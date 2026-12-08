//! [`Decoder::infer`] with the weights on the GPU. They go there once, when
//! the model is moved: f32 matrices as f32, the other kinds as the bytes the
//! file stores (half the size for f16, a quarter or less for the quantized
//! kinds), unpacked by the kernels where they are read. The keys and values of
//! the cache live there too, so a new token costs a few dozen kernel launches
//! and one read back, the scores of the last position. One-row products of f32
//! matrices run as the split matrix-vector kernel the GPT path uses, which
//! streams the weights at the memory's full speed.
//!
//! Latent attention (DeepSeek) keeps one normalized latent and one rotated
//! key part a position in its cache, as on the CPU; one kernel moves each
//! query into the latent space, scores the cache and turns the weighted
//! latents into the head's values.
//!
//! A mixture of experts chooses its experts on the CPU: each block's
//! normalized rows are read back, the router (kept on the CPU) scores them,
//! and the chosen experts (with their adapters) run on the GPU one token at a time.
//!
//! An adapter goes up too (A and B as f32, once per adapter) and is added
//! to its projection's output. Training an adapter uses the weights here for
//! its big products, the forward pass's x·Wᵀ and the backward pass's dy·W
//! ([`times`] and [`times_back`]); the rest of a training step stays on the CPU.

use std::sync::Arc;

use super::lora::{self, Lora, Pair};
use super::{Decoder, DecoderCache, Layer, Pictures, RopeChoice, RopeTables, alibi_slopes, route};
use crate::gpu::{Buf, alloc_buf, copy_buf, download, kernels as k, upload, upload_u32};
use crate::llm::weights::{Matrix, WKind};
use crate::llm::{Act, RopeStyle};
use crate::{Result, bail};

#[path = "decoder_gpu_mixer.rs"]
mod mixer;
use mixer::GpuMixer;

/// The widest attention head [`k::attend_cached_gqa`] takes.
const MAX_HEAD: usize = 256;
/// The widest latent, key part without rotation and rotated part [`k::attend_mla`] takes.
const MAX_LATENT: usize = 1024;
const MAX_NOPE: usize = 256;
const MAX_ROPE: usize = 128;

/// A weight matrix on the GPU.
pub(in crate::llm) enum GpuMat {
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
    /// The ungated feed-forward part's biases (falcon-rw).
    gate_bias: Option<Arc<Buf>>,
    down_bias: Option<Arc<Buf>>,
    q_norm: Option<Arc<Buf>>,
    k_norm: Option<Arc<Buf>>,
    post_attn_norm: Option<Arc<Buf>>,
    post_ffn_norm: Option<Arc<Buf>>,
    /// The norms' biases when they are LayerNorms (Falcon).
    attn_norm_b: Option<Arc<Buf>>,
    ffn_norm_b: Option<Arc<Buf>>,
    mla: Option<GpuMla>,
}

/// One block's latent attention weights on the GPU.
struct GpuMla {
    /// `q_a_proj`, its norm and `q_b_proj`, when queries go through a smaller width.
    q_a: Option<(GpuMat, Arc<Buf>, GpuMat)>,
    kv_a: GpuMat,
    kv_a_norm: Arc<Buf>,
    /// `kv_b_proj` as f32 [heads * (nope + v), latent].
    kv_b: Arc<Buf>,
}

/// Every weight of a decoder on the GPU, and the rotary tables.
pub(super) struct GpuWeights {
    /// The token embedding [vocab, dim], also the output layer when tied.
    embed: GpuMat,
    /// The output layer [vocab, dim] when it is not the embedding.
    head: Option<GpuMat>,
    norm: Arc<Buf>,
    norm_b: Option<Arc<Buf>>,
    layers: Vec<GpuLayer>,
    /// cos and sin of the model's rotation, and of LongRoPE's long one.
    rope: (Arc<Buf>, Arc<Buf>),
    rope_long: Option<(Arc<Buf>, Arc<Buf>)>,
    /// cos and sin of the blocks with a sliding window, when theirs differs (Gemma 3).
    rope_local: Option<(Arc<Buf>, Arc<Buf>)>,
    /// Zeros as wide as the widest output, the bias of a projection without one.
    zeros: Arc<Buf>,
    /// Mamba's or RWKV's blocks, in place of `layers`.
    mixers: Vec<GpuMixer>,
}

/// An adapter of one projection on the GPU: A [r, inputs] and B [outputs, r]
/// as f32 in their own layout, and what B·A is multiplied by.
pub(super) struct GpuAdapter {
    a: Arc<Buf>,
    b: Arc<Buf>,
    rank: usize,
    scale: f32,
}

/// Every adapter of a model on the GPU, per block in the order of
/// [`lora::TARGETS`], and the blocks' `kv_b_proj` with its adapter added in.
pub(super) struct GpuAdapters {
    layers: Vec<[Option<GpuAdapter>; lora::N]>,
    kv_b: Vec<Option<Arc<Buf>>>,
    /// Per block and expert, the adapters of gate, up and down (gate's and
    /// up's share their A: B's rows split in two).
    experts: Vec<Vec<[Option<GpuAdapter>; 3]>>,
}

/// Copies an adapter, and the `kv_b` it makes, to the GPU.
pub(super) fn upload_adapters(l: &Lora, kv_b: &[Option<Vec<f32>>]) -> GpuAdapters {
    let one = |p: &Pair| GpuAdapter { a: upload(&p.a), b: upload(&p.b), rank: p.rank(), scale: l.scale };
    let half = |p: &Pair, second: bool| {
        let (r, f) = (p.rank(), p.outputs / 2);
        let b = if second { &p.b[f * r..] } else { &p.b[..f * r] };
        GpuAdapter { a: upload(&p.a), b: upload(b), rank: r, scale: l.scale }
    };
    GpuAdapters {
        layers: l.layers.iter().map(|ps| std::array::from_fn(|w| ps[w].as_ref().map(one))).collect(),
        kv_b: kv_b.iter().map(|m| m.as_deref().map(upload)).collect(),
        experts: l
            .experts
            .iter()
            .map(|block| block.iter().map(|e| [e[lora::GATE_UP].as_ref().map(|p| half(p, false)), e[lora::GATE_UP].as_ref().map(|p| half(p, true)), e[lora::DOWN].as_ref().map(one)]).collect())
            .collect(),
    }
}

/// `y` [t, outputs] plus the adapter `ad` (if any) of the projection whose input is `x` [t, inputs].
fn adapt(y: Arc<Buf>, x: &Buf, t: usize, inputs: usize, outputs: usize, ad: Option<&GpuAdapter>) -> Arc<Buf> {
    let Some(a) = ad else { return y };
    let u = k::matmul(x, &a.a, 1, t, inputs, a.rank, false, true, 0, 0);
    let z = k::matmul(&u, &a.b, 1, t, a.rank, outputs, false, true, 0, 0);
    k::binary(&y, &z, t * outputs, 8, a.scale, 0, None)
}

/// Why the model cannot go to the GPU, or `None` when it can.
pub(super) fn refusal(d: &Decoder) -> Option<String> {
    let mut all = vec![&d.embed];
    all.extend(&d.head);
    for l in &d.layers {
        all.extend(l.ssm.iter().flat_map(|s| s.matrices()));
        all.extend(l.rwkv.iter().flat_map(|r| r.matrices()));
        all.extend([&l.q, &l.k, &l.v, &l.o, &l.gate, &l.up, &l.down]);
        if let Some(m) = &l.mla {
            all.push(&m.kv_a);
            all.extend(m.q_a.iter().flat_map(|(a, _, b)| [a, b]));
        }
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
    let words = k::packed_words(kind, bytes);
    checked(words.len(), what)?;
    Ok(GpuMat::Packed { w: upload_u32(&words), kind, row_bytes: bytes.len() / m.rows.max(1) })
}

/// A projection: f32 transposed, any other kind as its bytes.
pub(in crate::llm) fn turned(m: &Matrix, what: &str) -> Result<GpuMat> {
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
pub(in crate::llm) fn plain(m: &Matrix, what: &str) -> Result<GpuMat> {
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
    if c.ssm.is_some() || c.rwkv.is_some() {
        return mixer::upload_mixers(d);
    }
    match &c.mla {
        Some(m) => {
            if m.kv_lora > MAX_LATENT || m.nope > MAX_NOPE || m.rope > MAX_ROPE {
                bail!("latent attention of {} latent values and heads of {} + {} is wider than the GPU attention takes ({MAX_LATENT}, {MAX_NOPE} + {MAX_ROPE})", m.kv_lora, m.nope, m.rope);
            }
        }
        None if c.head_dim > MAX_HEAD => bail!("heads of {} values are wider than the GPU attention takes ({MAX_HEAD})", c.head_dim),
        None => {}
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
        let mla = match &l.mla {
            None => None,
            Some(m) => Some(GpuMla {
                q_a: match &m.q_a {
                    None => None,
                    Some((a, an, b)) => Some((turned(a, &n("self_attn.q_a_proj.weight"))?, upload(an), turned(b, &n("self_attn.q_b_proj.weight"))?)),
                },
                kv_a: turned(&m.kv_a, &n("self_attn.kv_a_proj_with_mqa.weight"))?,
                kv_a_norm: upload(&m.kv_a_norm),
                kv_b: {
                    checked(m.kv_b.len(), &n("self_attn.kv_b_proj.weight"))?;
                    upload(&m.kv_b)
                },
            }),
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
            gate_bias: vector(&l.gate_bias),
            down_bias: vector(&l.down_bias),
            q_norm: vector(&l.q_norm),
            k_norm: vector(&l.k_norm),
            post_attn_norm: vector(&l.post_attn_norm),
            post_ffn_norm: vector(&l.post_ffn_norm),
            attn_norm_b: vector(&l.attn_norm_b),
            ffn_norm_b: vector(&l.ffn_norm_b),
            mla,
        })
    };
    let layers = d.layers.iter().enumerate().map(|(i, l)| layer(i, l)).collect::<Result<Vec<_>>>()?;
    let shared_ffn = c.shared_experts * c.expert_ffn;
    let latent = c.mla.as_ref().map_or(0, |m| (c.heads * (m.nope + m.rope)).max(m.kv_lora + m.rope).max(m.q_lora.unwrap_or(0)));
    let widest = [c.dim, c.heads * c.head_dim, c.kv_heads * c.head_dim, c.ffn, c.expert_ffn, shared_ffn, latent].into_iter().max().unwrap_or(1).max(1);
    Ok(GpuWeights {
        embed: plain(&d.embed, "model.embed_tokens.weight")?,
        head: d.head.as_ref().map(|h| plain(h, "lm_head.weight")).transpose()?,
        norm: upload(&d.norm),
        norm_b: vector(&d.norm_b),
        layers,
        rope: rope_tables(&d.rope),
        rope_long: d.rope_long.as_ref().map(rope_tables),
        rope_local: d.rope_local.as_ref().map(rope_tables),
        zeros: upload(&vec![0.0; widest]),
        mixers: Vec::new(),
    })
}

impl GpuWeights {
    /// The GPU's copy of the matrix `m` of `d` (a projection, an expert's, the
    /// embedding or the output layer), or `None` for one kept on the CPU (a router).
    pub(super) fn find(&self, d: &Decoder, m: &Matrix) -> Option<&GpuMat> {
        let is = |a: &Matrix| std::ptr::eq(a, m);
        if is(&d.embed) {
            return Some(&self.embed);
        }
        if let (Some(h), Some(g)) = (&d.head, &self.head)
            && is(h)
        {
            return Some(g);
        }
        for (l, g) in d.layers.iter().zip(&self.layers) {
            for (a, b) in [(&l.q, &g.q), (&l.k, &g.k), (&l.v, &g.v), (&l.o, &g.o), (&l.gate, &g.gate), (&l.up, &g.up), (&l.down, &g.down)] {
                if is(a) {
                    return Some(b);
                }
            }
            if let (Some(m), Some(gm)) = (&l.mla, &g.mla) {
                if is(&m.kv_a) {
                    return Some(&gm.kv_a);
                }
                if let (Some((a, _, b)), Some((ga, _, gb))) = (&m.q_a, &gm.q_a) {
                    if is(a) {
                        return Some(ga);
                    }
                    if is(b) {
                        return Some(gb);
                    }
                }
            }
            if let Some(moe) = &l.moe {
                for (e, ge) in moe.experts.iter().chain(&moe.shared).zip(g.experts.iter().chain(&g.shared)) {
                    for (a, b) in [&e.gate, &e.up, &e.down].into_iter().zip(ge) {
                        if is(a) {
                            return Some(b);
                        }
                    }
                }
            }
        }
        None
    }
}

/// Rows from which a packed matrix is unpacked once and multiplied in tiles, rather
/// than unpacked again for every row (a training step or a prompt).
const DENSE_ROWS: usize = 8;
/// The most values a packed matrix unpacks to that way; a larger one (the output
/// layer of a big vocabulary) stays packed, so it never needs that much memory.
const DENSE_MAX: usize = 1 << 26;

/// `w` unpacked to f32 [outputs, inputs] when `t` rows are worth it.
fn unpacked(w: &GpuMat, t: usize, inputs: usize, outputs: usize) -> Option<Arc<Buf>> {
    match w {
        GpuMat::Packed { w, kind, row_bytes } if t >= DENSE_ROWS && inputs * outputs <= DENSE_MAX => Some(k::dequant(w, *kind, *row_bytes, outputs, inputs)),
        _ => None,
    }
}

/// `x` [t, inputs] times the GPU's matrix `w` [outputs, inputs]ᵀ: [t, outputs], read back.
pub(super) fn times(w: &GpuMat, x: &[f32], t: usize, inputs: usize, outputs: usize) -> Vec<f32> {
    let xb = upload(x);
    if let Some(d) = unpacked(w, t, inputs, outputs) {
        return download(&k::matmul(&xb, &d, 1, t, inputs, outputs, false, true, 0, 0));
    }
    let y = match w {
        GpuMat::Packed { w, kind, row_bytes } => k::qmatvec(&xb, 0, t, inputs, outputs, w, *kind, *row_bytes, None, None),
        GpuMat::Turned(wt) => k::matmul(&xb, wt, 1, t, inputs, outputs, false, false, 0, 0),
        GpuMat::Rows(wr) => k::matmul(&xb, wr, 1, t, inputs, outputs, false, true, 0, 0),
    };
    download(&y)
}

/// `dy` [t, outputs] times the GPU's matrix `w` [outputs, inputs]: [t, inputs], read back.
pub(super) fn times_back(w: &GpuMat, dy: &[f32], t: usize, inputs: usize, outputs: usize) -> Vec<f32> {
    let gb = upload(dy);
    if let Some(d) = unpacked(w, t, inputs, outputs) {
        return download(&k::matmul(&gb, &d, 1, t, outputs, inputs, false, false, 0, 0));
    }
    let y = match w {
        GpuMat::Packed { w, kind, row_bytes } => k::qmatvec_t(&gb, t, inputs, outputs, w, *kind, *row_bytes),
        GpuMat::Turned(wt) => k::matmul(&gb, wt, 1, t, outputs, inputs, false, true, 0, 0),
        GpuMat::Rows(wr) => k::matmul(&gb, wr, 1, t, outputs, inputs, false, false, 0, 0),
    };
    download(&y)
}

/// Key and value buffers [kv heads, cap, head size] for each block; for
/// latent attention the keys hold [cap, latent + rope] and the values nothing.
pub(super) fn cache(d: &Decoder, cap: usize) -> (Vec<Arc<Buf>>, Vec<Arc<Buf>>) {
    if let Some(sizes) = mixer::state_sizes(&d.cfg) {
        return (0..d.layers.len()).map(|_| (alloc_buf(sizes.0), alloc_buf(sizes.1))).unzip();
    }
    let (ksize, vsize) = match &d.cfg.mla {
        Some(m) => (cap * (m.kv_lora + m.rope), 1),
        None => (d.cfg.kv_heads * cap * d.cfg.head_dim, d.cfg.kv_heads * cap * d.cfg.head_dim),
    };
    (0..d.layers.len()).map(|_| (alloc_buf(ksize.max(1)), alloc_buf(vsize.max(1)))).unzip()
}

/// `x` [m, kd] times the projection `wt` (to `n` outputs) plus `bias`, then `res` added.
#[allow(clippy::too_many_arguments)]
pub(in crate::llm) fn linear(x: &Buf, m: usize, kd: usize, n: usize, wt: &GpuMat, bias: &Buf, res: Option<&Buf>) -> Arc<Buf> {
    if let Some(d) = unpacked(wt, m, kd, n) {
        let y = k::matmul_bias(x, &d, bias, m, kd, n, true);
        // only many rows at once (a prompt, a picture) unpack: send the work so
        // the unpacked copy is back in the pool for the next matrix of its size
        drop(d);
        crate::gpu::flush();
        return match res {
            Some(r) => k::binary(r, &y, m * n, 0, 1.0, 0, None),
            None => y,
        };
    }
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

/// One expert (gate, up, down; `ffn` wide, with the adapters `ad`) on the row `x` [1, dim].
fn expert(x: &Buf, e: &[GpuMat; 3], dim: usize, ffn: usize, gelu: bool, zeros: &Buf, ad: [Option<&GpuAdapter>; 3]) -> Arc<Buf> {
    let g = adapt(linear(x, 1, dim, ffn, &e[0], zeros, None), x, 1, dim, ffn, ad[0]);
    let u = adapt(linear(x, 1, dim, ffn, &e[1], zeros, None), x, 1, dim, ffn, ad[1]);
    let h = k::swiglu(&g, &u, ffn, gelu);
    adapt(linear(&h, 1, ffn, dim, &e[2], zeros, None), &h, 1, ffn, dim, ad[2])
}

/// The feed-forward part of a block of experts for the `t` normalized rows `a`
/// [t, dim]: the router scores them on the CPU, then each token's chosen
/// experts (and the shared part) run on the GPU, their outputs weighted and
/// summed into [t, dim].
/// `ads` are the adapters, if any.
fn moe(d: &Decoder, li: usize, l: &GpuLayer, a: &Arc<Buf>, t: usize, zeros: &Buf, ads: Option<&GpuAdapters>) -> Arc<Buf> {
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
            let ad = ads.and_then(|a| a.experts[li].get(e)).map_or([None, None, None], |p| [p[0].as_ref(), p[1].as_ref(), p[2].as_ref()]);
            sum = k::binary(&sum, &expert(&x, &l.experts[e], dim, c.expert_ffn, gelu, zeros, ad), dim, 8, w, 0, None);
        }
        if let Some(s) = &l.shared {
            let ad = ads.map_or([None, None, None], |a| [a.layers[li][4].as_ref(), a.layers[li][5].as_ref(), a.layers[li][6].as_ref()]);
            sum = k::binary(&sum, &expert(&x, s, dim, c.shared_experts * c.expert_ffn, gelu, zeros, ad), dim, 0, 1.0, 0, None);
        }
        copy_buf(&sum, 0, &out, i * dim, dim);
    }
    out
}

/// A model's norm of `rows` rows of `x`: RMSNorm, or LayerNorm with bias `b`
/// (no bias reads `zeros`) for a model that has those.
fn norm(c: &crate::llm::arch::DecoderConfig, x: &Buf, w: &Buf, b: Option<&Buf>, rows: usize, zeros: &Buf) -> Arc<Buf> {
    if c.layer_norm { k::layer_norm(x, w, b.unwrap_or(zeros), rows, c.dim, c.eps).0 } else { k::rms_norm(x, w, rows, c.dim, c.eps, c.norm_plus_one) }
}

/// [`Decoder::infer`] on the GPU; `ids` are already checked against the
/// vocabulary and the room in `cache`, whose keys and values are on the GPU.
/// `pictures` puts each picture's tokens in its span of `ids`.
pub(super) fn infer(d: &Decoder, w: &GpuWeights, ids: &[u32], cache: &mut DecoderCache, all: bool, pictures: Option<Pictures>) -> Vec<f32> {
    let c = &d.cfg;
    if !w.mixers.is_empty() {
        return mixer::infer(d, w, ids, cache, all);
    }
    let (t, past, cap) = (ids.len(), cache.len, cache.cap);
    let (dim, hd) = (c.dim, c.head_dim);
    let (qd, kd) = (c.heads * hd, c.kv_heads * hd);
    let (r, which) = d.rope_for(cache.rope.as_ref(), past + t);
    let half = r.inv_freq.len();
    // a picture's ids may be past the vocabulary; its tokens take their place below
    let mut plain = ids.to_vec();
    if let Some((sp, _)) = pictures {
        for &(lo, hi) in sp {
            plain[lo..hi].fill(0);
        }
    }
    let ids_buf = upload_u32(&plain);
    let mut h = match &w.embed {
        GpuMat::Packed { w, kind, row_bytes } => k::embed_q(&ids_buf, w, *kind, *row_bytes, t, dim),
        GpuMat::Rows(e) | GpuMat::Turned(e) => k::embed(&ids_buf, e, None, t, dim, 0),
    };
    if let Some(s) = c.embed_scale {
        h = k::unary(&h, t * dim, 16, s, 0.0);
    }
    // the pictures' tokens, unscaled
    if let Some((sp, pics)) = pictures {
        for (&(lo, hi), p) in sp.iter().zip(pics) {
            copy_buf(&upload(&p.tokens), 0, &h, lo * dim, (hi - lo) * dim);
        }
    }
    // ALiBi's slopes, and the spans where Gemma 3's picture tokens see each other both ways
    let slopes = if c.alibi { alibi_slopes(c.heads) } else { Vec::new() };
    let both = d.both_ways(past, pictures);
    let mut spans = Vec::new();
    if !both.is_empty() {
        spans = (past..past + t).map(|p| both.iter().copied().find(|&(lo, hi)| (lo..hi).contains(&p)).unwrap_or((0, 0))).collect();
    }
    let extra = (!slopes.is_empty() || !spans.is_empty()).then(|| k::Extra::new(&slopes, &spans, 1));
    // the rotation of each new position: from the table, or made now past its end
    let tables = match which {
        RopeChoice::Model => Some(&w.rope),
        RopeChoice::Long => w.rope_long.as_ref(),
        RopeChoice::Cache => cache.grope.as_ref(),
    };
    let mut new_shift = cache.shift;
    let (cos, sin, first) = match tables {
        // Qwen2-VL: each position turns by its time, row and column
        _ if c.mrope.is_some() => {
            let (mut cs, mut sn) = (vec![0.0f32; (t * half).max(1)], vec![0.0f32; (t * half).max(1)]);
            if let Some(sections) = c.mrope {
                new_shift = d.mrope(sections, past, cache.shift, t, pictures, &mut cs, &mut sn);
            }
            (upload(&cs), upload(&sn), 0)
        }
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
    let used = d.in_use();
    let adapters = used.as_ref().map(|u| u.gpu.get_or_init(|| upload_adapters(&u.lora, &u.kv_b)));
    for (li, l) in w.layers.iter().enumerate() {
        let ad = |which: usize| adapters.and_then(|a| a.layers[li][which].as_ref());
        let window = c.window(li).map_or(0, |v| v.min(u32::MAX as usize) as u32);
        let (cos, sin, first) = match &local {
            Some((cs, sn, f)) if c.local_rope(li) => (cs, sn, *f),
            _ => (&cos, &sin, first),
        };
        let a = norm(c, &h, &l.attn_norm, l.attn_norm_b.as_deref(), t, zeros);
        let (y, ow) = match (&l.mla, &c.mla) {
            (Some(g), Some(m)) => {
                let (qk, row) = (m.nope + m.rope, m.kv_lora + m.rope);
                let qw = c.heads * qk;
                let q = match &g.q_a {
                    Some((qa, an, qb)) => {
                        let r = m.q_lora.unwrap_or(0);
                        let x = adapt(linear(&a, t, dim, r, qa, zeros, None), &a, t, dim, r, ad(lora::Q_A));
                        let x = k::rms_norm(&x, an, t, r, c.eps, false);
                        adapt(linear(&x, t, r, qw, qb, zeros, None), &x, t, r, qw, ad(lora::Q_B))
                    }
                    None => adapt(linear(&a, t, dim, qw, &l.q, zeros, None), &a, t, dim, qw, ad(0)),
                };
                let q = k::rope_at(&q, t, c.heads, qk, m.nope, m.rope, first, cos, sin, interleaved);
                let kv = adapt(linear(&a, t, dim, row, &g.kv_a, zeros, None), &a, t, dim, row, ad(lora::KV_A));
                let kv = k::rope_at(&kv, t, 1, row, m.kv_lora, m.rope, first, cos, sin, interleaved);
                k::mla_store(&kv, &g.kv_a_norm, &cache.gk[li], t, m.kv_lora, m.rope, c.eps, past);
                let kv_b = adapters.and_then(|a| a.kv_b[li].as_ref()).unwrap_or(&g.kv_b);
                (k::attend_mla(&q, kv_b, &cache.gk[li], t, c.heads, m.nope, m.rope, m.v, m.kv_lora, past, scale), c.heads * m.v)
            }
            _ => {
                let mut q = adapt(linear(&a, t, dim, qd, &l.q, l.q_bias.as_deref().unwrap_or(zeros), None), &a, t, dim, qd, ad(0));
                let mut kk = adapt(linear(&a, t, dim, kd, &l.k, l.k_bias.as_deref().unwrap_or(zeros), None), &a, t, dim, kd, ad(1));
                let v = adapt(linear(&a, t, dim, kd, &l.v, l.v_bias.as_deref().unwrap_or(zeros), None), &a, t, dim, kd, ad(2));
                if let (Some(qn), Some(kn)) = (&l.q_norm, &l.k_norm) {
                    q = k::rms_norm(&q, qn, t * c.heads, hd, c.eps, c.norm_plus_one);
                    kk = k::rms_norm(&kk, kn, t * c.kv_heads, hd, c.eps, c.norm_plus_one);
                }
                // ALiBi places keys by a bias on the scores instead of turning them
                if !c.alibi {
                    q = k::rope(&q, t, c.heads, hd, 2 * half, first, cos, sin, interleaved);
                    kk = k::rope(&kk, t, c.kv_heads, hd, 2 * half, first, cos, sin, interleaved);
                }
                let (kc, vc) = (&cache.gk[li], &cache.gv[li]);
                k::kv_store(&kk, &v, kc, vc, t, c.kv_heads, hd, cap, past);
                (k::attend_cached_gqa(&q, kc, vc, t, c.heads, c.kv_heads, hd, cap, past, scale, window, softcap, extra.as_ref()), qd)
            }
        };
        // side by side (Falcon) the attention's output waits for the feed-forward part's
        let side = if c.parallel {
            Some(adapt(linear(&y, t, ow, dim, &l.o, l.o_bias.as_deref().unwrap_or(zeros), None), &y, t, ow, dim, ad(3)))
        } else {
            h = match &l.post_attn_norm {
                // Gemma 2 and 3 norm the output before adding it back
                Some(pn) => {
                    let o = adapt(linear(&y, t, ow, dim, &l.o, l.o_bias.as_deref().unwrap_or(zeros), None), &y, t, ow, dim, ad(3));
                    k::binary(&h, &k::rms_norm(&o, pn, t, dim, c.eps, c.norm_plus_one), t * dim, 0, 1.0, 0, None)
                }
                None => adapt(linear(&y, t, ow, dim, &l.o, l.o_bias.as_deref().unwrap_or(zeros), Some(&h)), &y, t, ow, dim, ad(3)),
            };
            None
        };
        let a = norm(c, &h, &l.ffn_norm, l.ffn_norm_b.as_deref(), t, zeros);
        if let Some(s) = side {
            h = k::binary(&h, &s, t * dim, 0, 1.0, 0, None);
        }
        if !l.experts.is_empty() {
            let o = moe(d, li, l, &a, t, zeros, adapters);
            let o = match &l.post_ffn_norm {
                Some(pn) => k::rms_norm(&o, pn, t, dim, c.eps, c.norm_plus_one),
                None => o,
            };
            h = k::binary(&h, &o, t * dim, 0, 1.0, 0, None);
            continue;
        }
        let g = adapt(linear(&a, t, dim, c.ffn, &l.gate, l.gate_bias.as_deref().unwrap_or(zeros), None), &a, t, dim, c.ffn, ad(4));
        let f = if c.gated {
            let u = adapt(linear(&a, t, dim, c.ffn, &l.up, zeros, None), &a, t, dim, c.ffn, ad(5));
            k::swiglu(&g, &u, t * c.ffn, c.act == Act::GeluTanh)
        } else {
            // the kernel's numbers of SiLU, GELU (tanh form) and GELU (error function)
            let op = match c.act {
                Act::Silu => 11,
                Act::GeluTanh => 10,
                Act::Gelu => 21,
            };
            k::unary(&g, t * c.ffn, op, 0.0, 0.0)
        };
        let down_bias = l.down_bias.as_deref().unwrap_or(zeros);
        h = match &l.post_ffn_norm {
            Some(pn) => {
                let o = adapt(linear(&f, t, c.ffn, dim, &l.down, down_bias, None), &f, t, c.ffn, dim, ad(6));
                k::binary(&h, &k::rms_norm(&o, pn, t, dim, c.eps, c.norm_plus_one), t * dim, 0, 1.0, 0, None)
            }
            None => adapt(linear(&f, t, c.ffn, dim, &l.down, down_bias, Some(&h)), &f, t, c.ffn, dim, ad(6)),
        };
    }
    cache.len += t;
    cache.shift = new_shift;
    let hn = norm(c, &h, &w.norm, w.norm_b.as_deref(), t, zeros);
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
