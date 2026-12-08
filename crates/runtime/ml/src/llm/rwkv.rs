//! RWKV-4's blocks, as transformers' `modeling_rwkv.py` runs them on the CPU:
//! time mixing (each position's input mixed with the previous position's, a
//! key, value and receptance from it, and the WKV recurrence: a running
//! average of the values weighted by exp(key) that decays by exp(-exp(w))
//! each step, with a bonus `u` for the current one), then channel mixing
//! (the same input mix, a squared-ReLU feed-forward gated by the
//! receptance). Both read LayerNorms of the stream and add back to it. The
//! state a block carries on is fixed in size: the last input of each mix and
//! the recurrence's numerator, denominator and their common exponent.

use crate::llm::Matrix;
use crate::{MlError, Result};

/// One block's weights.
pub(super) struct RwkvWeights {
    /// The norm block 0 puts on the embedding first.
    pub pre_ln: Option<(Vec<f32>, Vec<f32>)>,
    pub ln1: (Vec<f32>, Vec<f32>),
    pub ln2: (Vec<f32>, Vec<f32>),
    /// -exp(time_decay): the log of how much the running sums keep each step.
    pub decay: Vec<f32>,
    /// time_first: the bonus of the current position.
    pub first: Vec<f32>,
    /// How much of the current input the key, value and receptance take (the rest from the previous one).
    pub att_mix: [Vec<f32>; 3],
    pub key: Matrix,
    pub value: Matrix,
    pub receptance: Matrix,
    pub output: Matrix,
    /// The same for the key and receptance of the channel mixing.
    pub ffn_mix: [Vec<f32>; 2],
    pub ffn_key: Matrix,
    pub ffn_receptance: Matrix,
    pub ffn_value: Matrix,
}

impl RwkvWeights {
    pub fn matrices(&self) -> [&Matrix; 7] {
        [&self.key, &self.value, &self.receptance, &self.output, &self.ffn_key, &self.ffn_receptance, &self.ffn_value]
    }

    fn vectors(&self) -> usize {
        let pair = |p: &(Vec<f32>, Vec<f32>)| p.0.len() + p.1.len();
        self.pre_ln.as_ref().map_or(0, pair) + pair(&self.ln1) + pair(&self.ln2) + self.decay.len() + self.first.len() + self.att_mix.iter().chain(&self.ffn_mix).map(Vec::len).sum::<usize>()
    }

    pub fn params(&self) -> usize {
        self.matrices().iter().map(|m| m.rows * m.cols).sum::<usize>() + self.vectors()
    }

    pub fn bytes(&self) -> usize {
        self.matrices().iter().map(|m| m.bytes()).sum::<usize>() + self.vectors() * 4
    }
}

/// One block's tensors as they are read, before they are checked.
#[derive(Default)]
pub(super) struct RwkvParts {
    pub pre_ln: [Option<Vec<f32>>; 2],
    pub ln1: [Option<Vec<f32>>; 2],
    pub ln2: [Option<Vec<f32>>; 2],
    pub decay: Option<Vec<f32>>,
    pub first: Option<Vec<f32>>,
    pub att_mix: [Option<Vec<f32>>; 3],
    pub att: [Option<Matrix>; 4],
    pub ffn_mix: [Option<Vec<f32>>; 2],
    pub ffn: [Option<Matrix>; 3],
}

impl RwkvParts {
    /// Checks the tensors of block `block` against the widths (`dim`, the
    /// attention's `att`, the feed-forward's `ffn`) and makes the block.
    /// `n` gives a tensor's name in the file from its name in the block.
    pub fn build(self, block: usize, dim: usize, att: usize, ffn: usize, n: &dyn Fn(&str) -> String) -> Result<RwkvWeights> {
        let vec = |v: Option<Vec<f32>>, len: usize, name: &str| -> Result<Vec<f32>> {
            let v = v.ok_or_else(|| MlError(format!("the model has no tensor \"{}\"", n(name))))?;
            if v.len() != len {
                return Err(MlError(format!("\"{}\" has {} values, config.json says {len}", n(name), v.len())));
            }
            Ok(v)
        };
        let mat = |m: Option<Matrix>, rows: usize, cols: usize, name: &str| -> Result<Matrix> {
            let m = m.ok_or_else(|| MlError(format!("the model has no tensor \"{}\"", n(name))))?;
            if (m.rows, m.cols) != (rows, cols) {
                return Err(MlError(format!("\"{}\" is {}x{}, config.json says {rows}x{cols}", n(name), m.rows, m.cols)));
            }
            Ok(m)
        };
        let [p0, p1] = self.pre_ln;
        let pre_ln = if block == 0 { Some((vec(p0, dim, "pre_ln.weight")?, vec(p1, dim, "pre_ln.bias")?)) } else { None };
        let [a0, a1] = self.ln1;
        let [b0, b1] = self.ln2;
        let [mk, mv, mr] = self.att_mix;
        let [k, v, r, o] = self.att;
        let [fk, fr] = self.ffn_mix;
        let [wk, wr, wv] = self.ffn;
        Ok(RwkvWeights {
            pre_ln,
            ln1: (vec(a0, dim, "ln1.weight")?, vec(a1, dim, "ln1.bias")?),
            ln2: (vec(b0, dim, "ln2.weight")?, vec(b1, dim, "ln2.bias")?),
            decay: vec(self.decay, att, "attention.time_decay")?.into_iter().map(|w| -w.exp()).collect(),
            first: vec(self.first, att, "attention.time_first")?,
            att_mix: [vec(mk, dim, "attention.time_mix_key")?, vec(mv, dim, "attention.time_mix_value")?, vec(mr, dim, "attention.time_mix_receptance")?],
            key: mat(k, att, dim, "attention.key.weight")?,
            value: mat(v, att, dim, "attention.value.weight")?,
            receptance: mat(r, att, dim, "attention.receptance.weight")?,
            output: mat(o, dim, att, "attention.output.weight")?,
            ffn_mix: [vec(fk, dim, "feed_forward.time_mix_key")?, vec(fr, dim, "feed_forward.time_mix_receptance")?],
            ffn_key: mat(wk, ffn, dim, "feed_forward.key.weight")?,
            ffn_receptance: mat(wr, dim, dim, "feed_forward.receptance.weight")?,
            ffn_value: mat(wv, dim, ffn, "feed_forward.value.weight")?,
        })
    }
}

/// What one block carries from one position to the next.
pub(super) struct RwkvState {
    att_x: Vec<f32>,
    ffn_x: Vec<f32>,
    num: Vec<f32>,
    den: Vec<f32>,
    /// The exponent the numerator and denominator are kept under.
    max: Vec<f32>,
}

impl RwkvState {
    pub fn new(dim: usize, att: usize) -> RwkvState {
        let mut s = RwkvState { att_x: vec![0.0; dim], ffn_x: vec![0.0; dim], num: vec![0.0; att], den: vec![0.0; att], max: vec![0.0; att] };
        s.reset();
        s
    }

    /// Back to the start of a sequence (transformers' state of None).
    fn reset(&mut self) {
        self.att_x.fill(0.0);
        self.ffn_x.fill(0.0);
        self.num.fill(0.0);
        self.den.fill(0.0);
        self.max.fill(-1e38);
    }
}

/// The working buffers of a forward pass.
#[derive(Default)]
pub(super) struct RwkvScratch {
    xn: Vec<f32>,
    mixed: [Vec<f32>; 3],
    wkv: Vec<f32>,
}

fn fit(v: &mut Vec<f32>, n: usize) -> &mut [f32] {
    if v.len() < n {
        v.resize(n, 0.0);
    }
    &mut v[..n]
}

/// LayerNorm of each row of `x` (width `w.len()`) into `out`.
fn layer_norm(x: &[f32], (w, b): &(Vec<f32>, Vec<f32>), eps: f32, out: &mut [f32]) {
    let d = w.len();
    for (row, o) in x.chunks_exact(d).zip(out.chunks_exact_mut(d)) {
        let mean = row.iter().sum::<f32>() / d as f32;
        let var = row.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / d as f32;
        let inv = 1.0 / (var + eps).sqrt();
        for i in 0..d {
            o[i] = (row[i] - mean) * inv * w[i] + b[i];
        }
    }
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// Each row of `xn` mixed with the row before it (the first with `prev`),
/// by `mix` per channel, into `out`.
fn shift_mix(xn: &[f32], prev: &[f32], mix: &[f32], out: &mut [f32]) {
    let d = mix.len();
    for (t, (row, o)) in xn.chunks_exact(d).zip(out.chunks_exact_mut(d)).enumerate() {
        let before = if t == 0 { prev } else { &xn[(t - 1) * d..t * d] };
        for i in 0..d {
            o[i] = row[i] * mix[i] + before[i] * (1.0 - mix[i]);
        }
    }
}

/// Runs block `w` over the `t` rows of the stream `x`, adding its two parts
/// to it and carrying `st` on (from the start when `fresh`).
pub(super) fn forward(w: &RwkvWeights, eps: f32, x: &mut [f32], t: usize, st: &mut RwkvState, fresh: bool, s: &mut RwkvScratch) {
    let d = w.ln1.0.len();
    let a = w.first.len();
    if fresh {
        st.reset();
    }
    if let Some(ln) = &w.pre_ln {
        let xn = fit(&mut s.xn, t * d);
        layer_norm(x, ln, eps, xn);
        x.copy_from_slice(xn);
    }
    // time mixing
    let xn = fit(&mut s.xn, t * d);
    layer_norm(x, &w.ln1, eps, xn);
    let [m0, m1, m2] = &mut s.mixed;
    let (mk, mv, mr) = (fit(m0, t * d), fit(m1, t * d), fit(m2, t * d));
    shift_mix(xn, &st.att_x, &w.att_mix[0], mk);
    shift_mix(xn, &st.att_x, &w.att_mix[1], mv);
    shift_mix(xn, &st.att_x, &w.att_mix[2], mr);
    st.att_x.copy_from_slice(&xn[(t - 1) * d..]);
    let k = w.key.matmul_t(mk, t);
    let v = w.value.matmul_t(mv, t);
    let r = w.receptance.matmul_t(mr, t);
    let wkv = fit(&mut s.wkv, t * a);
    for p in 0..t {
        for c in 0..a {
            let (kc, vc) = (k[p * a + c], v[p * a + c]);
            let (max, num, den) = (st.max[c], st.num[c], st.den[c]);
            let out_max = max.max(kc + w.first[c]);
            let (e1, e2) = ((max - out_max).exp(), (kc + w.first[c] - out_max).exp());
            wkv[p * a + c] = sigmoid(r[p * a + c]) * (e1 * num + e2 * vc) / (e1 * den + e2);
            let new_max = (max + w.decay[c]).max(kc);
            let (e1, e2) = ((max + w.decay[c] - new_max).exp(), (kc - new_max).exp());
            st.num[c] = e1 * num + e2 * vc;
            st.den[c] = e1 * den + e2;
            st.max[c] = new_max;
        }
    }
    let o = w.output.matmul_t(wkv, t);
    x.iter_mut().zip(&o).for_each(|(x, o)| *x += o);
    // channel mixing
    layer_norm(x, &w.ln2, eps, xn);
    shift_mix(xn, &st.ffn_x, &w.ffn_mix[0], mk);
    shift_mix(xn, &st.ffn_x, &w.ffn_mix[1], mr);
    st.ffn_x.copy_from_slice(&xn[(t - 1) * d..]);
    let mut h = w.ffn_key.matmul_t(mk, t);
    h.iter_mut().for_each(|v| *v = v.max(0.0) * v.max(0.0));
    let val = w.ffn_value.matmul_t(&h, t);
    let r = w.ffn_receptance.matmul_t(mr, t);
    x.iter_mut().zip(val.iter().zip(&r)).for_each(|(x, (v, r))| *x += sigmoid(*r) * v);
}
