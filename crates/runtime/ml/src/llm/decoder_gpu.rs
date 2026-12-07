//! [`Decoder::infer`] with the weights on the GPU. They go there once, when
//! the model is moved: f32 matrices as f32, the other kinds as the bytes the
//! file stores (half the size for f16, a quarter or less for the quantized
//! kinds), unpacked by the kernels where they are read. The keys and values of
//! the cache live there too, so a new token costs a few dozen kernel launches
//! and one read back, the scores of the last position. One-row products of f32
//! matrices run as the split matrix-vector kernel the GPT path uses, which
//! streams the weights at the memory's full speed.
//!
//! A mixture of experts chooses its experts on the CPU: each block's
//! normalized rows are read back, the router (kept on the CPU) scores them,
//! and the chosen experts run on the GPU one token at a time.

use std::sync::Arc;

use super::{Decoder, DecoderCache, Layer, RopeChoice, RopeTables, route};
use crate::gpu::{Buf, alloc_buf, copy_buf, download, kernels as k, upload, upload_u32};
use crate::llm::weights::{Matrix, WKind};
use crate::llm::{Act, RopeStyle};
use crate::{Result, bail};

/// The widest attention head [`k::attend_cached_gqa`] takes.
const MAX_HEAD: usize = 256;

/// A weight matrix on the GPU.
pub(super) enum GpuMat {
    /// f32, transposed to [inputs, outputs], the layout the one-row product reads fastest.
    Turned(Arc<Buf>),
    /// f32 in its own layout [rows, cols] (the embedding and the output layer).
    Rows(Arc<Buf>),
    /// The file's bytes, `row_bytes` a row, of a kind [`k::packed_kind`] numbers.
    Packed { w: Arc<Buf>, kind: u32, row_bytes: usize },
}

/// One block's weights on the GPU.
pub(super) struct GpuLayer {
    attn_norm: Arc<Buf>,
    ffn_norm: Arc<Buf>,
    q: GpuMat,
    k: GpuMat,
    v: GpuMat,
    o: GpuMat,
    gate: GpuMat,
    up: GpuMat,
    down: GpuMat,
    /// Gate, up and down of each expert of a mixture, and of its shared part.
    experts: Vec<[GpuMat; 3]>,
    shared: Option<[GpuMat; 3]>,
    q_bias: Option<Arc<Buf>>,
    k_bias: Option<Arc<Buf>>,
    v_bias: Option<Arc<Buf>>,
    o_bias: Option<Arc<Buf>>,
    q_norm: Option<Arc<Buf>>,
    k_norm: Option<Arc<Buf>>,
    post_attn_norm: Option<Arc<Buf>>,
    post_ffn_norm: Option<Arc<Buf>>,
}

/// Every weight of a decoder on the GPU, and the rotary tables.
pub(super) struct GpuWeights {
    /// The token embedding [vocab, dim], also the output layer when tied.
    embed: GpuMat,
    /// The output layer [vocab, dim] when it is not the embedding.
    head: Option<GpuMat>,
    norm: Arc<Buf>,
    layers: Vec<GpuLayer>,
    /// cos and sin of the model's rotation, and of LongRoPE's long one.
    rope: (Arc<Buf>, Arc<Buf>),
    rope_long: Option<(Arc<Buf>, Arc<Buf>)>,
    /// cos and sin of the blocks with a sliding window, when theirs differs (Gemma 3).
    rope_local: Option<(Arc<Buf>, Arc<Buf>)>,
    /// Zeros as wide as the widest output, the bias of a projection without one.
    zeros: Arc<Buf>,
}

/// Why the model cannot go to the GPU, or `None` when it can.
pub(super) fn refusal(d: &Decoder) -> Option<String> {
    if d.cfg.mla.is_some() {
        return Some("models with latent attention (DeepSeek) run on the CPU only".into());
    }
    if d.lora().is_some() {
        return Some("a model with an adapter runs on the CPU only".into());
    }
    let mut all = vec![&d.embed];
    all.extend(&d.head);
    for l in &d.layers {
        all.extend([&l.q, &l.k, &l.v, &l.o, &l.gate, &l.up, &l.down]);
        if let Some(m) = &l.moe {
            all.extend(m.experts.iter().chain(&m.shared).flat_map(|e| [&e.gate, &e.up, &e.down]));
        }
    }
    let kind = all.into_iter().map(|m| m.kind).find(|&kd| kd != WKind::F32 && k::packed_kind(kd.name()).is_none())?;
    Some(format!("{} weights run on the CPU only", kind.name()))
}

fn checked(n: usize, what: &str) -> Result<()> {
    if n > crate::gpu::max_elems() {
        bail!("{what} has {n} values, more than one GPU buffer holds ({})", crate::gpu::max_elems());
    }
    Ok(())
}

/// `m` [rows, cols] as f32 in its own layout.
fn rows_f32(m: &Matrix) -> Vec<f32> {
    let mut out = vec![0.0f32; m.rows * m.cols];
    for (r, row) in out.chunks_mut(m.cols.max(1)).enumerate().take(m.rows) {
        m.row_into(r, row);
    }
    out
}

/// The file's bytes of `m` as whole words (the last one padded with zeros).
fn packed(m: &Matrix, bytes: &[u8], what: &str) -> Result<GpuMat> {
    let Some(kind) = k::packed_kind(m.kind.name()) else { bail!("{} weights run on the CPU only", m.kind.name()) };
    let words: Vec<u32> = bytes.chunks(4).map(|c| c.iter().rev().fold(0u32, |a, &b| (a << 8) | b as u32)).collect();
    checked(words.len(), what)?;
    Ok(GpuMat::Packed { w: upload_u32(&words), kind, row_bytes: bytes.len() / m.rows.max(1) })
}

/// A projection: f32 transposed, any other kind as its bytes.
fn turned(m: &Matrix, what: &str) -> Result<GpuMat> {
    if let Some(b) = m.packed() {
        return packed(m, b, what);
    }
    checked(m.rows * m.cols, what)?;
    let mut row = vec![0.0f32; m.cols];
    let mut out = vec![0.0f32; m.rows * m.cols];
    for r in 0..m.rows {
        m.row_into(r, &mut row);
        for (c, &v) in row.iter().enumerate() {
            out[c * m.rows + r] = v;
        }
    }
    Ok(GpuMat::Turned(upload(&out)))
}

/// The embedding or the output layer: f32 in its own layout, any other kind as its bytes.
fn plain(m: &Matrix, what: &str) -> Result<GpuMat> {
    if let Some(b) = m.packed() {
        return packed(m, b, what);
    }
    checked(m.rows * m.cols, what)?;
    Ok(GpuMat::Rows(upload(&rows_f32(m))))
}

fn vector(v: &Option<Vec<f32>>) -> Option<Arc<Buf>> {
    v.as_deref().map(upload)
}

/// A table that is never empty (a buffer of no values cannot be bound).
fn table(v: &[f32]) -> Arc<Buf> {
    if v.is_empty() { upload(&[0.0]) } else { upload(v) }
}

/// The cos and sin tables of a rotation, uploaded.
pub(super) fn rope_tables(r: &RopeTables) -> (Arc<Buf>, Arc<Buf>) {
    let (c, s) = r.tables();
    (table(c), table(s))
}

/// Copies every weight to the GPU.
pub(super) fn upload_weights(d: &Decoder) -> Result<GpuWeights> {
    let c = &d.cfg;
    if c.head_dim > MAX_HEAD {
        bail!("heads of {} values are wider than the GPU attention takes ({MAX_HEAD})", c.head_dim);
    }
    let layer = |i: usize, l: &Layer| -> Result<GpuLayer> {
        let n = |s: &str| format!("model.layers.{i}.{s}");
        let expert = |e: &super::Expert, at: &str| -> Result<[GpuMat; 3]> {
            Ok([turned(&e.gate, &n(&format!("{at}.gate")))?, turned(&e.up, &n(&format!("{at}.up")))?, turned(&e.down, &n(&format!("{at}.down")))?])
        };
        let (experts, shared) = match &l.moe {
            None => (Vec::new(), None),
            Some(m) => (
                m.experts.iter().enumerate().map(|(j, e)| expert(e, &format!("experts.{j}"))).collect::<Result<Vec<_>>>()?,
                m.shared.as_ref().map(|e| expert(e, "shared_experts")).transpose()?,
            ),
        };
        Ok(GpuLayer {
            attn_norm: upload(&l.attn_norm),
            ffn_norm: upload(&l.ffn_norm),
            q: turned(&l.q, &n("self_attn.q_proj.weight"))?,
            k: turned(&l.k, &n("self_attn.k_proj.weight"))?,
            v: turned(&l.v, &n("self_attn.v_proj.weight"))?,
            o: turned(&l.o, &n("self_attn.o_proj.weight"))?,
            gate: turned(&l.gate, &n("mlp.gate_proj.weight"))?,
            up: turned(&l.up, &n("mlp.up_proj.weight"))?,
            down: turned(&l.down, &n("mlp.down_proj.weight"))?,
            experts,
            shared,
            q_bias: vector(&l.q_bias),
            k_bias: vector(&l.k_bias),
            v_bias: vector(&l.v_bias),
            o_bias: vector(&l.o_bias),
            q_norm: vector(&l.q_norm),
            k_norm: vector(&l.k_norm),
            post_attn_norm: vector(&l.post_attn_norm),
            post_ffn_norm: vector(&l.post_ffn_norm),
        })
    };
    let layers = d.layers.iter().enumerate().map(|(i, l)| layer(i, l)).collect::<Result<Vec<_>>>()?;
    let shared_ffn = c.shared_experts * c.expert_ffn;
    let widest = [c.dim, c.heads * c.head_dim, c.kv_heads * c.head_dim, c.ffn, c.expert_ffn, shared_ffn].into_iter().max().unwrap_or(1).max(1);
    Ok(GpuWeights {
        embed: plain(&d.embed, "model.embed_tokens.weight")?,
        head: d.head.as_ref().map(|h| plain(h, "lm_head.weight")).transpose()?,
        norm: upload(&d.norm),
        layers,
        rope: rope_tables(&d.rope),
        rope_long: d.rope_long.as_ref().map(rope_tables),
        rope_local: d.rope_local.as_ref().map(rope_tables),
        zeros: upload(&vec![0.0; widest]),
    })
}

/// Key and value buffers [kv heads, cap, head size] for each block.
pub(super) fn cache(d: &Decoder, cap: usize) -> (Vec<Arc<Buf>>, Vec<Arc<Buf>>) {
    let size = (d.cfg.kv_heads * cap * d.cfg.head_dim).max(1);
    (0..d.layers.len()).map(|_| (alloc_buf(size), alloc_buf(size))).unzip()
}

/// `x` [m, kd] times the projection `wt` (to `n` outputs) plus `bias`, then `res` added.
#[allow(clippy::too_many_arguments)]
fn linear(x: &Buf, m: usize, kd: usize, n: usize, wt: &GpuMat, bias: &Buf, res: Option<&Buf>) -> Arc<Buf> {
    match wt {
        GpuMat::Packed { w, kind, row_bytes } => k::qmatvec(x, 0, m, kd, n, w, *kind, *row_bytes, Some(bias), res),
        GpuMat::Turned(wt) | GpuMat::Rows(wt) => {
            if m == 1 {
                return k::gemv(x, wt, bias, kd, n, false, res);
            }
            let y = k::matmul_bias(x, wt, bias, m, kd, n, false);
            match res {
                Some(r) => k::binary(r, &y, m * n, 0, 1.0, 0, None),
                None => y,
            }
        }
    }
}

/// One expert (gate, up, down; `ffn` wide) on the row `x` [1, dim].
fn expert(x: &Buf, e: &[GpuMat; 3], dim: usize, ffn: usize, gelu: bool, zeros: &Buf) -> Arc<Buf> {
    let g = linear(x, 1, dim, ffn, &e[0], zeros, None);
    let u = linear(x, 1, dim, ffn, &e[1], zeros, None);
    linear(&k::swiglu(&g, &u, ffn, gelu), 1, ffn, dim, &e[2], zeros, None)
}

/// The feed-forward part of a block of experts for the `t` normalized rows `a`
/// [t, dim]: the router scores them on the CPU, then each token's chosen
/// experts (and the shared part) run on the GPU, their outputs weighted and
/// summed into [t, dim].
fn moe(d: &Decoder, li: usize, l: &GpuLayer, a: &Arc<Buf>, t: usize, zeros: &Buf) -> Arc<Buf> {
    let c = &d.cfg;
    let Some(m) = &d.layers[li].moe else { unreachable!("a block with experts on the GPU has them on the CPU too") };
    let (dim, n) = (c.dim, m.experts.len());
    let used = c.experts.map_or(1, |e| e.1).clamp(1, n.min(super::MAX_USED));
    let gelu = c.act == Act::GeluTanh;
    let logits = m.router.matmul_t(&download(a), t);
    let out = alloc_buf(t * dim);
    for (i, row) in logits.chunks_exact(n).enumerate() {
        let x = alloc_buf(dim);
        copy_buf(a, i * dim, &x, 0, dim);
        let (idx, w) = route(row, used, &c.router, m.bias.as_deref());
        let mut sum = k::fill(dim, 0.0);
        for (&e, &w) in idx[..used].iter().zip(&w[..used]) {
            sum = k::binary(&sum, &expert(&x, &l.experts[e], dim, c.expert_ffn, gelu, zeros), dim, 8, w, 0, None);
        }
        if let Some(s) = &l.shared {
            sum = k::binary(&sum, &expert(&x, s, dim, c.shared_experts * c.expert_ffn, gelu, zeros), dim, 0, 1.0, 0, None);
        }
        copy_buf(&sum, 0, &out, i * dim, dim);
    }
    out
}

/// [`Decoder::infer`] on the GPU; `ids` are already checked against the
/// vocabulary and the room in `cache`, whose keys and values are on the GPU.
pub(super) fn infer(d: &Decoder, w: &GpuWeights, ids: &[u32], cache: &mut DecoderCache, all: bool) -> Vec<f32> {
    let c = &d.cfg;
    let (t, past, cap) = (ids.len(), cache.len, cache.cap);
    let (dim, hd) = (c.dim, c.head_dim);
    let (qd, kd) = (c.heads * hd, c.kv_heads * hd);
    let (r, which) = d.rope_for(cache.rope.as_ref(), past + t);
    let half = r.inv_freq.len();
    let ids_buf = upload_u32(ids);
    let mut h = match &w.embed {
        GpuMat::Packed { w, kind, row_bytes } => k::embed_q(&ids_buf, w, *kind, *row_bytes, t, dim),
        GpuMat::Rows(e) | GpuMat::Turned(e) => k::embed(&ids_buf, e, None, t, dim, 0),
    };
    if let Some(s) = c.embed_scale {
        h = k::unary(&h, t * dim, 16, s, 0.0);
    }
    // the rotation of each new position: from the table, or made now past its end
    let tables = match which {
        RopeChoice::Model => Some(&w.rope),
        RopeChoice::Long => w.rope_long.as_ref(),
        RopeChoice::Cache => cache.grope.as_ref(),
    };
    let (cos, sin, first) = match tables {
        Some((c, s)) if past + t <= r.rows() => (c.clone(), s.clone(), past),
        _ => {
            let (mut cs, mut sn) = (vec![0.0f32; (t * half).max(1)], vec![0.0f32; (t * half).max(1)]);
            if half > 0 {
                r.fill(past, &mut cs, &mut sn);
            }
            (upload(&cs), upload(&sn), 0)
        }
    };
    // Gemma 3's blocks with a window turn at their own speed
    let local = match (&d.rope_local, &w.rope_local) {
        (Some(r), Some((c, s))) if past + t <= r.rows() => Some((c.clone(), s.clone(), past)),
        (Some(r), _) => {
            let (mut cs, mut sn) = (vec![0.0f32; (t * half).max(1)], vec![0.0f32; (t * half).max(1)]);
            if half > 0 {
                r.fill(past, &mut cs, &mut sn);
            }
            Some((upload(&cs), upload(&sn), 0))
        }
        _ => None,
    };
    let interleaved = c.rope.style == RopeStyle::Interleaved;
    let scale = c.scale();
    let softcap = c.attn_softcap.unwrap_or(0.0);
    let zeros = &*w.zeros;
    for (li, l) in w.layers.iter().enumerate() {
        let window = c.window(li).map_or(0, |v| v.min(u32::MAX as usize) as u32);
        let (cos, sin, first) = match &local {
            Some((cs, sn, f)) if c.local_rope(li) => (cs, sn, *f),
            _ => (&cos, &sin, first),
        };
        let a = k::rms_norm(&h, &l.attn_norm, t, dim, c.eps, c.norm_plus_one);
        let mut q = linear(&a, t, dim, qd, &l.q, l.q_bias.as_deref().unwrap_or(zeros), None);
        let mut kk = linear(&a, t, dim, kd, &l.k, l.k_bias.as_deref().unwrap_or(zeros), None);
        let v = linear(&a, t, dim, kd, &l.v, l.v_bias.as_deref().unwrap_or(zeros), None);
        if let (Some(qn), Some(kn)) = (&l.q_norm, &l.k_norm) {
            q = k::rms_norm(&q, qn, t * c.heads, hd, c.eps, c.norm_plus_one);
            kk = k::rms_norm(&kk, kn, t * c.kv_heads, hd, c.eps, c.norm_plus_one);
        }
        let q = k::rope(&q, t, c.heads, hd, 2 * half, first, cos, sin, interleaved);
        let kk = k::rope(&kk, t, c.kv_heads, hd, 2 * half, first, cos, sin, interleaved);
        let (kc, vc) = (&cache.gk[li], &cache.gv[li]);
        k::kv_store(&kk, &v, kc, vc, t, c.kv_heads, hd, cap, past);
        let y = k::attend_cached_gqa(&q, kc, vc, t, c.heads, c.kv_heads, hd, cap, past, scale, window, softcap);
        h = match &l.post_attn_norm {
            // Gemma 2 and 3 norm the output before adding it back
            Some(pn) => {
                let o = linear(&y, t, qd, dim, &l.o, l.o_bias.as_deref().unwrap_or(zeros), None);
                k::binary(&h, &k::rms_norm(&o, pn, t, dim, c.eps, c.norm_plus_one), t * dim, 0, 1.0, 0, None)
            }
            None => linear(&y, t, qd, dim, &l.o, l.o_bias.as_deref().unwrap_or(zeros), Some(&h)),
        };
        let a = k::rms_norm(&h, &l.ffn_norm, t, dim, c.eps, c.norm_plus_one);
        if !l.experts.is_empty() {
            let o = moe(d, li, l, &a, t, zeros);
            let o = match &l.post_ffn_norm {
                Some(pn) => k::rms_norm(&o, pn, t, dim, c.eps, c.norm_plus_one),
                None => o,
            };
            h = k::binary(&h, &o, t * dim, 0, 1.0, 0, None);
            continue;
        }
        let g = linear(&a, t, dim, c.ffn, &l.gate, zeros, None);
        let u = linear(&a, t, dim, c.ffn, &l.up, zeros, None);
        let f = k::swiglu(&g, &u, t * c.ffn, c.act == Act::GeluTanh);
        h = match &l.post_ffn_norm {
            Some(pn) => {
                let o = linear(&f, t, c.ffn, dim, &l.down, zeros, None);
                k::binary(&h, &k::rms_norm(&o, pn, t, dim, c.eps, c.norm_plus_one), t * dim, 0, 1.0, 0, None)
            }
            None => linear(&f, t, c.ffn, dim, &l.down, zeros, Some(&h)),
        };
    }
    cache.len += t;
    let hn = k::rms_norm(&h, &w.norm, t, dim, c.eps, c.norm_plus_one);
    let (m, xoff) = if all && t > 1 { (t, 0) } else { (1, (t - 1) * dim) };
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
    let mut out = download(&scores);
    super::softcap_scores(&mut out, c.final_softcap);
    out
}
