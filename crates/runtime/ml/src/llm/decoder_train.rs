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

use super::lora::{KV_A, KV_B, Lora, N, Pair, Q_A, Q_B};
use super::mla::MlaWeights;
use super::{Decoder, Expert, ExpertAd, Moe, norm_rows, rms_norm_in_place, rotate, route};
use crate::llm::arch::{Act, Mla, Router};
use crate::llm::weights::{Matrix, dot};
use crate::{Result, bail};

/// One example: its token numbers, and where the answer starts (the tokens
/// from there on are what the model learns to write).
#[derive(Clone, Debug)]
pub struct Example {
    pub ids: Vec<u32>,
    pub answer_from: usize,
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
    xa: [Vec<f32>; N],
    /// The attention's and the feed-forward part's outputs before their own
    /// norm (Gemma 2 and 3).
    o_raw: Vec<f32>,
    f_raw: Vec<f32>,
    /// The experts' part of a block of experts.
    moe: Option<MoeTape>,
    /// Latent attention's own steps (then `q` holds the rotated queries and
    /// `p` and `att` the probabilities and the heads' outputs).
    mla: Option<MlaTape>,
}

/// What the backward pass needs of latent attention: the small width of the
/// queries before and after its norm, kv_a's output, the normalized latent,
/// the rotated key part shared by the heads, and the latent times kv_b (each
/// head's key part, then its values).
#[derive(Default)]
struct MlaTape {
    qa_raw: Vec<f32>,
    qa: Vec<f32>,
    kv_raw: Vec<f32>,
    lat: Vec<f32>,
    kr: Vec<f32>,
    kv: Vec<f32>,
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
    /// x·Aᵀ of the adapters on gate (or gate and up together), up and down.
    xa: [Vec<f32>; 3],
}

struct MoeTape {
    experts: Vec<ExpertTape>,
    /// Per token: each chosen expert, the token's row in its tape, and its weight.
    chosen: Vec<Vec<(usize, usize, f32)>>,
    /// The router's scores [t, experts].
    logits: Vec<f32>,
    /// The part every token goes through (DeepSeek).
    shared: Option<ExpertTape>,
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

/// One expert with its adapters `ad` on the `m` rows `et.x`: its activations
/// and outputs into `et`.
fn expert_fwd(d: &Decoder, e: &Expert, et: &mut ExpertTape, m: usize, ad: ExpertAd) {
    let (a, f, s) = (d.cfg.act, e.gate.rows, ad.scale);
    et.g = frozen(d, &e.gate, &et.x, m);
    et.u = frozen(d, &e.up, &et.x, m);
    if let Some(p) = ad.gate_up {
        p.add_rows(&et.x, m, s, 0, f, &mut et.g, &mut et.xa[0]);
        p.add_rows(&et.x, m, s, f, 2 * f, &mut et.u, &mut et.xa[0]);
    }
    if let Some(p) = ad.gate {
        p.add(&et.x, m, s, &mut et.g, &mut et.xa[0]);
    }
    if let Some(p) = ad.up {
        p.add(&et.x, m, s, &mut et.u, &mut et.xa[1]);
    }
    et.h = et.g.iter().zip(&et.u).map(|(&g, &u)| act(a, g).0 * u).collect();
    et.y = frozen(d, &e.down, &et.h, m);
    if let Some(p) = ad.down {
        p.add(&et.h, m, s, &mut et.y, &mut et.xa[2]);
    }
}

/// The gradient of an expert's input rows for `dy`, a row per row of `et.x`,
/// and its adapters' gradients into `g`: those of gate (or gate and up
/// together), up and down.
fn expert_back(d: &Decoder, e: &Expert, et: &ExpertTape, dy: &[f32], m: usize, ad: ExpertAd, g: [Option<&mut (Vec<f32>, Vec<f32>)>; 3]) -> Vec<f32> {
    let (a, f, s) = (d.cfg.act, e.gate.rows, ad.scale);
    let [g_gate, g_up, g_down] = g;
    let mut dh = vec![0.0f32; m * f];
    frozen_back(d, &e.down, dy, m, &mut dh);
    if let (Some(p), Some(gd)) = (ad.down, g_down) {
        pair_back(p, s, &et.h, &et.xa[2], dy, m, gd, &mut dh);
    }
    let (mut dg, mut du) = (vec![0.0f32; m * f], vec![0.0f32; m * f]);
    for j in 0..m * f {
        let (v, slope) = act(a, et.g[j]);
        dg[j] = dh[j] * et.u[j] * slope;
        du[j] = dh[j] * v;
    }
    let mut dx = vec![0.0f32; et.x.len()];
    frozen_back(d, &e.gate, &dg, m, &mut dx);
    frozen_back(d, &e.up, &du, m, &mut dx);
    match (ad.gate_up, g_gate) {
        (Some(p), Some(gg)) => {
            // gate's and up's gradients side by side, as the joined adapter's outputs
            let dgu: Vec<f32> = dg.chunks_exact(f).zip(du.chunks_exact(f)).flat_map(|(a, b)| a.iter().chain(b)).copied().collect();
            pair_back(p, s, &et.x, &et.xa[0], &dgu, m, gg, &mut dx);
        }
        (None, Some(gg)) => {
            if let Some(p) = ad.gate {
                pair_back(p, s, &et.x, &et.xa[0], &dg, m, gg, &mut dx);
            }
        }
        _ => {}
    }
    if let (Some(p), Some(gu)) = (ad.up, g_up) {
        pair_back(p, s, &et.x, &et.xa[1], &du, m, gu, &mut dx);
    }
    dx
}

/// The experts' part of block `li` for the normalized input `b` [t, dim],
/// with the experts' adapters in `lora`: its output and what its backward
/// pass needs. The router is Mixtral's or DeepSeek's, as [`route`] chooses;
/// DeepSeek's shared expert sees every token.
fn moe_fwd(moe: &Moe, d: &Decoder, b: &[f32], t: usize, lora: &Lora, li: usize) -> (Vec<f32>, MoeTape) {
    let c = &d.cfg;
    let (dim, n) = (c.dim, moe.experts.len());
    let k = c.experts.map_or(1, |e| e.1);
    let logits = frozen(d, &moe.router, b, t);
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
    experts.par_iter_mut().zip(&moe.experts).enumerate().filter(|(_, (et, _))| !et.tokens.is_empty()).for_each(|(j, (et, e))| {
        let m = et.tokens.len();
        expert_fwd(d, e, et, m, ExpertAd::of(Some(lora), li, Some(j)));
    });
    let mut f = vec![0.0f32; t * dim];
    for (i, ch) in chosen.iter().enumerate() {
        for &(e, row, w) in ch {
            f[i * dim..(i + 1) * dim].iter_mut().zip(&experts[e].y[row * dim..(row + 1) * dim]).for_each(|(o, &y)| *o += w * y);
        }
    }
    let shared = moe.shared.as_ref().map(|sh| {
        let mut et = ExpertTape { tokens: (0..t).collect(), x: b.to_vec(), ..ExpertTape::default() };
        expert_fwd(d, sh, &mut et, t, ExpertAd::of(Some(lora), li, None));
        f.iter_mut().zip(&et.y).for_each(|(o, &y)| *o += y);
        et
    });
    (f, MoeTape { experts, chosen, logits, shared })
}

/// The gradient of the router's scores of one token for `dw`, the gradient
/// of the chosen experts' weights `ch`, added to `dl` (the token's row).
fn router_back(router: &Router, logits: &[f32], ch: &[(usize, usize, f32)], dw: &[f32], dl: &mut [f32]) {
    match *router {
        // a softmax over the chosen experts' scores
        Router::Softmax => {
            let mean: f32 = ch.iter().zip(dw).map(|(&(_, _, w), &g)| w * g).sum();
            for (&(e, _, w), &g) in ch.iter().zip(dw) {
                dl[e] += w * (g - mean);
            }
        }
        // DeepSeek: each weight is scale·r (over the sum of the chosen r with
        // norm), r a sigmoid of the score or a softmax over every expert's
        Router::Deepseek { sigmoid, norm, scale, .. } => {
            let r: Vec<f32> = if sigmoid {
                logits.iter().map(|&l| 1.0 / (1.0 + (-l).exp())).collect()
            } else {
                let m = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                let e: Vec<f32> = logits.iter().map(|&l| (l - m).exp()).collect();
                let s: f32 = e.iter().sum();
                e.iter().map(|v| v / s).collect()
            };
            let (total, mixed) = if norm {
                (ch.iter().map(|&(e, _, _)| r[e]).sum::<f32>() + 1e-20, ch.iter().zip(dw).map(|(&(e, _, _), &g)| g * r[e]).sum::<f32>())
            } else {
                (1.0, 0.0)
            };
            let dr: Vec<f32> = dw.iter().map(|&g| scale * (g / total - mixed / (total * total))).collect();
            if sigmoid {
                for (&(e, _, _), &g) in ch.iter().zip(&dr) {
                    dl[e] += g * r[e] * (1.0 - r[e]);
                }
            } else {
                let through: f32 = ch.iter().zip(&dr).map(|(&(e, _, _), &g)| g * r[e]).sum();
                for (&(e, _, _), &g) in ch.iter().zip(&dr) {
                    dl[e] += g * r[e];
                }
                dl.iter_mut().zip(&r).for_each(|(d, &p)| *d -= p * through);
            }
        }
    }
}

/// The backward pass of the experts' part of block `li`: `db` += the
/// gradient of its input for `df`, and the experts' adapters' gradients into `gr`.
#[allow(clippy::too_many_arguments)]
fn moe_back(moe: &Moe, d: &Decoder, tape: &MoeTape, df: &[f32], t: usize, db: &mut [f32], lora: &Lora, li: usize, gr: &mut Grads) {
    let c = &d.cfg;
    let (dim, n) = (c.dim, moe.experts.len());
    let mut dlogits = vec![0.0f32; t * n];
    for (i, ch) in tape.chosen.iter().enumerate() {
        let dfi = &df[i * dim..(i + 1) * dim];
        let dw: Vec<f32> = ch.iter().map(|&(e, row, _)| dot(dfi, &tape.experts[e].y[row * dim..(row + 1) * dim])).collect();
        router_back(&c.router, &tape.logits[i * n..(i + 1) * n], ch, &dw, &mut dlogits[i * n..(i + 1) * n]);
    }
    let mut dy: Vec<Vec<f32>> = tape.experts.iter().map(|e| vec![0.0f32; e.tokens.len() * dim]).collect();
    for (i, ch) in tape.chosen.iter().enumerate() {
        for &(e, row, w) in ch {
            dy[e][row * dim..(row + 1) * dim].iter_mut().zip(&df[i * dim..(i + 1) * dim]).for_each(|(a, &g)| *a += w * g);
        }
    }
    // the experts' gradients, or nowhere to put them when they have no adapters
    let mut none: Vec<[PairGrads; 2]> = Vec::new();
    let eg = if gr.experts[li].len() == n {
        &mut gr.experts[li]
    } else {
        none.resize_with(n, Default::default);
        &mut none
    };
    let dxs: Vec<Option<Vec<f32>>> = moe
        .experts
        .par_iter()
        .zip(&tape.experts)
        .zip(&dy)
        .zip(eg.par_iter_mut())
        .enumerate()
        .map(|(j, (((e, et), dye), g))| {
            let [g_gate_up, g_down] = g;
            (!et.tokens.is_empty()).then(|| expert_back(d, e, et, dye, et.tokens.len(), ExpertAd::of(Some(lora), li, Some(j)), [g_gate_up.as_mut(), None, g_down.as_mut()]))
        })
        .collect();
    for (et, dx) in tape.experts.iter().zip(&dxs) {
        let Some(dx) = dx else { continue };
        for (row, &i) in et.tokens.iter().enumerate() {
            db[i * dim..(i + 1) * dim].iter_mut().zip(&dx[row * dim..(row + 1) * dim]).for_each(|(a, &g)| *a += g);
        }
    }
    if let (Some(sh), Some(st)) = (&moe.shared, &tape.shared) {
        let [_, _, _, _, g_gate, g_up, g_down, ..] = &mut gr.layers[li];
        let dx = expert_back(d, sh, st, df, t, ExpertAd::of(Some(lora), li, None), [g_gate.as_mut(), g_up.as_mut(), g_down.as_mut()]);
        db.iter_mut().zip(&dx).for_each(|(a, &g)| *a += g);
    }
    frozen_back(d, &moe.router, &dlogits, t, db);
}
/// `x` [t, cols] times `w` [rows, cols] (f32, row-major)ᵀ: [t, rows].
fn dense(w: &[f32], cols: usize, x: &[f32], t: usize) -> Vec<f32> {
    let rows = w.len() / cols;
    let mut y = vec![0.0f32; t * rows];
    y.par_chunks_mut(rows).zip(x.par_chunks(cols)).for_each(|(yr, xr)| {
        for (o, wr) in yr.iter_mut().zip(w.chunks_exact(cols)) {
            *o = dot(xr, wr);
        }
    });
    y
}

/// `dx` [t, cols] += `dy` [t, rows] times `w` [rows, cols].
fn dense_back(w: &[f32], cols: usize, dy: &[f32], t: usize, dx: &mut [f32]) {
    let rows = w.len() / cols;
    dx[..t * cols].par_chunks_mut(cols).zip(dy.par_chunks(rows)).for_each(|(dr, gr)| {
        for (&g, wr) in gr.iter().zip(w.chunks_exact(cols)) {
            if g != 0.0 {
                dr.iter_mut().zip(wr).for_each(|(d, &v)| *d += g * v);
            }
        }
    });
}

/// DeepSeek's latent attention for the normalized rows `a` [t, dim]: the
/// heads' outputs [t, heads * v], keeping what the backward pass needs in
/// `tp`. Unlike inference, each head's keys and values are made from the
/// latent (kv_b, plus its adapter), as transformers does.
#[allow(clippy::too_many_arguments)]
fn mla_fwd(d: &Decoder, lora: &Lora, li: usize, w: &MlaWeights, q_direct: &Matrix, m: &Mla, tp: &mut Tape, t: usize, cos: &[f32], sin: &[f32]) -> Vec<f32> {
    let c = &d.cfg;
    let (heads, qk, row, lat, half) = (c.heads, m.nope + m.rope, m.kv_lora + m.rope, m.kv_lora, m.rope / 2);
    let per = m.nope + m.v;
    let mut mt = MlaTape::default();
    let mut q = match &w.q_a {
        Some((qa_w, an, qb)) => {
            let mut qa = frozen(d, qa_w, &tp.a, t);
            lora_fwd(lora, li, Q_A, &tp.a, t, &mut qa, &mut tp.xa[Q_A]);
            mt.qa_raw = qa.clone();
            rms_norm_in_place(&mut qa, an, c.eps, false);
            let mut q = frozen(d, qb, &qa, t);
            lora_fwd(lora, li, Q_B, &qa, t, &mut q, &mut tp.xa[Q_B]);
            mt.qa = qa;
            q
        }
        None => {
            let mut q = frozen(d, q_direct, &tp.a, t);
            lora_fwd(lora, li, 0, &tp.a, t, &mut q, &mut tp.xa[0]);
            q
        }
    };
    let mut kv = frozen(d, &w.kv_a, &tp.a, t);
    lora_fwd(lora, li, KV_A, &tp.a, t, &mut kv, &mut tp.xa[KV_A]);
    mt.kv_raw = kv.clone();
    mt.lat = vec![0.0f32; t * lat];
    mt.kr = vec![0.0f32; t * m.rope];
    for i in 0..t {
        let (cs, sn) = (&cos[i * half..(i + 1) * half], &sin[i * half..(i + 1) * half]);
        let l = &mut mt.lat[i * lat..(i + 1) * lat];
        l.copy_from_slice(&kv[i * row..i * row + lat]);
        rms_norm_in_place(l, &w.kv_a_norm, c.eps, false);
        let kr = &mut mt.kr[i * m.rope..(i + 1) * m.rope];
        kr.copy_from_slice(&kv[i * row + lat..(i + 1) * row]);
        rotate(kr, cs, sn, c.rope.style);
        for h in 0..heads {
            let at = (i * heads + h) * qk + m.nope;
            rotate(&mut q[at..at + m.rope], cs, sn, c.rope.style);
        }
    }
    mt.kv = dense(&w.kv_b, lat, &mt.lat, t);
    lora_fwd(lora, li, KV_B, &mt.lat, t, &mut mt.kv, &mut tp.xa[KV_B]);
    let scale = c.scale();
    let mut p = vec![0.0f32; heads * t * t];
    let (qr, kv, kr) = (&q, &mt.kv, &mt.kr);
    p.par_chunks_mut(t * t).zip(0..heads).for_each(|(ph, h)| {
        for i in 0..t {
            let qh = &qr[(i * heads + h) * qk..(i * heads + h + 1) * qk];
            let row = &mut ph[i * t..(i + 1) * t];
            let mut mx = f32::NEG_INFINITY;
            for j in 0..=i {
                let kn = &kv[j * heads * per + h * per..j * heads * per + h * per + m.nope];
                row[j] = (dot(&qh[..m.nope], kn) + dot(&qh[m.nope..], &kr[j * m.rope..(j + 1) * m.rope])) * scale;
                mx = mx.max(row[j]);
            }
            let mut sum = 0.0;
            for v in &mut row[..=i] {
                *v = (*v - mx).exp();
                sum += *v;
            }
            row[..=i].iter_mut().for_each(|v| *v /= sum);
        }
    });
    let mut att = vec![0.0f32; t * heads * m.v];
    att.par_chunks_mut(m.v).enumerate().for_each(|(ci, out)| {
        let (i, h) = (ci / heads, ci % heads);
        for j in 0..=i {
            let pj = p[h * t * t + i * t + j];
            let at = j * heads * per + h * per + m.nope;
            out.iter_mut().zip(&kv[at..at + m.v]).for_each(|(o, &x)| *o += pj * x);
        }
    });
    tp.q = q;
    tp.p = p;
    tp.mla = Some(mt);
    att
}

/// The backward pass of latent attention from `datt`, the gradient of the
/// heads' outputs: adapter gradients into `gr`, the gradient of the
/// normalized input added to `da`.
#[allow(clippy::too_many_arguments)]
fn mla_back(d: &Decoder, lora: &Lora, li: usize, w: &MlaWeights, q_direct: &Matrix, m: &Mla, tp: &Tape, datt: &[f32], t: usize, cos: &[f32], neg_sin: &[f32], gr: &mut Grads, da: &mut [f32]) {
    let c = &d.cfg;
    let Some(mt) = &tp.mla else { return };
    let (heads, qk, row, lat, half) = (c.heads, m.nope + m.rope, m.kv_lora + m.rope, m.kv_lora, m.rope / 2);
    let per = m.nope + m.v;
    let scale = c.scale();
    let (mut dq, mut dkv, mut dkr) = (vec![0.0f32; t * heads * qk], vec![0.0f32; t * heads * per], vec![0.0f32; t * m.rope]);
    let mut dp = vec![0.0f32; t];
    for h in 0..heads {
        let ph = &tp.p[h * t * t..(h + 1) * t * t];
        for i in 0..t {
            let doh = &datt[(i * heads + h) * m.v..(i * heads + h + 1) * m.v];
            let prow = &ph[i * t..(i + 1) * t];
            let mut s = 0.0f32;
            for j in 0..=i {
                let vj = j * heads * per + h * per + m.nope;
                dp[j] = dot(doh, &mt.kv[vj..vj + m.v]);
                s += prow[j] * dp[j];
                dkv[vj..vj + m.v].iter_mut().zip(doh).for_each(|(a, &b)| *a += prow[j] * b);
            }
            let qi = (i * heads + h) * qk;
            for j in 0..=i {
                let ds = prow[j] * (dp[j] - s) * scale;
                if ds == 0.0 {
                    continue;
                }
                let kj = j * heads * per + h * per;
                let rj = j * m.rope;
                for e in 0..m.nope {
                    dq[qi + e] += ds * mt.kv[kj + e];
                    dkv[kj + e] += ds * tp.q[qi + e];
                }
                for e in 0..m.rope {
                    dq[qi + m.nope + e] += ds * mt.kr[rj + e];
                    dkr[rj + e] += ds * tp.q[qi + m.nope + e];
                }
            }
        }
    }
    // the latent: through kv_b and its adapter, then the latent's norm
    let mut dlat = vec![0.0f32; t * lat];
    dense_back(&w.kv_b, lat, &dkv, t, &mut dlat);
    lora_back(lora, li, KV_B, &mt.lat, &tp.xa[KV_B], &dkv, t, gr, &mut dlat);
    let mut dkv_raw = vec![0.0f32; t * row];
    for i in 0..t {
        let (cs, sn) = (&cos[i * half..(i + 1) * half], &neg_sin[i * half..(i + 1) * half]);
        let r = &mut dkv_raw[i * row..(i + 1) * row];
        rms_norm_back(&mt.kv_raw[i * row..i * row + lat], &w.kv_a_norm, c.eps, false, &dlat[i * lat..(i + 1) * lat], &mut r[..lat]);
        r[lat..].copy_from_slice(&dkr[i * m.rope..(i + 1) * m.rope]);
        rotate(&mut r[lat..], cs, sn, c.rope.style);
        for h in 0..heads {
            let at = (i * heads + h) * qk + m.nope;
            rotate(&mut dq[at..at + m.rope], cs, sn, c.rope.style);
        }
    }
    frozen_back(d, &w.kv_a, &dkv_raw, t, da);
    lora_back(lora, li, KV_A, &tp.a, &tp.xa[KV_A], &dkv_raw, t, gr, da);
    match &w.q_a {
        Some((qa_w, an, qb)) => {
            let mut dqa = vec![0.0f32; mt.qa.len()];
            frozen_back(d, qb, &dq, t, &mut dqa);
            lora_back(lora, li, Q_B, &mt.qa, &tp.xa[Q_B], &dq, t, gr, &mut dqa);
            let mut dqa_raw = vec![0.0f32; dqa.len()];
            rms_norm_back(&mt.qa_raw, an, c.eps, false, &dqa, &mut dqa_raw);
            frozen_back(d, qa_w, &dqa_raw, t, da);
            lora_back(lora, li, Q_A, &tp.a, &tp.xa[Q_A], &dqa_raw, t, gr, da);
        }
        None => {
            frozen_back(d, q_direct, &dq, t, da);
            lora_back(lora, li, 0, &tp.a, &tp.xa[0], &dq, t, gr, da);
        }
    }
}

/// `x` [t, inputs] times the frozen `w` [outputs, inputs]ᵀ: [t, outputs],
/// on the GPU when the model is there.
fn frozen(d: &Decoder, w: &Matrix, x: &[f32], t: usize) -> Vec<f32> {
    if let Some(g) = d.gpu_weights()
        && let Some(gm) = g.find(d, w)
    {
        return super::gpu::times(gm, x, t, w.cols, w.rows);
    }
    let mut y = vec![0.0; t * w.rows];
    w.matmul_t_into(x, t, &mut y);
    y
}

/// `dx` [t, inputs] += `dy` [t, outputs] times the frozen `w` [outputs, inputs],
/// on the GPU when the model is there.
fn frozen_back(d: &Decoder, w: &Matrix, dy: &[f32], t: usize, dx: &mut [f32]) {
    let (n, k) = (w.rows, w.cols);
    if let Some(g) = d.gpu_weights()
        && let Some(gm) = g.find(d, w)
    {
        let got = super::gpu::times_back(gm, dy, t, k, n);
        dx[..t * k].iter_mut().zip(&got).for_each(|(a, &b)| *a += b);
        return;
    }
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

/// The backward pass of LayerNorm (its weight and bias stay fixed): `dx` +=
/// `inv · (dŷ - mean(dŷ) - ŷ · mean(dŷ · ŷ))` with `dŷ = dy · w`.
fn layer_norm_back(x: &[f32], w: &[f32], eps: f32, dy: &[f32], dx: &mut [f32]) {
    let n = w.len();
    for ((xr, gr), dr) in x.chunks_exact(n).zip(dy.chunks_exact(n)).zip(dx.chunks_exact_mut(n)) {
        let mean = xr.iter().sum::<f32>() / n as f32;
        let var = xr.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n as f32;
        let inv = 1.0 / (var + eps).sqrt();
        let (mut m1, mut m2) = (0.0f32, 0.0f32);
        for i in 0..n {
            let g = gr[i] * w[i];
            m1 += g;
            m2 += g * (xr[i] - mean) * inv;
        }
        let (m1, m2) = (m1 / n as f32, m2 / n as f32);
        for i in 0..n {
            dr[i] += inv * (gr[i] * w[i] - m1 - (xr[i] - mean) * inv * m2);
        }
    }
}

/// The backward pass of a model's norm (RMSNorm, or LayerNorm for a model with those).
fn norm_back(c: &crate::llm::arch::DecoderConfig, x: &[f32], w: &[f32], dy: &[f32], dx: &mut [f32]) {
    if c.layer_norm {
        layer_norm_back(x, w, c.eps, dy, dx);
    } else {
        rms_norm_back(x, w, c.eps, c.norm_plus_one, dy, dx);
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
        Act::Gelu => {
            // Φ(g) + g φ(g)
            let cdf = 0.5 * (1.0 + super::erf(g * std::f32::consts::FRAC_1_SQRT_2));
            let pdf = (-0.5 * g * g).exp() * 0.398_942_3; // 1 / sqrt(2 pi)
            (g * cdf, cdf + g * pdf)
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
    pub layers: Vec<[PairGrads; N]>,
    /// Per block and expert, as [`Lora::experts`].
    pub experts: Vec<Vec<[PairGrads; 2]>>,
}

impl Grads {
    /// Zeros shaped as `lora`.
    pub fn zero(lora: &Lora) -> Grads {
        let z = |p: &Option<Pair>| p.as_ref().map(|p| (vec![0.0; p.a.len()], vec![0.0; p.b.len()]));
        Grads {
            layers: lora.layers.iter().map(|l| std::array::from_fn(|w| z(&l[w]))).collect(),
            experts: lora.experts.iter().map(|b| b.iter().map(|e| [z(&e[0]), z(&e[1])]).collect()).collect(),
        }
    }
}

/// The backward pass of adapter `w` of block `li`: its gradients into `gr`,
/// and the gradient of its input `x` added to `dx`.
#[allow(clippy::too_many_arguments)]
fn lora_back(lora: &Lora, li: usize, w: usize, x: &[f32], xa: &[f32], dy: &[f32], t: usize, gr: &mut Grads, dx: &mut [f32]) {
    let (Some(p), Some(g)) = (&lora.layers[li][w], &mut gr.layers[li][w]) else { return };
    pair_back(p, lora.scale, x, xa, dy, t, g, dx);
}

/// The backward pass of the adapter `p` (times `s`) on the rows `x`, whose
/// x·Aᵀ is `xa`: its gradients into `g`, and the gradient of `x` added to `dx`.
#[allow(clippy::too_many_arguments)]
fn pair_back(p: &Pair, s: f32, x: &[f32], xa: &[f32], dy: &[f32], t: usize, g: &mut (Vec<f32>, Vec<f32>), dx: &mut [f32]) {
    let (ga, gb) = (&mut g.0, &mut g.1);
    let r = p.rank();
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
    // ALiBi (falcon-rw) places keys by a slope per head instead of turning them
    let slopes = if c.alibi { super::alibi_slopes(heads) } else { Vec::new() };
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
        norm_rows(c, &x, &l.attn_norm, l.attn_norm_b.as_deref(), &mut tp.a);
        let (cos, sin) = if c.local_rope(li) { (&cos_local, &sin_local) } else { (&cos, &sin) };
        let att = if let (Some(w), Some(m)) = (&l.mla, &c.mla) {
            mla_fwd(d, lora, li, w, &l.q, m, &mut tp, t, cos, sin)
        } else {
            let mut q = frozen(d, &l.q, &tp.a, t);
            let mut k = frozen(d, &l.k, &tp.a, t);
            let mut v = frozen(d, &l.v, &tp.a, t);
            for (y, b) in [(&mut q, &l.q_bias), (&mut k, &l.k_bias), (&mut v, &l.v_bias)] {
                if let Some(b) = b {
                    super::add_rows(y, b);
                }
            }
            lora_fwd(lora, li, 0, &tp.a, t, &mut q, &mut tp.xa[0]);
            lora_fwd(lora, li, 1, &tp.a, t, &mut k, &mut tp.xa[1]);
            lora_fwd(lora, li, 2, &tp.a, t, &mut v, &mut tp.xa[2]);
            if let (Some(qn), Some(kn)) = (&l.q_norm, &l.k_norm) {
                tp.q_pre = q.clone();
                tp.k_pre = k.clone();
                super::rms_norm_in_place(&mut q, qn, c.eps, c.norm_plus_one);
                super::rms_norm_in_place(&mut k, kn, c.eps, c.norm_plus_one);
            }
            tp.q_mid = q.clone();
            tp.k_mid = k.clone();
            for i in (0..t).filter(|_| !c.alibi) {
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
                        if let Some(&s) = slopes.get(h) {
                            // as inference: slope times position kept in bfloat16
                            row[j] += super::to_bf16(s * j as f32) * scale;
                        }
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
            (tp.q, tp.k, tp.v, tp.p) = (q, k, v, p);
            att
        };
        let mut o = frozen(d, &l.o, &att, t);
        if let Some(b) = &l.o_bias {
            super::add_rows(&mut o, b);
        }
        lora_fwd(lora, li, 3, &att, t, &mut o, &mut tp.xa[3]);
        if let Some(w) = &l.post_attn_norm {
            tp.o_raw = o.clone();
            rms_norm_in_place(&mut o, w, c.eps, c.norm_plus_one);
        }
        // side by side (Falcon) the feed-forward part reads the block's input, and the attention's output joins at the end
        let side = if c.parallel {
            Some(o)
        } else {
            x.iter_mut().zip(&o).for_each(|(a, b)| *a += b);
            None
        };
        tp.mid = x.clone();
        tp.b = vec![0.0; t * dim];
        norm_rows(c, &x, &l.ffn_norm, l.ffn_norm_b.as_deref(), &mut tp.b);
        let mut f = if let Some(moe) = &l.moe {
            let (f, mt) = moe_fwd(moe, d, &tp.b, t, lora, li);
            tp.moe = Some(mt);
            f
        } else if !c.gated {
            let mut g = frozen(d, &l.gate, &tp.b, t);
            // falcon-rw's feed-forward part has biases
            if let Some(b) = &l.gate_bias {
                super::add_rows(&mut g, b);
            }
            lora_fwd(lora, li, 4, &tp.b, t, &mut g, &mut tp.xa[4]);
            let h: Vec<f32> = g.iter().map(|&g| act(c.act, g).0).collect();
            let mut f = frozen(d, &l.down, &h, t);
            if let Some(b) = &l.down_bias {
                super::add_rows(&mut f, b);
            }
            lora_fwd(lora, li, 6, &h, t, &mut f, &mut tp.xa[6]);
            (tp.g, tp.h) = (g, h);
            f
        } else {
            let mut g = frozen(d, &l.gate, &tp.b, t);
            let mut u = frozen(d, &l.up, &tp.b, t);
            lora_fwd(lora, li, 4, &tp.b, t, &mut g, &mut tp.xa[4]);
            lora_fwd(lora, li, 5, &tp.b, t, &mut u, &mut tp.xa[5]);
            let h: Vec<f32> = g.iter().zip(&u).map(|(&g, &u)| act(c.act, g).0 * u).collect();
            let mut f = frozen(d, &l.down, &h, t);
            lora_fwd(lora, li, 6, &h, t, &mut f, &mut tp.xa[6]);
            (tp.g, tp.u, tp.h) = (g, u, h);
            f
        };
        if let Some(w) = &l.post_ffn_norm {
            tp.f_raw = f.clone();
            rms_norm_in_place(&mut f, w, c.eps, c.norm_plus_one);
        }
        match side {
            Some(o) => x.iter_mut().zip(o.iter().zip(&f)).for_each(|(a, (at, b))| *a += at + b),
            None => x.iter_mut().zip(&f).for_each(|(a, b)| *a += b),
        }
        tp.att = att;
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
    norm_rows(c, &p.last, &d.norm, d.norm_b.as_deref(), &mut n);
    let mut s = frozen(d, head(d), &n, ids.len());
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
    norm_rows(c, &pass.last, &d.norm, d.norm_b.as_deref(), &mut n);
    let sel: Vec<f32> = rows.iter().flat_map(|&p| n[p * dim..(p + 1) * dim].iter().copied()).collect();
    let mut scores = frozen(d, head(d), &sel, rows.len());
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
    let slopes = if c.alibi { super::alibi_slopes(heads) } else { Vec::new() };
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
    frozen_back(d, head(d), dscores, rows.len(), &mut dsel);
    let mut dn = vec![0.0f32; t * dim];
    for (k, &p) in rows.iter().enumerate() {
        dn[p * dim..(p + 1) * dim].copy_from_slice(&dsel[k * dim..(k + 1) * dim]);
    }
    let mut dx = vec![0.0f32; t * dim];
    norm_back(c, &pass.last, &d.norm, &dn, &mut dx);
    for (li, (l, tp)) in d.layers.iter().zip(&pass.tapes).enumerate().rev() {
        // the feed-forward part: dx is the gradient of the block's output
        let df = through(&tp.f_raw, &l.post_ffn_norm, &dx);
        let mut db = vec![0.0f32; t * dim];
        if let (Some(moe), Some(mt)) = (&l.moe, &tp.moe) {
            moe_back(moe, d, mt, &df, t, &mut db, lora, li, gr);
        } else if !c.gated {
            let ffn = l.gate.rows;
            let mut dh = vec![0.0f32; t * ffn];
            frozen_back(d, &l.down, &df, t, &mut dh);
            lora_back(lora, li, 6, &tp.h, &tp.xa[6], &df, t, gr, &mut dh);
            let dg: Vec<f32> = dh.iter().zip(&tp.g).map(|(&dh, &g)| dh * act(c.act, g).1).collect();
            frozen_back(d, &l.gate, &dg, t, &mut db);
            lora_back(lora, li, 4, &tp.b, &tp.xa[4], &dg, t, gr, &mut db);
        } else {
            let ffn = l.gate.rows;
            let mut dh = vec![0.0f32; t * ffn];
            frozen_back(d, &l.down, &df, t, &mut dh);
            lora_back(lora, li, 6, &tp.h, &tp.xa[6], &df, t, gr, &mut dh);
            let (mut dg, mut du) = (vec![0.0f32; t * ffn], vec![0.0f32; t * ffn]);
            for i in 0..t * ffn {
                let (f, slope) = act(c.act, tp.g[i]);
                dg[i] = dh[i] * tp.u[i] * slope;
                du[i] = dh[i] * f;
            }
            frozen_back(d, &l.gate, &dg, t, &mut db);
            frozen_back(d, &l.up, &du, t, &mut db);
            lora_back(lora, li, 4, &tp.b, &tp.xa[4], &dg, t, gr, &mut db);
            lora_back(lora, li, 5, &tp.b, &tp.xa[5], &du, t, gr, &mut db);
        }
        // side by side, the attention's output went straight to the block's output
        let dblock = if c.parallel { Some(dx.clone()) } else { None };
        let mut dmid = dx;
        norm_back(c, &tp.mid, &l.ffn_norm, &db, &mut dmid);
        // the attention part
        let dout = through(&tp.o_raw, &l.post_attn_norm, dblock.as_deref().unwrap_or(&dmid));
        let mut datt = vec![0.0f32; tp.att.len()];
        frozen_back(d, &l.o, &dout, t, &mut datt);
        lora_back(lora, li, 3, &tp.att, &tp.xa[3], &dout, t, gr, &mut datt);
        let (cos, neg_sin) = if c.local_rope(li) { (&pass.cos_local, &neg_sin_local) } else { (&pass.cos, &neg_sin) };
        let mut da = vec![0.0f32; t * dim];
        if let (Some(w), Some(m)) = (&l.mla, &c.mla) {
            mla_back(d, lora, li, w, &l.q, m, tp, &datt, t, cos, neg_sin, gr, &mut da);
        } else {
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
                            let alibi = slopes.get(h).map_or(0.0, |&s| super::to_bf16(s * j as f32) * scale);
                            let th = ((dot(&tp.q[qi..qi + hd], &tp.k[kj..kj + hd]) * scale + alibi) / cap).tanh();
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
            for i in (0..t).filter(|_| !c.alibi) {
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
            frozen_back(d, &l.q, &dq, t, &mut da);
            frozen_back(d, &l.k, &dk, t, &mut da);
            frozen_back(d, &l.v, &dv, t, &mut da);
            lora_back(lora, li, 0, &tp.a, &tp.xa[0], &dq, t, gr, &mut da);
            lora_back(lora, li, 1, &tp.a, &tp.xa[1], &dk, t, gr, &mut da);
            lora_back(lora, li, 2, &tp.a, &tp.xa[2], &dv, t, gr, &mut da);
        }
        norm_back(c, &tp.x, &l.attn_norm, &da, &mut dmid);
        dx = dmid;
    }
}

/// Bytes a training step needs besides the model: the forward pass's record
/// of the longest example (`t` tokens, `answer` of them learned), the
/// backward pass's per-thread sums, and the adapter with its gradient and
/// AdamW's two moments.
pub fn memory_need(d: &Decoder, lora: &Lora, t: usize, answer: usize) -> u64 {
    let c = &d.cfg;
    let qd = c.heads * c.head_dim;
    // latent attention keeps the latent, kv_a's output and every head's keys and values
    let kd = c.mla.as_ref().map_or(c.kv_heads * c.head_dim, |m| c.heads * (m.nope + m.v) / 2 + m.kv_lora + m.rope);
    let ffn = c.ffn.max(c.expert_ffn * (c.experts.map_or(0, |e| e.1) + c.shared_experts));
    let per_block = t * (6 * c.dim + 4 * qd + 5 * kd + 3 * ffn) + c.heads * t * t;
    let widest = c.dim.max(ffn).max(qd);
    let threads = rayon::current_num_threads();
    let adapter: usize = lora.layers.iter().flatten().flatten().chain(lora.experts.iter().flatten().flatten().flatten()).map(|p| p.a.len() + p.b.len()).sum();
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
        let adam = |p: &mut Option<Pair>, g: &PairGrads, m: &mut PairGrads, v: &mut PairGrads| {
            let (Some(p), Some((ga, gb)), Some((ma, mb)), Some((va, vb))) = (p, g, m, v) else { return };
            for (x, gx, mx, vx) in [(&mut p.a, ga, ma, va), (&mut p.b, gb, mb, vb)] {
                for (((x, &gx), m), v) in x.iter_mut().zip(gx.iter()).zip(mx.iter_mut()).zip(vx.iter_mut()) {
                    *m = b1 * *m + (1.0 - b1) * gx;
                    *v = b2 * *v + (1.0 - b2) * gx * gx;
                    *x -= lr * (*m / c1) / ((*v / c2).sqrt() + eps);
                }
            }
        };
        for (li, l) in self.lora.layers.iter_mut().enumerate() {
            for (w, p) in l.iter_mut().enumerate() {
                adam(p, &g.layers[li][w], &mut self.m.layers[li][w], &mut self.v.layers[li][w]);
            }
        }
        for (li, block) in self.lora.experts.iter_mut().enumerate() {
            for (e, pairs) in block.iter_mut().enumerate() {
                for (k, p) in pairs.iter_mut().enumerate() {
                    adam(p, &g.experts[li][e][k], &mut self.m.experts[li][e][k], &mut self.v.experts[li][e][k]);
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

    /// The usual block's projections (a feed-forward part without a gate has no up_proj).
    fn all(d: &Decoder) -> Vec<String> {
        super::super::lora::TARGETS[..7].iter().filter(|s| d.cfg.gated || **s != "up_proj").map(|s| s.to_string()).collect()
    }

    /// Every projection an adapter can sit on in `d` (in a mixture of experts,
    /// the experts' and the shared expert's feed-forward projections).
    fn every(d: &Decoder) -> Vec<String> {
        let mut t = super::super::lora::default_targets(d);
        t.extend(["gate_proj", "up_proj", "down_proj"].into_iter().filter(|s| d.cfg.gated || *s != "up_proj").map(String::from));
        t
    }

    /// An adapter on every projection with B random too, so every gradient is non-zero.
    fn busy(d: &Decoder, seed: u64) -> Lora {
        let mut l = Lora::new(d, 4, 8.0, &every(d), seed).unwrap();
        let mut r = Rng::new(seed + 1);
        for p in l.layers.iter_mut().flatten().flatten().chain(l.experts.iter_mut().flatten().flatten().flatten()) {
            p.b.iter_mut().for_each(|v| *v = (r.uniform() - 0.5) * 0.2);
        }
        l
    }

    fn example() -> Example {
        Example { ids: vec![1, 17, 42, 9, 63, 5, 88, 23, 2], answer_from: 5 }
    }

    const TRAINABLE: [&str; 16] = ["llama", "mistral", "qwen2", "qwen3", "gemma", "gemma2", "gemma3", "phi3", "mixtral", "deepseek_v2", "deepseek_v3", "deepseek_v3_yarn", "falcon", "falcon_new", "falcon_seq", "falcon_rw"];

    /// An adapter of a block (by its place in TARGETS) or of an expert (expert, GATE_UP or DOWN).
    #[derive(Clone, Copy, Debug)]
    enum Spot {
        Block(usize),
        Expert(usize, usize),
    }

    fn pair_at(l: &mut Lora, li: usize, s: Spot) -> &mut Pair {
        match s {
            Spot::Block(w) => l.layers[li][w].as_mut().unwrap(),
            Spot::Expert(e, k) => l.experts[li][e][k].as_mut().unwrap(),
        }
    }

    fn grad_at(g: &Grads, li: usize, s: Spot) -> &(Vec<f32>, Vec<f32>) {
        match s {
            Spot::Block(w) => g.layers[li][w].as_ref().unwrap(),
            Spot::Expert(e, k) => g.experts[li][e][k].as_ref().unwrap(),
        }
    }

    #[test]
    fn new_ops_pass_gradient_check() {
        let ex = example();
        for fam in TRAINABLE {
            let d = Decoder::from_hf(&dir(fam), None).unwrap();
            let l = busy(&d, 7);
            let mut g = Grads::zero(&l);
            loss_and_grads(&d, &l, &ex, 1.0, Some(&mut g)).unwrap();
            let mut r = Rng::new(3);
            let (mut checked, mut jumps) = (0, 0);
            // every adapter of the blocks, and those of two experts of each block of experts
            let mut spots: Vec<(usize, Spot)> = Vec::new();
            for li in 0..l.layers.len() {
                spots.extend((0..N).filter(|&w| l.layers[li][w].is_some()).map(|w| (li, Spot::Block(w))));
                let n = l.experts[li].len();
                for e in [0, n / 2].into_iter().filter(|&e| e < n) {
                    spots.extend((0..2).filter(|&k| l.experts[li][e][k].is_some()).map(|k| (li, Spot::Expert(e, k))));
                }
            }
            for (li, spot) in spots {
                for which in 0..2 {
                    let mut probe = l.clone();
                    let p = pair_at(&mut probe, li, spot);
                    let n = if which == 0 { p.a.len() } else { p.b.len() };
                    for _ in 0..3 {
                        let i = (r.uniform() * n as f32) as usize % n;
                        let eps = 1e-2f32;
                        let at = |delta: f32| {
                            let mut m = l.clone();
                            let p = pair_at(&mut m, li, spot);
                            if which == 0 { p.a[i] += delta } else { p.b[i] += delta }
                            loss_and_grads(&d, &m, &ex, 1.0, None).unwrap().0 as f64
                        };
                        let num = (at(eps) - at(-eps)) / (2.0 * eps as f64);
                        // a step that changes which experts a router chooses jumps: the
                        // two step sizes disagree there, and that point proves nothing
                        let half = (at(eps / 2.0) - at(-eps / 2.0)) / eps as f64;
                        if (num - half).abs() > 1e-2 + 0.1 * num.abs().max(half.abs()) {
                            jumps += 1;
                            continue;
                        }
                        checked += 1;
                        let (ga, gb) = grad_at(&g, li, spot);
                        let ana = if which == 0 { ga[i] } else { gb[i] } as f64;
                        let err = (num - ana).abs();
                        assert!(err <= 2e-3 + 2e-2 * num.abs().max(ana.abs()), "{fam} block {li} {spot:?} {}[{i}]: numeric {num}, backward {ana}", if which == 0 { "A" } else { "B" });
                    }
                }
            }
            // DeepSeek V3's sigmoid router has near ties that the experts' wider
            // gate_up adapters cross more often; most points must still be smooth
            assert!(jumps * 4 <= checked, "{fam}: {jumps} of {} points jumped", checked + jumps);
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
        let mut tr = Trainer::new(Lora::new(d, 8, 16.0, &all(d), 5).unwrap(), 1e-2);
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
        learns(&Decoder::from_hf(&dir("falcon_new"), None).unwrap());
        learns(&Decoder::from_hf(&dir("falcon_rw"), None).unwrap());
    }

    /// A Falcon adapter on up_proj is refused: its feed-forward part has no gate.
    #[test]
    fn falcon_has_no_up_proj() {
        let d = Decoder::from_hf(&dir("falcon"), None).unwrap();
        let e = Lora::new(&d, 4, 8.0, &["up_proj".into()], 1).unwrap_err().to_string();
        assert!(e.contains("no up_proj"), "{e}");
    }

    #[test]
    fn quantized_base_trains() {
        let d = Decoder::from_hf(&dir("qwen2"), Some(WKind::Q8_0)).unwrap();
        assert_eq!(d.kind_name(), "q8_0");
        learns(&d);
    }

    /// Saved and read back, an adapter is the same; the experts' too, joined
    /// and split again, with only gate and up or only down as well.
    #[test]
    fn saved_adapter_round_trips() {
        for (fam, targets) in [("qwen3", None), ("mixtral", None), ("deepseek_v2", None), ("mixtral", Some(["gate_proj", "up_proj"].as_slice())), ("deepseek_v3", Some(["down_proj"].as_slice()))] {
            let d = Decoder::from_hf(&dir(fam), None).unwrap();
            let mut l = busy(&d, 9);
            if let Some(t) = targets {
                l = Lora::new(&d, 4, 8.0, &t.iter().map(|s| s.to_string()).collect::<Vec<_>>(), 9).unwrap();
            }
            let out = std::env::temp_dir().join(format!("qb_lora_round_trip_{fam}_{}_{}", targets.map_or(0, <[&str]>::len), std::process::id()));
            l.save(&out, fam, &d).unwrap();
            let back = Lora::load(&out, &d).unwrap();
            std::fs::remove_dir_all(&out).ok();
            assert_eq!(back, l, "{fam} {targets:?}");
        }
    }

    /// Phi-3's adapters are saved on its joined projections (with a rank of
    /// their own in rank_pattern) and give the same scores when read back,
    /// also when only some of the joined parts had one.
    /// Falcon's are saved on its fused query_key_value, in its own row order.
    #[test]
    fn joined_adapters_round_trip() {
        let cases: [(&str, &[&str], &[&str]); 2] = [
            ("phi3", &["q_proj", "v_proj", "up_proj", "down_proj"], &["qkv_proj", "gate_up_proj"]),
            ("falcon_new", &["q_proj", "v_proj", "gate_proj", "down_proj"], &["query_key_value", "dense_h_to_4h"]),
        ];
        for (fam, partial, joined) in cases {
            let d = Decoder::from_hf(&dir(fam), None).unwrap();
            let ids = example().ids;
            let mut some = Lora::new(&d, 4, 8.0, &partial.iter().map(|s| s.to_string()).collect::<Vec<_>>(), 4).unwrap();
            let mut r = Rng::new(6);
            for p in some.layers.iter_mut().flatten().flatten() {
                p.b.iter_mut().for_each(|v| *v = (r.uniform() - 0.5) * 0.2);
            }
            for (k, l) in [busy(&d, 3), some].into_iter().enumerate() {
                let out = std::env::temp_dir().join(format!("qb_lora_joined_{fam}_{}_{k}", std::process::id()));
                l.save(&out, fam, &d).unwrap();
                let cfg: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(out.join("adapter_config.json")).unwrap()).unwrap();
                let names: Vec<&str> = cfg["target_modules"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
                assert!(joined.iter().all(|n| names.contains(n)), "{fam}: {names:?}");
                let back = Lora::load(&out, &d).unwrap();
                std::fs::remove_dir_all(&out).ok();
                let (a, b) = (logits(&d, &l, &ids), logits(&d, &back, &ids));
                let diff = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
                assert!(diff <= 1e-5, "{fam} case {k}: the scores differ by {diff} after saving");
            }
        }
    }

    /// Adapters written as PEFT writes them (with a rank and alpha of o_proj's
    /// own, and Phi-3's on its joined projections) give transformers' scores,
    /// and the backward pass its gradients of every A and B; so do adapters
    /// PEFT made on the experts of a mixture (and DeepSeek's shared experts).
    #[test]
    fn lora_matches_transformers() {
        for (fam, adapter) in [("llama", "llama"), ("gemma2", "gemma2"), ("phi3", "phi3"), ("mixtral", "mixtral"), ("deepseek_v2", "deepseek_v2"), ("deepseek_v3", "deepseek_v3"), ("mixtral", "mixtral_experts"), ("deepseek_v2", "deepseek_v2_experts"), ("deepseek_v3", "deepseek_v3_experts"), ("falcon_new", "falcon_new"), ("falcon_rw", "falcon_rw")] {
            let d = Decoder::from_hf(&dir(fam), None).unwrap();
            let folder = dir(&format!("lora_{adapter}"));
            let fam = adapter;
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
            let check = |name: &str, ab: &str, ours: &[f32], k: f32| {
                let theirs = p[&format!("grad.{name}.lora_{ab}.weight")].data();
                let worst = ours.iter().zip(theirs).map(|(&o, &t)| (o * k - t).abs() / (1e-3 + t.abs())).fold(0.0f32, f32::max);
                assert!(worst <= 2e-2, "{fam} {name} {ab}: gradients differ (worst relative {worst})");
            };
            for (li, block) in g.experts.iter().enumerate() {
                let both = block.iter().any(|e| e[0].is_some()) && block.iter().any(|e| e[1].is_some());
                for k in 0..2 {
                    let parts: Vec<(&[f32], &[f32])> = block.iter().filter_map(|e| e[k].as_ref()).map(|(a, b)| (&a[..], &b[..])).collect();
                    let Some(pair) = l.experts[li].iter().find_map(|e| e[k].as_ref()) else { continue };
                    let (a, b) = super::super::lora::join_experts(&parts, pair.rank(), pair.inputs, pair.outputs);
                    let at = if k == 0 && both { "mlp.experts.base_layer" } else { "mlp.experts" };
                    let name = format!("base_model.model.model.layers.{li}.{at}");
                    check(&name, "A", &a, 1.0);
                    check(&name, "B", &b, 1.0);
                }
            }
            for (li, layer) in g.layers.iter().enumerate() {
                for (w, pg) in layer.iter().enumerate() {
                    let Some((ga, gb)) = pg else { continue };
                    let ffn = if d.layers[li].moe.is_some() { "mlp.shared_experts" } else { "mlp" };
                    let name = if fam.starts_with("falcon") {
                        // the fused query_key_value was split on loading; its parts are checked by the gradient check
                        let Some(path) = [(3, "self_attention.dense"), (4, "mlp.dense_h_to_4h"), (6, "mlp.dense_4h_to_h")].into_iter().find_map(|(k, p)| (k == w).then_some(p)) else { continue };
                        format!("base_model.model.transformer.h.{li}.{path}")
                    } else {
                        format!("base_model.model.model.layers.{li}.{}.{}", if (4..7).contains(&w) { ffn } else { "self_attn" }, super::super::lora::TARGETS[w])
                    };
                    // B was loaded multiplied by o_proj's own scale over the adapter's, so its
                    // gradient is divided by it (the PEFT-made adapters have no scale of o_proj's own)
                    let fold = if w == 3 && !fam.ends_with("_experts") { (6.0 / 2.0) / (8.0 / 4.0) } else { 1.0 };
                    check(&name, "A", ga, 1.0);
                    check(&name, "B", gb, fold);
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
    fn projections_a_model_lacks_are_refused() {
        let d = Decoder::from_hf(&dir("deepseek_v2"), None).unwrap();
        assert_eq!(super::super::lora::default_targets(&d), ["q_proj", "o_proj", "kv_a_proj_with_mqa", "kv_b_proj"]);
        let e = Lora::new(&d, 4, 8.0, &["k_proj".into()], 1).unwrap_err().to_string();
        assert!(e.contains("no k_proj") && e.contains("kv_b_proj"), "{e}");
        let d = Decoder::from_hf(&dir("deepseek_v3"), None).unwrap();
        assert_eq!(super::super::lora::default_targets(&d), ["o_proj", "q_a_proj", "q_b_proj", "kv_a_proj_with_mqa", "kv_b_proj"]);
        assert!(Lora::new(&d, 4, 8.0, &["q_proj".into()], 1).is_err());
        // an expert's gate and up are one matrix with one adapter
        let d = Decoder::from_hf(&dir("mixtral"), None).unwrap();
        let e = Lora::new(&d, 4, 8.0, &["gate_proj".into()], 1).unwrap_err().to_string();
        assert!(e.contains("gate_proj and up_proj"), "{e}");
        let l = Lora::new(&d, 4, 8.0, &all(&d), 1).unwrap();
        assert!(l.layers.iter().all(|b| b[4].is_none()) && l.experts.iter().flatten().all(|e| e[0].is_some() && e[1].is_some()));
        let d = Decoder::from_hf(&dir("llama"), None).unwrap();
        assert!(Lora::new(&d, 4, 8.0, &["kv_b_proj".into()], 1).is_err());
    }

    /// DeepSeek learns too: latent attention's adapters, its own router and the shared expert.
    #[test]
    fn deepseek_learns_a_tiny_dataset() {
        for fam in ["deepseek_v2", "deepseek_v3"] {
            let d = Decoder::from_hf(&dir(fam), None).unwrap();
            let data = dataset();
            let mut tr = Trainer::new(Lora::new(&d, 8, 16.0, &super::super::lora::default_targets(&d), 5).unwrap(), 1e-2);
            let first = tr.step(&d, &data).unwrap();
            let mut last = first;
            for _ in 0..59 {
                last = tr.step(&d, &data).unwrap();
            }
            assert!(last <= first / 2.0, "{fam}: the loss went from {first} to {last}");
            d.set_lora(Some(tr.lora.clone())).unwrap();
            let right = data.iter().filter(|e| greedy(&d, &e.ids[..e.answer_from], 2) == e.ids[e.answer_from..]).count();
            d.set_lora(None).unwrap();
            assert!(right >= 3, "{fam}: {right} of 4 answers learned (loss {first} to {last})");
            let out = std::env::temp_dir().join(format!("qb_lora_{fam}_{}", std::process::id()));
            tr.lora.save(&out, fam, &d).unwrap();
            let back = Lora::load(&out, &d).unwrap();
            std::fs::remove_dir_all(&out).ok();
            assert_eq!(back, tr.lora, "{fam}");
        }
    }
}
