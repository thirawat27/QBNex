//! The CPU loops behind the tensor operations, split across the cores (rayon's
//! pool) once a tensor is large enough to pay for it; small tensors stay on
//! the calling thread. Each output value is computed by one thread in the same
//! order as the single-threaded loop, so results do not depend on the split.

use std::cell::RefCell;

use rayon::prelude::*;

use crate::gemm::{self, View};
use crate::{Result, pool};
use crate::tensor::Tensor;

/// Values below which an elementwise loop runs on one thread (waking the pool
/// costs about as much as a few tens of thousands of simple operations).
const PAR_MIN: usize = 1 << 15;
/// The smallest piece of an elementwise loop handed to one thread.
const CHUNK: usize = 1 << 12;

/// `f` of every value.
pub fn map(src: &[f32], f: impl Fn(f32) -> f32 + Sync) -> Vec<f32> {
    let mut out = pool::take(src.len());
    if src.len() < PAR_MIN {
        out.extend(src.iter().map(|&x| f(x)));
    } else {
        src.par_iter().with_min_len(CHUNK).map(|&x| f(x)).collect_into_vec(&mut out);
    }
    out
}

/// `f` of every pair (the slices have one length).
pub fn zip(a: &[f32], b: &[f32], f: impl Fn(f32, f32) -> f32 + Sync) -> Vec<f32> {
    let mut out = pool::take(a.len());
    if a.len() < PAR_MIN {
        out.extend(a.iter().zip(b).map(|(&x, &y)| f(x, y)));
    } else {
        a.par_iter().with_min_len(CHUNK).zip(b).map(|(&x, &y)| f(x, y)).collect_into_vec(&mut out);
    }
    out
}

/// `f` of every triple (the slices have one length).
pub fn zip3(a: &[f32], b: &[f32], c: &[f32], f: impl Fn(f32, f32, f32) -> f32 + Sync) -> Vec<f32> {
    let mut out = pool::take(a.len());
    if a.len() < PAR_MIN {
        out.extend(a.iter().zip(b).zip(c).map(|((&x, &y), &z)| f(x, y, z)));
    } else {
        a.par_iter().with_min_len(CHUNK).zip(b).zip(c).map(|((&x, &y), &z)| f(x, y, z)).collect_into_vec(&mut out);
    }
    out
}

/// Copies each source into its destination (the pairs have equal lengths), on
/// all cores when there is enough to copy: the runs are cut into pieces of
/// about the same size so a few large runs spread over the threads too.
pub fn copy_runs(runs: Vec<(&mut [f32], &[f32])>) {
    let total: usize = runs.iter().map(|r| r.1.len()).sum();
    if total < PAR_MIN * 4 {
        for (d, s) in runs {
            d.copy_from_slice(s);
        }
        return;
    }
    let piece = CHUNK * 4;
    let pieces: Vec<(&mut [f32], &[f32])> = runs.into_iter().flat_map(|(d, s)| d.chunks_mut(piece).zip(s.chunks(piece))).collect();
    pieces.into_par_iter().for_each(|(d, s)| d.copy_from_slice(s));
}

// ------------------------------------------------------------------- GELU

const GELU_C: f32 = 0.797_884_6; // sqrt(2 / pi)

/// `e^x` to about one unit in the last place (Cephes' polynomial), written so
/// the compiler vectorizes it: the library's `exp` and `tanh` are calls it
/// cannot vectorize, and GELU's tanh was most of a transformer's elementwise time.
#[inline(always)]
fn exp_fast(x: f32) -> f32 {
    let x = x.clamp(-87.0, 88.0);
    // round to nearest with the 1.5 * 2^23 trick (no call to round)
    let n = (x * std::f32::consts::LOG2_E + 12_582_912.0) - 12_582_912.0;
    let r = x - n * 0.693_359_4 + n * 2.121_944_4e-4;
    let p = (((((1.987_569_1e-4 * r + 1.398_199_9e-3) * r + 8.333_452e-3) * r + 4.166_579_6e-2) * r + 0.166_666_65) * r + 0.5) * r * r + r + 1.0;
    p * f32::from_bits(((n as i32 + 127) << 23) as u32)
}

/// tanh(GELU_C (x + 0.044715 x^3)), the inner part of GELU's tanh form.
#[inline(always)]
fn gelu_tanh(x: f32) -> f32 {
    let u = GELU_C * (x + 0.044715 * x * x * x);
    1.0 - 2.0 / (exp_fast(2.0 * u) + 1.0)
}

#[inline(always)]
fn gelu_one(x: f32) -> f32 {
    0.5 * x * (1.0 + gelu_tanh(x))
}

#[inline(always)]
fn gelu_grad_one(g: f32, x: f32) -> f32 {
    let t = gelu_tanh(x);
    g * (0.5 * (1.0 + t) + 0.5 * x * (1.0 - t * t) * GELU_C * (1.0 + 3.0 * 0.044715 * x * x))
}

/// Runs `body` compiled for AVX2 + FMA when the CPU has them.
macro_rules! simd_dispatch {
    ($name:ident, $avx:ident, ($($arg:ident: $ty:ty),*), $body:expr) => {
        #[cfg(target_arch = "x86_64")]
        #[target_feature(enable = "avx2,fma")]
        fn $avx($($arg: $ty),*) {
            $body
        }
        fn $name($($arg: $ty),*) {
            #[cfg(target_arch = "x86_64")]
            if std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma") {
                // SAFETY: the CPU has the features the function was compiled for.
                return unsafe { $avx($($arg),*) };
            }
            $body
        }
    };
}

simd_dispatch!(gelu_run, gelu_run_avx, (src: &[f32], dst: &mut [f32]), {
    for (d, &x) in dst.iter_mut().zip(src) {
        *d = gelu_one(x);
    }
});

simd_dispatch!(gelu_grad_run, gelu_grad_run_avx, (g: &[f32], x: &[f32], dst: &mut [f32]), {
    for ((d, &g), &x) in dst.iter_mut().zip(g).zip(x) {
        *d = gelu_grad_one(g, x);
    }
});

/// GELU (tanh form) of every value.
pub fn gelu(src: &[f32]) -> Vec<f32> {
    let mut out = pool::dirty(src.len());
    if src.len() < PAR_MIN {
        gelu_run(src, &mut out);
    } else {
        out.par_chunks_mut(CHUNK).zip(src.par_chunks(CHUNK)).for_each(|(d, s)| gelu_run(s, d));
    }
    out
}

/// The input gradient of an elementwise function `u` from the output gradient
/// `g`, the input `x` and the output `y`; `slow` is the general formula.
pub fn unary_grad(u: crate::autograd::Unary, g: &[f32], x: &[f32], y: &[f32], slow: impl Fn(f32, f32, f32) -> f32 + Sync) -> Vec<f32> {
    if u != crate::autograd::Unary::Gelu || g.len() != x.len() {
        return zip3(g, x, y, slow);
    }
    let mut out = pool::dirty(x.len());
    if x.len() < PAR_MIN {
        gelu_grad_run(g, x, &mut out);
    } else {
        out.par_chunks_mut(CHUNK).zip(g.par_chunks(CHUNK).zip(x.par_chunks(CHUNK))).for_each(|(d, (g, x))| gelu_grad_run(g, x, d));
    }
    out
}

/// `dst[i] = f(dst[i], src[i])`.
pub fn update(dst: &mut [f32], src: &[f32], f: impl Fn(f32, f32) -> f32 + Sync) {
    if dst.len() < PAR_MIN {
        for (d, &s) in dst.iter_mut().zip(src) {
            *d = f(*d, s);
        }
        return;
    }
    dst.par_chunks_mut(CHUNK).zip(src.par_chunks(CHUNK)).for_each(|(d, s)| {
        for (d, &s) in d.iter_mut().zip(s) {
            *d = f(*d, s);
        }
    });
}

/// A vector of `rows` rows of `width` values, row `r` written in full by `fill(r, row)`
/// (rows are handed to threads in runs).
pub fn rows(rows: usize, width: usize, fill: impl Fn(usize, &mut [f32]) + Sync) -> Vec<f32> {
    let mut out = pool::dirty(rows * width);
    if width == 0 {
        return out;
    }
    if rows * width < PAR_MIN || rows == 1 {
        for (r, row) in out.chunks_mut(width).enumerate() {
            fill(r, row);
        }
        return out;
    }
    let per = CHUNK.div_ceil(width).max(1);
    out.par_chunks_mut(per * width).enumerate().for_each(|(t, part)| {
        for (i, row) in part.chunks_mut(width).enumerate() {
            fill(t * per + i, row);
        }
    });
    out
}

/// Folds the middle axis of `[outer, n, inner]` with `f`, starting from `init`.
pub fn fold(src: &[f32], outer: usize, n: usize, inner: usize, init: f32, f: impl Fn(f32, f32) -> f32 + Sync) -> Vec<f32> {
    let total = outer * n * inner;
    let fold_rows = |o: usize, c0: usize, dst: &mut [f32]| {
        for i in 0..n {
            let s = &src[(o * n + i) * inner + c0..][..dst.len()];
            for (d, &s) in dst.iter_mut().zip(s) {
                *d = f(*d, s);
            }
        }
    };
    let mut out = pool::dirty(outer * inner);
    out.fill(init);
    if total < PAR_MIN || inner == 0 {
        for (o, dst) in out.chunks_mut(inner.max(1)).enumerate() {
            fold_rows(o, 0, dst);
        }
        return out;
    }
    if inner == 1 {
        // one contiguous run per output (a last-axis reduction)
        let per = CHUNK.div_ceil(n).max(1);
        out.par_chunks_mut(per).enumerate().for_each(|(t, dst)| {
            for (i, d) in dst.iter_mut().enumerate() {
                let o = t * per + i;
                *d = src[o * n..(o + 1) * n].iter().fold(*d, |a, &b| f(a, b));
            }
        });
        return out;
    }
    // runs of columns, so that few outer rows (a sum over the batch) still split
    let cols = 256.min(inner);
    out.par_chunks_mut(inner).enumerate().for_each(|(o, row)| {
        row.par_chunks_mut(cols).enumerate().for_each(|(ci, dst)| fold_rows(o, ci * cols, dst));
    });
    out
}

/// Softmax (or with `log` its logarithm) of each run of `n` values.
pub fn softmax_rows(src: &[f32], n: usize, log: bool) -> Vec<f32> {
    let one = |r: usize, out: &mut [f32]| {
        let x = &src[r * n..(r + 1) * n];
        let m = x.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        if log {
            let mut s = 0.0f32;
            for &v in x {
                s += (v - m).exp();
            }
            let lse = s.ln();
            for (o, &v) in out.iter_mut().zip(x) {
                *o = (v - m) - lse;
            }
        } else {
            let mut s = 0.0f32;
            for (o, &v) in out.iter_mut().zip(x) {
                *o = (v - m).exp();
                s += *o;
            }
            for o in out.iter_mut() {
                *o /= s;
            }
        }
    };
    rows(src.len().checked_div(n).unwrap_or(0), n, one)
}

/// Softmax of each row of `tk` values in place, with attention's causal mask:
/// row `r` of each `tq x tk` block sees the first `r + tk - tq + 1` values.
pub fn causal_softmax(data: &mut [f32], tq: usize, tk: usize) {
    let one = |r: usize, row: &mut [f32]| {
        let seen = r % tq.max(1) + (tk - tq) + 1;
        let (vis, hidden) = row.split_at_mut(seen.min(tk));
        let m = vis.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let mut s = 0.0f32;
        for v in vis.iter_mut() {
            *v = (*v - m).exp();
            s += *v;
        }
        for v in vis.iter_mut() {
            *v /= s;
        }
        hidden.fill(0.0);
    };
    if tk == 0 {
        return;
    }
    if data.len() < PAR_MIN {
        data.chunks_mut(tk).enumerate().for_each(|(r, row)| one(r, row));
        return;
    }
    let per = CHUNK.div_ceil(tk).max(1);
    data.par_chunks_mut(per * tk).enumerate().for_each(|(t, part)| {
        for (i, row) in part.chunks_mut(tk).enumerate() {
            one(t * per + i, row);
        }
    });
}

/// The transposes of the `r x c` matrices stacked in `src`.
pub fn transpose_stack(src: &[f32], r: usize, c: usize) -> Vec<f32> {
    const B: usize = 32;
    let mut out = pool::dirty(src.len());
    if r * c == 0 {
        return out;
    }
    // a band of B output rows (B input columns) of one matrix, blocked over the input rows
    let band = |m: usize, j0: usize, dst: &mut [f32]| {
        let s = &src[m * r * c..(m + 1) * r * c];
        let j1 = (j0 + B).min(c);
        for i0 in (0..r).step_by(B) {
            for j in j0..j1 {
                let d = &mut dst[(j - j0) * r..];
                for i in i0..(i0 + B).min(r) {
                    d[i] = s[i * c + j];
                }
            }
        }
    };
    if src.len() < PAR_MIN {
        for (m, mat) in out.chunks_mut(r * c).enumerate() {
            for (bi, dst) in mat.chunks_mut(B * r).enumerate() {
                band(m, bi * B, dst);
            }
        }
        return out;
    }
    out.par_chunks_mut(r * c).enumerate().for_each(|(m, mat)| {
        mat.par_chunks_mut(B * r).enumerate().for_each(|(bi, dst)| band(m, bi * B, dst));
    });
    out
}

/// A permutation that keeps the trailing axes: the output is made of runs of
/// `run` contiguous values, run number `t` (counted over the output's leading
/// axes `shape`) starting at `sum(index[a] * st[a])` in `src`.
pub fn gather_runs(src: &[f32], shape: &[usize], st: &[usize], run: usize) -> Vec<f32> {
    let runs: usize = shape.iter().product();
    let per = CHUNK.div_ceil(run).max(1);
    let fill = |first: usize, part: &mut [f32]| {
        // the multi-index of the first run, then counted up
        let mut idx = vec![0usize; shape.len()];
        let mut rest = first;
        for a in (0..shape.len()).rev() {
            idx[a] = rest % shape[a];
            rest /= shape[a];
        }
        for dst in part.chunks_mut(run) {
            let off: usize = idx.iter().zip(st).map(|(i, s)| i * s).sum();
            dst.copy_from_slice(&src[off..off + run]);
            for a in (0..shape.len()).rev() {
                idx[a] += 1;
                if idx[a] < shape[a] {
                    break;
                }
                idx[a] = 0;
            }
        }
    };
    let mut out = pool::dirty(runs * run);
    if run == 0 {
        return out;
    }
    if out.len() < PAR_MIN {
        fill(0, &mut out);
    } else {
        out.par_chunks_mut(per * run).enumerate().for_each(|(t, part)| fill(t * per, part));
    }
    out
}

/// A zero tensor of `shape` ([outer, n, inner] around the axis) with row `k`
/// of `g` added at position `idx[k]` of the axis (the gradient of selecting
/// rows). Each output row sums the rows that land on it in order, one row per
/// task, so repeated indices (an embedding's tokens) need no locking.
pub fn scatter_rows(shape: &[usize], (outer, n, inner): (usize, usize, usize), idx: &[usize], g: &Tensor) -> Tensor {
    // for each target row, the positions of idx that land on it, in order
    let mut offs = vec![0usize; n + 1];
    for &i in idx {
        offs[i + 1] += 1;
    }
    for i in 0..n {
        offs[i + 1] += offs[i];
    }
    let mut fill = offs.clone();
    let mut list = vec![0usize; idx.len()];
    for (k, &i) in idx.iter().enumerate() {
        list[fill[i]] = k;
        fill[i] += 1;
    }
    let gd = g.data();
    let data = rows(outer * n, inner, |r, out| {
        let (o, i) = (r / n, r % n);
        out.fill(0.0);
        for &k in &list[offs[i]..offs[i + 1]] {
            let src = &gd[(o * idx.len() + k) * inner..(o * idx.len() + k + 1) * inner];
            for (d, &s) in out.iter_mut().zip(src) {
                *d += s;
            }
        }
    });
    Tensor::new(shape, data).expect("scatter shape")
}

// ------------------------------------------------------------- layer norm

/// The sum of `x` in eight running lanes, so the loop vectorizes (one running
/// sum would be a chain of dependent adds the compiler must keep in order).
#[inline(always)]
fn lane_sum(x: impl Iterator<Item = f32>) -> f32 {
    let mut acc = [0.0f32; 8];
    for (i, v) in x.enumerate() {
        acc[i & 7] += v;
    }
    acc.iter().sum()
}

/// Layer norm of each row of `d` values: `(x - mean) / sqrt(var + eps) * gamma
/// + beta`. Returns the output and each row's mean and 1 / std (for backward).
pub fn layer_norm(x: &[f32], gamma: &[f32], beta: &[f32], d: usize, eps: f32) -> (Vec<f32>, Vec<f32>) {
    let rows_n = x.len().checked_div(d).unwrap_or(0);
    let mut stats = vec![0.0f32; rows_n * 2];
    let one = |r: usize, out: &mut [f32], st: &mut [f32]| {
        let xr = &x[r * d..(r + 1) * d];
        let mean = lane_sum(xr.iter().copied()) / d as f32;
        let var = lane_sum(xr.iter().map(|&v| (v - mean) * (v - mean))) / d as f32;
        let rstd = 1.0 / (var + eps).sqrt();
        for (((o, &v), &g), &b) in out.iter_mut().zip(xr).zip(gamma).zip(beta) {
            *o = (v - mean) * rstd * g + b;
        }
        st[0] = mean;
        st[1] = rstd;
    };
    let mut out = pool::dirty(x.len());
    if d == 0 {
        return (out, stats);
    }
    if x.len() < PAR_MIN {
        for (r, (o, st)) in out.chunks_mut(d).zip(stats.chunks_mut(2)).enumerate() {
            one(r, o, st);
        }
    } else {
        let per = CHUNK.div_ceil(d).max(1);
        out.par_chunks_mut(per * d).zip(stats.par_chunks_mut(per * 2)).enumerate().for_each(|(t, (o, st))| {
            for (i, (o, st)) in o.chunks_mut(d).zip(st.chunks_mut(2)).enumerate() {
                one(t * per + i, o, st);
            }
        });
    }
    (out, stats)
}

/// The gradients of [`layer_norm`] from the output gradient `g`: those of
/// `x`, `gamma` and `beta`. The sums over rows for `gamma` and `beta` are
/// taken per block of rows, then the blocks are added in order.
pub fn layer_norm_backward(g: &[f32], x: &[f32], gamma: &[f32], stats: &[f32], d: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let rows_n = x.len().checked_div(d).unwrap_or(0);
    let mut dx = pool::dirty(x.len());
    if d == 0 || rows_n == 0 {
        return (dx, vec![0.0; d], vec![0.0; d]);
    }
    let inv_d = 1.0 / d as f32;
    // rows r0.., their dx in `out`, adding to the block's sums of gamma and beta
    let block = |r0: usize, out: &mut [f32], dg: &mut [f32], db: &mut [f32]| {
        for (i, dxr) in out.chunks_mut(d).enumerate() {
            let r = r0 + i;
            let (gr, xr) = (&g[r * d..(r + 1) * d], &x[r * d..(r + 1) * d]);
            let (mean, rstd) = (stats[2 * r], stats[2 * r + 1]);
            let a = lane_sum(gr.iter().zip(gamma).map(|(&gv, &w)| gv * w)) * inv_d;
            let b = lane_sum(gr.iter().zip(gamma).zip(xr).map(|((&gv, &w), &v)| gv * w * ((v - mean) * rstd))) * inv_d;
            for ((((o, &gv), &w), &v), (sg, sb)) in dxr.iter_mut().zip(gr).zip(gamma).zip(xr).zip(dg.iter_mut().zip(db.iter_mut())) {
                let xh = (v - mean) * rstd;
                *o = rstd * (gv * w - a - xh * b);
                *sg += gv * xh;
                *sb += gv;
            }
        }
    };
    let blocks = if x.len() < PAR_MIN { 1 } else { rayon::current_num_threads().clamp(1, rows_n) };
    if blocks == 1 {
        let (mut dg, mut db) = (vec![0.0f32; d], vec![0.0f32; d]);
        block(0, &mut dx, &mut dg, &mut db);
        return (dx, dg, db);
    }
    let per = rows_n.div_ceil(blocks);
    let mut sums = vec![0.0f32; blocks * 2 * d];
    dx.par_chunks_mut(per * d).zip(sums.par_chunks_mut(2 * d)).enumerate().for_each(|(t, (out, s))| {
        let (dg, db) = s.split_at_mut(d);
        block(t * per, out, dg, db);
    });
    let (mut dg, mut db) = (vec![0.0f32; d], vec![0.0f32; d]);
    for s in sums.chunks(2 * d) {
        for (a, &v) in dg.iter_mut().zip(&s[..d]) {
            *a += v;
        }
        for (a, &v) in db.iter_mut().zip(&s[d..]) {
            *a += v;
        }
    }
    (dx, dg, db)
}

// -------------------------------------------------------------- optimizers

/// The update rule and hyperparameters of one optimizer step, as
/// [`optimize`] applies them to every value.
#[derive(Clone, Copy, Debug)]
pub enum OptRule {
    /// `w -= lr * g` (with momentum: through the buffer `m`, Nesterov's form if set).
    Sgd { lr: f32, momentum: f32, nesterov: bool },
    /// Adam's moments `m`, `v`; `decay` multiplies the weight first (AdamW's
    /// decoupled weight decay, 1 for none); `bc1`, `bc2` are the bias corrections.
    Adam { lr: f32, beta1: f32, beta2: f32, eps: f32, bc1: f32, bc2: f32, decay: f32 },
    /// RMSprop's running mean of squares `v`.
    RmsProp { lr: f32, alpha: f32, eps: f32 },
}

/// One parameter's values for [`optimize`]: the weight, its gradient and the
/// state buffers the rule uses (empty when it uses none).
pub struct OptSlices<'a> {
    pub w: &'a mut [f32],
    pub g: &'a [f32],
    pub m: &'a mut [f32],
    pub v: &'a mut [f32],
}

/// The values a piece of an optimizer step covers, so small parameters and
/// pieces of large ones spread evenly over the threads.
const OPT_PIECE: usize = 1 << 14;

/// One step of `rule` on every parameter in one pass per value: the weight
/// decay `wd` added to the gradient (when not 0), the state updates and the
/// weight's update, with the same operations in the same order as the
/// tensor-by-tensor form so the results are the same.
pub fn optimize(rule: OptRule, wd: f32, params: Vec<OptSlices>) {
    let run = |p: OptSlices| {
        let gw = |g: f32, w: f32| if wd != 0.0 { g + w * wd } else { g };
        match rule {
            OptRule::Sgd { lr, momentum, nesterov } if momentum != 0.0 => {
                for ((w, &g), m) in p.w.iter_mut().zip(p.g).zip(p.m.iter_mut()) {
                    let g = gw(g, *w);
                    *m = *m * momentum + g;
                    let s = if nesterov { g + *m * momentum } else { *m };
                    *w += s * -lr;
                }
            }
            OptRule::Sgd { lr, .. } => {
                for (w, &g) in p.w.iter_mut().zip(p.g) {
                    *w += gw(g, *w) * -lr;
                }
            }
            OptRule::Adam { lr, beta1, beta2, eps, bc1, bc2, decay } => {
                for (((w, &g), m), v) in p.w.iter_mut().zip(p.g).zip(p.m.iter_mut()).zip(p.v.iter_mut()) {
                    let g = gw(g, *w);
                    *w *= decay;
                    *m = *m * beta1 + g * (1.0 - beta1);
                    *v = *v * beta2 + g * g * (1.0 - beta2);
                    *w -= lr * (*m / bc1) / ((*v / bc2).sqrt() + eps);
                }
            }
            OptRule::RmsProp { lr, alpha, eps } => {
                for ((w, &g), v) in p.w.iter_mut().zip(p.g).zip(p.v.iter_mut()) {
                    let g = gw(g, *w);
                    *v = *v * alpha + g * g * (1.0 - alpha);
                    *w -= lr * g / (v.sqrt() + eps);
                }
            }
        }
    };
    let total: usize = params.iter().map(|p| p.w.len()).sum();
    if total < PAR_MIN {
        params.into_iter().for_each(run);
        return;
    }
    let mut pieces = Vec::with_capacity(total / OPT_PIECE + params.len());
    for p in params {
        let (mut m, mut v) = (p.m, p.v);
        for (w, g) in p.w.chunks_mut(OPT_PIECE).zip(p.g.chunks(OPT_PIECE)) {
            // the state buffers are empty when the rule does not use them
            let (lm, lv) = (w.len().min(m.len()), w.len().min(v.len()));
            let (mh, mt) = std::mem::take(&mut m).split_at_mut(lm);
            let (vh, vt) = std::mem::take(&mut v).split_at_mut(lv);
            (m, v) = (mt, vt);
            pieces.push(OptSlices { w, g, m: mh, v: vh });
        }
    }
    pieces.into_par_iter().for_each(run);
}

// ---------------------------------------------------------------- pooling

/// Max pooling of a CPU tensor [N, C, H, W]: the output and, per output, the
/// flat index of the input that won (as the bits of each value; the first of
/// equal values wins). One plane per task. `None` for a GPU tensor or bad sizes.
pub fn max_pool2d(x: &Tensor, k: usize, stride: usize) -> Option<Result<(Tensor, Tensor)>> {
    let &[n, c, h, w] = x.shape() else { return None };
    if x.is_gpu() || k == 0 || stride == 0 || h < k || w < k {
        return None;
    }
    let (oh, ow) = ((h - k) / stride + 1, (w - k) / stride + 1);
    let (xd, per) = (x.data(), oh * ow);
    let mut out = pool::dirty(n * c * per);
    let mut arg = pool::dirty(n * c * per);
    let each = |p: usize, o: &mut [f32], a: &mut [f32]| {
        let base = p * h * w;
        for oy in 0..oh {
            for ox in 0..ow {
                let mut best = base + oy * stride * w + ox * stride;
                for i in 0..k {
                    for j in 0..k {
                        let at = base + (oy * stride + i) * w + ox * stride + j;
                        if xd[at] > xd[best] {
                            best = at;
                        }
                    }
                }
                o[oy * ow + ox] = xd[best];
                a[oy * ow + ox] = f32::from_bits(best as u32);
            }
        }
    };
    if per > 0 {
        if xd.len() < PAR_MIN {
            out.chunks_mut(per).zip(arg.chunks_mut(per)).enumerate().for_each(|(p, (o, a))| each(p, o, a));
        } else {
            out.par_chunks_mut(per).zip(arg.par_chunks_mut(per)).enumerate().for_each(|(p, (o, a))| each(p, o, a));
        }
    }
    let shape = [n, c, oh, ow];
    Some(Tensor::new(&shape, out).and_then(|o| Ok((o, Tensor::new(&shape, arg)?))))
}

/// The input gradient of max pooling: each output's gradient added to the
/// input that won (`argmax` from [`max_pool2d`] or the GPU's), one plane per task.
pub fn max_pool2d_backward(xs: &[usize], g: &Tensor, argmax: &Tensor) -> Result<Tensor> {
    let total: usize = xs.iter().product();
    let (gd, ad) = (g.data(), argmax.data());
    let planes = if xs.len() == 4 { xs[0] * xs[1] } else { 1 };
    let mut gx = pool::dirty(total);
    let (hw, per) = (total / planes.max(1), gd.len() / planes.max(1));
    let each = |p: usize, dst: &mut [f32]| {
        dst.fill(0.0);
        for o in p * per..(p + 1) * per {
            dst[ad[o].to_bits() as usize - p * hw] += gd[o];
        }
    };
    if hw == 0 || per * planes != gd.len() {
        gx.fill(0.0);
        for (o, &src) in ad.iter().enumerate() {
            gx[src.to_bits() as usize] += gd[o];
        }
    } else if total < PAR_MIN {
        gx.chunks_mut(hw).enumerate().for_each(|(p, d)| each(p, d));
    } else {
        gx.par_chunks_mut(hw).enumerate().for_each(|(p, d)| each(p, d));
    }
    Tensor::new(xs, gx)
}

// ------------------------------------------------------------ convolution


thread_local! {
    /// One image's columns, kept between calls.
    static SCRATCH: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
}

/// Runs `f` with this thread's scratch buffer of at least `len` values.
fn with_scratch<R>(len: usize, f: impl FnOnce(&mut [f32]) -> R) -> R {
    SCRATCH.with(|s| match s.try_borrow_mut() {
        Ok(mut v) => {
            if v.len() < len {
                v.resize(len, 0.0);
            }
            f(&mut v[..len])
        }
        Err(_) => f(&mut vec![0.0; len]),
    })
}

/// Sizes of a convolution. Strides, padding and dilations are (rows, columns);
/// the padding is what comes before the first row and column (the padding after
/// the last ones only shows in the output size).
#[derive(Clone, Copy)]
struct Conv {
    n: usize,
    c: usize,
    h: usize,
    w: usize,
    o: usize,
    kh: usize,
    kw: usize,
    s: [usize; 2],
    p: [usize; 2],
    d: [usize; 2],
    oh: usize,
    ow: usize,
}

impl Conv {
    /// The sizes, or `None` when they do not fit (the caller reports the error).
    fn new(xs: &[usize], ws: &[usize], stride: usize, pad: usize) -> Option<Conv> {
        let (&[n, c, h, w], &[o, wc, kh, kw]) = (xs, ws) else { return None };
        if c != wc || stride == 0 || h + 2 * pad < kh || w + 2 * pad < kw {
            return None;
        }
        let (oh, ow) = ((h + 2 * pad - kh) / stride + 1, (w + 2 * pad - kw) / stride + 1);
        Some(Conv { n, c, h, w, o, kh, kw, s: [stride; 2], p: [pad; 2], d: [1; 2], oh, ow })
    }

    fn ckk(&self) -> usize {
        self.c * self.kh * self.kw
    }

    fn ohw(&self) -> usize {
        self.oh * self.ow
    }

    fn img(&self) -> usize {
        self.c * self.h * self.w
    }

    /// How the images are shared out: (tasks, threads per product). Many
    /// images go one per task with single-threaded products; one or a few
    /// large ones go in turn with every thread on each product.
    fn split(&self) -> (usize, usize) {
        let threads = rayon::current_num_threads();
        let work = self.n * self.o * self.ohw() * self.ckk();
        if work < 1 << 20 {
            (1, 1)
        } else if self.n * 2 >= threads {
            (threads.min(self.n), 1)
        } else {
            (1, usize::MAX)
        }
    }

    /// Whether the CPU does this convolution: the products would stay on the CPU.
    fn on_cpu(&self, ts: &[&Tensor]) -> bool {
        !ts.iter().any(|t| t.is_gpu()) && !(crate::backend::wants_gpu(self.o, self.ckk(), self.n * self.ohw()) && crate::gpu::available())
    }

    /// For kernel offset (`i`, `j`) and output row `oy`, the input row read,
    /// and the output columns `ox0..ox1` that read inside the input (the rest is padding).
    fn span(&self, i: usize, j: usize, oy: usize) -> Option<(usize, usize, usize)> {
        let iy = (oy * self.s[0] + i * self.d[0]).checked_sub(self.p[0]).filter(|&v| v < self.h)?;
        // ox * stride + j * dilation - pad in 0..w
        let (sw, off) = (self.s[1], j * self.d[1]);
        let lo = self.p[1].saturating_sub(off).div_ceil(sw);
        let hi = ((self.w + self.p[1]).saturating_sub(off)).div_ceil(sw).min(self.ow);
        Some((iy, lo.min(hi), hi))
    }

    /// The input column that output column `ox` reads for kernel column `j`
    /// (only for `ox` inside the range [`Conv::span`] gives).
    fn col(&self, ox: usize, j: usize) -> usize {
        ox * self.s[1] + j * self.d[1] - self.p[1]
    }

    /// How many output positions (columns) of one image are made and
    /// multiplied at a time: about 256 KB of columns, so that they, their
    /// packed copy and the packed weights stay in the core's L2 cache.
    fn chunk(&self) -> usize {
        let ohw = self.ohw();
        let target = ((1 << 16) / self.ckk().max(1)).max(16);
        if target >= ohw {
            return ohw.max(1);
        }
        ohw.div_ceil(ohw.div_ceil(target)).next_multiple_of(16).min(ohw)
    }

    /// The output rows `oy` that columns `j0..j1` touch, each with its range
    /// `a..b` of `ox` (the columns `oy * ow + a - j0 ..` of the chunk).
    fn rows_of(&self, (j0, j1): (usize, usize)) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
        let ow = self.ow;
        (j0 / ow..j1.div_ceil(ow)).map(move |oy| (oy, j0.max(oy * ow) - oy * ow, j1.min((oy + 1) * ow) - oy * ow))
    }

    /// Columns `j0..j1` (output positions) of the column matrix of one image
    /// `x` [c, h, w], into `dst` [ckk, j1 - j0].
    fn im2col(&self, x: &[f32], (j0, j1): (usize, usize), dst: &mut [f32]) {
        let nj = j1 - j0;
        for ci in 0..self.c {
            let plane = &x[ci * self.h * self.w..(ci + 1) * self.h * self.w];
            for i in 0..self.kh {
                for j in 0..self.kw {
                    let row = &mut dst[((ci * self.kh + i) * self.kw + j) * nj..][..nj];
                    for (oy, a, b) in self.rows_of((j0, j1)) {
                        let d = &mut row[oy * self.ow + a - j0..oy * self.ow + b - j0];
                        let Some((iy, lo, hi)) = self.span(i, j, oy) else {
                            d.fill(0.0);
                            continue;
                        };
                        let (lo, hi) = (lo.clamp(a, b), hi.clamp(a, b));
                        d[..lo - a].fill(0.0);
                        d[hi - a..].fill(0.0);
                        if lo >= hi {
                            continue;
                        }
                        let src = &plane[iy * self.w..(iy + 1) * self.w];
                        if self.s[1] == 1 {
                            let x0 = self.col(lo, j);
                            d[lo - a..hi - a].copy_from_slice(&src[x0..x0 + hi - lo]);
                        } else {
                            for ox in lo..hi {
                                d[ox - a] = src[self.col(ox, j)];
                            }
                        }
                    }
                }
            }
        }
    }

    /// Adds columns `j0..j1` of one image's column matrix, `src` [ckk, j1 - j0],
    /// back into the image `x` [c, h, w].
    fn col2im(&self, src: &[f32], (j0, j1): (usize, usize), x: &mut [f32]) {
        let nj = j1 - j0;
        for ci in 0..self.c {
            let plane = &mut x[ci * self.h * self.w..(ci + 1) * self.h * self.w];
            for i in 0..self.kh {
                for j in 0..self.kw {
                    let row = &src[((ci * self.kh + i) * self.kw + j) * nj..][..nj];
                    for (oy, a, b) in self.rows_of((j0, j1)) {
                        let Some((iy, lo, hi)) = self.span(i, j, oy) else { continue };
                        let s = &row[oy * self.ow + a - j0..oy * self.ow + b - j0];
                        let d = &mut plane[iy * self.w..(iy + 1) * self.w];
                        for ox in lo.clamp(a, b)..hi.clamp(a, b) {
                            d[self.col(ox, j)] += s[ox - a];
                        }
                    }
                }
            }
        }
    }
}

/// The chunks `(j0, j1)` of `0..n` of at most `size`.
fn chunks_of(n: usize, size: usize) -> impl Iterator<Item = (usize, usize)> {
    (0..n).step_by(size.max(1)).map(move |j0| (j0, (j0 + size).min(n)))
}

/// The CPU convolution of `x` [N, C, H, W] with `w` [O, C, kh, kw]: the output
/// [N, O, OH, OW] and what backward needs, which here is the input itself.
/// Each image's columns are made in a buffer that stays in cache and
/// multiplied at once; backward makes them again. That costs less than
/// writing out and reading back C*kh*kw values per output position (115 MB
/// for a 32-to-64-channel 3x3 layer on a batch of 128 28x28 images).
/// `None` when the GPU should do it or the shapes are wrong.
pub fn conv2d_forward(x: &Tensor, w: &Tensor, stride: usize, pad: usize) -> Option<Result<(Tensor, Tensor)>> {
    let cv = Conv::new(x.shape(), w.shape(), stride, pad)?;
    if !cv.on_cpu(&[x, w]) {
        return None;
    }
    let (n, o, ckk, ohw, img) = (cv.n, cv.o, cv.ckk(), cv.ohw(), cv.img());
    let (xd, wd) = (x.data(), w.data());
    let mut out = pool::dirty(n * o * ohw);
    let (tasks, threads) = cv.split();
    let chunk = cv.chunk();
    let each = |b: usize, ob: &mut [f32]| {
        with_scratch(ckk * chunk, |buf| {
            for (j0, j1) in chunks_of(ohw, chunk) {
                let cols = &mut buf[..ckk * (j1 - j0)];
                cv.im2col(&xd[b * img..(b + 1) * img], (j0, j1), cols);
                let (wv, colv) = (View::new(wd, o, ckk, false), View::new(cols, ckk, j1 - j0, false));
                gemm::gemm_ld(o, ckk, j1 - j0, wv, colv, &mut ob[j0..], ohw, threads, false);
            }
        });
    };
    if tasks > 1 {
        out.par_chunks_mut(o * ohw).enumerate().for_each(|(b, ob)| each(b, ob));
    } else {
        out.chunks_mut(o * ohw).enumerate().for_each(|(b, ob)| each(b, ob));
    }
    Some(Tensor::new(&[n, o, cv.oh, cv.ow], out).map(|t| (t, x.clone())))
}

/// The gradients of a CPU convolution's input (when `want_x`) and weight (when
/// `want_w`) from `g` [N, O, OH, OW] and the input `saved` that
/// [`conv2d_forward`] kept. Each task takes a run of images: for each it makes
/// the columns again and adds `g_b cols_b^T` to its share of the weight's
/// gradient, and turns `W^T g_b` straight back into that image's gradient.
/// `None` when the forward was not this one (it kept columns instead).
#[allow(clippy::too_many_arguments)]
pub fn conv2d_backward(
    xs: &[usize],
    w: &Tensor,
    saved: &Tensor,
    g: &Tensor,
    stride: usize,
    pad: usize,
    want_x: bool,
    want_w: bool,
) -> Option<Result<(Option<Tensor>, Option<Tensor>)>> {
    let cv = Conv::new(xs, w.shape(), stride, pad)?;
    if saved.shape() != xs || g.shape() != [cv.n, cv.o, cv.oh, cv.ow] {
        return None;
    }
    let (n, o, ckk, ohw, img) = (cv.n, cv.o, cv.ckk(), cv.ohw(), cv.img());
    let (xd, wd, gd) = (saved.data(), w.data(), g.data());
    let (tasks, threads) = cv.split();
    let ranges: Vec<(usize, usize)> = (0..tasks).map(|t| (t * n / tasks, (t + 1) * n / tasks)).collect();
    let mut gx = if want_x { pool::dirty(n * img) } else { Vec::new() };
    let mut slices = Vec::with_capacity(tasks);
    let mut rest: &mut [f32] = &mut gx;
    for &(b0, b1) in &ranges {
        let (head, tail) = std::mem::take(&mut rest).split_at_mut(if want_x { (b1 - b0) * img } else { 0 });
        slices.push(head);
        rest = tail;
    }
    let chunk = cv.chunk();
    let run = |(b0, b1): (usize, usize), gxs: &mut [f32]| -> Option<Vec<f32>> {
        let mut acc = want_w.then(|| vec![0.0f32; o * ckk]);
        with_scratch(ckk * chunk, |buf| {
            for b in b0..b1 {
                let xb = &xd[b * img..(b + 1) * img];
                let gxb = if want_x { &mut gxs[(b - b0) * img..(b - b0 + 1) * img] } else { &mut [][..] };
                gxb.fill(0.0);
                for (j0, j1) in chunks_of(ohw, chunk) {
                    let nj = j1 - j0;
                    let cols = &mut buf[..ckk * nj];
                    // g_b's columns j0..j1: [O, nj], rows ohw apart
                    let gb = View::strided(&gd[b * o * ohw + j0..(b + 1) * o * ohw], ohw, 1);
                    if let Some(acc) = acc.as_mut() {
                        cv.im2col(xb, (j0, j1), cols);
                        gemm::gemm_into(o, nj, ckk, gb, View::new(cols, nj, ckk, true), acc, threads, b > b0 || j0 > 0);
                    }
                    if want_x {
                        gemm::gemm_ld(ckk, o, nj, View::new(wd, ckk, o, true), gb, cols, nj, threads, false);
                        cv.col2im(cols, (j0, j1), gxb);
                    }
                }
            }
        });
        acc
    };
    let parts: Vec<Option<Vec<f32>>> = if tasks > 1 {
        ranges.into_par_iter().zip(slices).map(|(r, s)| run(r, s)).collect()
    } else {
        ranges.into_iter().zip(slices).map(|(r, s)| run(r, s)).collect()
    };
    let gw = want_w.then(|| {
        let mut parts = parts.into_iter().flatten();
        let mut sum = parts.next().unwrap_or_else(|| vec![0.0; o * ckk]);
        for p in parts {
            for (s, v) in sum.iter_mut().zip(p) {
                *s += v;
            }
        }
        Tensor::new(w.shape(), sum)
    });
    let gx = want_x.then(|| Tensor::new(xs, gx));
    Some((|| Ok((gx.transpose()?, gw.transpose()?)))())
}

/// The geometry of a 2-D convolution for inference, beyond its tensors' shapes:
/// strides, padding before the first row and column, dilations (each as rows,
/// columns), the output size and the number of channel groups.
#[derive(Clone, Copy, Debug)]
pub struct ConvGeometry {
    pub stride: [usize; 2],
    pub pad: [usize; 2],
    pub dilation: [usize; 2],
    pub out: [usize; 2],
    pub groups: usize,
}

simd_dispatch!(bias_silu_run, bias_silu_run_avx, (row: &mut [f32], bias: f32, silu: bool), {
    if silu {
        for v in row.iter_mut() {
            let x = *v + bias;
            *v = x / (1.0 + exp_fast(-x));
        }
    } else {
        for v in row.iter_mut() {
            *v += bias;
        }
    }
});

/// Where the convolution's output goes; each piece of work writes its own
/// rectangle of it, so several threads write at once through this pointer.
#[derive(Clone, Copy)]
struct OutPtr(*mut f32);
// SAFETY: the pieces of work write disjoint parts of the output (see conv2d_infer).
unsafe impl Send for OutPtr {}
unsafe impl Sync for OutPtr {}

impl OutPtr {
    /// Value `i` of the output (a method, so closures capture the whole
    /// wrapper rather than the bare pointer inside it).
    fn at(self, i: usize) -> *mut f32 {
        self.0.wrapping_add(i)
    }
}

/// A convolution for inference on the CPU: `x` [N, C, H, W] with `w`
/// [O, C / groups, kh, kw], plus `bias` [O] and then SiLU (`x * sigmoid(x)`)
/// when asked, all in one pass: [N, O, OH, OW] as a flat vector.
///
/// The work is cut into pieces of (image, group, block of output positions);
/// each piece makes its columns in a buffer that stays in cache, multiplies
/// them by the group's weights, adds the bias and applies the activation while
/// the result is still in cache, and copies it into place. The pieces run on
/// all cores, so even one large image keeps every core busy (one product per
/// block on many threads would leave most of them idle: a block of a layer
/// with few channels is not worth more than one).
pub fn conv2d_infer(x: &[f32], xs: [usize; 4], w: &[f32], ws: [usize; 4], bias: Option<&[f32]>, geo: &ConvGeometry, silu: bool) -> Vec<f32> {
    let ([n, c, h, wd], [o, cg, kh, kw]) = (xs, ws);
    let groups = geo.groups.max(1);
    let mg = o / groups;
    assert!(cg * groups == c && mg * groups == o && x.len() >= n * c * h * wd && w.len() >= o * cg * kh * kw, "conv2d_infer: shapes do not fit");
    let [oh, ow] = geo.out;
    let cv = Conv { n, c: cg, h, w: wd, o: mg, kh, kw, s: geo.stride, p: geo.pad, d: geo.dilation, oh, ow };
    let (ckk, ohw) = (cv.ckk(), cv.ohw());
    let mut out = pool::dirty(n * o * ohw);
    if out.is_empty() {
        return out;
    }
    let chunk = cv.chunk();
    let blocks = ohw.div_ceil(chunk);
    let jobs = n * groups * blocks;
    let threads = rayon::current_num_threads();
    // threads per product: all of them when there are few pieces
    let per = (threads / jobs).max(1);
    let dst = OutPtr(out.as_mut_ptr());
    let piece = |job: usize| {
        let (img, blk) = (job / blocks, job % blocks);
        let (b, g) = (img / groups, img % groups);
        let (j0, j1) = (blk * chunk, ((blk + 1) * chunk).min(ohw));
        let nj = j1 - j0;
        let xg = &x[(b * c + g * cg) * h * wd..][..cg * h * wd];
        let wg = &w[g * mg * ckk..][..mg * ckk];
        with_scratch(ckk * chunk + mg * chunk, |buf| {
            let (cols, res) = buf.split_at_mut(ckk * chunk);
            let (cols, res) = (&mut cols[..ckk * nj], &mut res[..mg * nj]);
            cv.im2col(xg, (j0, j1), cols);
            gemm::gemm_ld(mg, ckk, nj, View::new(wg, mg, ckk, false), View::new(cols, ckk, nj, false), res, nj, per, false);
            for (m, row) in res.chunks_mut(nj).enumerate() {
                let oc = g * mg + m;
                bias_silu_run(row, bias.map_or(0.0, |bv| bv[oc]), silu);
                // SAFETY: the row lands at columns j0..j1 of output channel oc of image b,
                // inside the output; no other piece has that (image, channel, block).
                unsafe { std::ptr::copy_nonoverlapping(row.as_ptr(), dst.at((b * o + oc) * ohw + j0), nj) };
            }
        });
    };
    if jobs == 1 || n * o * ohw * ckk < 1 << 20 {
        (0..jobs).for_each(piece);
    } else {
        (0..jobs).into_par_iter().for_each(piece);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_and_softmax_match_the_plain_loops() {
        let (outer, n, inner) = (3, 50, 700);
        let src: Vec<f32> = (0..outer * n * inner).map(|i| ((i * 37 % 101) as f32 - 50.0) * 0.01).collect();
        let got = fold(&src, outer, n, inner, 0.0, |a, b| a + b);
        for o in 0..outer {
            for j in 0..inner {
                let mut s = 0.0f32;
                for i in 0..n {
                    s += src[(o * n + i) * inner + j];
                }
                assert_eq!(got[o * inner + j], s);
            }
        }
        let rowsum = fold(&src, outer * n, inner, 1, 0.0, |a, b| a + b);
        assert_eq!(rowsum[7], src[7 * inner..8 * inner].iter().fold(0.0, |a, &b| a + b));
        let sm = softmax_rows(&src, inner, false);
        let s: f32 = sm[..inner].iter().sum();
        assert!((s - 1.0).abs() < 1e-5);
        let ls = softmax_rows(&src, inner, true);
        assert!((ls[3].exp() - sm[3]).abs() < 1e-6);
    }

    #[test]
    fn transposes_and_runs_match_index_arithmetic() {
        let (m, r, c) = (3, 70, 45);
        let src: Vec<f32> = (0..m * r * c).map(|i| i as f32).collect();
        let t = transpose_stack(&src, r, c);
        for k in 0..m {
            for i in 0..r {
                for j in 0..c {
                    assert_eq!(t[k * r * c + j * r + i], src[k * r * c + i * c + j]);
                }
            }
        }
        // [2, 3, 4] -> permute (1, 0, 2): runs of 4
        let src: Vec<f32> = (0..24).map(|i| i as f32).collect();
        let g = gather_runs(&src, &[3, 2], &[4, 12], 4);
        assert_eq!(&g[..8], &[0.0, 1.0, 2.0, 3.0, 12.0, 13.0, 14.0, 15.0]);
    }

    #[test]
    fn convolution_matches_a_direct_sum() {
        // the second shape has more columns per image than one chunk
        for &(stride, pad, (n, c, h, w, o, k)) in &[
            (1, 1, (3, 2, 7, 6, 4, 3)),
            (2, 0, (3, 2, 7, 6, 4, 3)),
            (2, 1, (3, 2, 7, 6, 4, 3)),
            (1, 0, (3, 2, 7, 6, 4, 3)),
            (1, 1, (2, 64, 12, 11, 3, 3)),
            (2, 1, (2, 64, 25, 23, 3, 3)),
        ] {
            let x = Tensor::new(&[n, c, h, w], (0..n * c * h * w).map(|i| ((i * 13 % 17) as f32 - 8.0) * 0.1).collect()).unwrap();
            let wt = Tensor::new(&[o, c, k, k], (0..o * c * k * k).map(|i| ((i * 7 % 11) as f32 - 5.0) * 0.1).collect()).unwrap();
            // None only when another test has sent large products to a GPU
            let Some(r) = conv2d_forward(&x, &wt, stride, pad) else { return };
            let (y, cols) = r.unwrap();
            let (oh, ow) = (y.shape()[2], y.shape()[3]);
            let at = |b: usize, ci: usize, iy: isize, ix: isize| {
                if iy < 0 || ix < 0 || iy >= h as isize || ix >= w as isize { 0.0 } else { x.data()[((b * c + ci) * h + iy as usize) * w + ix as usize] }
            };
            for b in 0..n {
                for oc in 0..o {
                    for oy in 0..oh {
                        for ox in 0..ow {
                            let mut s = 0.0;
                            for ci in 0..c {
                                for i in 0..k {
                                    for j in 0..k {
                                        let (iy, ix) = ((oy * stride + i) as isize - pad as isize, (ox * stride + j) as isize - pad as isize);
                                        s += at(b, ci, iy, ix) * wt.data()[((oc * c + ci) * k + i) * k + j];
                                    }
                                }
                            }
                            let got = y.data()[((b * o + oc) * oh + oy) * ow + ox];
                            assert!((got - s).abs() < 1e-4, "stride {stride} pad {pad}: {got} vs {s}");
                        }
                    }
                }
            }
            // the gradients against the sums they come from: d(sum(y * gy))/dx and /dw
            let gy = Tensor::new(y.shape(), (0..y.numel()).map(|i| ((i * 5 % 7) as f32 - 3.0) * 0.1).collect()).unwrap();
            let (gx, gw) = conv2d_backward(x.shape(), &wt, &cols, &gy, stride, pad, true, true).unwrap().unwrap();
            let (gx, gw) = (gx.unwrap(), gw.unwrap());
            let mut wantx = vec![0.0f32; x.numel()];
            let mut wantw = vec![0.0f32; wt.numel()];
            for b in 0..n {
                for oc in 0..o {
                    for oy in 0..oh {
                        for ox in 0..ow {
                            let gv = gy.data()[((b * o + oc) * oh + oy) * ow + ox];
                            for ci in 0..c {
                                for i in 0..k {
                                    for j in 0..k {
                                        let (iy, ix) = ((oy * stride + i) as isize - pad as isize, (ox * stride + j) as isize - pad as isize);
                                        let wi = ((oc * c + ci) * k + i) * k + j;
                                        wantw[wi] += gv * at(b, ci, iy, ix);
                                        if iy >= 0 && ix >= 0 && iy < h as isize && ix < w as isize {
                                            wantx[((b * c + ci) * h + iy as usize) * w + ix as usize] += gv * wt.data()[wi];
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            for (a, b) in gx.data().iter().zip(&wantx) {
                assert!((a - b).abs() < 1e-4, "gx {a} vs {b}");
            }
            for (a, b) in gw.data().iter().zip(&wantw) {
                assert!((a - b).abs() < 1e-4, "gw {a} vs {b}");
            }
        }
    }
}
