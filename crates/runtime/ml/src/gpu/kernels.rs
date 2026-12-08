//! Launches of the kernels in [`super::shaders`]: each takes GPU buffers and
//! sizes, records its dispatches and returns the new buffers at once (the
//! values exist when the GPU gets there; reading them waits for that).

use std::sync::Arc;

use super::device::{Buf, alloc, launch};
use super::shaders as sh;

fn groups(n: usize) -> [u32; 3] {
    [n.div_ceil(256).clamp(1, 65535) as u32, 1, 1]
}

fn w(v: usize) -> u32 {
    v as u32
}

fn fb(v: f32) -> u32 {
    v.to_bits()
}

pub fn unary(x: &Buf, n: usize, op: u32, a: f32, b: f32) -> Arc<Buf> {
    let o = alloc(n);
    launch(&sh::UNARY, &[w(n), op, fb(a), fb(b)], &[x, &o], groups(n));
    o
}

/// `g * f'(x)` for the unary function `op` (`y` = its output).
pub fn unary_bwd(g: &Buf, x: &Buf, y: &Buf, n: usize, op: u32, a: f32, b: f32) -> Arc<Buf> {
    let o = alloc(n);
    launch(&sh::UNARY_BWD, &[w(n), op, fb(a), fb(b)], &[g, x, y, &o], groups(n));
    o
}

/// Binary operation `op` over `n` outputs; `index` says how the inputs are read:
/// `None` same shape, or (shape, strides of a, strides of b) with at most 6 axes.
pub fn binary(a: &Buf, b: &Buf, n: usize, op: u32, s: f32, mode: u32, index: Option<(&[usize], &[usize], &[usize])>) -> Arc<Buf> {
    let o = alloc(n);
    let mut p = [0u32; 23];
    p[0] = w(n);
    p[1] = op;
    p[2] = mode;
    p[4] = fb(s);
    if let Some((shape, sa, sb)) = index {
        p[3] = w(shape.len());
        for (k, ((&d, &x), &y)) in shape.iter().zip(sa).zip(sb).enumerate() {
            p[5 + k] = w(d);
            p[11 + k] = w(x);
            p[17 + k] = w(y);
        }
    }
    launch(&sh::BINARY, &p, &[a, b, &o], groups(n));
    o
}

/// `out[i]` = `x` at the offset of `i`'s position in `shape` under `strides` (at most 6 axes).
pub fn gather(x: &Buf, shape: &[usize], strides: &[usize]) -> Arc<Buf> {
    let n: usize = shape.iter().product();
    let o = alloc(n);
    let mut p = [0u32; 14];
    p[0] = w(n);
    p[1] = w(shape.len());
    for (k, (&d, &s)) in shape.iter().zip(strides).enumerate() {
        p[2 + k] = w(d);
        p[8 + k] = w(s);
    }
    launch(&sh::GATHER, &p, &[x, &o], groups(n));
    o
}

pub const SUM: u32 = 0;
pub const MAX: u32 = 1;
pub const MIN: u32 = 2;
pub const SUM_SQUARES: u32 = 3;

/// Folds the middle axis of `x` viewed as (outer, n, inner) with `op`; sums
/// are multiplied by `scale`. A long axis with few outputs is split among
/// many threads first, then the parts are folded again.
pub fn reduce(x: &Buf, outer: usize, n: usize, inner: usize, op: u32, scale: f32) -> Arc<Buf> {
    const THREADS: usize = 16384;
    let outs = (outer * inner).max(1);
    let parts = if n >= 64 && outs < THREADS { (THREADS / outs).min(n / 32).max(1) } else { 1 };
    let chunk = n.div_ceil(parts);
    let count = outer * parts * inner;
    let o = alloc(count);
    let first_scale = if parts == 1 { scale } else { 1.0 };
    launch(&sh::REDUCE, &[w(count), w(n), w(inner), op, fb(first_scale), w(parts), w(chunk)], &[x, &o], groups(count));
    if parts == 1 {
        return o;
    }
    let again = if op == SUM_SQUARES { SUM } else { op };
    reduce(&o, outer, parts, inner, again, scale)
}

/// Softmax along the middle axis of (rows / inner, n, inner); `mode` 0 softmax,
/// 1 log softmax, 2 causal softmax over the last axis (`tq` queries, `tk` keys).
pub fn softmax(x: &Buf, rows: usize, n: usize, inner: usize, mode: u32, tq: usize, tk: usize) -> Arc<Buf> {
    if inner == 1 {
        return softmax_scaled(x, rows, n, mode, tq, tk, 1.0);
    }
    let o = alloc(rows * n);
    launch(&sh::SOFTMAX, &[w(rows), w(n), w(inner), mode, w(tq), w(tk)], &[x, &o], groups(rows));
    o
}

/// [`softmax`] of `x * scale` over rows of `n` contiguous values (a workgroup per row).
pub fn softmax_scaled(x: &Buf, rows: usize, n: usize, mode: u32, tq: usize, tk: usize, scale: f32) -> Arc<Buf> {
    let o = alloc(rows * n);
    launch(&sh::SOFTMAX_ROWS, &[w(rows), w(n), mode, w(tq), w(tk), fb(scale)], &[x, &o], row_groups(rows));
    o
}

/// The gradient of [`softmax_scaled`] (`mode` 0 or 2: softmax, 1: log softmax).
pub fn softmax_scaled_bwd(g: &Buf, y: &Buf, rows: usize, n: usize, mode: u32, scale: f32) -> Arc<Buf> {
    let o = alloc(rows * n);
    launch(&sh::SOFTMAX_ROWS_BWD, &[w(rows), w(n), u32::from(mode == 1), fb(scale)], &[g, y, &o], row_groups(rows));
    o
}

/// The input gradient of softmax (`mode` 0) or log softmax (1) from the output `y`.
pub fn softmax_bwd(g: &Buf, y: &Buf, rows: usize, n: usize, inner: usize, mode: u32) -> Arc<Buf> {
    if inner == 1 {
        return softmax_scaled_bwd(g, y, rows, n, mode, 1.0);
    }
    let o = alloc(rows * n);
    launch(&sh::SOFTMAX_BWD, &[w(rows), w(n), w(inner), mode], &[g, y, &o], groups(rows));
    o
}

/// `batch` products `op(A) op(B)` of `m` x `k` by `k` x `n`; `sa`, `sb` are the
/// batch strides (0: the same matrix for every batch).
#[allow(clippy::too_many_arguments)]
pub fn matmul(a: &Buf, b: &Buf, batch: usize, m: usize, k: usize, n: usize, ta: bool, tb: bool, sa: usize, sb: usize) -> Arc<Buf> {
    super::gemm::matmul(a, b, batch, m, k, n, ta, tb, sa, sb)
}

/// Rows `idx` of the middle axis of (outer, n, inner).
pub fn index_select(x: &Buf, idx: &Buf, outer: usize, n: usize, inner: usize, len: usize) -> Arc<Buf> {
    let count = outer * len * inner;
    let o = alloc(count);
    launch(&sh::INDEX_SELECT, &[w(count), w(n), w(inner), w(len)], &[x, idx, &o], groups(count));
    o
}

/// The gradient of [`index_select`]: rows of `g` added back at their indices
/// (`offs`, `list`: for each of the `n` rows, which rows of `g` point at it).
#[allow(clippy::too_many_arguments)]
pub fn scatter(g: &Buf, offs: &Buf, list: &Buf, outer: usize, n: usize, inner: usize, len: usize) -> Arc<Buf> {
    let count = outer * n * inner;
    let o = alloc(count);
    launch(&sh::SCATTER, &[w(count), w(n), w(inner), w(len)], &[g, offs, list, &o], groups(count));
    o
}

/// Joins parts (buffer, values per outer row) row by row.
pub fn concat(parts: &[(&Buf, usize)], outer: usize) -> Arc<Buf> {
    let total: usize = parts.iter().map(|p| p.1).sum();
    let o = alloc(outer * total);
    let mut at = 0;
    for &(b, width) in parts {
        let count = outer * width;
        if count > 0 {
            launch(&sh::CONCAT, &[w(count), w(width), w(total), w(at)], &[b, &o], groups(count));
        }
        at += width;
    }
    o
}

pub use super::gemm::Conv;

/// `A op(B) + bias` for `m` rows (a linear layer; `B` [n, k] when `tb`, else [k, n]).
pub fn matmul_bias(a: &Buf, b: &Buf, bias: &Buf, m: usize, k: usize, n: usize, tb: bool) -> Arc<Buf> {
    super::gemm::matmul_bias(a, b, bias, m, k, n, tb)
}

/// A convolution without the patch matrix: [N, O, OH, OW], plus `bias` [O].
pub fn conv2d(x: &Buf, wt: &Buf, bias: Option<&Buf>, d: &Conv) -> Arc<Buf> {
    super::gemm::conv(x, wt, bias, d)
}

/// The weight gradient of [`conv2d`].
pub fn conv2d_wgrad(g: &Buf, x: &Buf, d: &Conv) -> Arc<Buf> {
    super::gemm::conv_wgrad(g, x, d)
}

/// The input gradient of [`conv2d`] with stride 1 (and padding smaller than
/// the kernel): the convolution of `g` with the flipped, transposed weights.
/// `None` for other convolutions.
pub fn conv2d_dgrad(g: &Buf, wt: &Buf, d: &Conv) -> Option<Arc<Buf>> {
    if d.stride != 1 || d.pad_h >= d.kh || d.pad_w >= d.kw {
        return None;
    }
    let count = d.o * d.c * d.kh * d.kw;
    let flipped = alloc(count);
    launch(&sh::CONV_FLIP, &[w(count), w(d.o), w(d.c), w(d.kh * d.kw)], &[wt, &flipped], groups(count));
    let t = Conv { n: d.n, c: d.o, h: d.oh, w: d.ow, o: d.c, kh: d.kh, kw: d.kw, stride: 1, pad_h: d.kh - 1 - d.pad_h, pad_w: d.kw - 1 - d.pad_w, oh: d.h, ow: d.w };
    Some(super::gemm::conv(g, &flipped, None, &t))
}

/// (n, c, h, w, kh, kw, stride, pad, oh, ow) of a convolution.
pub type ConvDims = [usize; 10];

fn conv_params(count: usize, d: ConvDims) -> [u32; 11] {
    let [n, c, h, wd, kh, kw, stride, pad, oh, ow] = d;
    [w(count), w(c), w(h), w(wd), w(kh), w(kw), w(stride), w(pad), w(n), w(oh), w(ow)]
}

pub fn im2col(x: &Buf, d: ConvDims) -> Arc<Buf> {
    let [n, c, _, _, kh, kw, _, _, oh, ow] = d;
    let count = c * kh * kw * n * oh * ow;
    let o = alloc(count);
    launch(&sh::IM2COL, &conv_params(count, d), &[x, &o], groups(count));
    o
}

pub fn col2im(cols: &Buf, d: ConvDims) -> Arc<Buf> {
    let [n, c, h, wd, ..] = d;
    let count = n * c * h * wd;
    let o = alloc(count);
    launch(&sh::COL2IM, &conv_params(count, d), &[cols, &o], groups(count));
    o
}

/// (planes, h, w, k, stride, oh, ow) of a pooling.
pub type PoolDims = [usize; 7];

/// Max pooling: the values and, per output, the flat index of the input that won.
pub fn maxpool(x: &Buf, d: PoolDims) -> (Arc<Buf>, Arc<Buf>) {
    let [p, h, wd, k, s, oh, ow] = d;
    let count = p * oh * ow;
    let o = alloc(count);
    let arg = alloc(count);
    launch(&sh::MAXPOOL, &[w(count), w(h), w(wd), w(k), w(s), w(oh), w(ow)], &[x, &o, &arg], groups(count));
    (o, arg)
}

pub fn avgpool(x: &Buf, d: PoolDims) -> Arc<Buf> {
    let [p, h, wd, k, s, oh, ow] = d;
    let count = p * oh * ow;
    let o = alloc(count);
    launch(&sh::AVGPOOL, &[w(count), w(h), w(wd), w(k), w(s), w(oh), w(ow), fb(1.0 / (k * k) as f32)], &[x, &o], groups(count));
    o
}

/// The input gradient of max pooling (`arg` given) or average pooling (`arg` None).
pub fn pool_bwd(g: &Buf, arg: Option<&Buf>, d: PoolDims) -> Arc<Buf> {
    let [p, h, wd, k, s, oh, ow] = d;
    let count = p * h * wd;
    let o = alloc(count);
    let avg = arg.is_none();
    let params = [w(count), w(h), w(wd), w(k), w(s), w(oh), w(ow), fb(1.0 / (k * k) as f32), u32::from(avg)];
    launch(&sh::POOL_BWD, &params, &[g, arg.unwrap_or(g), &o], groups(count));
    o
}

/// Softmax probabilities of `rows` rows of `c` scores and each row's loss against its class.
pub fn ce_fwd(z: &Buf, cls: &Buf, rows: usize, c: usize) -> (Arc<Buf>, Arc<Buf>) {
    let probs = alloc(rows * c);
    let loss = alloc(rows);
    launch(&sh::CE_FWD, &[w(rows), w(c)], &[z, cls, &probs, &loss], groups(rows));
    (probs, loss)
}

/// `(probs - one_hot) * g[0] * scale`.
pub fn ce_bwd(probs: &Buf, cls: &Buf, g: &Buf, rows: usize, c: usize, scale: f32) -> Arc<Buf> {
    let count = rows * c;
    let o = alloc(count);
    launch(&sh::CE_BWD, &[w(count), w(c), fb(scale)], &[probs, cls, g, &o], groups(count));
    o
}

/// A dropout mask: `keep` where the counter-based draw for the position is at least `p`, else 0.
pub fn dropout(n: usize, seed: u64, p: f32, keep: f32) -> Arc<Buf> {
    let o = alloc(n);
    launch(&sh::DROPOUT, &[w(n), seed as u32, (seed >> 32) as u32, fb(p), fb(keep)], &[&o], groups(n));
    o
}

pub fn fill(n: usize, v: f32) -> Arc<Buf> {
    let o = alloc(n);
    launch(&sh::FILL, &[w(n), fb(v)], &[&o], groups(n));
    o
}

/// Plain SGD: the new weights.
pub fn sgd(wt: &Buf, g: &Buf, n: usize, lr: f32, wd: f32) -> Arc<Buf> {
    let o = alloc(n);
    launch(&sh::SGD, &[w(n), fb(lr), fb(wd)], &[wt, g, &o], groups(n));
    o
}

/// SGD with momentum: the new weights and momentum buffer.
#[allow(clippy::too_many_arguments)]
pub fn sgd_momentum(wt: &Buf, g: &Buf, m: &Buf, n: usize, lr: f32, wd: f32, momentum: f32, nesterov: bool) -> (Arc<Buf>, Arc<Buf>) {
    let (wo, mo) = (alloc(n), alloc(n));
    launch(&sh::SGD_MOMENTUM, &[w(n), fb(lr), fb(wd), fb(momentum), u32::from(nesterov)], &[wt, g, m, &wo, &mo], groups(n));
    (wo, mo)
}

/// Adam / AdamW: the new weights and moments. `hp` = (lr, weight decay, beta1, beta2, eps, bias correction 1, 2).
pub fn adam(wt: &Buf, g: &Buf, m: &Buf, v: &Buf, n: usize, hp: [f32; 7], decoupled: bool) -> (Arc<Buf>, Arc<Buf>, Arc<Buf>) {
    let (wo, mo, vo) = (alloc(n), alloc(n), alloc(n));
    let mut p = [0u32; 9];
    p[0] = w(n);
    for (i, &x) in hp.iter().enumerate() {
        p[1 + i] = fb(x);
    }
    p[8] = u32::from(decoupled);
    launch(&sh::ADAM, &p, &[wt, g, m, v, &wo, &mo, &vo], groups(n));
    (wo, mo, vo)
}

/// RMSprop: the new weights and mean square.
#[allow(clippy::too_many_arguments)]
pub fn rmsprop(wt: &Buf, g: &Buf, v: &Buf, n: usize, lr: f32, wd: f32, alpha: f32, eps: f32) -> (Arc<Buf>, Arc<Buf>) {
    let (wo, vo) = (alloc(n), alloc(n));
    launch(&sh::RMSPROP, &[w(n), fb(lr), fb(wd), fb(alpha), fb(eps)], &[wt, g, v, &wo, &vo], groups(n));
    (wo, vo)
}

fn row_groups(rows: usize) -> [u32; 3] {
    [rows.clamp(1, 65535) as u32, 1, 1]
}

/// Layer norm of `rows` rows of `d` values: the output and per row (mean, 1 / std).
pub fn layer_norm(x: &Buf, gamma: &Buf, beta: &Buf, rows: usize, d: usize, eps: f32) -> (Arc<Buf>, Arc<Buf>) {
    let y = alloc(rows * d);
    let stats = alloc(rows * 2);
    launch(&sh::LN_FWD, &[w(rows), w(d), fb(eps)], &[x, gamma, beta, &y, &stats], row_groups(rows));
    (y, stats)
}

/// Layer norm's gradients: the input's, the scale's and the shift's.
pub fn layer_norm_bwd(g: &Buf, x: &Buf, gamma: &Buf, stats: &Buf, rows: usize, d: usize) -> (Arc<Buf>, Arc<Buf>, Arc<Buf>) {
    let dx = alloc(rows * d);
    let gx = alloc(rows * d);
    launch(&sh::LN_BWD, &[w(rows), w(d)], &[g, x, gamma, stats, &dx, &gx], row_groups(rows));
    let dgamma = reduce(&gx, 1, rows, d, SUM, 1.0);
    let dbeta = reduce(g, 1, rows, d, SUM, 1.0);
    (dx, dgamma, dbeta)
}

/// The position of the largest (`largest`) or smallest value along the middle
/// axis of (outer, n, inner), as numbers.
pub fn arg_axis(x: &Buf, outer: usize, n: usize, inner: usize, largest: bool) -> Arc<Buf> {
    let count = outer * inner;
    let o = alloc(count);
    launch(&sh::ARG_AXIS, &[w(count), w(n), w(inner), u32::from(largest)], &[x, &o], groups(count));
    o
}

/// How many of `rows` rows of `c` scores (`c` = 1: one score, a hit when it is
/// above 0 for class 1) pick the class `y` says: one value.
pub fn count_hits(x: &Buf, y: &Buf, rows: usize, c: usize) -> Arc<Buf> {
    let hits = alloc(rows);
    launch(&sh::HITS, &[w(rows), w(c)], &[x, y, &hits], groups(rows));
    reduce(&hits, 1, rows, 1, SUM, 1.0)
}

/// One-hot rows [rows, classes] of class numbers.
pub fn one_hot(x: &Buf, rows: usize, classes: usize) -> Arc<Buf> {
    let count = rows * classes;
    let o = alloc(count);
    launch(&sh::ONE_HOT, &[w(count), w(classes)], &[x, &o], groups(count));
    o
}

/// `a` where `cond` is not 0, else `b`; all `n` values long.
pub fn select(cond: &Buf, a: &Buf, b: &Buf, n: usize) -> Arc<Buf> {
    let o = alloc(n);
    launch(&sh::WHERE, &[w(n)], &[cond, a, b, &o], groups(n));
    o
}

/// How batch norm cuts each channel's `m` values: (parts, values per part).
/// Enough parts that the whole GPU works even with few channels, none shorter
/// than 512 values.
fn bn_parts(c: usize, m: usize) -> (usize, usize) {
    let parts = m.div_ceil(512).min(1024usize.div_ceil(c.max(1))).max(1);
    let chunk = m.div_ceil(parts).max(1);
    (m.div_ceil(chunk).max(1), chunk)
}

/// Batch norm in training of `x` viewed as (N, C, S): the output, per channel
/// (mean, 1 / std), and the new running mean and variance (moved toward the
/// batch's by `momentum`, with the unbiased variance as PyTorch keeps it).
#[allow(clippy::too_many_arguments)]
pub fn batch_norm(x: &Buf, gamma: &Buf, beta: &Buf, rmean: &Buf, rvar: &Buf, n: usize, c: usize, s: usize, eps: f32, momentum: f32) -> [Arc<Buf>; 4] {
    let m = n * s;
    let (parts, chunk) = bn_parts(c, m);
    let part = alloc(c * parts * 2);
    launch(&sh::BN_PART, &[w(c), w(s), w(m), w(parts), w(chunk)], &[x, &part], row_groups(c * parts));
    let (stats, rm, rv) = (alloc(2 * c), alloc(c), alloc(c));
    let unbias = m as f32 / (m.max(2) - 1) as f32;
    let params = [w(c), w(parts), w(m), w(chunk), fb(eps), fb(momentum), fb(unbias)];
    launch(&sh::BN_FINAL, &params, &[&part, rmean, rvar, &stats, &rm, &rv], groups(c));
    let count = m * c;
    let y = alloc(count);
    launch(&sh::BN_APPLY, &[w(count), w(c), w(s)], &[x, &stats, gamma, beta, &y], groups(count));
    [y, stats, rm, rv]
}

/// Batch norm's gradients (training statistics `stats` from [`batch_norm`]):
/// the input's, the scale's and the shift's.
pub fn batch_norm_bwd(g: &Buf, x: &Buf, gamma: &Buf, stats: &Buf, n: usize, c: usize, s: usize) -> [Arc<Buf>; 3] {
    let m = n * s;
    let (parts, chunk) = bn_parts(c, m);
    let part = alloc(c * parts * 2);
    launch(&sh::BN_BWD_PART, &[w(c), w(s), w(m), w(parts), w(chunk)], &[g, x, stats, &part], row_groups(c * parts));
    let (dgamma, dbeta) = (alloc(c), alloc(c));
    launch(&sh::BN_BWD_FINAL, &[w(c), w(parts)], &[&part, &dgamma, &dbeta], groups(c));
    let count = m * c;
    let dx = alloc(count);
    launch(&sh::BN_BWD_APPLY, &[w(count), w(c), w(s), fb(1.0 / m.max(1) as f32)], &[g, x, stats, gamma, &dgamma, &dbeta, &dx], groups(count));
    [dx, dgamma, dbeta]
}

/// Adam / AdamW over `n` packed values in place: the weights `wt`, the moments
/// `m` and `v` are updated, `g` holds the gradients. `hp` as for [`adam`].
pub fn adam_flat(wt: &Buf, g: &Buf, m: &Buf, v: &Buf, n: usize, hp: [f32; 7], decoupled: bool) {
    let mut p = [0u32; 9];
    p[0] = w(n);
    for (i, &x) in hp.iter().enumerate() {
        p[1 + i] = fb(x);
    }
    p[8] = u32::from(decoupled);
    launch(&sh::ADAM_FLAT, &p, &[wt, g, m, v], groups(n));
}

/// Workgroups that keep the GPU's memory busy for a one-row product.
const GEMV_GROUPS: usize = 256;

/// One row `x` [k] times `wt` [k, n] plus `bias`, then GELU (`gelu`) and
/// `res` added: a linear layer for one token. The inner axis is split so
/// even a narrow output streams its weights through many workgroups.
pub fn gemv(x: &Buf, wt: &Buf, bias: &Buf, k: usize, n: usize, gelu: bool, res: Option<&Buf>) -> Arc<Buf> {
    let cols = n.div_ceil(64);
    let splits = GEMV_GROUPS.div_ceil(cols).clamp(1, k.div_ceil(32).max(1));
    // whole steps of the four lanes per chunk
    let chunk = k.div_ceil(splits).next_multiple_of(4).max(4);
    let splits = k.div_ceil(chunk).max(1);
    let part = alloc(splits * n);
    launch(&sh::GEMV, &[w(k), w(n), w(chunk)], &[x, wt, &part], [cols as u32, splits as u32, 1]);
    let o = alloc(n);
    let flags = u32::from(gelu) | (u32::from(res.is_some()) << 1);
    launch(&sh::GEMV_SUM, &[w(n), w(splits), flags], &[&part, bias, res.unwrap_or(bias), &o], groups(n));
    o
}

/// Scores of the row of `x` at `xoff` (`k` values) against each of the `n`
/// rows of `wt` [n, k], plus `bias`: the output layer for one token.
pub fn gemv_t(x: &Buf, xoff: usize, wt: &Buf, bias: Option<&Buf>, k: usize, n: usize) -> Arc<Buf> {
    let o = alloc(n);
    let params = [w(n), w(k), w(xoff), u32::from(bias.is_some())];
    launch(&sh::GEMV_T, &params, &[x, wt, bias.unwrap_or(wt), &o], row_groups(n.div_ceil(2)));
    o
}

/// Rows of the token embedding `wte` [vocab, c] for `ids` (`t` of them), plus
/// the position embedding rows from `past` on when `wpe` is given.
pub fn embed(ids: &Buf, wte: &Buf, wpe: Option<&Buf>, t: usize, c: usize, past: usize) -> Arc<Buf> {
    let count = t * c;
    let o = alloc(count);
    launch(&sh::EMBED, &[w(count), w(c), w(past), u32::from(wpe.is_some())], &[ids, wte, wpe.unwrap_or(wte), &o], groups(count));
    o
}

/// Writes the keys and values of `t` rows of packed (query, key, value) [t, 3c]
/// into the caches `kc`, `vc` [heads, cap, d] at positions `past ..`.
#[allow(clippy::too_many_arguments)]
pub fn kv_append(qkv: &Buf, kc: &Buf, vc: &Buf, t: usize, c: usize, d: usize, cap: usize, past: usize) {
    let count = t * c;
    launch(&sh::KV_APPEND, &[w(count), w(c), w(d), w(cap), w(past)], &[qkv, kc, vc], groups(count));
}

/// Causal attention of the `t` queries in `qkv` [t, 3c] over the cached keys
/// and values (query `i` sees positions `0 ..= past + i`): [t, c]. `d` <= 256.
#[allow(clippy::too_many_arguments)]
pub fn attend_cached(qkv: &Buf, kc: &Buf, vc: &Buf, t: usize, heads: usize, d: usize, cap: usize, past: usize, scale: f32) -> Arc<Buf> {
    let o = alloc(t * heads * d);
    let rows = t * heads;
    let params = [w(rows), w(heads), w(d), w(heads * d), w(cap), w(past), fb(scale)];
    launch(&sh::ATTEND_CACHED, &params, &[qkv, kc, vc, &o], row_groups(rows));
    o
}
/// RMSNorm of `rows` rows of `c` values: each row over its root mean square
/// (plus `eps`) times `w`, or times `1 + w` when `plus_one`.
pub fn rms_norm(x: &Buf, w_: &Buf, rows: usize, c: usize, eps: f32, plus_one: bool) -> Arc<Buf> {
    let y = alloc(rows * c);
    launch(&sh::RMS_NORM, &[w(rows), w(c), fb(eps), u32::from(plus_one)], &[x, w_, &y], row_groups(rows));
    y
}

/// Rotary positions for `t` rows of `heads` heads of `head_dim` values: the
/// first `rot_dims` values of each head turn by the angles of table row
/// `past + i` (`cos`, `sin` [rows, rot_dims / 2]), in halves or in
/// neighbouring pairs (`interleaved`); the rest are copied.
#[allow(clippy::too_many_arguments)]
pub fn rope(x: &Buf, t: usize, heads: usize, head_dim: usize, rot_dims: usize, past: usize, cos: &Buf, sin: &Buf, interleaved: bool) -> Arc<Buf> {
    rope_at(x, t, heads, head_dim, 0, rot_dims, past, cos, sin, interleaved)
}

/// [`rope`] turning the `rot_dims` values of each head from value `start` on.
#[allow(clippy::too_many_arguments)]
pub fn rope_at(x: &Buf, t: usize, heads: usize, head_dim: usize, start: usize, rot_dims: usize, past: usize, cos: &Buf, sin: &Buf, interleaved: bool) -> Arc<Buf> {
    let count = t * heads * head_dim;
    let o = alloc(count);
    let params = [w(count), w(head_dim), w(rot_dims / 2), w(past), u32::from(interleaved), w(heads * head_dim), w(start)];
    launch(&sh::ROPE, &params, &[x, cos, sin, &o], groups(count));
    o
}

/// The gated activation of a feed-forward block: SiLU(`gate`) * `up`, or
/// GELU (tanh form) when `gelu`; `n` values.
pub fn swiglu(gate: &Buf, up: &Buf, n: usize, gelu: bool) -> Arc<Buf> {
    let o = alloc(n);
    launch(&sh::SWIGLU, &[w(n), u32::from(gelu)], &[gate, up, &o], groups(n));
    o
}

/// Writes `t` rows of keys `k` and values `v` [t, kv_heads * d] into the
/// caches `kc`, `vc` [kv_heads, cap, d] at positions `past ..`.
#[allow(clippy::too_many_arguments)]
pub fn kv_store(k: &Buf, v: &Buf, kc: &Buf, vc: &Buf, t: usize, kv_heads: usize, d: usize, cap: usize, past: usize) {
    let kd = kv_heads * d;
    let count = t * kd;
    launch(&sh::KV_STORE, &[w(count), w(kd), w(d), w(cap), w(past)], &[k, v, kc, vc], groups(count));
}

/// Mamba's causal convolution of `ch` channels over `t` positions, each
/// reading `k` inputs, the first `k - 1` from the state `st` [ch, k - 1] and
/// the rest from column `x_at` on of the rows of `proj` (`rows` wide), then
/// SiLU: [t, ch]. Also returns the state after the `t` positions.
#[allow(clippy::too_many_arguments)]
pub fn ssm_conv(proj: &Buf, st: &Buf, wc: &Buf, bias: Option<&Buf>, t: usize, ch: usize, k: usize, rows: usize, x_at: usize) -> (Arc<Buf>, Arc<Buf>) {
    let count = t * ch;
    let o = alloc(count);
    launch(&sh::SSM_CONV, &[w(count), w(ch), w(k), w(rows), w(x_at), u32::from(bias.is_some())], &[proj, st, wc, bias.unwrap_or(wc), &o], groups(count));
    let keep = ch * (k - 1);
    let next = alloc(keep.max(1));
    if keep > 0 {
        launch(&sh::SSM_CONV_KEEP, &[w(keep), w(k - 1), w(t), w(rows), w(x_at)], &[proj, st, &next], groups(keep));
    }
    (o, next)
}

/// FalconMamba's RMS norm (eps `eps`, no weight) of the three parts of
/// each of the `t` rows [r | n | n] (`width` apart) of `x`, in place.
pub fn ssm_part_rms(x: &Buf, t: usize, r: usize, n: usize, width: usize, eps: f32) {
    launch(&sh::SSM_PART_RMS, &[w(t * 3), w(r), w(n), w(width), fb(eps)], &[x], groups(t * 3));
}

/// The sizes [`ssm_scan1`] and [`ssm_scan2`] read their inputs with: `t`
/// positions, `n` state values, the projection's row width and where the
/// gate starts in it, and the convolution's row width.
pub struct ScanDims {
    pub t: usize,
    pub inner: usize,
    pub n: usize,
    pub rows: usize,
    pub z_at: usize,
    pub ch: usize,
}

/// Mamba 1's selective scan of `inner` channels; `dt` [t, inner] before
/// its softplus, B and C at `r` and `r + n` of each `width`-wide row of
/// `dbl`, the state `h` [inner, n] carried on in place: [t, inner].
#[allow(clippy::too_many_arguments)]
pub fn ssm_scan1(proj: &Buf, xc: &Buf, dt: &Buf, dbl: &Buf, a: &Buf, dd: &Buf, h: &Buf, s: &ScanDims, width: usize, r: usize) -> Arc<Buf> {
    let y = alloc(s.t * s.inner);
    let p = [w(s.inner), w(s.t), w(s.n), w(s.rows), w(s.z_at), w(s.ch), w(width), w(r)];
    launch(&sh::SSM_SCAN1, &p, &[proj, xc, dt, dbl, a, dd, h, &y], groups(s.inner));
    y
}

/// Mamba 2's scan of `inner` values in heads of `hd`; the step sizes at
/// `dt_at` of each projection row (plus `dtb`, clamped to `limit`), `groups`
/// groups of B and C after the input in each convolution row: [t, inner],
/// gated by SiLU of z and not yet normed.
#[allow(clippy::too_many_arguments)]
pub fn ssm_scan2(proj: &Buf, xc: &Buf, dtb: &Buf, a: &Buf, dd: &Buf, h: &Buf, s: &ScanDims, dt_at: usize, hd: usize, per_group: usize, groups_: usize, limit: (f32, f32)) -> Arc<Buf> {
    let y = alloc(s.t * s.inner);
    let p = [w(s.inner), w(s.t), w(s.n), w(s.rows), w(s.z_at), w(s.ch), w(dt_at), w(hd), w(per_group), w(groups_), fb(limit.0), fb(limit.1)];
    launch(&sh::SSM_SCAN2, &p, &[proj, xc, dtb, a, dd, h, &y], groups(s.inner));
    y
}

/// RWKV's token shift of the `t` rows of `xn` [t, d]: each mixed by `mix`
/// with the one before it, the first with `d` values of `st` from `at`.
pub fn rwkv_mix(xn: &Buf, st: &Buf, mix: &Buf, t: usize, d: usize, at: usize) -> Arc<Buf> {
    let count = t * d;
    let o = alloc(count);
    launch(&sh::RWKV_MIX, &[w(count), w(d), w(at)], &[xn, st, mix, &o], groups(count));
    o
}

/// RWKV-4's WKV over `t` positions of `a` channels times the sigmoid of
/// `r`, carrying the state `st` [3a] on in place: [t, a].
#[allow(clippy::too_many_arguments)]
pub fn rwkv_wkv(k: &Buf, v: &Buf, r: &Buf, first: &Buf, decay: &Buf, st: &Buf, t: usize, a: usize) -> Arc<Buf> {
    let o = alloc(t * a);
    launch(&sh::RWKV_WKV, &[w(a), w(t)], &[k, v, r, first, decay, st, &o], groups(a));
    o
}

/// `x + sigmoid(r) * v` over `n` values.
pub fn rwkv_gate_add(x: &Buf, r: &Buf, v: &Buf, n: usize) -> Arc<Buf> {
    let o = alloc(n);
    launch(&sh::RWKV_GATE_ADD, &[w(n)], &[x, r, v, &o], groups(n));
    o
}

/// Causal attention of the `t` queries `q` [t, heads * d] over the cached
/// keys and values [kv_heads, cap, d], each group of `heads / kv_heads` query
/// heads reading one key/value head. Query `i` sees positions up to
/// `past + i`, and only the last `window` of them when `window` is not 0.
/// Scores become `softcap * tanh(s / softcap)` when `softcap` is not 0.
/// `extra` holds ALiBi's slopes and each query's span ([`Extra`]).
/// `d` <= 256.
#[allow(clippy::too_many_arguments)]
pub fn attend_cached_gqa(q: &Buf, kc: &Buf, vc: &Buf, t: usize, heads: usize, kv_heads: usize, d: usize, cap: usize, past: usize, scale: f32, window: u32, softcap: f32, extra: Option<&Extra>) -> Arc<Buf> {
    let rows = t * heads;
    let o = alloc(rows * d);
    let (bias, spans, off, (tw, tc)) = extra.map_or((0, 0, 0, (0, 0)), |e| (e.bias, e.spans, e.span_at, e.table));
    let params = [w(rows), w(heads), w(d), w(heads / kv_heads.max(1)), w(cap), w(past), fb(scale), window, fb(softcap), bias, spans, w(off), w(tw), w(tc)];
    let ex = extra.map_or(q, |e| &e.values);
    launch(&sh::ATTEND_GQA, &params, &[q, kc, vc, &o, ex], row_groups(rows));
    o
}

/// What [`attend_cached_gqa`] adds to plain causal attention: `values`
/// holds each head's ALiBi slope from 0 (when `alibi`) and, from `span_at`,
/// a start and an end for each query; `spans` is 1 when those widen what the
/// query sees, 2 when they are all it sees, 0 without spans.
pub struct Extra {
    pub values: Arc<Buf>,
    /// 0 none, 1 ALiBi's slopes, 2 a table of each head's bias by distance.
    pub bias: u32,
    pub spans: u32,
    pub span_at: usize,
    /// The table's width a head and the value of a key at the query's own position.
    pub table: (usize, usize),
}

impl Extra {
    /// The extras from ALiBi's slopes (empty without ALiBi) and each query's
    /// span (`[start, end)`, empty without spans).
    pub fn new(slopes: &[f32], spans: &[(usize, usize)], mode: u32) -> Extra {
        let mut v: Vec<f32> = slopes.to_vec();
        let span_at = v.len();
        v.extend(spans.iter().flat_map(|&(lo, hi)| [lo as f32, hi as f32]));
        if v.is_empty() {
            v.push(0.0);
        }
        Extra { values: super::upload(&v), bias: u32::from(!slopes.is_empty()), spans: if spans.is_empty() { 0 } else { mode }, span_at, table: (0, 0) }
    }

    /// The extras of a table `bias` [heads, width] of each head's bias by
    /// distance (a key at the query's position reads column `center`), and
    /// each query's span as in [`Extra::new`].
    pub fn table(bias: &[f32], width: usize, center: usize, spans: &[(usize, usize)], mode: u32) -> Extra {
        let mut v = bias.to_vec();
        let span_at = v.len();
        v.extend(spans.iter().flat_map(|&(lo, hi)| [lo as f32, hi as f32]));
        Extra { values: super::upload(&v), bias: 2, spans: if spans.is_empty() { 0 } else { mode }, span_at, table: (width, center) }
    }
}

/// Writes the `t` rows of `kv` [t, lat + rope] (rope part already rotated)
/// to the latent attention's cache [cap, lat + rope] from position `past`,
/// the latent part normalized by RMS times `g`.
#[allow(clippy::too_many_arguments)]
pub fn mla_store(kv: &Buf, g: &Buf, cache: &Buf, t: usize, lat: usize, rope: usize, eps: f32, past: usize) {
    launch(&sh::MLA_STORE, &[w(t), w(lat), w(lat + rope), fb(eps), w(past)], &[kv, g, cache], row_groups(t));
}

/// Latent attention of the `t` queries `q` [t, heads, nope + rope] over the
/// cache [cap, lat + rope] through `kvb` [heads * (nope + v), lat]: [t, heads * v].
/// lat <= 1024, nope <= 256, rope <= 128.
#[allow(clippy::too_many_arguments)]
pub fn attend_mla(q: &Buf, kvb: &Buf, cache: &Buf, t: usize, heads: usize, nope: usize, rope: usize, v: usize, lat: usize, past: usize, scale: f32) -> Arc<Buf> {
    let rows = t * heads;
    let o = alloc(rows * v);
    let params = [w(rows), w(heads), w(nope), w(rope), w(v), w(lat), w(past), fb(scale)];
    launch(&sh::ATTEND_MLA, &params, &[q, kvb, cache, &o], row_groups(rows));
    o
}

/// The kinds of weights the GPU reads as their file's bytes, by the number
/// the quantized kernels take.
pub fn packed_kind(name: &str) -> Option<u32> {
    Some(match name {
        "f16" => 1,
        "bf16" => 2,
        "q8_0" => 3,
        "q4_0" => 4,
        "q4_k" => 5,
        "q5_k" => 6,
        "q6_k" => 7,
        "q4_1" => 8,
        "q5_0" => 9,
        "q5_1" => 10,
        "q8_1" => 11,
        "q8_k" => 12,
        "q2_k" => 13,
        "q3_k" => 14,
        "iq4_nl" => 15,
        "iq4_xs" => 16,
        // these read the tables packed_words puts first
        "iq2_xxs" => 17,
        "iq2_xs" => 18,
        "iq2_s" => 19,
        "iq3_xxs" => 20,
        "iq3_s" => 21,
        "iq1_s" => 22,
        "iq1_m" => 23,
        _ => return None,
    })
}

/// The words the GPU reads for a matrix of `kind` ([`packed_kind`]) kept as
/// the file's `bytes` (the last word padded with zeros).
/// The i-quants with grids (codes 17 and up) have the lookup tables first,
/// where the shader finds them at fixed places ([`IQ_TABLES`] bytes).
pub fn packed_words(kind: u32, bytes: &[u8]) -> Vec<u32> {
    let mut all = if kind >= 17 { iq_tables() } else { Vec::new() };
    all.extend_from_slice(bytes);
    all.chunks(4).map(|c| c.iter().rev().fold(0u32, |a, &b| (a << 8) | b as u32)).collect()
}

/// The bytes of the i-quant tables ahead of a matrix: the sign patterns, then
/// the grids of IQ2_XXS, IQ2_XS, IQ2_S, IQ3_XXS, IQ3_S and IQ1_S, at the
/// places `QUANT_SUM` in the shaders reads them.
pub const IQ_TABLES: usize = 33920;

fn iq_tables() -> Vec<u8> {
    use crate::llm::iq_tables::{IQ1S_GRID, IQ2S_GRID, IQ2XS_GRID, IQ2XXS_GRID, IQ3S_GRID, IQ3XXS_GRID, KSIGNS_IQ2XS};
    let mut t = KSIGNS_IQ2XS.to_vec();
    for g in [&IQ2XXS_GRID[..], &IQ2XS_GRID, &IQ2S_GRID] {
        t.extend(g.iter().flat_map(|v| v.to_le_bytes()));
    }
    for g in [&IQ3XXS_GRID[..], &IQ3S_GRID] {
        t.extend(g.iter().flat_map(|v| v.to_le_bytes()));
    }
    t.extend(IQ1S_GRID.iter().flat_map(|v| v.to_le_bytes()));
    debug_assert_eq!(t.len(), IQ_TABLES);
    t
}

/// Rows `x` [m, k] (from value `xoff`) times the `n` rows of `wq`, a matrix of
/// `kind` ([`packed_kind`]) kept as its file's bytes, `row_bytes` a row; plus
/// `bias` and then `res` when given: [m, n].
#[allow(clippy::too_many_arguments)]
pub fn qmatvec(x: &Buf, xoff: usize, m: usize, k: usize, n: usize, wq: &Buf, kind: u32, row_bytes: usize, bias: Option<&Buf>, res: Option<&Buf>) -> Arc<Buf> {
    let o = alloc(m * n);
    let flags = u32::from(res.is_some()) | (u32::from(bias.is_some()) << 1);
    let params = [w(n), w(k), kind, w(row_bytes), w(xoff), flags, w(m)];
    let any = bias.or(res).unwrap_or(x);
    launch(&sh::QMATVEC, &params, &[x, wq, bias.unwrap_or(any), res.unwrap_or(any), &o], [n.div_ceil(2).clamp(1, 65535) as u32, m.clamp(1, 65535) as u32, 1]);
    o
}

/// Rows `dy` [m, n] times `wq` [n, k] (kept as [`qmatvec`] keeps it): [m, k].
pub fn qmatvec_t(dy: &Buf, m: usize, k: usize, n: usize, wq: &Buf, kind: u32, row_bytes: usize) -> Arc<Buf> {
    let o = alloc(m * k);
    launch(&sh::QMATVEC_T, &[w(n), w(k), kind, w(row_bytes), w(m)], &[dy, wq, &o], [k.div_ceil(2).clamp(1, 65535) as u32, m.clamp(1, 65535) as u32, 1]);
    o
}

/// Rows of the embedding `wq` (as [`qmatvec`] keeps it, `c` values a row) for `ids` (`t` of them).
pub fn embed_q(ids: &Buf, wq: &Buf, kind: u32, row_bytes: usize, t: usize, c: usize) -> Arc<Buf> {
    let count = t * c;
    let o = alloc(count);
    launch(&sh::EMBED_Q, &[w(count), w(c), kind, w(row_bytes)], &[ids, wq, &o], groups(count));
    o
}

/// The whole of `wq` (as [`qmatvec`] keeps it) unpacked to f32 [rows, cols].
pub fn dequant(wq: &Buf, kind: u32, row_bytes: usize, rows: usize, cols: usize) -> Arc<Buf> {
    let ids: Vec<u32> = (0..rows as u32).collect();
    embed_q(&super::device::upload_u32(&ids), wq, kind, row_bytes, rows, cols)
}