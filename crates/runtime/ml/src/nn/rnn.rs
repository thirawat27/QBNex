//! Recurrent layers with PyTorch's `nn.RNN`, `nn.LSTM` and `nn.GRU` semantics
//! (always `batch_first=True`): input [N, T, F], output [N, T, H * directions].
//!
//! Weight names, shapes, gate order and equations are PyTorch's, so a state dict
//! moves between the two through safetensors:
//!
//! - `weight_ih_l{k}` [G*H, in], `weight_hh_l{k}` [G*H, H], `bias_ih_l{k}`,
//!   `bias_hh_l{k}` [G*H]; the backward direction adds `_reverse`.
//! - G = 1 (RNN), 4 (LSTM: gates i, f, g, o), 3 (GRU: gates r, z, n).
//! - GRU's candidate is `tanh(W_in x + b_in + r * (W_hn h + b_hn))`.
//!
//! Everything is built from the public [`Graph`] operations, so the layers train
//! (and run on whatever backend the graph uses) without operations of their own.

use std::sync::OnceLock;

use super::{dropout, param, uniform_init};
use crate::autograd::{Graph, Unary};
use crate::tensor::{Tensor, fmt_shape};
use crate::{Result, bail};

/// PyTorch's tensor names are built from the layer number; this is how far they go.
pub const MAX_LAYERS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// `h = act(W_ih x + b_ih + W_hh h + b_hh)`; `relu` swaps tanh for ReLU.
    Rnn { relu: bool },
    Lstm,
    Gru,
}

impl Cell {
    fn gates(self) -> usize {
        match self {
            Cell::Rnn { .. } => 1,
            Cell::Lstm => 4,
            Cell::Gru => 3,
        }
    }
}

/// The tensors of one layer in one direction.
#[derive(Clone, Copy, Debug)]
struct Weights {
    w_ih: usize,
    w_hh: usize,
    b_ih: Option<usize>,
    b_hh: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Rnn {
    pub cell: Cell,
    pub input: usize,
    pub hidden: usize,
    pub layers: usize,
    pub bidirectional: bool,
    /// Between stacked layers (not after the last), while training.
    pub dropout: f32,
    /// Keep only the final hidden state of the last layer: [N, H * directions].
    pub last: bool,
    /// Index: layer * directions + direction.
    weights: Vec<Weights>,
}

/// Names like `weight_ih_l1_reverse` have to be `&'static str` for the layer
/// listing; they are made once for every layer number the library allows.
fn names() -> &'static [&'static str] {
    static NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut v = Vec::new();
        for layer in 0..MAX_LAYERS {
            for suffix in ["", "_reverse"] {
                for kind in ["weight_ih", "weight_hh", "bias_ih", "bias_hh"] {
                    v.push(&*Box::leak(format!("{kind}_l{layer}{suffix}").into_boxed_str()));
                }
            }
        }
        v
    })
}

/// A recurrent layer with PyTorch's initialization: uniform in ±1/sqrt(hidden).
#[allow(clippy::too_many_arguments)]
pub fn recurrent(g: &mut Graph, cell: Cell, input: usize, hidden: usize, layers: usize, bidirectional: bool, dropout: f32, bias: bool, last: bool) -> Result<Rnn> {
    if input == 0 || hidden == 0 {
        bail!("a recurrent layer needs an input size and a hidden size of at least 1");
    }
    if layers == 0 || layers > MAX_LAYERS {
        bail!("a recurrent layer stacks 1 to {MAX_LAYERS} layers, got {layers}");
    }
    if !(0.0..1.0).contains(&dropout) {
        bail!("dropout between recurrent layers is a fraction in [0, 1), got {dropout}");
    }
    let dirs = if bidirectional { 2 } else { 1 };
    let rows = cell.gates() * hidden;
    let mut weights = Vec::new();
    for layer in 0..layers {
        let width = if layer == 0 { input } else { hidden * dirs };
        for _ in 0..dirs {
            let w_ih = param(g, uniform_init(&[rows, width], hidden), true);
            let w_hh = param(g, uniform_init(&[rows, hidden], hidden), true);
            let b_ih = bias.then(|| param(g, uniform_init(&[rows], hidden), true));
            let b_hh = bias.then(|| param(g, uniform_init(&[rows], hidden), true));
            weights.push(Weights { w_ih, w_hh, b_ih, b_hh });
        }
    }
    Ok(Rnn { cell, input, hidden, layers, bidirectional, dropout, last, weights })
}

impl Rnn {
    pub fn name(&self) -> &'static str {
        match self.cell {
            Cell::Rnn { .. } => "RNN",
            Cell::Lstm => "LSTM",
            Cell::Gru => "GRU",
        }
    }

    /// Named tensors in PyTorch's order, trainable.
    pub(super) fn tensors(&self) -> Vec<(&'static str, usize, bool)> {
        let dirs = self.dirs();
        let table = names();
        let mut out = Vec::new();
        for (i, w) in self.weights.iter().enumerate() {
            let (layer, dir) = (i / dirs, i % dirs);
            let base = (layer * 2 + dir) * 4;
            out.push((table[base], w.w_ih, true));
            out.push((table[base + 1], w.w_hh, true));
            if let Some(b) = w.b_ih {
                out.push((table[base + 2], b, true));
            }
            if let Some(b) = w.b_hh {
                out.push((table[base + 3], b, true));
            }
        }
        out
    }

    fn dirs(&self) -> usize {
        if self.bidirectional { 2 } else { 1 }
    }
}

pub(super) fn forward(g: &mut Graph, r: &Rnn, x: usize, training: bool) -> Result<usize> {
    let s = g.value(x)?.shape().to_vec();
    let &[n, t, f] = s.as_slice() else { bail!("{} needs (N, T, features), got {}", r.name(), fmt_shape(&s)) };
    if f != r.input {
        bail!("{} takes {} features per step, got {}", r.name(), r.input, f);
    }
    if t == 0 {
        bail!("{} needs at least one time step", r.name());
    }
    let dirs = r.dirs();
    let mut seq = x;
    for layer in 0..r.layers {
        let is_last = layer + 1 == r.layers;
        let want_seq = !(is_last && r.last);
        let mut outs = Vec::new();
        let mut finals = Vec::new();
        for dir in 0..dirs {
            let (o, h) = run_direction(g, r, &r.weights[layer * dirs + dir], seq, (n, t), dir == 1, want_seq)?;
            outs.push(o);
            finals.push(h);
        }
        if is_last {
            return if r.last { cat(g, &finals, 1) } else { cat(g, &outs, 2) };
        }
        seq = cat(g, &outs, 2)?;
        seq = dropout(g, seq, r.dropout, training)?;
    }
    unreachable!("a recurrent layer has at least one layer")
}

fn cat(g: &mut Graph, parts: &[usize], axis: isize) -> Result<usize> {
    if parts.len() == 1 { Ok(parts[0]) } else { g.concat(parts, axis) }
}

/// One direction of one layer over the whole sequence: the outputs [N, T, H]
/// (when wanted, else a placeholder) and the final hidden state [N, H].
fn run_direction(g: &mut Graph, r: &Rnn, w: &Weights, x: usize, (n, t): (usize, usize), reverse: bool, want_seq: bool) -> Result<(usize, usize)> {
    let hid = r.hidden;
    let rows = r.cell.gates() * hid;
    let w_ih_t = g.transpose(w.w_ih, 0, 1)?;
    let w_hh_t = g.transpose(w.w_hh, 0, 1)?;
    // the input side of every step in one product
    let mut xi = g.matmul(x, w_ih_t)?; // [N, T, G*H]
    if let Some(b) = w.b_ih {
        xi = g.add(xi, b)?;
    }
    // everything but the GRU adds both biases to the same sum, so fold b_hh in once
    let fold_hh = !matches!(r.cell, Cell::Gru);
    if fold_hh && let Some(b) = w.b_hh {
        xi = g.add(xi, b)?;
    }
    let zeros = |g: &mut Graph| g.leaf(Tensor::zeros(&[n, hid]), false);
    let mut h = zeros(g);
    let mut c = zeros(g);
    let order: Vec<usize> = if reverse { (0..t).rev().collect() } else { (0..t).collect() };
    let mut outs = Vec::with_capacity(t);
    for &step in &order {
        let xt = g.slice(xi, 1, step as isize, step as isize + 1, 1)?;
        let xt = g.reshape(xt, &[n as isize, rows as isize])?;
        let mut hh = g.matmul(h, w_hh_t)?; // [N, G*H]
        if !fold_hh && let Some(b) = w.b_hh {
            hh = g.add(hh, b)?;
        }
        (h, c) = match r.cell {
            Cell::Rnn { relu } => {
                let pre = g.add(xt, hh)?;
                (g.unary(pre, if relu { Unary::Relu } else { Unary::Tanh })?, c)
            }
            Cell::Lstm => {
                let gates = g.add(xt, hh)?;
                let gi = gate(g, gates, 0, hid)?;
                let gf = gate(g, gates, 1, hid)?;
                let gg = gate(g, gates, 2, hid)?;
                let go = gate(g, gates, 3, hid)?;
                let i = g.unary(gi, Unary::Sigmoid)?;
                let f = g.unary(gf, Unary::Sigmoid)?;
                let cand = g.unary(gg, Unary::Tanh)?;
                let o = g.unary(go, Unary::Sigmoid)?;
                let keep = g.mul(f, c)?;
                let add = g.mul(i, cand)?;
                let c2 = g.add(keep, add)?;
                let tc = g.unary(c2, Unary::Tanh)?;
                (g.mul(o, tc)?, c2)
            }
            Cell::Gru => {
                let (xr, xz, xn) = (gate(g, xt, 0, hid)?, gate(g, xt, 1, hid)?, gate(g, xt, 2, hid)?);
                let (hr, hz, hn) = (gate(g, hh, 0, hid)?, gate(g, hh, 1, hid)?, gate(g, hh, 2, hid)?);
                let rs = g.add(xr, hr)?;
                let zs = g.add(xz, hz)?;
                let rg = g.unary(rs, Unary::Sigmoid)?;
                let zg = g.unary(zs, Unary::Sigmoid)?;
                let gated = g.mul(rg, hn)?;
                let pre = g.add(xn, gated)?;
                let cand = g.unary(pre, Unary::Tanh)?;
                // (1 - z) * n + z * h
                let diff = g.sub(h, cand)?;
                let mix = g.mul(zg, diff)?;
                (g.add(cand, mix)?, c)
            }
        };
        if want_seq {
            outs.push(g.reshape(h, &[n as isize, 1, hid as isize])?);
        }
    }
    if !want_seq {
        return Ok((h, h));
    }
    if reverse {
        outs.reverse();
    }
    Ok((g.concat(&outs, 1)?, h))
}

/// Columns `k*H .. (k+1)*H` of a [N, G*H] sum.
fn gate(g: &mut Graph, x: usize, k: usize, hid: usize) -> Result<usize> {
    g.slice(x, 1, (k * hid) as isize, ((k + 1) * hid) as isize, 1)
}

/// [N, T, F] -> [N, F]: the last time step.
pub(super) fn last_step(g: &mut Graph, x: usize) -> Result<usize> {
    let s = g.value(x)?.shape().to_vec();
    let &[n, t, f] = s.as_slice() else { bail!("the last time step needs (N, T, features), got {}", fmt_shape(&s)) };
    if t == 0 {
        bail!("the last time step of an empty sequence");
    }
    let one = g.select(x, 1, &[t - 1])?;
    g.reshape(one, &[n as isize, f as isize])
}
