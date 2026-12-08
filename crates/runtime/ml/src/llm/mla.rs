//! DeepSeek's multi-head latent attention on the CPU.
//!
//! Each position keeps one latent vector (`kv_lora` values, normalized) and
//! one rotated key part (`rope` values) shared by every head: that is all the
//! cache holds. A head's keys and values are the latent times its rows of
//! `kv_b_proj`; instead of making them for every cached position, the query
//! is moved into the latent's space once (`q_nope` times the head's key rows)
//! and the weighted sum of latents is turned into the head's values once at
//! the end. The scores are the same as transformers' up to rounding.

use std::cell::RefCell;

use rayon::prelude::*;

use super::super::arch::{DecoderConfig, Mla};
use super::lora::Pair;
use super::super::weights::{Matrix, dot};
use super::{PARALLEL_ATTENTION, fit, rms_norm_in_place, rotate};

/// One block's attention weights.
pub(super) struct MlaWeights {
    /// `q_a_proj`, its norm and `q_b_proj` when queries go through a smaller width
    /// (otherwise the block's `q` projects them directly).
    pub(super) q_a: Option<(Matrix, Vec<f32>, Matrix)>,
    /// `kv_a_proj_with_mqa` [kv_lora + rope, width] and the latent's norm.
    pub(super) kv_a: Matrix,
    pub(super) kv_a_norm: Vec<f32>,
    /// `kv_b_proj` as f32, [heads * (nope + v), kv_lora]: each head's key rows, then its value rows.
    pub(super) kv_b: Vec<f32>,
}

impl MlaWeights {
    pub(super) fn params(&self) -> usize {
        let m = |x: &Matrix| x.rows * x.cols;
        self.q_a.as_ref().map_or(0, |(a, n, b)| m(a) + n.len() + m(b)) + m(&self.kv_a) + self.kv_a_norm.len() + self.kv_b.len()
    }

    pub(super) fn bytes(&self) -> usize {
        self.q_a.as_ref().map_or(0, |(a, n, b)| a.bytes() + n.len() * 4 + b.bytes()) + self.kv_a.bytes() + (self.kv_a_norm.len() + self.kv_b.len()) * 4
    }
}

/// Buffers of the attention part, kept between forward passes.
#[derive(Default)]
pub(super) struct MlaScratch {
    qa: Vec<f32>,
    kv: Vec<f32>,
    /// An adapter's x·Aᵀ.
    u: Vec<f32>,
}

/// The adapters on the projections before the attention, each with its scale
/// (kv_b's is already folded into the kv_b handed over).
#[derive(Clone, Copy, Default)]
pub(super) struct Adapters<'a> {
    pub(super) q: Option<(&'a Pair, f32)>,
    pub(super) q_a: Option<(&'a Pair, f32)>,
    pub(super) q_b: Option<(&'a Pair, f32)>,
    pub(super) kv_a: Option<(&'a Pair, f32)>,
}

fn add(ad: Option<(&Pair, f32)>, x: &[f32], t: usize, y: &mut [f32], u: &mut Vec<f32>) {
    if let Some((p, scale)) = ad {
        p.add(x, t, scale, y, u);
    }
}

thread_local! {
    /// The query in the latent's space, the weighted latents and the scores of one query, per thread.
    static BUF: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
}

/// What one query needs to read the cache.
#[derive(Clone, Copy)]
struct Shape {
    heads: usize,
    nope: usize,
    rope: usize,
    v: usize,
    lat: usize,
    past: usize,
    scale: f32,
}

/// The attention part of an MLA block for the `t` normalized rows `xn` after
/// `past` positions: keeps each new position's latent and rotated key part in
/// `cache` ([cap, kv_lora + rope]) and writes the heads' outputs to `att`
/// ([t, heads * v]). `q` is the block's direct query projection, used when
/// there is no `q_a`; `cos` and `sin` hold the new positions' rotation;
/// `kv_b` is the block's, or that with its adapter added in.
#[allow(clippy::too_many_arguments)]
pub(super) fn attention(w: &MlaWeights, q_direct: &Matrix, c: &DecoderConfig, m: &Mla, xn: &[f32], t: usize, past: usize, cos: &[f32], sin: &[f32], cache: &mut [f32], s: &mut MlaScratch, q: &mut [f32], att: &mut [f32], kv_b: &[f32], ad: Adapters) {
    let heads = c.heads;
    let qk = m.nope + m.rope;
    let row = m.kv_lora + m.rope;
    let half = m.rope / 2;
    let q = &mut q[..t * heads * qk];
    match &w.q_a {
        Some((a, an, b)) => {
            let qa = fit(&mut s.qa, t * a.rows);
            a.matmul_t_into(xn, t, qa);
            add(ad.q_a, xn, t, qa, &mut s.u);
            rms_norm_in_place(qa, an, c.eps, false);
            b.matmul_t_into(qa, t, q);
            add(ad.q_b, qa, t, q, &mut s.u);
        }
        None => {
            q_direct.matmul_t_into(xn, t, q);
            add(ad.q, xn, t, q, &mut s.u);
        }
    }
    let kv = fit(&mut s.kv, t * row);
    w.kv_a.matmul_t_into(xn, t, kv);
    add(ad.kv_a, xn, t, kv, &mut s.u);
    for i in 0..t {
        let (cs, sn) = (&cos[i * half..(i + 1) * half], &sin[i * half..(i + 1) * half]);
        let r = &mut kv[i * row..(i + 1) * row];
        rms_norm_in_place(&mut r[..m.kv_lora], &w.kv_a_norm, c.eps, false);
        rotate(&mut r[m.kv_lora..], cs, sn, c.rope.style);
        cache[(past + i) * row..(past + i + 1) * row].copy_from_slice(r);
        for h in 0..heads {
            let at = (i * heads + h) * qk + m.nope;
            rotate(&mut q[at..at + m.rope], cs, sn, c.rope.style);
        }
    }
    let shape = Shape { heads, nope: m.nope, rope: m.rope, v: m.v, lat: m.kv_lora, past, scale: c.scale() };
    let (q, cache) = (&q[..], &cache[..]);
    let att = &mut att[..t * heads * m.v];
    if t * heads * (past + t) * row >= PARALLEL_ATTENTION {
        att.par_chunks_mut(m.v).enumerate().for_each(|(ci, out)| attend_one(ci, out, q, cache, kv_b, shape));
    } else {
        att.chunks_mut(m.v).enumerate().for_each(|(ci, out)| attend_one(ci, out, q, cache, kv_b, shape));
    }
}

/// Query `ci` (new position `ci / heads`, head `ci % heads`) over every
/// position it may see, into `out` (`v` values).
fn attend_one(ci: usize, out: &mut [f32], q: &[f32], cache: &[f32], kv_b: &[f32], a: Shape) {
    let (i, h) = (ci / a.heads, ci % a.heads);
    let seen = a.past + i + 1;
    let (qk, row, lat) = (a.nope + a.rope, a.lat + a.rope, a.lat);
    let qh = &q[ci * qk..(ci + 1) * qk];
    let (q_nope, q_rope) = qh.split_at(a.nope);
    // this head's rows of kv_b: `nope` key rows, then `v` value rows
    let rows = &kv_b[h * (a.nope + a.v) * lat..(h + 1) * (a.nope + a.v) * lat];
    BUF.with(|b| {
        let mut b = b.borrow_mut();
        let buf = fit(&mut b, 2 * lat + seen);
        let (q_lat, rest) = buf.split_at_mut(lat);
        let (sum, scores) = rest.split_at_mut(lat);
        q_lat.fill(0.0);
        for (&x, key_row) in q_nope.iter().zip(rows.chunks_exact(lat)) {
            q_lat.iter_mut().zip(key_row).for_each(|(d, &k)| *d += x * k);
        }
        let mut m = f32::NEG_INFINITY;
        for (j, s) in scores.iter_mut().enumerate() {
            let e = &cache[j * row..(j + 1) * row];
            *s = (dot(q_lat, &e[..lat]) + dot(q_rope, &e[lat..])) * a.scale;
            m = m.max(*s);
        }
        let mut total = 0.0f32;
        for s in scores.iter_mut() {
            *s = (*s - m).exp();
            total += *s;
        }
        sum.fill(0.0);
        for (j, &p) in scores.iter().enumerate() {
            let p = p / total;
            let e = &cache[j * row..j * row + lat];
            sum.iter_mut().zip(e).for_each(|(d, &x)| *d += p * x);
        }
        for (o, value_row) in out.iter_mut().zip(rows[a.nope * lat..].chunks_exact(lat)) {
            *o = dot(value_row, sum);
        }
    });
}
