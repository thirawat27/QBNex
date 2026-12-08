//! Training an adapter ([`Lora`]) on examples, on the CPU.
//!
//! The model's own weights stay frozen in whatever kind they are stored in:
//! the forward pass multiplies by them as inference does, and the backward
//! pass only needs `dy·W` from them (the gradient of their input), read a row
//! at a time. Only the adapters' A and B get gradients, and AdamW updates
//! them. The forward pass is inference's, written out to keep what the
//! backward pass needs: every block's inputs, the attention probabilities,
//! the feed-forward activations and each adapter's x·Aᵀ.
//!
//! The loss is the cross-entropy of the answer's tokens only (the prompt is
//! given, not learned), as fine-tuning on chat examples usually does.

use rayon::prelude::*;

use super::lora::{Lora, check_model};
use super::{Decoder, Moe, rms_norm, rms_norm_in_place, rotate, route};
use crate::llm::arch::{Act, Router};
use crate::llm::weights::{Matrix, dot};
use crate::{Result, bail};

/// One example: its token numbers, and where the answer starts (the tokens
/// from there on are what the model learns to write).
#[derive(Clone, Debug)]
pub struct Example {
    pub ids: Vec<u32>,
    pub answer_from: usize,
}

/// Refuses the models this training does not cover.
pub fn check(d: &Decoder) -> Result<()> {
    check_model(d)?;
    if d.cfg.experts.is_some() && !matches!(d.cfg.router, Router::Softmax) {
        bail!("{} models cannot be trained here yet: their experts are chosen in groups (Mixtral's mixture can)", d.cfg.arch);
    }
    Ok(())
}

/// What the backward pass needs of one block.
#[derive(Default)]
struct Tape {
    /// The block's input, and the attention's normalized input.
    x: Vec<f32>,
    a: Vec<f32>,
    /// Queries and keys before the per-head norm (models with one).
    q_pre: Vec<f32>,
    k_pre: Vec<f32>,
    /// Queries and keys after the norm, before the rotation.
    q_mid: Vec<f32>,
    k_mid: Vec<f32>,
    /// Rotated queries and keys, and the values.
    q: Vec<f32>,
    k: Vec<f32>,
    v: Vec<f32>,
    /// Attention probabilities [heads, t, t].
    p: Vec<f32>,
    /// The heads' outputs, the input of o_proj.
    att: Vec<f32>,
    /// After the attention's residual, and the feed-forward's normalized input.
    mid: Vec<f32>,
    b: Vec<f32>,
    /// Gate and up before the activation, and act(gate)·up.
    g: Vec<f32>,
    u: Vec<f32>,
    h: Vec<f32>,
    /// Each adapter's x·Aᵀ.
    xa: [Vec<f32>; 7],
    /// The attention's and the feed-forward part's outputs before their own
    /// norm (Gemma 2 and 3).
    o_raw: Vec<f32>,
    f_raw: Vec<f32>,
    /// The experts' part of a block of experts.
    moe: Option<MoeTape>,
}

/// What one expert did in a block of experts: the tokens routed to it, their
/// inputs, its activations and its outputs, a row per token.
#[derive(Default)]
struct ExpertTape {
    tokens: Vec<usize>,
    x: Vec<f32>,
    g: Vec<f32>,
    u: Vec<f32>,
    h: Vec<f32>,
    y: Vec<f32>,
}

struct MoeTape {
    experts: Vec<ExpertTape>,
    /// Per token: each chosen expert, the token's row in its tape, and its weight.
    chosen: Vec<Vec<(usize, usize, f32)>>,
}

/// The forward pass of one example.
struct Pass {
    tapes: Vec<Tape>,
    /// The last block's output.
    last: Vec<f32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
    /// The rotation of the blocks with their own (Gemma 3's local blocks).
    cos_local: Vec<f32>,
    sin_local: Vec<f32>,
}

/// cos and sin of positions 0..t from `r`.
fn rope_rows(r: &super::RopeTables, t: usize) -> (Vec<f32>, Vec<f32>) {
    let half = r.inv_freq.len();
    if t <= r.rows() {
        (r.cos[..t * half].to_vec(), r.sin[..t * half].to_vec())
    } else {
        let (mut cs, mut sn) = (vec![0.0; t * half], vec![0.0; t * half]);
        r.fill(0, &mut cs, &mut sn);
        (cs, sn)
    }
}

/// The experts' part of a block for the normalized input `b` [t, dim]:
/// Mixtral's mixture, its output and what its backward pass needs.
fn moe_fwd(moe: &Moe, d: &Decoder, b: &[f32], t: usize) -> (Vec<f32>, MoeTape) {
    let c = &d.cfg;
    let (dim, n) = (c.dim, moe.experts.len());
    let k = c.experts.map_or(1, |e| e.1);
    let logits = frozen(&moe.router, b, t);
    let mut experts: Vec<ExpertTape> = (0..n).map(|_| ExpertTape::default()).collect();
    let mut chosen = vec![Vec::with_capacity(k); t];
    for i in 0..t {
        let (ids, ws) = route(&logits[i * n..(i + 1) * n], k, &c.router, moe.bias.as_deref());
        for s in 0..k {
            let e = &mut experts[ids[s]];
            chosen[i].push((ids[s], e.tokens.len(), ws[s]));
            e.tokens.push(i);
            e.x.extend_from_slice(&b[i * dim..(i + 1) * dim]);
        }
    }
    for (e, et) in moe.experts.iter().zip(&mut experts) {
        let m = et.tokens.len();
        if m == 0 {
            continue;
        }
        et.g = frozen(&e.gate, &et.x, m);
        et.u = frozen(&e.up, &et.x, m);
        et.h = et.g.iter().zip(&et.u).map(|(&g, &u)| act(c.act, g).0 * u).collect();
        et.y = frozen(&e.down, &et.h, m);
    }
    let mut f = vec![0.0f32; t * dim];
    for (i, ch) in chosen.iter().enumerate() {
        for &(e, row, w) in ch {
            f[i * dim..(i + 1) * dim].iter_mut().zip(&experts[e].y[row * dim..(row + 1) * dim]).for_each(|(o, &y)| *o += w * y);
        }
    }
    (f, MoeTape { experts, chosen })
}

/// The backward pass of the experts' part: `db` += the gradient of its input for `df`.
fn moe_back(moe: &Moe, d: &Decoder, tape: &MoeTape, df: &[f32], t: usize, db: &mut [f32]) {
    let c = &d.cfg;
    let (dim, n) = (c.dim, moe.experts.len());
    // the weights are a softmax over the chosen experts' router scores
    let mut dlogits = vec![0.0f32; t * n];
    for (i, ch) in tape.chosen.iter().enumerate() {
        let dfi = &df[i * dim..(i + 1) * dim];
        let dw: Vec<f32> = ch.iter().map(|&(e, row, _)| dot(dfi, &tape.experts[e].y[row * dim..(row + 1) * dim])).collect();
        let mean: f32 = ch.iter().zip(&dw).map(|(&(_, _, w), &g)| w * g).sum();
        for (&(e, _, w), &g) in ch.iter().zip(&dw) {
            dlogits[i * n + e] += w * (g - mean);
        }
    }
    let mut dy: Vec<Vec<f32>> = tape.experts.iter().map(|e| vec![0.0f32; e.tokens.len() * dim]).collect();
    for (i, ch) in tape.chosen.iter().enumerate() {
        for &(e, row, w) in ch {
            dy[e][row * dim..(row + 1) * dim].iter_mut().zip(&df[i * dim..(i + 1) * dim]).for_each(|(a, &g)| *a += w * g);
        }
    }
    for ((e, et), dye) in moe.experts.iter().zip(&tape.experts).zip(&dy) {
        let m = et.tokens.len();
        if m == 0 {
            continue;
        }
        let f = e.gate.rows;
        let mut dh = vec![0.0f32; m * f];
        frozen_back(&e.down, dye, m, &mut dh);
        let (mut dg, mut du) = (vec![0.0f32; m * f], vec![0.0f32; m * f]);
        for j in 0..m * f {
            let (a, slope) = act(c.act, et.g[j]);
            dg[j] = dh[j] * et.u[j] * slope;
            du[j] = dh[j] * a;
        }
        let mut dx = vec![0.0f32; m * dim];
        frozen_back(&e.gate, &dg, m, &mut dx);
        frozen_back(&e.up, &du, m, &mut dx);
        for (row, &i) in et.tokens.iter().enumerate() {
            db[i * dim..(i + 1) * dim].iter_mut().zip(&dx[row * dim..(row + 1) * dim]).for_each(|(a, &g)| *a += g);
        }
    }
    frozen_back(&moe.router, &dlogits, t, db);
}

/// `x` [t, inputs] times the frozen `w` [outputs, inputs]ᵀ: [t, outputs].
fn frozen(w: &Matrix, x: &[f32], t: usize) -> Vec<f32> {
    let mut y = vec![0.0; t * w.rows];
    w.matmul_t_into(x, t, &mut y);
    y
}

/// `dx` [t, inputs] += `dy` [t, outputs] times the frozen `w` [outputs, inputs].
fn frozen_back(w: &Matrix, dy: &[f32], t: usize, dx: &mut [f32]) {
    let (n, k) = (w.rows, w.cols);
    // one sum per thread over its share of the rows (each row unpacked once),
    // then the sums added up a slice of dx at a time
    let shares = rayon::current_num_threads().clamp(1, n.max(1));
    let per = n.div_ceil(shares);
    let parts: Vec<Vec<f32>> = (0..shares)
        .into_par_iter()
        .map(|s| {
            let (mut acc, mut row) = (vec![0.0f32; t * k], vec![0.0f32; k]);
            for r in s * per..((s + 1) * per).min(n) {
                w.row_into(r, &mut row);
                for i in 0..t {
                    let g = dy[i * n + r];
                    if g != 0.0 {
                        acc[i * k..(i + 1) * k].iter_mut().zip(&row).for_each(|(a, &w)| *a += g * w);
                    }
                }
            }
            acc
        })
        .collect();
    dx.par_chunks_mut(k).enumerate().for_each(|(i, d)| {
        for p in &parts {
            d.iter_mut().zip(&p[i * k..(i + 1) * k]).for_each(|(x, &y)| *x += y);
        }
    });
}

/// The backward pass of RMSNorm: `dx` += the gradient of `x` for `dy`.
fn rms_norm_back(x: &[f32], w: &[f32], eps: f32, plus_one: bool, dy: &[f32], dx: &mut [f32]) {
    let n = w.len();
    for ((xr, gr), dr) in x.chunks_exact(n).zip(dy.chunks_exact(n)).zip(dx.chunks_exact_mut(n)) {
        let inv = 1.0 / (xr.iter().map(|v| v * v).sum::<f32>() / n as f32 + eps).sqrt();
        let wg = |i: usize| gr[i] * if plus_one { 1.0 + w[i] } else { w[i] };
        let s: f32 = (0..n).map(|i| wg(i) * xr[i]).sum();
        let k = inv * inv * inv * s / n as f32;
        for i in 0..n {
            dr[i] += inv * wg(i) - xr[i] * k;
        }
    }
}

/// The activation and its slope at `g`.
fn act(a: Act, g: f32) -> (f32, f32) {
    match a {
        Act::Silu => {
            let s = 1.0 / (1.0 + (-g).exp());
            (g * s, s * (1.0 + g * (1.0 - s)))
        }
        Act::GeluTanh => {
            const C: f32 = 0.797_884_6;
            let th = (C * (g + 0.044715 * g * g * g)).tanh();
            (0.5 * g * (1.0 + th), 0.5 * (1.0 + th) + 0.5 * g * (1.0 - th * th) * C * (1.0 + 3.0 * 0.044715 * g * g))
        }
    }
}

/// Adds adapter `w` of block `li` to `y` for the rows `x`, keeping x·Aᵀ in `xa`.
fn lora_fwd(lora: &Lora, li: usize, w: usize, x: &[f32], t: usize, y: &mut [f32], xa: &mut Vec<f32>) {
    if let Some(p) = &lora.layers[li][w] {
        p.add(x, t, lora.scale, y, xa);
    }
}

/// The gradients of one adapter's A and B.
pub type PairGrads = Option<(Vec<f32>, Vec<f32>)>;

/// Gradients of every adapter, shaped as the adapter.
pub struct Grads {
    pub layers: Vec<[PairGrads; 7]>,
}

impl Grads {
    fn zero(lora: &Lora) -> Grads {
        Grads { layers: lora.layers.iter().map(|l| std::array::from_fn(|w| l[w].as_ref().map(|p| (vec![0.0; p.a.len()], vec![0.0; p.b.len()])))).collect() }
    }
}

/// The backward pass of adapter `w` of block `li`: its gradients into `gr`,
/// and the gradient of its input `x` added to `dx`.
#[allow(clippy::too_many_arguments)]
fn lora_back(lora: &Lora, li: usize, w: usize, x: &[f32], xa: &[f32], dy: &[f32], t: usize, gr: &mut Grads, dx: &mut [f32]) {
    let (Some(p), Some((ga, gb))) = (&lora.layers[li][w], &mut gr.layers[li][w]) else { return };
    let (r, s) = (p.rank(), lora.scale);
    let mut du = vec![0.0f32; t * r];
    for i in 0..t {
        let (dyr, xar) = (&dy[i * p.outputs..(i + 1) * p.outputs], &xa[i * r..(i + 1) * r]);
        for (o, &g) in dyr.iter().enumerate() {
            if g == 0.0 {
                continue;
            }
            let g = s * g;
            let br = &p.b[o * r..(o + 1) * r];
            for k in 0..r {
                gb[o * r + k] += g * xar[k];
                du[i * r + k] += g * br[k];
            }
        }
    }
    for i in 0..t {
        let xr = &x[i * p.inputs..(i + 1) * p.inputs];
        let dxr = &mut dx[i * p.inputs..(i + 1) * p.inputs];
        for k in 0..r {
            let g = du[i * r + k];
            let ar = &p.a[k * p.inputs..(k + 1) * p.inputs];
            ga[k * p.inputs..(k + 1) * p.inputs].iter_mut().zip(xr).for_each(|(a, &v)| *a += g * v);
            dxr.iter_mut().zip(ar).for_each(|(d, &a)| *d += g * a);
        }
    }
}

/// The forward pass over `ids`, keeping what the backward pass needs.
fn forward(d: &Decoder, lora: &Lora, ids: &[u32]) -> Pass {
    let c = &d.cfg;
    let t = ids.len();
    let (dim, hd) = (c.dim, c.head_dim);
    let (qd, kd, heads, group) = (c.heads * hd, c.kv_heads * hd, c.heads, c.heads / c.kv_heads);
    let (r, _) = d.rope_for(None, t);
    let half = r.inv_freq.len();
    let (cos, sin) = rope_rows(r, t);
    let (cos_local, sin_local) = d.rope_local.as_ref().map_or((Vec::new(), Vec::new()), |r| rope_rows(r, t));
    let softcap = c.attn_softcap;
    let mut x = vec![0.0f32; t * dim];
    for (row, &id) in x.chunks_exact_mut(dim).zip(ids) {
        d.embed.row_into(id as usize, row);
        if let Some(sc) = c.embed_scale {
            row.iter_mut().for_each(|v| *v *= sc);
        }
    }
    let scale = c.scale();
    let mut tapes = Vec::with_capacity(d.layers.len());
    for (li, l) in d.layers.iter().enumerate() {
        let mut tp = Tape { x: x.clone(), ..Tape::default() };
        tp.a = vec![0.0; t * dim];
        rms_norm(&x, &l.attn_norm, c.eps, c.norm_plus_one, &mut tp.a);
        let mut q = frozen(&l.q, &tp.a, t);
        let mut k = frozen(&l.k, &tp.a, t);
        let mut v = frozen(&l.v, &tp.a, t);
        for (y, b) in [(&mut q, &l.q_bias), (&mut k, &l.k_bias), (&mut v, &l.v_bias)] {
            if let Some(b) = b {
                super::add_rows(y, b);
            }
        }
        let [x0, x1, x2, x3, x4, x5, x6] = &mut tp.xa;
        lora_fwd(lora, li, 0, &tp.a, t, &mut q, x0);
        lora_fwd(lora, li, 1, &tp.a, t, &mut k, x1);
        lora_fwd(lora, li, 2, &tp.a, t, &mut v, x2);
        if let (Some(qn), Some(kn)) = (&l.q_norm, &l.k_norm) {
            tp.q_pre = q.clone();
            tp.k_pre = k.clone();
            super::rms_norm_in_place(&mut q, qn, c.eps, c.norm_plus_one);
            super::rms_norm_in_place(&mut k, kn, c.eps, c.norm_plus_one);
        }
        tp.q_mid = q.clone();
        tp.k_mid = k.clone();
        let (cos, sin) = if c.local_rope(li) { (&cos_local, &sin_local) } else { (&cos, &sin) };
        for i in 0..t {
            let (cs, sn) = (&cos[i * half..(i + 1) * half], &sin[i * half..(i + 1) * half]);
            q[i * qd..(i + 1) * qd].chunks_exact_mut(hd).for_each(|h| rotate(h, cs, sn, c.rope.style));
            k[i * kd..(i + 1) * kd].chunks_exact_mut(hd).for_each(|h| rotate(h, cs, sn, c.rope.style));
        }
        let window = c.window(li);
        let mut p = vec![0.0f32; heads * t * t];
        let mut att = vec![0.0f32; t * qd];
        p.par_chunks_mut(t * t).zip(0..heads).for_each(|(ph, h)| {
            let g = h / group;
            for i in 0..t {
                let start = window.map_or(0, |w| (i + 1).saturating_sub(w));
                let row = &mut ph[i * t..(i + 1) * t];
                let qh = &q[i * qd + h * hd..i * qd + (h + 1) * hd];
                let mut m = f32::NEG_INFINITY;
                for j in start..=i {
                    row[j] = dot(qh, &k[j * kd + g * hd..j * kd + (g + 1) * hd]) * scale;
                    if let Some(cap) = softcap {
                        row[j] = cap * (row[j] / cap).tanh();
                    }
                    m = m.max(row[j]);
                }
                let mut sum = 0.0;
                for v in &mut row[start..=i] {
                    *v = (*v - m).exp();
                    sum += *v;
                }
                row[start..=i].iter_mut().for_each(|v| *v /= sum);
            }
        });
        for h in 0..heads {
            let g = h / group;
            for i in 0..t {
                let out = &mut att[i * qd + h * hd..i * qd + (h + 1) * hd];
                for j in 0..=i {
                    let pj = p[h * t * t + i * t + j];
                    if pj != 0.0 {
                        out.iter_mut().zip(&v[j * kd + g * hd..j * kd + (g + 1) * hd]).for_each(|(o, &x)| *o += pj * x);
                    }
                }
            }
        }
        let mut o = frozen(&l.o, &att, t);
        if let Some(b) = &l.o_bias {
            super::add_rows(&mut o, b);
        }
        lora_fwd(lora, li, 3, &att, t, &mut o, x3);
        if let Some(w) = &l.post_attn_norm {
            tp.o_raw = o.clone();
            rms_norm_in_place(&mut o, w, c.eps, c.norm_plus_one);
        }
        x.iter_mut().zip(&o).for_each(|(a, b)| *a += b);
        tp.mid = x.clone();
        tp.b = vec![0.0; t * dim];
        rms_norm(&x, &l.ffn_norm, c.eps, c.norm_plus_one, &mut tp.b);
        let mut f = if let Some(moe) = &l.moe {
            let (f, mt) = moe_fwd(moe, d, &tp.b, t);
            tp.moe = Some(mt);
            f
        } else {
            let mut g = frozen(&l.gate, &tp.b, t);
            let mut u = frozen(&l.up, &tp.b, t);
            lora_fwd(lora, li, 4, &tp.b, t, &mut g, x4);
            lora_fwd(lora, li, 5, &tp.b, t, &mut u, x5);
            let h: Vec<f32> = g.iter().zip(&u).map(|(&g, &u)| act(c.act, g).0 * u).collect();
            let mut f = frozen(&l.down, &h, t);
            lora_fwd(lora, li, 6, &h, t, &mut f, x6);
            (tp.g, tp.u, tp.h) = (g, u, h);
            f
        };
        if let Some(w) = &l.post_ffn_norm {
            tp.f_raw = f.clone();
            rms_norm_in_place(&mut f, w, c.eps, c.norm_plus_one);
        }
        x.iter_mut().zip(&f).for_each(|(a, b)| *a += b);
        (tp.q, tp.k, tp.v, tp.p, tp.att) = (q, k, v, p, att);
        tapes.push(tp);
    }
    Pass { tapes, last: x, cos, sin, cos_local, sin_local }
}

/// The model's output layer.
fn head(d: &Decoder) -> &Matrix {
    d.head.as_ref().unwrap_or(&d.embed)
}

/// Scores [t, vocab] of every position of `ids` with the adapter: the
/// training pass's forward, for tests against inference.
pub fn logits(d: &Decoder, lora: &Lora, ids: &[u32]) -> Vec<f32> {
    let c = &d.cfg;
    let p = forward(d, lora, ids);
    let mut n = vec![0.0; p.last.len()];
    rms_norm(&p.last, &d.norm, c.eps, c.norm_plus_one, &mut n);
    let mut s = frozen(head(d), &n, ids.len());
    super::softcap_scores(&mut s, c.final_softcap);
    s
}

/// The loss of `ex` (summed over its answer tokens) and how many tokens that
/// is; with `grads`, the adapter's gradients of that sum times `weight` are added.
pub fn loss_and_grads(d: &Decoder, lora: &Lora, ex: &Example, weight: f32, grads: Option<&mut Grads>) -> Result<(f32, usize)> {
    let c = &d.cfg;
    let (ids, t) = (&ex.ids, ex.ids.len());
    if t < 2 || ex.answer_from == 0 || ex.answer_from >= t {
        bail!("an example needs a prompt and an answer of at least one token");
    }
    if let Some(&id) = ids.iter().find(|&&id| id as usize >= c.vocab) {
        bail!("token {id} is out of range for a vocabulary of {}", c.vocab);
    }
    let pass = forward(d, lora, ids);
    // position p predicts token p + 1; the answer's tokens are the ones learned
    let rows: Vec<usize> = (ex.answer_from - 1..t - 1).collect();
    let dim = c.dim;
    let mut n = vec![0.0; t * dim];
    rms_norm(&pass.last, &d.norm, c.eps, c.norm_plus_one, &mut n);
    let sel: Vec<f32> = rows.iter().flat_map(|&p| n[p * dim..(p + 1) * dim].iter().copied()).collect();
    let mut scores = frozen(head(d), &sel, rows.len());
    super::softcap_scores(&mut scores, c.final_softcap);
    let v = c.vocab;
    let mut loss = 0.0f32;
    let mut dscores = vec![0.0f32; scores.len()];
    for (k, &p) in rows.iter().enumerate() {
        let s = &scores[k * v..(k + 1) * v];
        let m = s.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let sum: f32 = s.iter().map(|x| (x - m).exp()).sum();
        let target = ids[p + 1] as usize;
        loss += m + sum.ln() - s[target];
        for (dv, &x) in dscores[k * v..(k + 1) * v].iter_mut().zip(s) {
            *dv = (x - m).exp() / sum * weight;
        }
        dscores[k * v + target] -= weight;
    }
    // through Gemma 2's soft cap, cap·tanh(x / cap), whose slope is 1 - (s / cap)²
    if let Some(cap) = c.final_softcap {
        dscores.iter_mut().zip(&scores).for_each(|(g, &s)| *g *= 1.0 - (s / cap) * (s / cap));
    }
    let Some(gr) = grads else { return Ok((loss, rows.len())) };
    backward(d, lora, &pass, &rows, &dscores, gr);
    Ok((loss, rows.len()))
}

/// Gradients of the adapters from the gradient of the scores at `rows`.
fn backward(d: &Decoder, lora: &Lora, pass: &Pass, rows: &[usize], dscores: &[f32], gr: &mut Grads) {
    let c = &d.cfg;
    let t = pass.last.len() / c.dim;
    let (dim, hd) = (c.dim, c.head_dim);
    let (qd, kd, heads, group) = (c.heads * hd, c.kv_heads * hd, c.heads, c.heads / c.kv_heads);
    let half = pass.cos.len() / t.max(1);
    let neg_sin: Vec<f32> = pass.sin.iter().map(|v| -v).collect();
    let neg_sin_local: Vec<f32> = pass.sin_local.iter().map(|v| -v).collect();
    let scale = c.scale();
    let softcap = c.attn_softcap;
    // the gradient of a norm's input for `dy` when there is a norm, else `dy`
    let through = |raw: &[f32], w: &Option<Vec<f32>>, dy: &[f32]| -> Vec<f32> {
        match w {
            Some(w) => {
                let mut g = vec![0.0f32; dy.len()];
                rms_norm_back(raw, w, c.eps, c.norm_plus_one, dy, &mut g);
                g
            }
            None => dy.to_vec(),
        }
    };
    let mut dsel = vec![0.0f32; rows.len() * dim];
    frozen_back(head(d), dscores, rows.len(), &mut dsel);
    let mut dn = vec![0.0f32; t * dim];
    for (k, &p) in rows.iter().enumerate() {
        dn[p * dim..(p + 1) * dim].copy_from_slice(&dsel[k * dim..(k + 1) * dim]);
    }
    let mut dx = vec![0.0f32; t * dim];
    rms_norm_back(&pass.last, &d.norm, c.eps, c.norm_plus_one, &dn, &mut dx);
    for (li, (l, tp)) in d.layers.iter().zip(&pass.tapes).enumerate().rev() {
        // the feed-forward part: dx is the gradient of the block's output
        let df = through(&tp.f_raw, &l.post_ffn_norm, &dx);
        let mut db = vec![0.0f32; t * dim];
        if let (Some(moe), Some(mt)) = (&l.moe, &tp.moe) {
            moe_back(moe, d, mt, &df, t, &mut db);
        } else {
            let ffn = l.gate.rows;
            let mut dh = vec![0.0f32; t * ffn];
            frozen_back(&l.down, &df, t, &mut dh);
            lora_back(lora, li, 6, &tp.h, &tp.xa[6], &df, t, gr, &mut dh);
            let (mut dg, mut du) = (vec![0.0f32; t * ffn], vec![0.0f32; t * ffn]);
            for i in 0..t * ffn {
                let (f, slope) = act(c.act, tp.g[i]);
                dg[i] = dh[i] * tp.u[i] * slope;
                du[i] = dh[i] * f;
            }
            frozen_back(&l.gate, &dg, t, &mut db);
            frozen_back(&l.up, &du, t, &mut db);
            lora_back(lora, li, 4, &tp.b, &tp.xa[4], &dg, t, gr, &mut db);
            lora_back(lora, li, 5, &tp.b, &tp.xa[5], &du, t, gr, &mut db);
        }
        let mut dmid = dx;
        rms_norm_back(&tp.mid, &l.ffn_norm, c.eps, c.norm_plus_one, &db, &mut dmid);
        // the attention part
        let dout = through(&tp.o_raw, &l.post_attn_norm, &dmid);
        let mut datt = vec![0.0f32; t * qd];
        frozen_back(&l.o, &dout, t, &mut datt);
        lora_back(lora, li, 3, &tp.att, &tp.xa[3], &dout, t, gr, &mut datt);
        let (mut dq, mut dk, mut dv) = (vec![0.0f32; t * qd], vec![0.0f32; t * kd], vec![0.0f32; t * kd]);
        for h in 0..heads {
            let g = h / group;
            let ph = &tp.p[h * t * t..(h + 1) * t * t];
            let mut dp = vec![0.0f32; t];
            for i in 0..t {
                let doh = &datt[i * qd + h * hd..i * qd + (h + 1) * hd];
                let row = &ph[i * t..(i + 1) * t];
                let mut s = 0.0f32;
                for j in 0..=i {
                    if row[j] == 0.0 {
                        dp[j] = 0.0;
                        continue;
                    }
                    let vj = j * kd + g * hd;
                    dp[j] = dot(doh, &tp.v[vj..vj + hd]);
                    s += row[j] * dp[j];
                    dv[vj..vj + hd].iter_mut().zip(doh).for_each(|(a, &b)| *a += row[j] * b);
                }
                let qi = i * qd + h * hd;
                for j in 0..=i {
                    if row[j] == 0.0 {
                        continue;
                    }
                    let kj = j * kd + g * hd;
                    let mut ds = row[j] * (dp[j] - s) * scale;
                    if let Some(cap) = softcap {
                        // the slope of cap·tanh(x / cap) at this score, made again from q and k
                        let th = (dot(&tp.q[qi..qi + hd], &tp.k[kj..kj + hd]) * scale / cap).tanh();
                        ds *= 1.0 - th * th;
                    }
                    for e in 0..hd {
                        dq[qi + e] += ds * tp.k[kj + e];
                        dk[kj + e] += ds * tp.q[qi + e];
                    }
                }
            }
        }
        // undo the rotation: the same turn backwards (cos and sin carry any attention factor)
        let (cos, neg_sin) = if c.local_rope(li) { (&pass.cos_local, &neg_sin_local) } else { (&pass.cos, &neg_sin) };
        for i in 0..t {
            let (cs, sn) = (&cos[i * half..(i + 1) * half], &neg_sin[i * half..(i + 1) * half]);
            dq[i * qd..(i + 1) * qd].chunks_exact_mut(hd).for_each(|h| rotate(h, cs, sn, c.rope.style));
            dk[i * kd..(i + 1) * kd].chunks_exact_mut(hd).for_each(|h| rotate(h, cs, sn, c.rope.style));
        }
        if let (Some(qn), Some(kn)) = (&l.q_norm, &l.k_norm) {
            let (mut dq0, mut dk0) = (vec![0.0f32; dq.len()], vec![0.0f32; dk.len()]);
            rms_norm_back(&tp.q_pre, qn, c.eps, c.norm_plus_one, &dq, &mut dq0);
            rms_norm_back(&tp.k_pre, kn, c.eps, c.norm_plus_one, &dk, &mut dk0);
            (dq, dk) = (dq0, dk0);
        }
        let mut da = vec![0.0f32; t * dim];
        frozen_back(&l.q, &dq, t, &mut da);
        frozen_back(&l.k, &dk, t, &mut da);
        frozen_back(&l.v, &dv, t, &mut da);
        lora_back(lora, li, 0, &tp.a, &tp.xa[0], &dq, t, gr, &mut da);
        lora_back(lora, li, 1, &tp.a, &tp.xa[1], &dk, t, gr, &mut da);
        lora_back(lora, li, 2, &tp.a, &tp.xa[2], &dv, t, gr, &mut da);
        rms_norm_back(&tp.x, &l.attn_norm, c.eps, c.norm_plus_one, &da, &mut dmid);
        dx = dmid;
    }
}

/// Bytes a training step needs besides the model: the forward pass's record
/// of the longest example (`t` tokens, `answer` of them learned), the
/// backward pass's per-thread sums, and the adapter with its gradient and
/// AdamW's two moments.
pub fn memory_need(d: &Decoder, lora: &Lora, t: usize, answer: usize) -> u64 {
    let c = &d.cfg;
    let (qd, kd) = (c.heads * c.head_dim, c.kv_heads * c.head_dim);
    let ffn = c.ffn.max(c.expert_ffn * c.experts.map_or(0, |e| e.1));
    let per_block = t * (6 * c.dim + 4 * qd + 5 * kd + 3 * ffn) + c.heads * t * t;
    let widest = c.dim.max(ffn).max(qd);
    let threads = rayon::current_num_threads();
    let adapter: usize = lora.layers.iter().flatten().flatten().map(|p| p.a.len() + p.b.len()).sum();
    let floats = c.layers * per_block + threads * t * widest + 2 * answer * c.vocab + 4 * adapter;
    floats as u64 * 4
}

/// Warnings for training `d` on examples of up to `t` tokens: too little
/// free memory, or a model too big to train at a useful speed on a CPU.
pub fn warnings(d: &Decoder, lora: &Lora, t: usize, answer: usize) -> Vec<String> {
    let mut w = Vec::new();
    let need = memory_need(d, lora, t, answer);
    if let Some(free) = crate::llm::load::free_memory()
        && need > free
    {
        w.push(format!("training needs about {:.1} GB more memory, only {:.1} GB is free: use shorter examples or a smaller model", need as f64 / 1e9, free as f64 / 1e9));
    }
    let params = d.params();
    if params > 1_500_000_000 {
        w.push(format!("this model has {:.1} billion parameters: training it on a CPU is very slow (a model of 0.5 to 1.5 billion learns in minutes)", params as f64 / 1e9));
    }
    w
}

/// AdamW on an adapter (no weight decay, as PEFT's usual settings).
pub struct Trainer {
    pub lora: Lora,
    pub lr: f32,
    m: Grads,
    v: Grads,
    step: i32,
}

impl Trainer {
    pub fn new(lora: Lora, lr: f32) -> Trainer {
        let (m, v) = (Grads::zero(&lora), Grads::zero(&lora));
        Trainer { lora, lr, m, v, step: 0 }
    }

    /// Steps taken so far.
    pub fn steps(&self) -> usize {
        self.step as usize
    }

    /// One step over `batch`: the mean loss of its answer tokens, and the
    /// adapter moved down its gradient.
    pub fn step(&mut self, d: &Decoder, batch: &[Example]) -> Result<f32> {
        check(d)?;
        let total: usize = batch.iter().map(|e| e.ids.len().saturating_sub(e.answer_from)).sum();
        if total == 0 {
            bail!("the examples have no answer tokens to learn");
        }
        let mut g = Grads::zero(&self.lora);
        let mut loss = 0.0f32;
        for ex in batch {
            loss += loss_and_grads(d, &self.lora, ex, 1.0 / total as f32, Some(&mut g))?.0;
        }
        self.step += 1;
        let (b1, b2, eps) = (0.9f32, 0.999f32, 1e-8f32);
        let (c1, c2) = (1.0 - b1.powi(self.step), 1.0 - b2.powi(self.step));
        let lr = self.lr;
        for (li, l) in self.lora.layers.iter_mut().enumerate() {
            for (w, p) in l.iter_mut().enumerate() {
                let (Some(p), Some((ga, gb)), Some((ma, mb)), Some((va, vb))) = (p, &g.layers[li][w], &mut self.m.layers[li][w], &mut self.v.layers[li][w]) else { continue };
                for (x, gx, mx, vx) in [(&mut p.a, ga, ma, va), (&mut p.b, gb, mb, vb)] {
                    for (((x, &gx), m), v) in x.iter_mut().zip(gx.iter()).zip(mx.iter_mut()).zip(vx.iter_mut()) {
                        *m = b1 * *m + (1.0 - b1) * gx;
                        *v = b2 * *v + (1.0 - b2) * gx * gx;
                        *x -= lr * (*m / c1) / ((*v / c2).sqrt() + eps);
                    }
                }
            }
        }
        Ok(loss / total as f32)
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::llm::weights::WKind;
    use crate::rng::Rng;

    fn dir(fam: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/llm").join(format!("tiny_{fam}"))
    }

    fn all() -> Vec<String> {
        super::super::lora::TARGETS.iter().map(|s| s.to_string()).collect()
    }

    /// Every projection an adapter can sit on in `d` (the attention's only in a mixture of experts).
    fn every(d: &Decoder) -> Vec<String> {
        let mut t = all();
        if d.cfg.experts.is_some() {
            t.truncate(4);
        }
        t
    }

    /// An adapter on every projection with B random too, so every gradient is non-zero.
    fn busy(d: &Decoder, seed: u64) -> Lora {
        let mut l = Lora::new(d, 4, 8.0, &every(d), seed).unwrap();
        let mut r = Rng::new(seed + 1);
        for p in l.layers.iter_mut().flatten().flatten() {
            p.b.iter_mut().for_each(|v| *v = (r.uniform() - 0.5) * 0.2);
        }
        l
    }

    fn example() -> Example {
        Example { ids: vec![1, 17, 42, 9, 63, 5, 88, 23, 2], answer_from: 5 }
    }

    const TRAINABLE: [&str; 9] = ["llama", "mistral", "qwen2", "qwen3", "gemma", "gemma2", "gemma3", "phi3", "mixtral"];

    #[test]
    fn new_ops_pass_gradient_check() {
        let ex = example();
        for fam in TRAINABLE {
            let d = Decoder::from_hf(&dir(fam), None).unwrap();
            let l = busy(&d, 7);
            let mut g = Grads::zero(&l);
            loss_and_grads(&d, &l, &ex, 1.0, Some(&mut g)).unwrap();
            let mut r = Rng::new(3);
            for li in 0..l.layers.len() {
                for w in 0..7 {
                    if l.layers[li][w].is_none() {
                        continue;
                    }
                    for which in 0..2 {
                        let n = if which == 0 { l.layers[li][w].as_ref().unwrap().a.len() } else { l.layers[li][w].as_ref().unwrap().b.len() };
                        for _ in 0..3 {
                            let i = (r.uniform() * n as f32) as usize % n;
                            let eps = 1e-2f32;
                            let at = |delta: f32| {
                                let mut m = l.clone();
                                let p = m.layers[li][w].as_mut().unwrap();
                                if which == 0 { p.a[i] += delta } else { p.b[i] += delta }
                                loss_and_grads(&d, &m, &ex, 1.0, None).unwrap().0 as f64
                            };
                            let num = (at(eps) - at(-eps)) / (2.0 * eps as f64);
                            let (ga, gb) = g.layers[li][w].as_ref().unwrap();
                            let ana = if which == 0 { ga[i] } else { gb[i] } as f64;
                            let err = (num - ana).abs();
                            assert!(err <= 2e-3 + 2e-2 * num.abs().max(ana.abs()), "{fam} block {li} {} {}[{i}]: numeric {num}, backward {ana}", super::super::lora::TARGETS[w], if which == 0 { "A" } else { "B" });
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn training_forward_matches_inference() {
        let ids = example().ids;
        for fam in TRAINABLE {
            let d = Decoder::from_hf(&dir(fam), None).unwrap();
            for l in [Lora::new(&d, 4, 8.0, &every(&d), 1).unwrap(), busy(&d, 2)] {
                d.set_lora(Some(l.clone())).unwrap();
                let mut cache = d.new_cache(ids.len());
                let want = d.infer(&ids, &mut cache, true).unwrap();
                let got = logits(&d, &l, &ids);
                let diff = want.iter().zip(&got).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                assert!(diff <= 1e-4, "{fam}: the training pass differs from inference by {diff}");
            }
            d.set_lora(None).unwrap();
        }
    }

    /// Four questions of two tokens, each answered with two tokens.
    fn dataset() -> Vec<Example> {
        [([1u32, 10, 11], [50u32, 51]), ([1, 12, 13], [60, 61]), ([1, 14, 15], [70, 71]), ([1, 16, 17], [80, 81])]
            .into_iter()
            .map(|(q, a)| Example { ids: q.iter().chain(&a).copied().collect(), answer_from: q.len() })
            .collect()
    }

    fn greedy(d: &Decoder, prompt: &[u32], n: usize) -> Vec<u32> {
        let mut cache = d.new_cache(prompt.len() + n);
        let mut s = d.infer(prompt, &mut cache, false).unwrap();
        let mut out = Vec::new();
        for _ in 0..n {
            let best = s.iter().enumerate().fold((0, f32::NEG_INFINITY), |b, (i, &v)| if v > b.1 { (i, v) } else { b }).0 as u32;
            out.push(best);
            s = d.infer(&[best], &mut cache, false).unwrap();
        }
        out
    }

    fn learns(d: &Decoder) {
        let data = dataset();
        let mut tr = Trainer::new(Lora::new(d, 8, 16.0, &all(), 5).unwrap(), 1e-2);
        let first = tr.step(d, &data).unwrap();
        let mut last = first;
        for _ in 0..49 {
            last = tr.step(d, &data).unwrap();
        }
        assert!(last <= first / 2.0, "the loss went from {first} to {last}");
        d.set_lora(Some(tr.lora.clone())).unwrap();
        let right = data.iter().filter(|e| greedy(d, &e.ids[..e.answer_from], 2) == e.ids[e.answer_from..]).count();
        d.set_lora(None).unwrap();
        assert!(right >= 3, "{right} of 4 answers learned (loss {first} to {last})");
    }

    #[test]
    fn lora_learns_a_tiny_dataset() {
        learns(&Decoder::from_hf(&dir("llama"), None).unwrap());
    }

    #[test]
    fn quantized_base_trains() {
        let d = Decoder::from_hf(&dir("qwen2"), Some(WKind::Q8_0)).unwrap();
        assert_eq!(d.kind_name(), "q8_0");
        learns(&d);
    }

    #[test]
    fn saved_adapter_round_trips() {
        let d = Decoder::from_hf(&dir("qwen3"), None).unwrap();
        let l = busy(&d, 9);
        let out = std::env::temp_dir().join(format!("qb_lora_round_trip_{}", std::process::id()));
        l.save(&out, "tiny_qwen3", &d).unwrap();
        let back = Lora::load(&out, &d).unwrap();
        std::fs::remove_dir_all(&out).ok();
        assert_eq!(back, l);
    }

    /// Phi-3's adapters are saved on its joined projections (with a rank of
    /// their own in rank_pattern) and give the same scores when read back,
    /// also when only some of the joined parts had one.
    #[test]
    fn joined_adapters_round_trip() {
        let d = Decoder::from_hf(&dir("phi3"), None).unwrap();
        let ids = example().ids;
        let mut some = Lora::new(&d, 4, 8.0, &["q_proj".into(), "v_proj".into(), "up_proj".into(), "down_proj".into()], 4).unwrap();
        let mut r = Rng::new(6);
        for p in some.layers.iter_mut().flatten().flatten() {
            p.b.iter_mut().for_each(|v| *v = (r.uniform() - 0.5) * 0.2);
        }
        for (k, l) in [busy(&d, 3), some].into_iter().enumerate() {
            let out = std::env::temp_dir().join(format!("qb_lora_joined_{}_{k}", std::process::id()));
            l.save(&out, "tiny_phi3", &d).unwrap();
            let cfg: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(out.join("adapter_config.json")).unwrap()).unwrap();
            let names: Vec<&str> = cfg["target_modules"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
            assert!(names.contains(&"qkv_proj") && names.contains(&"gate_up_proj"), "{names:?}");
            let back = Lora::load(&out, &d).unwrap();
            std::fs::remove_dir_all(&out).ok();
            let (a, b) = (logits(&d, &l, &ids), logits(&d, &back, &ids));
            let diff = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
            assert!(diff <= 1e-5, "case {k}: the scores differ by {diff} after saving");
        }
    }

    /// Adapters written as PEFT writes them (with a rank and alpha of o_proj's
    /// own, and Phi-3's on its joined projections) give transformers' scores,
    /// and the backward pass its gradients of every A and B.
    #[test]
    fn lora_matches_transformers() {
        for fam in ["llama", "gemma2", "phi3", "mixtral"] {
            let d = Decoder::from_hf(&dir(fam), None).unwrap();
            let folder = dir(&format!("lora_{fam}"));
            let p: std::collections::HashMap<String, crate::tensor::Tensor> = crate::io::load_safetensors(&folder.join("parity.safetensors")).unwrap().into_iter().collect();
            let l = Lora::load(&folder, &d).unwrap();
            let ids: Vec<u32> = p["ids"].data().iter().map(|&v| v as u32).collect();
            let got = logits(&d, &l, &ids);
            let diff = got.iter().zip(p["logits"].data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(diff <= 1e-4, "{fam}: scores differ from transformers by {diff}");
            d.set_lora(Some(l.clone())).unwrap();
            let mut cache = d.new_cache(ids.len());
            let inferred = d.infer(&ids, &mut cache, true).unwrap();
            d.set_lora(None).unwrap();
            let diff = inferred.iter().zip(p["logits"].data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(diff <= 1e-4, "{fam}: inference with the adapter differs by {diff}");
            let mut g = Grads::zero(&l);
            let (loss, _) = loss_and_grads(&d, &l, &Example { ids, answer_from: 5 }, 1.0, Some(&mut g)).unwrap();
            let want = p["loss"].data()[0];
            assert!((loss - want).abs() <= 1e-3 * want.abs().max(1.0), "{fam}: loss {loss}, transformers {want}");
            if fam == "phi3" {
                // the joined adapters were split on loading; their gradients are checked by the gradient check
                continue;
            }
            for (li, layer) in g.layers.iter().enumerate() {
                for (w, pg) in layer.iter().enumerate() {
                    let Some((ga, gb)) = pg else { continue };
                    let name = format!("base_model.model.model.layers.{li}.{}.{}", if w < 4 { "self_attn" } else { "mlp" }, super::super::lora::TARGETS[w]);
                    // B was loaded multiplied by o_proj's own scale over the adapter's, so its gradient is divided by it
                    let fold = if w == 3 { (6.0 / 2.0) / (8.0 / 4.0) } else { 1.0 };
                    for (ab, ours, k) in [("A", ga, 1.0f32), ("B", gb, fold)] {
                        let theirs = p[&format!("grad.{name}.lora_{ab}.weight")].data();
                        let worst = ours.iter().zip(theirs).map(|(&o, &t)| (o * k - t).abs() / (1e-3 + t.abs())).fold(0.0f32, f32::max);
                        assert!(worst <= 2e-2, "{fam} {name} {ab}: gradients differ (worst relative {worst})");
                    }
                }
            }
        }
    }

    #[test]
    fn training_memory_is_estimated() {
        let d = Decoder::from_hf(&dir("llama"), None).unwrap();
        let l = busy(&d, 1);
        let (short, long) = (memory_need(&d, &l, 8, 2), memory_need(&d, &l, 32, 2));
        assert!(short > 0 && long > 2 * short, "{short} and {long} bytes");
        assert!(warnings(&d, &l, 8, 2).is_empty(), "a tiny model needs no warning");
    }
    #[test]
    fn models_training_does_not_cover_are_refused() {
        let d = Decoder::from_hf(&dir("deepseek_v2"), None).unwrap();
        assert!(Lora::new(&d, 4, 8.0, &all(), 1).unwrap_err().to_string().contains("latent attention"));
        let d = Decoder::from_hf(&dir("mixtral"), None).unwrap();
        let e = Lora::new(&d, 4, 8.0, &all(), 1).unwrap_err().to_string();
        assert!(e.contains("mixture of experts"), "{e}");
    }
}