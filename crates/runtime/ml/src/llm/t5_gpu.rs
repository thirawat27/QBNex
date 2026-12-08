//! T5 on the GPU: every product, norm and attention of both stacks runs
//! there, with the keys and values of the cross-attention (made once from
//! the encoder's output) and of the decoder's own positions kept on the GPU.
//! The position bias goes to the attention kernel as a table of each head's
//! bias by distance, the buckets worked out on the CPU once per input (the
//! encoder's) and once per cache (the decoder's).

use std::sync::Arc;

use super::{Block, FfAct, T5, T5Config, bucket};
use crate::Result;
use crate::gpu::{Buf, alloc_buf, download, kernels as k, upload, upload_u32};
use crate::llm::decoder::gpu::{GpuMat, linear, plain, turned};

struct GpuAttn {
    q: GpuMat,
    k: GpuMat,
    v: GpuMat,
    o: GpuMat,
}

struct GpuBlock {
    attn_norm: Arc<Buf>,
    attn: GpuAttn,
    cross: Option<(Arc<Buf>, GpuAttn)>,
    ff_norm: Arc<Buf>,
    wi: GpuMat,
    /// The part multiplied in (v1.1).
    wi1: Option<GpuMat>,
    wo: GpuMat,
}

/// Every weight of a T5 on the GPU.
pub(super) struct GpuT5 {
    shared: GpuMat,
    head: Option<GpuMat>,
    enc: Vec<GpuBlock>,
    dec: Vec<GpuBlock>,
    enc_norm: Arc<Buf>,
    dec_norm: Arc<Buf>,
    /// Zeros as wide as the widest output, the bias of every projection.
    zeros: Arc<Buf>,
}

/// One input's encoding on the GPU: each decoder block's cross-attention
/// keys and values [heads, input, head size] and its own [heads, cap, head
/// size], and the decoder's position bias.
pub(super) struct GpuCache {
    cross: Vec<(Arc<Buf>, Arc<Buf>)>,
    own: Vec<(Arc<Buf>, Arc<Buf>)>,
    table: k::Extra,
}

/// The widest attention head the GPU's attention takes.
const MAX_HEAD: usize = 256;

/// Copies every weight of `m` to the GPU.
pub(super) fn upload_t5(m: &T5) -> Result<GpuT5> {
    let c = &m.cfg;
    if c.head_dim > MAX_HEAD {
        crate::bail!("heads of {} values are wider than the GPU attention takes ({MAX_HEAD})", c.head_dim);
    }
    let attn = |a: &super::Attn, at: &str| -> Result<GpuAttn> {
        Ok(GpuAttn { q: turned(&a.q, &format!("{at}.q"))?, k: turned(&a.k, &format!("{at}.k"))?, v: turned(&a.v, &format!("{at}.v"))?, o: turned(&a.o, &format!("{at}.o"))? })
    };
    let block = |b: &Block, at: String| -> Result<GpuBlock> {
        Ok(GpuBlock {
            attn_norm: upload(&b.attn_norm),
            attn: attn(&b.attn, &format!("{at}.SelfAttention"))?,
            cross: match &b.cross {
                Some((n, a)) => Some((upload(n), attn(a, &format!("{at}.EncDecAttention"))?)),
                None => None,
            },
            ff_norm: upload(&b.ff_norm),
            wi: turned(&b.ff.wi, &format!("{at}.DenseReluDense.wi"))?,
            wi1: if c.gated { Some(turned(&b.ff.wi1, &format!("{at}.DenseReluDense.wi_1"))?) } else { None },
            wo: turned(&b.ff.wo, &format!("{at}.DenseReluDense.wo"))?,
        })
    };
    let enc = m.enc.iter().enumerate().map(|(i, b)| block(b, format!("encoder.block.{i}"))).collect::<Result<Vec<_>>>()?;
    let dec = m.dec.iter().enumerate().map(|(i, b)| block(b, format!("decoder.block.{i}"))).collect::<Result<Vec<_>>>()?;
    Ok(GpuT5 {
        shared: plain(&m.shared, "shared.weight")?,
        head: m.head.as_ref().map(|h| plain(h, "lm_head.weight")).transpose()?,
        enc,
        dec,
        enc_norm: upload(&m.enc_norm),
        dec_norm: upload(&m.dec_norm),
        zeros: upload(&vec![0.0; c.dim.max(c.ffn).max(c.heads * c.head_dim)]),
    })
}

fn embed(w: &GpuMat, ids: &[u32], dim: usize) -> Arc<Buf> {
    let ids_buf = upload_u32(ids);
    match w {
        GpuMat::Packed { w, kind, row_bytes } => k::embed_q(&ids_buf, w, *kind, *row_bytes, ids.len(), dim),
        GpuMat::Rows(e) | GpuMat::Turned(e) => k::embed(&ids_buf, e, None, ids.len(), dim, 0),
    }
}

/// The feed-forward part of block `b` over the `t` rows of `x`, added back.
fn feed_forward(c: &T5Config, b: &GpuBlock, x: &Arc<Buf>, t: usize, zeros: &Buf) -> Arc<Buf> {
    let (dim, ffn) = (c.dim, c.ffn);
    let n = t * ffn;
    let xn = k::rms_norm(x, &b.ff_norm, t, dim, c.eps, false);
    let h = linear(&xn, t, dim, ffn, &b.wi, zeros, None);
    // the kernel's numbers of ReLU, GELU (error function), GELU (tanh form) and SiLU
    let op = match c.act {
        FfAct::Relu => 7,
        FfAct::Gelu => 21,
        FfAct::GeluTanh => 10,
        FfAct::Silu => 11,
    };
    let f = match &b.wi1 {
        Some(wi1) => {
            let u = linear(&xn, t, dim, ffn, wi1, zeros, None);
            match c.act {
                FfAct::GeluTanh => k::swiglu(&h, &u, n, true),
                FfAct::Silu => k::swiglu(&h, &u, n, false),
                _ => k::binary(&k::unary(&h, n, op, 0.0, 0.0), &u, n, 2, 1.0, 0, None),
            }
        }
        None => k::unary(&h, n, op, 0.0, 0.0),
    };
    linear(&f, t, ffn, dim, &b.wo, zeros, Some(x))
}

/// Each head's bias by distance [heads, width]: column `col` is a key
/// `col - center` positions after the query.
fn bias_table(c: &T5Config, table: &[f32], width: usize, center: usize, both_ways: bool) -> Vec<f32> {
    let mut out = vec![0.0f32; c.heads * width];
    for col in 0..width {
        let b = bucket(col as i64 - center as i64, both_ways, c.buckets, c.max_distance);
        for h in 0..c.heads {
            out[h * width + col] = table[b * c.heads + h];
        }
    }
    out
}

/// The encoder over `ids` on the GPU, and a cache with room for `cap` decoder positions.
pub(super) fn encode(m: &T5, w: &GpuT5, ids: &[u32], cap: usize) -> GpuCache {
    let c = &m.cfg;
    let (t, dim, heads, hd) = (ids.len(), c.dim, c.heads, c.head_dim);
    let inner = heads * hd;
    let zeros = &*w.zeros;
    // every query sees every key, with the bias of the distance both ways
    let ex = k::Extra::table(&bias_table(c, &m.enc_bias, 2 * t - 1, t - 1, true), 2 * t - 1, t - 1, &vec![(0, t); t], 2);
    let mut x = embed(&w.shared, ids, dim);
    for b in &w.enc {
        let xn = k::rms_norm(&x, &b.attn_norm, t, dim, c.eps, false);
        let q = linear(&xn, t, dim, inner, &b.attn.q, zeros, None);
        let kk = linear(&xn, t, dim, inner, &b.attn.k, zeros, None);
        let v = linear(&xn, t, dim, inner, &b.attn.v, zeros, None);
        let (kc, vc) = (alloc_buf(t * inner), alloc_buf(t * inner));
        k::kv_store(&kk, &v, &kc, &vc, t, heads, hd, t, 0);
        let a = k::attend_cached_gqa(&q, &kc, &vc, t, heads, heads, hd, t, 0, 1.0, 0, 0.0, Some(&ex));
        x = linear(&a, t, inner, dim, &b.attn.o, zeros, Some(&x));
        x = feed_forward(c, b, &x, t, zeros);
    }
    let out = k::rms_norm(&x, &w.enc_norm, t, dim, c.eps, false);
    let cross = w
        .dec
        .iter()
        .filter_map(|b| b.cross.as_ref())
        .map(|(_, a)| {
            let kk = linear(&out, t, dim, inner, &a.k, zeros, None);
            let v = linear(&out, t, dim, inner, &a.v, zeros, None);
            let (kc, vc) = (alloc_buf(t * inner), alloc_buf(t * inner));
            k::kv_store(&kk, &v, &kc, &vc, t, heads, hd, t, 0);
            (kc, vc)
        })
        .collect();
    let own = w.dec.iter().map(|_| (alloc_buf((cap * inner).max(1)), alloc_buf((cap * inner).max(1)))).collect();
    // the decoder's keys are never after the query
    let width = cap.max(1);
    let table = k::Extra::table(&bias_table(c, &m.dec_bias, width, width - 1, false), width, width - 1, &[], 0);
    GpuCache { cross, own, table }
}

/// The decoder over `ids` after `past` positions of `g` (room for `cap`, an
/// input of `enc_len`): the scores of every new position (`all`) or of the last.
#[allow(clippy::too_many_arguments)]
pub(super) fn decode(m: &T5, w: &GpuT5, g: &GpuCache, ids: &[u32], past: usize, cap: usize, enc_len: usize, all: bool) -> Vec<f32> {
    let c = &m.cfg;
    let (t, dim, heads, hd) = (ids.len(), c.dim, c.heads, c.head_dim);
    let inner = heads * hd;
    let zeros = &*w.zeros;
    // the cross-attention sees the whole input
    let whole = k::Extra::new(&[], &vec![(0, enc_len); t], 2);
    let mut x = embed(&w.shared, ids, dim);
    for (li, b) in w.dec.iter().enumerate() {
        let xn = k::rms_norm(&x, &b.attn_norm, t, dim, c.eps, false);
        let q = linear(&xn, t, dim, inner, &b.attn.q, zeros, None);
        let kk = linear(&xn, t, dim, inner, &b.attn.k, zeros, None);
        let v = linear(&xn, t, dim, inner, &b.attn.v, zeros, None);
        let (kc, vc) = &g.own[li];
        k::kv_store(&kk, &v, kc, vc, t, heads, hd, cap, past);
        let a = k::attend_cached_gqa(&q, kc, vc, t, heads, heads, hd, cap, past, 1.0, 0, 0.0, Some(&g.table));
        x = linear(&a, t, inner, dim, &b.attn.o, zeros, Some(&x));
        if let Some((n, ca)) = &b.cross {
            let xn = k::rms_norm(&x, n, t, dim, c.eps, false);
            let q = linear(&xn, t, dim, inner, &ca.q, zeros, None);
            let (kc, vc) = &g.cross[li];
            let a = k::attend_cached_gqa(&q, kc, vc, t, heads, heads, hd, enc_len, 0, 1.0, 0, 0.0, Some(&whole));
            x = linear(&a, t, inner, dim, &ca.o, zeros, Some(&x));
        }
        x = feed_forward(c, b, &x, t, zeros);
    }
    let mut hn = k::rms_norm(&x, &w.dec_norm, t, dim, c.eps, false);
    if c.tied {
        hn = k::unary(&hn, t * dim, 16, (dim as f32).powf(-0.5), 0.0);
    }
    let (rows, xoff) = if all && t > 1 { (t, 0) } else { (1, (t - 1) * dim) };
    let scores = match w.head.as_ref().unwrap_or(&w.shared) {
        GpuMat::Packed { w, kind, row_bytes } => k::qmatvec(&hn, xoff, rows, dim, c.vocab, w, *kind, *row_bytes, None, None),
        GpuMat::Rows(head) | GpuMat::Turned(head) => {
            if rows > 1 {
                k::matmul(&hn, head, 1, t, dim, c.vocab, false, true, 0, 0)
            } else {
                k::gemv_t(&hn, xoff, head, None, dim, c.vocab)
            }
        }
    };
    download(&scores)
}
