//! Mamba's and RWKV-4's blocks on the GPU. The products run as the
//! attention models' do; the convolution, the scans and RWKV's recurrence
//! are kernels of their own with one thread per channel walking the new
//! positions in order. Each block's state stays on the GPU in the cache's
//! two buffers a block: Mamba's convolution inputs and scan state, RWKV's
//! two shifted rows and its running sums.

use std::sync::Arc;

use super::super::{Decoder, DecoderCache};
use super::{GpuMat, GpuWeights, linear, norm, plain, turned, vector};
use crate::Result;
use crate::gpu::{Buf, copy_buf, download, kernels as k, upload, upload_u32};
use crate::llm::arch::DecoderConfig;

/// One Mamba block on the GPU.
pub(super) struct GpuSsm {
    norm: Arc<Buf>,
    in_proj: GpuMat,
    /// `in_proj`'s outputs (Mamba 2's may start with an MLP's two parts, skipped).
    rows: usize,
    in_b: Option<Arc<Buf>>,
    conv: Arc<Buf>,
    conv_b: Option<Arc<Buf>>,
    /// Mamba 1's x_proj and dt_proj.
    x_proj: Option<GpuMat>,
    dt_proj: Option<GpuMat>,
    dt_b: Arc<Buf>,
    a: Arc<Buf>,
    d: Arc<Buf>,
    /// Mamba 2's gated norm.
    gnorm: Option<Arc<Buf>>,
    out_proj: GpuMat,
    out_b: Option<Arc<Buf>>,
}

/// One RWKV-4 block on the GPU.
pub(super) struct GpuRwkv {
    pre_ln: Option<(Arc<Buf>, Arc<Buf>)>,
    ln1: (Arc<Buf>, Arc<Buf>),
    ln2: (Arc<Buf>, Arc<Buf>),
    decay: Arc<Buf>,
    first: Arc<Buf>,
    att_mix: [Arc<Buf>; 3],
    key: GpuMat,
    value: GpuMat,
    receptance: GpuMat,
    output: GpuMat,
    ffn_mix: [Arc<Buf>; 2],
    ffn_key: GpuMat,
    ffn_receptance: GpuMat,
    ffn_value: GpuMat,
}

pub(super) enum GpuMixer {
    Ssm(GpuSsm),
    Rwkv(GpuRwkv),
}

fn pair((w, b): &(Vec<f32>, Vec<f32>)) -> (Arc<Buf>, Arc<Buf>) {
    (upload(w), upload(b))
}

/// The two state buffers' sizes of each block, for a Mamba or RWKV model.
pub(super) fn state_sizes(c: &DecoderConfig) -> Option<(usize, usize)> {
    if let Some(s) = &c.ssm {
        let (conv, h) = s.state_len();
        return Some((conv.max(1), h.max(1)));
    }
    c.rwkv.map(|att| (2 * c.dim, 3 * att))
}

/// Copies a Mamba or RWKV model's weights to the GPU.
pub(super) fn upload_mixers(d: &Decoder) -> Result<GpuWeights> {
    let c = &d.cfg;
    let mut mixers = Vec::with_capacity(d.layers.len());
    let mut widest = c.dim.max(c.ffn);
    for (i, l) in d.layers.iter().enumerate() {
        let n = |s: &str| format!("layers.{i}.{s}");
        if let (Some(w), Some(s)) = (&l.ssm, &c.ssm) {
            widest = widest.max(w.in_proj.rows).max(s.inner);
            let v1 = !s.v2();
            mixers.push(GpuMixer::Ssm(GpuSsm {
                norm: upload(&l.attn_norm),
                in_proj: turned(&w.in_proj, &n("mixer.in_proj.weight"))?,
                rows: w.in_proj.rows,
                in_b: vector(&w.in_b),
                conv: upload(&w.conv),
                conv_b: vector(&w.conv_b),
                x_proj: v1.then(|| turned(&w.x_proj, &n("mixer.x_proj.weight"))).transpose()?,
                dt_proj: v1.then(|| turned(&w.dt_proj, &n("mixer.dt_proj.weight"))).transpose()?,
                dt_b: upload(&w.dt_b),
                a: upload(&w.a),
                d: upload(&w.d),
                gnorm: (!v1).then(|| upload(&w.norm)),
                out_proj: turned(&w.out_proj, &n("mixer.out_proj.weight"))?,
                out_b: vector(&w.out_b),
            }));
        } else if let Some(r) = &l.rwkv {
            widest = widest.max(r.first.len());
            mixers.push(GpuMixer::Rwkv(GpuRwkv {
                pre_ln: r.pre_ln.as_ref().map(pair),
                ln1: pair(&r.ln1),
                ln2: pair(&r.ln2),
                decay: upload(&r.decay),
                first: upload(&r.first),
                att_mix: [upload(&r.att_mix[0]), upload(&r.att_mix[1]), upload(&r.att_mix[2])],
                key: turned(&r.key, &n("attention.key.weight"))?,
                value: turned(&r.value, &n("attention.value.weight"))?,
                receptance: turned(&r.receptance, &n("attention.receptance.weight"))?,
                output: turned(&r.output, &n("attention.output.weight"))?,
                ffn_mix: [upload(&r.ffn_mix[0]), upload(&r.ffn_mix[1])],
                ffn_key: turned(&r.ffn_key, &n("feed_forward.key.weight"))?,
                ffn_receptance: turned(&r.ffn_receptance, &n("feed_forward.receptance.weight"))?,
                ffn_value: turned(&r.ffn_value, &n("feed_forward.value.weight"))?,
            }));
        }
    }
    let none = || upload(&[0.0]);
    Ok(GpuWeights {
        embed: plain(&d.embed, "embeddings.weight")?,
        head: d.head.as_ref().map(|h| plain(h, "head.weight")).transpose()?,
        norm: upload(&d.norm),
        norm_b: vector(&d.norm_b),
        layers: Vec::new(),
        rope: (none(), none()),
        rope_long: None,
        rope_local: None,
        zeros: upload(&vec![0.0; widest.max(1)]),
        mixers,
    })
}

/// The state of each block at the start of a sequence: zeros, and RWKV's
/// exponents at -1e38 (transformers' state of None).
fn reset(c: &DecoderConfig, cache: &mut DecoderCache) {
    for (gk, gv) in cache.gk.iter_mut().zip(cache.gv.iter_mut()) {
        *gk = k::fill(gk.len(), 0.0);
        *gv = match c.rwkv {
            Some(att) => {
                let mut v = vec![0.0f32; 3 * att];
                v[2 * att..].fill(-1e38);
                upload(&v)
            }
            None => k::fill(gv.len(), 0.0),
        };
    }
}

/// [`super::infer`] of a Mamba or RWKV model.
pub(super) fn infer(d: &Decoder, w: &GpuWeights, ids: &[u32], cache: &mut DecoderCache, all: bool) -> Vec<f32> {
    let c = &d.cfg;
    let (t, dim) = (ids.len(), c.dim);
    if cache.len == 0 {
        reset(c, cache);
    }
    let ids_buf = upload_u32(ids);
    let mut h = match &w.embed {
        GpuMat::Packed { w, kind, row_bytes } => k::embed_q(&ids_buf, w, *kind, *row_bytes, t, dim),
        GpuMat::Rows(e) | GpuMat::Turned(e) => k::embed(&ids_buf, e, None, t, dim, 0),
    };
    let zeros = &*w.zeros;
    for (li, m) in w.mixers.iter().enumerate() {
        h = match m {
            GpuMixer::Ssm(s) => ssm_block(c, s, &h, t, &mut cache.gk[li], &cache.gv[li], zeros),
            GpuMixer::Rwkv(r) => rwkv_block(c, r, h, t, &cache.gk[li], &cache.gv[li], zeros),
        };
    }
    cache.len += t;
    let (m, xoff) = if all && t > 1 { (t, 0) } else { (1, (t - 1) * dim) };
    let hn = norm(c, &h, &w.norm, w.norm_b.as_deref(), t, zeros);
    let scores = match w.head.as_ref().unwrap_or(&w.embed) {
        GpuMat::Packed { w, kind, row_bytes } => k::qmatvec(&hn, xoff, m, dim, c.vocab, w, *kind, *row_bytes, None, None),
        GpuMat::Rows(head) | GpuMat::Turned(head) => {
            if m > 1 {
                k::matmul(&hn, head, 1, t, dim, c.vocab, false, true, 0, 0)
            } else {
                k::gemv_t(&hn, xoff, head, None, dim, c.vocab)
            }
        }
    };
    download(&scores)
}

/// One Mamba block over the `t` rows of `h`, added back; `conv` and `state`
/// are its convolution inputs (replaced) and scan state (carried on in place).
fn ssm_block(c: &DecoderConfig, w: &GpuSsm, h: &Arc<Buf>, t: usize, conv: &mut Arc<Buf>, state: &Buf, zeros: &Buf) -> Arc<Buf> {
    let Some(s) = &c.ssm else { unreachable!("a Mamba block of a model without Mamba's settings") };
    let dim = c.dim;
    let (inner, n, ch) = (s.inner, s.state, s.conv_channels());
    let xn = norm(c, h, &w.norm, None, t, zeros);
    let rows = w.rows;
    let proj = linear(&xn, t, dim, rows, &w.in_proj, w.in_b.as_deref().unwrap_or(zeros), None);
    let skip = rows - s.in_rows();
    let (x_at, z_at, dt_at) = if s.v2() { (skip + inner, skip, skip + inner + ch) } else { (0, inner, 0) };
    let (xc, next) = k::ssm_conv(&proj, conv, &w.conv, w.conv_b.as_deref(), t, ch, s.conv, rows, x_at);
    if s.conv > 1 {
        *conv = next;
    }
    let dims = k::ScanDims { t, inner, n, rows, z_at, ch };
    let y = match (&w.x_proj, &w.dt_proj, &w.gnorm) {
        (Some(xp), Some(dp), _) => {
            let r = s.dt_rank;
            let width = r + 2 * n;
            let dbl = linear(&xc, t, inner, width, xp, zeros, None);
            if let Some(e) = s.bcdt_eps {
                k::ssm_part_rms(&dbl, t, r, n, width, e);
            }
            let dt_in = k::gather(&dbl, &[t, r], &[width, 1]);
            let dt = linear(&dt_in, t, r, inner, dp, &w.dt_b, None);
            k::ssm_scan1(&proj, &xc, &dt, &dbl, &w.a, &w.d, state, &dims, width, r)
        }
        (_, _, Some(g)) => {
            let hd = inner / s.heads;
            let y = k::ssm_scan2(&proj, &xc, &w.dt_b, &w.a, &w.d, state, &dims, dt_at, hd, s.heads / s.groups, s.groups, s.dt_limit);
            // RMSNorm over each group's channels, each group with its part of the weight
            let part = inner / s.groups;
            if s.groups == 1 {
                k::rms_norm(&y, g, t, inner, c.eps, false)
            } else {
                let normed = k::rms_norm(&y, &upload(&vec![1.0; part]), t * s.groups, part, c.eps, false);
                k::binary(&normed, g, t * inner, 2, 1.0, 3, Some((&[t, inner], &[inner, 1], &[0, 1])))
            }
        }
        _ => unreachable!("a Mamba block has either x_proj and dt_proj or a gated norm"),
    };
    linear(&y, t, inner, dim, &w.out_proj, w.out_b.as_deref().unwrap_or(zeros), Some(h))
}

/// One RWKV block over the `t` rows of `x`: time mixing and channel mixing,
/// each added back; `shift` holds the last rows the two mixes saw [2, dim],
/// `sums` the recurrence's state, both carried on in place.
fn rwkv_block(c: &DecoderConfig, w: &GpuRwkv, mut x: Arc<Buf>, t: usize, shift: &Buf, sums: &Buf, zeros: &Buf) -> Arc<Buf> {
    let (d, a, eps) = (c.dim, w.first.len(), c.eps);
    if let Some((g, b)) = &w.pre_ln {
        x = k::layer_norm(&x, g, b, t, d, eps).0;
    }
    let xn = k::layer_norm(&x, &w.ln1.0, &w.ln1.1, t, d, eps).0;
    let mk = k::rwkv_mix(&xn, shift, &w.att_mix[0], t, d, 0);
    let mv = k::rwkv_mix(&xn, shift, &w.att_mix[1], t, d, 0);
    let mr = k::rwkv_mix(&xn, shift, &w.att_mix[2], t, d, 0);
    copy_buf(&xn, (t - 1) * d, shift, 0, d);
    let kk = linear(&mk, t, d, a, &w.key, zeros, None);
    let v = linear(&mv, t, d, a, &w.value, zeros, None);
    let r = linear(&mr, t, d, a, &w.receptance, zeros, None);
    let wkv = k::rwkv_wkv(&kk, &v, &r, &w.first, &w.decay, sums, t, a);
    let x = linear(&wkv, t, a, d, &w.output, zeros, Some(&x));
    let xn = k::layer_norm(&x, &w.ln2.0, &w.ln2.1, t, d, eps).0;
    let mk = k::rwkv_mix(&xn, shift, &w.ffn_mix[0], t, d, d);
    let mr = k::rwkv_mix(&xn, shift, &w.ffn_mix[1], t, d, d);
    copy_buf(&xn, (t - 1) * d, shift, d, d);
    let ffn = c.ffn;
    let hk = linear(&mk, t, d, ffn, &w.ffn_key, zeros, None);
    let hk = k::unary(&k::unary(&hk, t * ffn, 7, 0.0, 0.0), t * ffn, 20, 0.0, 0.0);
    let val = linear(&hk, t, ffn, d, &w.ffn_value, zeros, None);
    let r = linear(&mr, t, d, d, &w.ffn_receptance, zeros, None);
    k::rwkv_gate_add(&x, &r, &val, t * d)
}
