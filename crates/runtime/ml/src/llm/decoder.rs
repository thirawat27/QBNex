//! Decoder-only language models of the Llama family (Llama, Mistral, Mixtral,
//! Qwen2, Qwen3, Gemma, Phi-3) run on the CPU, for inference only.
//!
//! Weights stay in the type they were stored in ([`Matrix`]) and become f32
//! one row at a time inside each product. A forward pass for one new token
//! reuses the buffers of its [`DecoderCache`]; nothing in it grows with the
//! length of the text except attention over the cached keys and values.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use rayon::prelude::*;
use serde_json::Value;

use super::arch::{Act, Bias, DecoderConfig, RopeScaling, RopeStyle, Router, config_from_hf};
use super::gguf::{GgufFile, config_from_gguf};
use super::weights::{Matrix, WKind, dot};
use crate::backend::Device;
use crate::gpu::Buf;
use crate::io::{RawTensor, for_each_safetensor};
use crate::nn;
use crate::tensor::Tensor;
use crate::{MlError, Result, bail};

#[path = "decoder_gpu.rs"]
mod gpu;
#[path = "lora.rs"]
pub mod lora;
#[path = "mla.rs"]
mod mla;
#[path = "rwkv.rs"]
mod rwkv;
#[path = "picture.rs"]
pub mod picture;
#[path = "ssm.rs"]
mod ssm;
#[path = "decoder_train.rs"]
pub mod train;

/// One Transformer block: attention, then the gated feed-forward part.
pub struct Layer {
    attn_norm: Vec<f32>,
    /// The biases of the two norms when they are LayerNorms (Falcon).
    attn_norm_b: Option<Vec<f32>>,
    ffn_norm_b: Option<Vec<f32>>,
    q: Matrix,
    k: Matrix,
    v: Matrix,
    o: Matrix,
    q_bias: Option<Vec<f32>>,
    k_bias: Option<Vec<f32>>,
    v_bias: Option<Vec<f32>>,
    o_bias: Option<Vec<f32>>,
    q_norm: Option<Vec<f32>>,
    k_norm: Option<Vec<f32>>,
    ffn_norm: Vec<f32>,
    /// Gemma 2 and 3: the norms of the attention's and the feed-forward part's outputs.
    post_attn_norm: Option<Vec<f32>>,
    post_ffn_norm: Option<Vec<f32>>,
    /// The dense feed-forward part; 0x0 in a block of experts (`moe`).
    gate: Matrix,
    up: Matrix,
    down: Matrix,
    /// The feed-forward part's biases (falcon-rw): after `gate` and after `down`.
    gate_bias: Option<Vec<f32>>,
    down_bias: Option<Vec<f32>>,
    moe: Option<Moe>,
    /// DeepSeek's latent attention (then `q` is its direct query projection, or
    /// 0x0, and `k` and `v` are 0x0).
    mla: Option<mla::MlaWeights>,
    /// Mamba's mixer, in place of attention and the feed-forward part (whose
    /// matrices are then 0x0); `attn_norm` is the norm before it.
    ssm: Option<ssm::SsmWeights>,
    /// RWKV-4's time and channel mixing, in place of attention and the
    /// feed-forward part (whose matrices are then 0x0), with their own norms.
    rwkv: Option<rwkv::RwkvWeights>,
}

impl Layer {
    /// A Mamba block (its norm and mixer) or an RWKV block, every attention and feed-forward matrix 0x0.
    fn mixer(attn_norm: Vec<f32>, ssm: Option<ssm::SsmWeights>, rwkv: Option<rwkv::RwkvWeights>) -> Layer {
        let none = || Matrix::from_f32(0, 0, Vec::new());
        Layer {
            attn_norm,
            attn_norm_b: None,
            ffn_norm_b: None,
            q: none(),
            k: none(),
            v: none(),
            o: none(),
            q_bias: None,
            k_bias: None,
            v_bias: None,
            o_bias: None,
            q_norm: None,
            k_norm: None,
            ffn_norm: Vec::new(),
            post_attn_norm: None,
            post_ffn_norm: None,
            gate: none(),
            up: none(),
            down: none(),
            gate_bias: None,
            down_bias: None,
            moe: None,
            mla: None,
            ssm,
            rwkv,
        }
    }
}

/// One expert of a mixture: a gated feed-forward part of its own.
struct Expert {
    gate: Matrix,
    up: Matrix,
    down: Matrix,
}

/// The feed-forward part of a mixture-of-experts block: the router scores
/// every expert for each token and the best few run, their outputs mixed by
/// those scores.
struct Moe {
    /// [experts, width]
    router: Matrix,
    experts: Vec<Expert>,
    /// Added to the scores to choose experts, not to weigh them (DeepSeek V3).
    bias: Option<Vec<f32>>,
    /// The part every token goes through besides its chosen experts (DeepSeek).
    shared: Option<Expert>,
}

impl Moe {
    /// The router and every expert's matrices.
    fn matrices(&self) -> impl Iterator<Item = &Matrix> {
        std::iter::once(&self.router).chain(self.experts.iter().chain(&self.shared).flat_map(|e| [&e.gate, &e.up, &e.down]))
    }
}

/// The most experts a block may have and the most one token may use: the
/// router works in fixed arrays of these sizes on the stack, so choosing
/// experts allocates nothing.
const MAX_EXPERTS: usize = 256;
const MAX_USED: usize = 16;

/// Below this many multiply-adds the chosen experts run one after another.
const PARALLEL_EXPERTS: usize = 1 << 16;
/// Experts run side by side only for a few new tokens; with more, each
/// product is big enough to spread over the threads by itself, and one set
/// of buffers serves every expert.
const PARALLEL_EXPERT_TOKENS: usize = 16;

/// A loaded model: its shape, its weights and the rotary tables.
pub struct Decoder {
    pub cfg: DecoderConfig,
    embed: Matrix,
    layers: Vec<Layer>,
    norm: Vec<f32>,
    /// The final norm's bias when it is a LayerNorm (Falcon).
    norm_b: Option<Vec<f32>>,
    /// The output layer; `None` uses the token embedding (tied weights).
    head: Option<Matrix>,
    /// The rotation within the trained length (and past it, for the scalings
    /// that do not depend on the length).
    rope: RopeTables,
    /// LongRoPE's rotation for sequences longer than the trained length.
    rope_long: Option<RopeTables>,
    /// The rotation of the blocks with a sliding window, when theirs differs (Gemma 3).
    rope_local: Option<RopeTables>,
    /// The checkpoint also had a vision part, which was not loaded.
    pub text_only: bool,
    /// The picture encoder of a model that sees pictures (Gemma 3, LLaVA).
    pub vision: Option<Arc<picture::Vision>>,
    /// A copy of the weights on the GPU, made by [`Decoder::to_device`].
    gpu: RwLock<Option<Arc<gpu::GpuWeights>>>,
    /// The adapter added to the projections, if any ([`Decoder::set_lora`]).
    lora: RwLock<Option<Arc<InUse>>>,
}

/// An adapter in use, and each block's kv_b with its adapter added in:
/// latent attention reads kv_b whole, so that adapter is folded in once. Its
/// copy on the GPU is made the first time the GPU runs with it.
struct InUse {
    lora: Arc<lora::Lora>,
    kv_b: Vec<Option<Vec<f32>>>,
    gpu: std::sync::OnceLock<gpu::GpuAdapters>,
}

/// Positions whose rotary angles are computed at load. Longer contexts work
/// too: later positions get theirs once per forward pass, which costs a few
/// dozen sines next to millions of multiply-adds, while a table for a whole
/// 128k context would cost tens of megabytes and a slower load.
const ROPE_TABLE: usize = 8192;
/// The most positions of a prompt that go through the model in one pass.
const PREFILL_CHUNK: usize = 512;

/// The rotation speed of each pair, and cos and sin of every (position, pair)
/// up to [`ROPE_TABLE`] positions, multiplied by the attention factor.
pub(super) struct RopeTables {
    inv_freq: Vec<f32>,
    scale: f32,
    cos: Vec<f32>,
    sin: Vec<f32>,
}

impl RopeTables {
    fn new(inv_freq: Vec<f32>, scale: f32, positions: usize) -> RopeTables {
        let half = inv_freq.len();
        if half == 0 {
            // nothing rotates (Mamba)
            return RopeTables { inv_freq, scale, cos: Vec::new(), sin: Vec::new() };
        }
        let (mut cos, mut sin) = (vec![0.0f32; positions * half], vec![0.0f32; positions * half]);
        for (p, (c, s)) in cos.chunks_exact_mut(half).zip(sin.chunks_exact_mut(half)).enumerate() {
            angles(&inv_freq, scale, p, c, s);
        }
        RopeTables { inv_freq, scale, cos, sin }
    }

    /// Positions the tables hold.
    pub(super) fn rows(&self) -> usize {
        self.cos.len() / self.inv_freq.len().max(1)
    }

    /// cos and sin of positions `first..` past the tables, one row of each per position.
    pub(super) fn fill(&self, first: usize, cos: &mut [f32], sin: &mut [f32]) {
        let half = self.inv_freq.len();
        for (i, (cc, ss)) in cos.chunks_exact_mut(half).zip(sin.chunks_exact_mut(half)).enumerate() {
            angles(&self.inv_freq, self.scale, first + i, cc, ss);
        }
    }

    pub(super) fn tables(&self) -> (&[f32], &[f32]) {
        (&self.cos, &self.sin)
    }
}

/// Keys and values of the positions seen so far, `[layer][kv head][position][head value]`,
/// with room for `cap` positions made at the start, and the working buffers
/// of a forward pass (kept so the next token allocates nothing).
pub struct DecoderCache {
    k: Vec<Vec<f32>>,
    v: Vec<Vec<f32>>,
    /// Positions held.
    pub len: usize,
    /// Positions there is room for.
    pub cap: usize,
    s: Scratch,
    /// The keys and values on the GPU, per layer, when the model was there
    /// as the cache was made (then `k` and `v` are empty).
    gk: Vec<Arc<Buf>>,
    gv: Vec<Arc<Buf>>,
    /// Dynamic scaling's rotation for this cache's length, when that is past
    /// the trained one, and its cos and sin tables on the GPU.
    rope: Option<RopeTables>,
    grope: Option<(Arc<Buf>, Arc<Buf>)>,
    /// Each block's state, for a Mamba model (then `k` and `v` are empty).
    ssm: Vec<ssm::SsmState>,
    /// Each block's state, for an RWKV model (then `k` and `v` are empty).
    rwkv: Vec<rwkv::RwkvState>,
    /// What the next position turns by, less its place in the cache: after a
    /// Qwen2-VL picture the text goes on from the picture's last row or
    /// column, not from its token count.
    shift: i64,
}

impl DecoderCache {
    /// Forgets every position (the buffers stay).
    pub fn clear(&mut self) {
        self.len = 0;
        self.shift = 0;
    }
}

#[derive(Default)]
struct Scratch {
    /// Qwen2-VL's rotation of the pass's positions.
    mcos: Vec<f32>,
    msin: Vec<f32>,
    x: Vec<f32>,
    xn: Vec<f32>,
    q: Vec<f32>,
    k: Vec<f32>,
    v: Vec<f32>,
    att: Vec<f32>,
    o: Vec<f32>,
    /// The attention's output, kept until the feed-forward part's joins it (Falcon).
    side: Vec<f32>,
    gate: Vec<f32>,
    up: Vec<f32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
    cos_local: Vec<f32>,
    sin_local: Vec<f32>,
    moe: MoeScratch,
    mla: mla::MlaScratch,
    ssm: ssm::SsmScratch,
    rwkv: rwkv::RwkvScratch,
    /// An adapter's x·Aᵀ.
    lora_u: Vec<f32>,
}

/// Adds adapter `w` of block `li` (if there is one) for the `t` rows `x` to `y`.
fn add_lora(lora: Option<&lora::Lora>, li: usize, w: usize, x: &[f32], t: usize, y: &mut [f32], u: &mut Vec<f32>) {
    if let Some(l) = lora
        && let Some(p) = &l.layers[li][w]
    {
        p.add(x, t, l.scale, y, u);
    }
}

/// Buffers of a block of experts, kept between forward passes.
#[derive(Default)]
struct MoeScratch {
    /// Router scores [token, expert].
    logits: Vec<f32>,
    /// Per expert, the (new position, weight) of each token routed to it.
    routes: Vec<Vec<(u32, f32)>>,
    /// Per expert when they run side by side; the first serves them all otherwise.
    bufs: Vec<ExpertBuf>,
    /// Every token with weight 1, the route of the shared experts.
    all: Vec<(u32, f32)>,
}

#[derive(Default)]
struct ExpertBuf {
    x: Vec<f32>,
    gate: Vec<f32>,
    up: Vec<f32>,
    out: Vec<f32>,
    /// An adapter's x·Aᵀ.
    u: Vec<f32>,
}

/// The adapters on one expert's projections (a routed expert's gate and up
/// have one together, a shared expert's one each), and what they are multiplied by.
#[derive(Clone, Copy, Default)]
pub(super) struct ExpertAd<'a> {
    pub(super) gate_up: Option<&'a lora::Pair>,
    pub(super) gate: Option<&'a lora::Pair>,
    pub(super) up: Option<&'a lora::Pair>,
    pub(super) down: Option<&'a lora::Pair>,
    pub(super) scale: f32,
}

impl<'a> ExpertAd<'a> {
    /// Those of expert `e` of block `li` in adapter `of`, or with `e` `None`
    /// those of the block's shared expert.
    pub(super) fn of(of: Option<&'a lora::Lora>, li: usize, e: Option<usize>) -> ExpertAd<'a> {
        let Some(l) = of else { return ExpertAd::default() };
        match e {
            Some(e) => l.experts[li].get(e).map_or_else(ExpertAd::default, |p| ExpertAd { gate_up: p[lora::GATE_UP].as_ref(), down: p[lora::DOWN].as_ref(), scale: l.scale, ..ExpertAd::default() }),
            None => ExpertAd { gate: l.layers[li][4].as_ref(), up: l.layers[li][5].as_ref(), down: l.layers[li][6].as_ref(), scale: l.scale, ..ExpertAd::default() },
        }
    }

    /// Adds the adapters of gate and up for the `m` rows `x` to `gate` and `up` [m, ffn].
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_gate_up(&self, x: &[f32], m: usize, ffn: usize, gate: &mut [f32], up: &mut [f32], u: &mut Vec<f32>) {
        if let Some(p) = self.gate_up {
            p.add_rows(x, m, self.scale, 0, ffn, gate, u);
            p.add_rows(x, m, self.scale, ffn, 2 * ffn, up, u);
        }
        if let Some(p) = self.gate {
            p.add(x, m, self.scale, gate, u);
        }
        if let Some(p) = self.up {
            p.add(x, m, self.scale, up, u);
        }
    }
}

/// The first `n` values of `v`, which grows to hold them (and never shrinks).
fn fit(v: &mut Vec<f32>, n: usize) -> &mut [f32] {
    if v.len() < n {
        v.resize(n, 0.0);
    }
    &mut v[..n]
}

thread_local! {
    /// Attention scores of one query, per thread.
    static SCORES: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
}

/// Below this many multiply-adds attention stays on the calling thread.
const PARALLEL_ATTENTION: usize = 1 << 16;

fn rms_norm(x: &[f32], w: &[f32], eps: f32, plus_one: bool, out: &mut [f32]) {
    let n = w.len();
    for (row, dst) in x.chunks_exact(n).zip(out.chunks_exact_mut(n)) {
        let inv = 1.0 / (row.iter().map(|v| v * v).sum::<f32>() / n as f32 + eps).sqrt();
        if plus_one {
            for ((d, &v), &g) in dst.iter_mut().zip(row).zip(w) {
                *d = v * inv * (1.0 + g);
            }
        } else {
            for ((d, &v), &g) in dst.iter_mut().zip(row).zip(w) {
                *d = v * inv * g;
            }
        }
    }
}

/// LayerNorm of each row: `(x - mean) / sqrt(variance + eps) * w + b`.
pub(super) fn layer_norm(x: &[f32], w: &[f32], b: Option<&[f32]>, eps: f32, out: &mut [f32]) {
    let n = w.len();
    for (row, dst) in x.chunks_exact(n).zip(out.chunks_exact_mut(n)) {
        let mean = row.iter().sum::<f32>() / n as f32;
        let var = row.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n as f32;
        let inv = 1.0 / (var + eps).sqrt();
        for (i, (d, &v)) in dst.iter_mut().zip(row).enumerate() {
            *d = (v - mean) * inv * w[i] + b.map_or(0.0, |b| b[i]);
        }
    }
}

/// A model's norm of each row of `x`: RMSNorm, or LayerNorm with bias `b` for a model that has those.
pub(super) fn norm_rows(c: &DecoderConfig, x: &[f32], w: &[f32], b: Option<&[f32]>, out: &mut [f32]) {
    if c.layer_norm {
        layer_norm(x, w, b, c.eps, out);
    } else {
        rms_norm(x, w, c.eps, c.norm_plus_one, out);
    }
}

/// The error function to within 1.5e-7 (Abramowitz and Stegun 7.1.26).
pub(super) fn erf(x: f32) -> f32 {
    let (s, x) = (x.signum(), x.abs() as f64);
    let t = 1.0 / (1.0 + 0.327_591_1 * x);
    let p = t * (0.254_829_592 + t * (-0.284_496_736 + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429))));
    s * (1.0 - p * (-x * x).exp()) as f32
}

/// GELU with the error function: `x * Φ(x)`.
pub(super) fn gelu_erf(x: f32) -> f32 {
    0.5 * x * (1.0 + erf(x * std::f32::consts::FRAC_1_SQRT_2))
}

/// The activation of each value of a feed-forward part without a gate.
fn activate_alone(act: Act, x: &mut [f32]) {
    match act {
        Act::Gelu => x.iter_mut().for_each(|v| *v = gelu_erf(*v)),
        Act::Silu => x.iter_mut().for_each(|v| *v /= 1.0 + (-*v).exp()),
        Act::GeluTanh => {
            const C: f32 = 0.797_884_6; // sqrt(2 / pi)
            x.iter_mut().for_each(|v| *v = 0.5 * *v * (1.0 + (C * (*v + 0.044715 * *v * *v * *v)).tanh()));
        }
    }
}

fn rms_norm_in_place(x: &mut [f32], w: &[f32], eps: f32, plus_one: bool) {
    let n = w.len();
    for row in x.chunks_exact_mut(n) {
        let inv = 1.0 / (row.iter().map(|v| v * v).sum::<f32>() / n as f32 + eps).sqrt();
        for (v, &g) in row.iter_mut().zip(w) {
            *v = *v * inv * if plus_one { 1.0 + g } else { g };
        }
    }
}

/// Gemma 2's soft cap of the output scores: `cap * tanh(x / cap)`.
pub(super) fn softcap_scores(x: &mut [f32], cap: Option<f32>) {
    if let Some(cap) = cap {
        x.iter_mut().for_each(|v| *v = cap * (*v / cap).tanh());
    }
}

fn add_rows(y: &mut [f32], b: &[f32]) {
    for row in y.chunks_exact_mut(b.len()) {
        for (v, &bv) in row.iter_mut().zip(b) {
            *v += bv;
        }
    }
}

/// Rotates the first `2 * cos.len()` values of one head.
#[inline]
fn rotate(x: &mut [f32], cos: &[f32], sin: &[f32], style: RopeStyle) {
    let half = cos.len();
    match style {
        RopeStyle::Neox => {
            for i in 0..half {
                let (a, b) = (x[i], x[i + half]);
                x[i] = a * cos[i] - b * sin[i];
                x[i + half] = b * cos[i] + a * sin[i];
            }
        }
        RopeStyle::Interleaved => {
            for i in 0..half {
                let (a, b) = (x[2 * i], x[2 * i + 1]);
                x[2 * i] = a * cos[i] - b * sin[i];
                x[2 * i + 1] = b * cos[i] + a * sin[i];
            }
        }
    }
}

/// cos and sin of position `pos` for each pair times `scale`, as transformers
/// computes them (the angle in f32, then its cosine, then the product in f32).
fn angles(inv_freq: &[f32], scale: f32, pos: usize, cos: &mut [f32], sin: &mut [f32]) {
    for ((c, s), &f) in cos.iter_mut().zip(sin.iter_mut()).zip(inv_freq) {
        let a = (pos as f32 * f) as f64;
        *c = a.cos() as f32 * scale;
        *s = a.sin() as f32 * scale;
    }
}

fn activate(act: Act, gate: &mut [f32], up: &[f32]) {
    match act {
        Act::Silu => {
            for (g, &u) in gate.iter_mut().zip(up) {
                *g = *g / (1.0 + (-*g).exp()) * u;
            }
        }
        Act::GeluTanh => {
            const C: f32 = 0.797_884_6; // sqrt(2 / pi)
            for (g, &u) in gate.iter_mut().zip(up) {
                let x = *g;
                *g = 0.5 * x * (1.0 + (C * (x + 0.044715 * x * x * x)).tanh()) * u;
            }
        }
        Act::Gelu => {
            for (g, &u) in gate.iter_mut().zip(up) {
                *g = gelu_erf(*g) * u;
            }
        }
    }
}

/// The `k` experts a token's router scores choose (on a tie the lower
/// number) and their weights, as `router` says: for Mixtral a softmax over
/// all experts and the chosen probabilities scaled to sum to 1
/// (`MixtralSparseMoeBlock`); for DeepSeek its group-limited choice.
fn route(logits: &[f32], k: usize, router: &Router, bias: Option<&[f32]>) -> ([usize; MAX_USED], [f32; MAX_USED]) {
    let n = logits.len();
    let mut probs = [0.0f32; MAX_EXPERTS];
    let p = &mut probs[..n];
    let sigmoid = matches!(router, Router::Deepseek { sigmoid: true, .. });
    if sigmoid {
        for (d, &l) in p.iter_mut().zip(logits) {
            *d = 1.0 / (1.0 + (-l).exp());
        }
    } else {
        let m = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let mut sum = 0.0f32;
        for (d, &l) in p.iter_mut().zip(logits) {
            *d = (l - m).exp();
            sum += *d;
        }
        p.iter_mut().for_each(|v| *v /= sum);
    }
    // what the choice compares: the scores, after V3's bias and outside the kept groups
    let mut choice = [0.0f32; MAX_EXPERTS];
    let ch = &mut choice[..n];
    ch.copy_from_slice(p);
    if let Some(b) = bias {
        ch.iter_mut().zip(b).for_each(|(c, &b)| *c += b);
    }
    if let Router::Deepseek { groups, keep, .. } = *router
        && groups > 1
        && keep < groups
    {
        let size = n / groups;
        let mut score = [0.0f32; MAX_EXPERTS];
        for (g, s) in score[..groups].iter_mut().enumerate() {
            let grp = &ch[g * size..(g + 1) * size];
            *s = if sigmoid {
                // the best two
                let (mut a, mut b) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
                for &v in grp {
                    if v > a {
                        (a, b) = (v, a);
                    } else if v > b {
                        b = v;
                    }
                }
                a + if size > 1 { b } else { 0.0 }
            } else {
                grp.iter().copied().fold(f32::NEG_INFINITY, f32::max)
            };
        }
        let mut kept = [false; MAX_EXPERTS];
        for _ in 0..keep {
            let mut best = None;
            for g in 0..groups {
                if !kept[g] && best.is_none_or(|b: usize| score[g] > score[b]) {
                    best = Some(g);
                }
            }
            if let Some(g) = best {
                kept[g] = true;
            }
        }
        // transformers fills V2's left-out experts with 0 and V3's with minus infinity
        let out = if sigmoid { f32::NEG_INFINITY } else { 0.0 };
        for (e, c) in ch.iter_mut().enumerate() {
            if !kept[e / size] {
                *c = out;
            }
        }
    }
        // the best k, the lower number first on a tie (also when groups left out are all minus infinity)
    let mut idx = [0usize; MAX_USED];
    let mut taken = [false; MAX_EXPERTS];
    for slot in idx[..k].iter_mut() {
        let mut best: Option<usize> = None;
        for e in 0..n {
            if !taken[e] && best.is_none_or(|b| ch[e] > ch[b]) {
                best = Some(e);
            }
        }
        let e = best.unwrap_or(0);
        taken[e] = true;
        *slot = e;
    }
    let mut w = [0.0f32; MAX_USED];
    for (w, &e) in w[..k].iter_mut().zip(&idx[..k]) {
        *w = p[e];
    }
    match *router {
        Router::Softmax => {
            let total: f32 = w[..k].iter().sum();
            w[..k].iter_mut().for_each(|v| *v /= total);
        }
        Router::Deepseek { norm, scale, .. } => {
            if norm {
                let total = w[..k].iter().sum::<f32>() + 1e-20;
                w[..k].iter_mut().for_each(|v| *v /= total);
            }
            w[..k].iter_mut().for_each(|v| *v *= scale);
        }
    }
    (idx, w)
}

/// One expert (with its adapters `ad`) on the tokens routed to it: `b.out`
/// [tokens, width] holds each token's output already times its weight.
fn run_expert(e: &Expert, act: Act, xn: &[f32], dim: usize, route: &[(u32, f32)], b: &mut ExpertBuf, ad: ExpertAd) {
    let (m, ffn) = (route.len(), e.gate.rows);
    let x = fit(&mut b.x, m * dim);
    for (row, &(i, _)) in x.chunks_exact_mut(dim).zip(route) {
        let at = i as usize * dim;
        row.copy_from_slice(&xn[at..at + dim]);
    }
    let (gate, up) = (fit(&mut b.gate, m * ffn), fit(&mut b.up, m * ffn));
    e.gate.matmul_t_into(x, m, gate);
    e.up.matmul_t_into(x, m, up);
    ad.add_gate_up(x, m, ffn, gate, up, &mut b.u);
    activate(act, gate, up);
    let out = fit(&mut b.out, m * dim);
    e.down.matmul_t_into(gate, m, out);
    if let Some(p) = ad.down {
        p.add(gate, m, ad.scale, out, &mut b.u);
    }
    for (row, &(_, w)) in out.chunks_exact_mut(dim).zip(route) {
        row.iter_mut().for_each(|v| *v *= w);
    }
}

/// Adds an expert's weighted outputs to the rows of the tokens they belong to.
fn add_expert(o: &mut [f32], out: &[f32], route: &[(u32, f32)], dim: usize) {
    for (row, &(i, _)) in out.chunks_exact(dim).zip(route) {
        let at = i as usize * dim;
        o[at..at + dim].iter_mut().zip(row).for_each(|(a, b)| *a += b);
    }
}

/// The feed-forward part of block `li`, a block of experts, for `t`
/// normalized rows `xn`, into `o` [t, width], with the experts' adapters in
/// `lora`. Experts are added in their order, as transformers adds them.
#[allow(clippy::too_many_arguments)]
fn moe_forward(moe: &Moe, c: &DecoderConfig, xn: &[f32], t: usize, s: &mut MoeScratch, o: &mut [f32], lora: Option<&lora::Lora>, li: usize) {
    let (n, dim, act) = (moe.experts.len(), c.dim, c.act);
    let used = c.experts.map_or(1, |e| e.1).clamp(1, n.min(MAX_USED));
    let logits = fit(&mut s.logits, t * n);
    moe.router.matmul_t_into(xn, t, logits);
    if s.routes.len() < n {
        s.routes.resize_with(n, Vec::new);
    }
    if s.bufs.len() < n {
        s.bufs.resize_with(n, ExpertBuf::default);
    }
    let routes = &mut s.routes[..n];
    routes.iter_mut().for_each(Vec::clear);
    for (i, row) in logits.chunks_exact(n).enumerate() {
        let (idx, w) = route(row, used, &c.router, moe.bias.as_deref());
        for (&e, &w) in idx[..used].iter().zip(&w[..used]) {
            routes[e].push((i as u32, w));
        }
    }
    o.fill(0.0);
    let routes = &s.routes[..n];
    let active = routes.iter().filter(|r| !r.is_empty()).count();
    let ffn = moe.experts[0].gate.rows;
    if active > 1 && t <= PARALLEL_EXPERT_TOKENS && t * used * 3 * ffn * dim >= PARALLEL_EXPERTS {
        s.bufs[..n].par_iter_mut().zip(&moe.experts).zip(routes).enumerate().filter(|(_, (_, r))| !r.is_empty()).for_each(|(j, ((b, e), r))| run_expert(e, act, xn, dim, r, b, ExpertAd::of(lora, li, Some(j))));
        for (b, r) in s.bufs.iter().zip(routes) {
            add_expert(o, &b.out, r, dim);
        }
    } else {
        let b = &mut s.bufs[0];
        for (j, (e, r)) in moe.experts.iter().zip(routes).enumerate().filter(|(_, (_, r))| !r.is_empty()) {
            run_expert(e, act, xn, dim, r, b, ExpertAd::of(lora, li, Some(j)));
            add_expert(o, &b.out, r, dim);
        }
    }
    if let Some(sh) = &moe.shared {
        s.all.clear();
        s.all.extend((0..t as u32).map(|i| (i, 1.0)));
        let b = &mut s.bufs[0];
        run_expert(sh, act, xn, dim, &s.all, b, ExpertAd::of(lora, li, None));
        add_expert(o, &b.out, &s.all, dim);
    }
}

// ---------------------------------------------------------------- loading

/// Gate, up and down of one expert as the file hands them out.
type ExpertParts = [Option<Matrix>; 3];

/// The pieces of one block as the file hands them out, in any order.
#[derive(Default)]
struct Parts {
    attn_norm: Option<Vec<f32>>,
    attn_norm_b: Option<Vec<f32>>,
    ffn_norm_b: Option<Vec<f32>>,
    q: Option<Matrix>,
    k: Option<Matrix>,
    v: Option<Matrix>,
    o: Option<Matrix>,
    q_bias: Option<Vec<f32>>,
    k_bias: Option<Vec<f32>>,
    v_bias: Option<Vec<f32>>,
    o_bias: Option<Vec<f32>>,
    q_norm: Option<Vec<f32>>,
    k_norm: Option<Vec<f32>>,
    ffn_norm: Option<Vec<f32>>,
    post_attn_norm: Option<Vec<f32>>,
    post_ffn_norm: Option<Vec<f32>>,
    gate: Option<Matrix>,
    up: Option<Matrix>,
    down: Option<Matrix>,
    gate_bias: Option<Vec<f32>>,
    down_bias: Option<Vec<f32>>,
    router: Option<Matrix>,
    /// As many as the config has experts (none in a dense model).
    experts: Vec<ExpertParts>,
    router_bias: Option<Vec<f32>>,
    shared: ExpertParts,
    // DeepSeek's latent attention
    q_a: Option<Matrix>,
    q_a_norm: Option<Vec<f32>>,
    q_b: Option<Matrix>,
    kv_a: Option<Matrix>,
    kv_a_norm: Option<Vec<f32>>,
    kv_b: Option<Matrix>,
    /// GGUF splits kv_b per head into key rows (stored turned) and value rows.
    k_b: Option<Vec<Matrix>>,
    v_b: Option<Vec<Matrix>>,
    ssm: ssm::SsmParts,
    rwkv: rwkv::RwkvParts,
}

fn kind_of(t: &RawTensor) -> Result<WKind> {
    Ok(match t.dtype.as_str() {
        "F32" => WKind::F32,
        "F16" => WKind::F16,
        "BF16" => WKind::Bf16,
        d => bail!("tensor \"{}\" is {d}; decoder weights must be F32, F16 or BF16", t.name),
    })
}

pub(super) fn matrix(t: RawTensor) -> Result<Matrix> {
    let kind = kind_of(&t)?;
    let &[rows, cols] = t.shape.as_slice() else { bail!("tensor \"{}\" has {} axes, a weight matrix has 2", t.name, t.shape.len()) };
    Matrix::new(kind, rows, cols, t.bytes).map_err(|e| MlError(format!("tensor \"{}\": {e}", t.name)))
}

/// A tensor of 3 axes (expert, rows, columns) as one matrix per expert.
fn stack(t: RawTensor) -> Result<Vec<Matrix>> {
    let kind = kind_of(&t)?;
    let &[n, rows, cols] = t.shape.as_slice() else { bail!("tensor \"{}\" has {} axes, a stack of experts has 3", t.name, t.shape.len()) };
    if n == 0 || !t.bytes.len().is_multiple_of(n) {
        bail!("tensor \"{}\" of {} bytes does not split into {n} experts", t.name, t.bytes.len());
    }
    t.bytes.chunks_exact(t.bytes.len() / n).map(|b| Matrix::new(kind, rows, cols, b.to_vec()).map_err(|e| MlError(format!("tensor \"{}\": {e}", t.name)))).collect()
}

/// Puts one matrix per expert into slot `w` (gate, up, down) of the experts.
fn fill_experts(experts: &mut [ExpertParts], w: usize, ms: Vec<Matrix>, name: &str) -> Result<()> {
    if ms.len() != experts.len() {
        bail!("\"{name}\" holds {} experts, the config says {}", ms.len(), experts.len());
    }
    for (x, m) in experts.iter_mut().zip(ms) {
        x[w] = Some(m);
    }
    Ok(())
}

/// The number of experts and the number each token uses, within what the
/// router's fixed arrays hold.
fn check_experts(cfg: &DecoderConfig) -> Result<()> {
    if let Some((n, k)) = cfg.experts {
        if n > MAX_EXPERTS {
            bail!("{n} experts are more than the {MAX_EXPERTS} supported");
        }
        if k == 0 || k > n || k > MAX_USED {
            bail!("the config uses {k} of {n} experts per token (1 to {} can be)", n.min(MAX_USED));
        }
    }
    Ok(())
}

pub(super) fn vector(t: RawTensor) -> Result<Vec<f32>> {
    let kind = kind_of(&t)?;
    let &[n] = t.shape.as_slice() else { bail!("tensor \"{}\" has {} axes, a norm or bias has 1", t.name, t.shape.len()) };
    Ok(Matrix::new(kind, 1, n, t.bytes)?.row(0))
}

/// The matrix in the kind asked for at load (`quant`); rows that are not a
/// whole number of blocks stay as they are.
pub(super) fn convert(m: Matrix, quant: Option<WKind>) -> Result<Matrix> {
    match quant {
        Some(WKind::Q8_0) if m.cols.is_multiple_of(32) => m.to_q8_0(),
        _ => Ok(m),
    }
}

fn hf_name(layer: Option<usize>, s: &str) -> String {
    match layer {
        Some(i) => format!("model.layers.{i}.{s}"),
        None => s.to_string(),
    }
}

/// A tensor's name in a Falcon checkpoint from the Llama name the loader uses.
fn falcon_name(layer: Option<usize>, s: &str) -> String {
    let f = match s {
        "model.embed_tokens.weight" => "word_embeddings.weight",
        "model.norm.weight" => "ln_f.weight",
        "model.norm.bias" => "ln_f.bias",
        "lm_head.weight" => return s.to_string(),
        "input_layernorm.weight" => "input_layernorm.weight (or ln_attn.weight)",
        "input_layernorm.bias" => "input_layernorm.bias (or ln_attn.bias)",
        "post_attention_layernorm.weight" => "ln_mlp.weight",
        "post_attention_layernorm.bias" => "ln_mlp.bias",
        "self_attn.q_proj.weight" | "self_attn.k_proj.weight" | "self_attn.v_proj.weight" => "self_attention.query_key_value.weight",
        "self_attn.q_proj.bias" | "self_attn.k_proj.bias" | "self_attn.v_proj.bias" => "self_attention.query_key_value.bias",
        "self_attn.o_proj.weight" => "self_attention.dense.weight",
        "self_attn.o_proj.bias" => "self_attention.dense.bias",
        "mlp.gate_proj.weight" => "mlp.dense_h_to_4h.weight",
        "mlp.gate_proj.bias" => "mlp.dense_h_to_4h.bias",
        "mlp.down_proj.weight" => "mlp.dense_4h_to_h.weight",
        "mlp.down_proj.bias" => "mlp.dense_4h_to_h.bias",
        other => other,
    };
    match layer {
        Some(i) => format!("transformer.h.{i}.{f}"),
        None => format!("transformer.{f}"),
    }
}

/// A tensor's name in a Mamba checkpoint from the name the loader uses.
fn mamba_name(layer: Option<usize>, s: &str) -> String {
    let m = match s {
        "model.embed_tokens.weight" => "embeddings.weight",
        "model.norm.weight" => "norm_f.weight",
        "lm_head.weight" => return s.to_string(),
        "input_layernorm.weight" => "norm.weight",
        other => other,
    };
    match layer {
        Some(i) => format!("backbone.layers.{i}.{m}"),
        None => format!("backbone.{m}"),
    }
}

/// A tensor's name in an RWKV checkpoint from the name the loader uses.
fn rwkv_name(layer: Option<usize>, s: &str) -> String {
    let m = match s {
        "model.embed_tokens.weight" => "embeddings.weight",
        "model.norm.weight" => "ln_out.weight",
        "model.norm.bias" => "ln_out.bias",
        "lm_head.weight" => return "head.weight".to_string(),
        other => other,
    };
    match layer {
        Some(i) => format!("rwkv.blocks.{i}.{m}"),
        None => format!("rwkv.{m}"),
    }
}

/// Every value of a tensor of any number of axes, in order.
fn flat(t: RawTensor) -> Result<Vec<f32>> {
    let kind = kind_of(&t)?;
    let n = t.shape.iter().product::<usize>();
    Ok(Matrix::new(kind, 1, n, t.bytes).map_err(|e| MlError(format!("tensor \"{}\": {e}", t.name)))?.row(0))
}

/// Falcon's fused `query_key_value` split into queries, keys and values. Its
/// rows are `kv` groups, each the group's query heads then one key head and
/// one value head (one group for Falcon 7B, a group per head without
/// multi-query, which is the same layout); the query heads keep their order.
fn falcon_qkv(m: &Matrix, heads: usize, kv: usize, hd: usize) -> Result<(Matrix, Matrix, Matrix)> {
    let g = heads / kv;
    let per = (g + 2) * hd;
    if m.rows != kv * per {
        bail!("has {} rows, the config says {}", m.rows, kv * per);
    }
    let pick = |off: usize, n: usize| {
        let parts: Vec<Matrix> = (0..kv).map(|i| m.rows_slice(i * per + off, i * per + off + n)).collect();
        Matrix::concat_rows(&parts).ok_or_else(|| MlError("cannot be split into queries, keys and values".into()))
    };
    Ok((pick(0, g * hd)?, pick(g * hd, hd)?, pick((g + 1) * hd, hd)?))
}

/// A tensor's name in a GGUF file from its Hugging Face name.
fn gguf_name(layer: Option<usize>, s: &str) -> String {
    // the file stacks the experts' matrices into one tensor each
    let expert = s.strip_prefix("block_sparse_moe.experts.").map(|r| r.split_once('.').map_or(r, |(_, w)| w));
    let g = match expert.unwrap_or(s) {
        "w1.weight" if expert.is_some() => "ffn_gate_exps.weight",
        "w3.weight" if expert.is_some() => "ffn_up_exps.weight",
        "w2.weight" if expert.is_some() => "ffn_down_exps.weight",
        "block_sparse_moe.gate.weight" => "ffn_gate_inp.weight",
        "model.embed_tokens.weight" => "token_embd.weight",
        "model.norm.weight" => "output_norm.weight",
        "lm_head.weight" => "output.weight",
        "input_layernorm.weight" => "attn_norm.weight",
        "input_layernorm.bias" => "attn_norm.bias",
        "post_attention_layernorm.weight" => "ffn_norm.weight",
        "post_attention_layernorm.bias" => "ffn_norm.bias",
        "model.norm.bias" => "output_norm.bias",
        "pre_feedforward_layernorm.weight" => "ffn_norm.weight",
        "post_feedforward_layernorm.weight" => "post_ffw_norm.weight",
        "self_attn.q_proj.weight" => "attn_q.weight",
        "self_attn.k_proj.weight" => "attn_k.weight",
        "self_attn.v_proj.weight" => "attn_v.weight",
        "self_attn.o_proj.weight" => "attn_output.weight",
        "self_attn.q_proj.bias" => "attn_q.bias",
        "self_attn.k_proj.bias" => "attn_k.bias",
        "self_attn.v_proj.bias" => "attn_v.bias",
        "self_attn.o_proj.bias" => "attn_output.bias",
        "self_attn.q_norm.weight" => "attn_q_norm.weight",
        "self_attn.k_norm.weight" => "attn_k_norm.weight",
        "mlp.gate_proj.weight" => "ffn_gate.weight",
        "mlp.up_proj.weight" => "ffn_up.weight",
        "mlp.down_proj.weight" => "ffn_down.weight",
        "self_attn.q_a_proj.weight" => "attn_q_a.weight",
        "self_attn.q_a_layernorm.weight" => "attn_q_a_norm.weight",
        "self_attn.q_b_proj.weight" => "attn_q_b.weight",
        "self_attn.kv_a_proj_with_mqa.weight" => "attn_kv_a_mqa.weight",
        "self_attn.kv_a_layernorm.weight" => "attn_kv_a_norm.weight",
        "self_attn.kv_b_proj.weight" => "attn_kv_b.weight",
        "mlp.gate.e_score_correction_bias" => "exp_probs_b.bias",
        "mlp.shared_experts.gate_proj.weight" => "ffn_gate_shexp.weight",
        "mlp.shared_experts.up_proj.weight" => "ffn_up_shexp.weight",
        "mlp.shared_experts.down_proj.weight" => "ffn_down_shexp.weight",
        "mixer.in_proj.weight" => "ssm_in.weight",
        "mixer.in_proj.bias" => "ssm_in.bias",
        "mixer.conv1d.weight" => "ssm_conv1d.weight",
        "mixer.conv1d.bias" => "ssm_conv1d.bias",
        "mixer.x_proj.weight" => "ssm_x.weight",
        "mixer.dt_proj.weight" => "ssm_dt.weight",
        "mixer.dt_proj.bias" | "mixer.dt_bias" => "ssm_dt.bias",
        "mixer.A_log" => "ssm_a",
        "mixer.D" => "ssm_d",
        "mixer.norm.weight" => "ssm_norm.weight",
        "mixer.out_proj.weight" => "ssm_out.weight",
        "mixer.out_proj.bias" => "ssm_out.bias",
        other => other,
    };
    match layer {
        Some(i) => format!("blk.{i}.{g}"),
        None => g.to_string(),
    }
}

fn want<T>(v: Option<T>, name: &str) -> Result<T> {
    v.ok_or_else(|| MlError(format!("the model has no tensor \"{name}\"")))
}

fn check(m: &Matrix, rows: usize, cols: usize, name: &str) -> Result<()> {
    if (m.rows, m.cols) != (rows, cols) {
        bail!("\"{name}\" is {}x{}, config.json says {rows}x{cols}", m.rows, m.cols);
    }
    Ok(())
}

fn check_len(v: &[f32], n: usize, name: &str) -> Result<()> {
    if v.len() != n {
        bail!("\"{name}\" has {} values, config.json says {n}", v.len());
    }
    Ok(())
}

impl Decoder {
    /// Reads a Hugging Face folder (`config.json` + `model.safetensors` or its
    /// shards), one tensor at a time. `quant = Some(WKind::Q8_0)` stores every
    /// weight matrix as Q8_0 (norms and biases stay f32).
    pub fn from_hf(dir: &Path, quant: Option<WKind>) -> Result<Decoder> {
        if quant.is_some_and(|q| q != WKind::Q8_0) {
            bail!("only q8_0 can be made while loading, not {}", quant.map_or("", WKind::name));
        }
        let dir: PathBuf = if dir.is_dir() { dir.to_path_buf() } else { dir.parent().map_or_else(PathBuf::new, Path::to_path_buf) };
        let cfg_file = dir.join("config.json");
        let text = std::fs::read_to_string(&cfg_file).map_err(|e| MlError(format!("{}: {e}", cfg_file.display())))?;
        // Python's json writes Infinity and NaN (Mamba 2's time_step_limit), which JSON has not
        let v: Value = serde_json::from_str(&text)
            .or_else(|e| serde_json::from_str(&text.replace("-Infinity", "-3.4e38").replace("Infinity", "3.4e38").replace("NaN", "null")).map_err(|_| e))
            .map_err(|e| MlError(format!("{}: {e}", cfg_file.display())))?;
        let cfg = config_from_hf(&v, &cfg_file)?;
        check_experts(&cfg).map_err(|e| MlError(format!("{}: {e}", cfg_file.display())))?;
        // the picture side of Gemma 3, LLaVA and Qwen2-VL; other models that see pictures load as text only
        let mut vision = match (v["model_type"].as_str(), v.get("vision_config")) {
            (Some("gemma3" | "llava" | "qwen2_vl" | "qwen2_5_vl"), Some(_)) => Some(picture::VisionConfig::from_hf(&v).map_err(|e| MlError(format!("{}: {e}", cfg_file.display())))?),
            _ => None,
        };
        // Qwen2-VL's processor keeps its limits on a picture's size beside the model
        if let (Some(vc), Ok(text)) = (vision.as_mut(), std::fs::read_to_string(dir.join("preprocessor_config.json")))
            && let Ok(pre) = serde_json::from_str::<Value>(&text)
        {
            vc.set_area(&pre);
        }
        Decoder::load(cfg, &dir, quant, vision).map_err(|e| MlError(format!("{}: {e}", dir.display())))
    }

    fn load(cfg: DecoderConfig, dir: &Path, quant: Option<WKind>, vision: Option<picture::VisionConfig>) -> Result<Decoder> {
        let (qd, kd) = (cfg.heads * cfg.head_dim, cfg.kv_heads * cfg.head_dim);
        let ne = cfg.experts.map_or(0, |e| e.0);
        let mut parts: Vec<Parts> = (0..cfg.layers).map(|_| Parts { experts: (0..ne).map(|_| ExpertParts::default()).collect(), ..Parts::default() }).collect();
        let (mut embed, mut norm, mut norm_b, mut head) = (None, None, None, None);
        let mut text_only = false;
        let mut seen = picture::VisionParts::default();
        for_each_safetensor(dir, |t| {
            let full = t.name.clone();
            if cfg.rwkv.is_some() {
                match full.as_str() {
                    "rwkv.embeddings.weight" => embed = Some(convert(matrix(t)?, quant)?),
                    "rwkv.ln_out.weight" => norm = Some(vector(t)?),
                    "rwkv.ln_out.bias" => norm_b = Some(vector(t)?),
                    "head.weight" if !cfg.tied => head = Some(convert(matrix(t)?, quant)?),
                    name => {
                        let Some((i, what)) = name.strip_prefix("rwkv.blocks.").and_then(|r| r.split_once('.')) else { return Ok(()) };
                        let Some(p) = i.parse::<usize>().ok().and_then(|i| parts.get_mut(i)) else { return Ok(()) };
                        let r = &mut p.rwkv;
                        match what {
                            "pre_ln.weight" => r.pre_ln[0] = Some(vector(t)?),
                            "pre_ln.bias" => r.pre_ln[1] = Some(vector(t)?),
                            "ln1.weight" => r.ln1[0] = Some(vector(t)?),
                            "ln1.bias" => r.ln1[1] = Some(vector(t)?),
                            "ln2.weight" => r.ln2[0] = Some(vector(t)?),
                            "ln2.bias" => r.ln2[1] = Some(vector(t)?),
                            "attention.time_decay" => r.decay = Some(flat(t)?),
                            "attention.time_first" => r.first = Some(flat(t)?),
                            "attention.time_mix_key" => r.att_mix[0] = Some(flat(t)?),
                            "attention.time_mix_value" => r.att_mix[1] = Some(flat(t)?),
                            "attention.time_mix_receptance" => r.att_mix[2] = Some(flat(t)?),
                            "attention.key.weight" => r.att[0] = Some(convert(matrix(t)?, quant)?),
                            "attention.value.weight" => r.att[1] = Some(convert(matrix(t)?, quant)?),
                            "attention.receptance.weight" => r.att[2] = Some(convert(matrix(t)?, quant)?),
                            "attention.output.weight" => r.att[3] = Some(convert(matrix(t)?, quant)?),
                            "feed_forward.time_mix_key" => r.ffn_mix[0] = Some(flat(t)?),
                            "feed_forward.time_mix_receptance" => r.ffn_mix[1] = Some(flat(t)?),
                            "feed_forward.key.weight" => r.ffn[0] = Some(convert(matrix(t)?, quant)?),
                            "feed_forward.receptance.weight" => r.ffn[1] = Some(convert(matrix(t)?, quant)?),
                            "feed_forward.value.weight" => r.ffn[2] = Some(convert(matrix(t)?, quant)?),
                            _ => {}
                        }
                    }
                }
                return Ok(());
            }
            if cfg.ssm.is_some() {
                match full.as_str() {                    "backbone.embeddings.weight" | "backbone.embedding.weight" => embed = Some(convert(matrix(t)?, quant)?),
                    "backbone.norm_f.weight" => norm = Some(vector(t)?),
                    "lm_head.weight" if !cfg.tied => head = Some(convert(matrix(t)?, quant)?),
                    name => {
                        let Some((i, what)) = name.strip_prefix("backbone.layers.").and_then(|r| r.split_once('.')) else { return Ok(()) };
                        let Some(p) = i.parse::<usize>().ok().and_then(|i| parts.get_mut(i)) else { return Ok(()) };
                        let m = &mut p.ssm;
                        match what {
                            "norm.weight" => p.attn_norm = Some(vector(t)?),
                            "mixer.in_proj.weight" => m.in_proj = Some(convert(matrix(t)?, quant)?),
                            "mixer.in_proj.bias" => m.in_b = Some(vector(t)?),
                            "mixer.conv1d.weight" => m.conv = Some(flat(t)?),
                            "mixer.conv1d.bias" => m.conv_b = Some(vector(t)?),
                            "mixer.x_proj.weight" => m.x_proj = Some(convert(matrix(t)?, quant)?),
                            "mixer.dt_proj.weight" => m.dt_proj = Some(matrix(t)?),
                            "mixer.dt_proj.bias" | "mixer.dt_bias" => m.dt_b = Some(vector(t)?),
                            "mixer.A_log" => m.a = Some(flat(t)?.into_iter().map(|v| -v.exp()).collect()),
                            "mixer.D" => m.d = Some(vector(t)?),
                            "mixer.norm.weight" => m.norm = Some(vector(t)?),
                            "mixer.out_proj.weight" => m.out_proj = Some(convert(matrix(t)?, quant)?),
                            "mixer.out_proj.bias" => m.out_b = Some(vector(t)?),
                            _ => {}
                        }
                    }
                }
                return Ok(());
            }
            if cfg.arch == "falcon" {
                match full.as_str() {
                    "transformer.word_embeddings.weight" => embed = Some(convert(matrix(t)?, quant)?),
                    "transformer.ln_f.weight" => norm = Some(vector(t)?),
                    "transformer.ln_f.bias" => norm_b = Some(vector(t)?),
                    "lm_head.weight" if !cfg.tied => head = Some(convert(matrix(t)?, quant)?),
                    name => {
                        let Some((i, what)) = name.strip_prefix("transformer.h.").and_then(|r| r.split_once('.')) else { return Ok(()) };
                        let Some(p) = i.parse::<usize>().ok().and_then(|i| parts.get_mut(i)) else { return Ok(()) };
                        // Falcon 7B's one norm serves both sides (copied at build); 40B has ln_attn and ln_mlp
                        match what {
                            "input_layernorm.weight" | "ln_attn.weight" => p.attn_norm = Some(vector(t)?),
                            "input_layernorm.bias" | "ln_attn.bias" => p.attn_norm_b = Some(vector(t)?),
                            "ln_mlp.weight" | "post_attention_layernorm.weight" => p.ffn_norm = Some(vector(t)?),
                            "ln_mlp.bias" | "post_attention_layernorm.bias" => p.ffn_norm_b = Some(vector(t)?),
                            "self_attention.query_key_value.weight" => {
                                let (q, k, v) = falcon_qkv(&matrix(t)?, cfg.heads, cfg.kv_heads, cfg.head_dim).map_err(|e| MlError(format!("\"{full}\" {e}")))?;
                                (p.q, p.k, p.v) = (Some(convert(q, quant)?), Some(convert(k, quant)?), Some(convert(v, quant)?));
                            }
                            "self_attention.query_key_value.bias" => {
                                // the same rows as the weight, one value each
                                let b = vector(t)?;
                                let (q, k, v) = falcon_qkv(&Matrix::from_f32(b.len(), 1, b), cfg.heads, cfg.kv_heads, cfg.head_dim).map_err(|e| MlError(format!("\"{full}\" {e}")))?;
                                let col = |m: Matrix| (0..m.rows).map(|r| m.row(r)[0]).collect::<Vec<f32>>();
                                (p.q_bias, p.k_bias, p.v_bias) = (Some(col(q)), Some(col(k)), Some(col(v)));
                            }
                            "self_attention.dense.weight" => p.o = Some(convert(matrix(t)?, quant)?),
                            "self_attention.dense.bias" => p.o_bias = Some(vector(t)?),
                            "mlp.dense_h_to_4h.weight" => p.gate = Some(convert(matrix(t)?, quant)?),
                            "mlp.dense_h_to_4h.bias" => p.gate_bias = Some(vector(t)?),
                            "mlp.dense_4h_to_h.weight" => p.down = Some(convert(matrix(t)?, quant)?),
                            "mlp.dense_4h_to_h.bias" => p.down_bias = Some(vector(t)?),
                            _ => {}
                        }
                    }
                }
                return Ok(());
            }
            // a model that also sees images keeps its language part under language_model
            let name = ["model.language_model.", "language_model.model.", "language_model.", "model."].iter().find_map(|p| full.strip_prefix(p)).unwrap_or(&full);
            if name.starts_with("vision_tower.") || name.starts_with("multi_modal_projector.") || name.starts_with("visual.") {
                if vision.is_some() {
                    seen.take(RawTensor { name: name.to_string(), ..t })?;
                } else {
                    text_only = true;
                }
                return Ok(());
            }
            match name {
                "embed_tokens.weight" => embed = Some(convert(matrix(t)?, quant)?),
                "norm.weight" => norm = Some(vector(t)?),
                // a tied model reads its scores from the embedding (a copy in the file is not kept)
                "lm_head.weight" if !cfg.tied => head = Some(convert(matrix(t)?, quant)?),
                _ => {
                    let Some((i, what)) = name.strip_prefix("layers.").and_then(|r| r.split_once('.')) else { return Ok(()) };
                    let Some(p) = i.parse::<usize>().ok().and_then(|i| parts.get_mut(i)) else { return Ok(()) };
                    match what {
                        "input_layernorm.weight" => p.attn_norm = Some(vector(t)?),
                        // Gemma 2 and 3 norm the attention's output with it, and the feed-forward input with the next
                        "post_attention_layernorm.weight" if cfg.sandwich => p.post_attn_norm = Some(vector(t)?),
                        "post_attention_layernorm.weight" => p.ffn_norm = Some(vector(t)?),
                        "pre_feedforward_layernorm.weight" if cfg.sandwich => p.ffn_norm = Some(vector(t)?),
                        "post_feedforward_layernorm.weight" if cfg.sandwich => p.post_ffn_norm = Some(vector(t)?),
                        "self_attn.q_proj.weight" => p.q = Some(convert(matrix(t)?, quant)?),
                        "self_attn.k_proj.weight" => p.k = Some(convert(matrix(t)?, quant)?),
                        "self_attn.v_proj.weight" => p.v = Some(convert(matrix(t)?, quant)?),
                        "self_attn.o_proj.weight" => p.o = Some(convert(matrix(t)?, quant)?),
                        "self_attn.q_proj.bias" => p.q_bias = Some(vector(t)?),
                        "self_attn.k_proj.bias" => p.k_bias = Some(vector(t)?),
                        "self_attn.v_proj.bias" => p.v_bias = Some(vector(t)?),
                        "self_attn.o_proj.bias" => p.o_bias = Some(vector(t)?),
                        "self_attn.q_norm.weight" => p.q_norm = Some(vector(t)?),
                        "self_attn.k_norm.weight" => p.k_norm = Some(vector(t)?),
                        "mlp.gate_proj.weight" => p.gate = Some(convert(matrix(t)?, quant)?),
                        "mlp.up_proj.weight" => p.up = Some(convert(matrix(t)?, quant)?),
                        "mlp.down_proj.weight" => p.down = Some(convert(matrix(t)?, quant)?),
                        // Phi-3 keeps queries, keys and values in one matrix, and gate and up in another
                        "self_attn.qkv_proj.weight" => {
                            let m = matrix(t)?;
                            if m.rows != qd + 2 * kd {
                                bail!("\"{full}\" has {} rows, config.json says {}", m.rows, qd + 2 * kd);
                            }
                            p.q = Some(convert(m.rows_slice(0, qd), quant)?);
                            p.k = Some(convert(m.rows_slice(qd, qd + kd), quant)?);
                            p.v = Some(convert(m.rows_slice(qd + kd, qd + 2 * kd), quant)?);
                        }
                        "self_attn.q_a_proj.weight" => p.q_a = Some(convert(matrix(t)?, quant)?),
                        "self_attn.q_a_layernorm.weight" => p.q_a_norm = Some(vector(t)?),
                        "self_attn.q_b_proj.weight" => p.q_b = Some(convert(matrix(t)?, quant)?),
                        "self_attn.kv_a_proj_with_mqa.weight" => p.kv_a = Some(convert(matrix(t)?, quant)?),
                        "self_attn.kv_a_layernorm.weight" => p.kv_a_norm = Some(vector(t)?),
                        // read at every step for every head, so it is kept as f32
                        "self_attn.kv_b_proj.weight" => p.kv_b = Some(matrix(t)?),
                        "mlp.gate.e_score_correction_bias" => p.router_bias = Some(vector(t)?),
                        "mlp.shared_experts.gate_proj.weight" => p.shared[0] = Some(convert(matrix(t)?, quant)?),
                        "mlp.shared_experts.up_proj.weight" => p.shared[1] = Some(convert(matrix(t)?, quant)?),
                        "mlp.shared_experts.down_proj.weight" => p.shared[2] = Some(convert(matrix(t)?, quant)?),
                        "mlp.gate_up_proj.weight" => {
                            let m = matrix(t)?;
                            if m.rows != 2 * cfg.ffn {
                                bail!("\"{full}\" has {} rows, config.json says {}", m.rows, 2 * cfg.ffn);
                            }
                            p.gate = Some(convert(m.rows_slice(0, cfg.ffn), quant)?);
                            p.up = Some(convert(m.rows_slice(cfg.ffn, 2 * cfg.ffn), quant)?);
                        }
                        // the router keeps its stored type: which experts run hangs on small differences
                        "block_sparse_moe.gate.weight" | "mlp.gate.weight" if ne > 0 => p.router = Some(matrix(t)?),
                        // newer checkpoints stack the experts: gate and up in one [experts, 2 * ffn, width] tensor
                        "mlp.experts.gate_up_proj" if ne > 0 => {
                            let ms = stack(t)?;
                            let ef = cfg.expert_ffn;
                            if ms.iter().any(|m| m.rows != 2 * ef) {
                                bail!("\"{full}\" does not hold rows of 2 x {ef} per expert");
                            }
                            let gate = ms.iter().map(|m| convert(m.rows_slice(0, ef), quant)).collect::<Result<Vec<_>>>()?;
                            let up = ms.iter().map(|m| convert(m.rows_slice(ef, 2 * ef), quant)).collect::<Result<Vec<_>>>()?;
                            fill_experts(&mut p.experts, 0, gate, &full)?;
                            fill_experts(&mut p.experts, 1, up, &full)?;
                        }
                        "mlp.experts.down_proj" if ne > 0 => {
                            let down = stack(t)?.into_iter().map(|m| convert(m, quant)).collect::<Result<Vec<_>>>()?;
                            fill_experts(&mut p.experts, 2, down, &full)?;
                        }
                        _ => {
                            // Mixtral numbers its experts' matrices w1-w3, DeepSeek names them
                            let Some((e, w)) = what.strip_prefix("block_sparse_moe.experts.").or_else(|| what.strip_prefix("mlp.experts.")).and_then(|r| r.split_once('.')) else { return Ok(()) };
                            let slot = match w {
                                "w1.weight" | "gate_proj.weight" => 0,
                                "w3.weight" | "up_proj.weight" => 1,
                                "w2.weight" | "down_proj.weight" => 2,
                                _ => return Ok(()),
                            };
                            if let Some(x) = e.parse::<usize>().ok().and_then(|e| p.experts.get_mut(e)) {
                                x[slot] = Some(convert(matrix(t)?, quant)?);
                            }
                        }
                    }
                }
            }
            Ok(())
        })?;
        let label: &dyn Fn(Option<usize>, &str) -> String = if cfg.rwkv.is_some() {
            &rwkv_name
        } else if cfg.ssm.is_some() {
            &mamba_name
        } else if cfg.arch == "falcon" {
            &falcon_name
        } else {
            &hf_name
        };
        let mut d = Decoder::build(cfg, embed, norm, head, parts, label)?;
        d.set_norm_b(norm_b, &label(None, "model.norm.bias"))?;
        d.text_only = text_only;
        if let Some(vc) = vision.filter(|_| !seen.is_empty()) {
            d.vision = Some(Arc::new(picture::Vision::build(vc, seen, d.cfg.dim)?));
        }
        Ok(d)
    }

    /// The final norm's bias, which a model with LayerNorms must have.
    fn set_norm_b(&mut self, b: Option<Vec<f32>>, name: &str) -> Result<()> {
        match &b {
            Some(b) => check_len(b, self.cfg.dim, name)?,
            None if self.cfg.layer_norm => bail!("the model has no tensor \"{name}\""),
            None => {}
        }
        self.norm_b = b;
        Ok(())
    }

    /// Checks every part against the config and makes the model. `label`
    /// gives the file's name of a tensor from its Hugging Face name (the
    /// part after `model.layers.{i}.` for a block, the whole name otherwise).
    fn build(cfg: DecoderConfig, embed: Option<Matrix>, norm: Option<Vec<f32>>, head: Option<Matrix>, parts: Vec<Parts>, label: &dyn Fn(Option<usize>, &str) -> String) -> Result<Decoder> {
        let (qd, kd) = (cfg.heads * cfg.head_dim, cfg.kv_heads * cfg.head_dim);
        let embed = want(embed, &label(None, "model.embed_tokens.weight"))?;
        check(&embed, cfg.vocab, cfg.dim, &label(None, "model.embed_tokens.weight"))?;
        let norm = want(norm, &label(None, "model.norm.weight"))?;
        check_len(&norm, cfg.dim, &label(None, "model.norm.weight"))?;
        if let Some(h) = &head {
            check(h, cfg.vocab, cfg.dim, &label(None, "lm_head.weight"))?;
        } else if !cfg.tied {
            bail!("the model has no tensor \"{}\" and its config does not tie it to the embedding", label(None, "lm_head.weight"));
        }
        let mut layers = Vec::with_capacity(cfg.layers);
        for (i, mut p) in parts.into_iter().enumerate() {
            let n = |s: &str| label(Some(i), s);
            let none = || Some(Matrix::from_f32(0, 0, Vec::new()));
            if let Some(att) = cfg.rwkv {
                layers.push(Layer::mixer(Vec::new(), None, Some(p.rwkv.build(i, cfg.dim, att, cfg.ffn, &n)?)));
                continue;
            }
            if let Some(s) = &cfg.ssm {
                let attn_norm = want(p.attn_norm, &n("input_layernorm.weight"))?;                check_len(&attn_norm, cfg.dim, &n("input_layernorm.weight"))?;
                layers.push(Layer::mixer(attn_norm, Some(p.ssm.build(s, cfg.dim, &n)?), None));
                continue;
            }
            let moe = match cfg.experts {
                // DeepSeek's first blocks are dense
                Some((ne, _)) if i >= cfg.dense_first => {
                    let ef = cfg.expert_ffn;
                    let router = want(p.router.take(), &n("block_sparse_moe.gate.weight"))?;
                    check(&router, ne, cfg.dim, &n("block_sparse_moe.gate.weight"))?;
                    let mut experts = Vec::with_capacity(ne);
                    for (e, [gate, up, down]) in std::mem::take(&mut p.experts).into_iter().enumerate() {
                        let w = |s: &str| n(&format!("block_sparse_moe.experts.{e}.{s}"));
                        let x = Expert { gate: want(gate, &w("w1.weight"))?, up: want(up, &w("w3.weight"))?, down: want(down, &w("w2.weight"))? };
                        check(&x.gate, ef, cfg.dim, &w("w1.weight"))?;
                        check(&x.up, ef, cfg.dim, &w("w3.weight"))?;
                        check(&x.down, cfg.dim, ef, &w("w2.weight"))?;
                        experts.push(x);
                    }
                    let shared = if cfg.shared_experts > 0 {
                        let sf = cfg.shared_experts * ef;
                        let [gate, up, down] = std::mem::take(&mut p.shared);
                        let w = |s: &str| n(&format!("mlp.shared_experts.{s}"));
                        let x = Expert { gate: want(gate, &w("gate_proj.weight"))?, up: want(up, &w("up_proj.weight"))?, down: want(down, &w("down_proj.weight"))? };
                        check(&x.gate, sf, cfg.dim, &w("gate_proj.weight"))?;
                        check(&x.up, sf, cfg.dim, &w("up_proj.weight"))?;
                        check(&x.down, cfg.dim, sf, &w("down_proj.weight"))?;
                        Some(x)
                    } else {
                        None
                    };
                    let bias = p.router_bias.take();
                    if let Some(b) = &bias {
                        check_len(b, ne, &n("mlp.gate.e_score_correction_bias"))?;
                    }
                    // a block of experts has no dense part
                    (p.gate, p.up, p.down) = (none(), none(), none());
                    Some(Moe { router, experts, bias, shared })
                }
                _ => None,
            };
            let mla = match &cfg.mla {
                None => None,
                Some(m) => {
                    let qk = m.nope + m.rope;
                    let q_a = match m.q_lora {
                        None => None,
                        Some(r) => {
                            let (a, an, b) = (want(p.q_a.take(), &n("self_attn.q_a_proj.weight"))?, want(p.q_a_norm.take(), &n("self_attn.q_a_layernorm.weight"))?, want(p.q_b.take(), &n("self_attn.q_b_proj.weight"))?);
                            check(&a, r, cfg.dim, &n("self_attn.q_a_proj.weight"))?;
                            check_len(&an, r, &n("self_attn.q_a_layernorm.weight"))?;
                            check(&b, cfg.heads * qk, r, &n("self_attn.q_b_proj.weight"))?;
                            p.q = none();
                            Some((a, an, b))
                        }
                    };
                    let kv_a = want(p.kv_a.take(), &n("self_attn.kv_a_proj_with_mqa.weight"))?;
                    check(&kv_a, m.kv_lora + m.rope, cfg.dim, &n("self_attn.kv_a_proj_with_mqa.weight"))?;
                    let kv_a_norm = want(p.kv_a_norm.take(), &n("self_attn.kv_a_layernorm.weight"))?;
                    check_len(&kv_a_norm, m.kv_lora, &n("self_attn.kv_a_layernorm.weight"))?;
                    let per = m.nope + m.v;
                    let kv_b = match (p.kv_b.take(), p.k_b.take(), p.v_b.take()) {
                        (Some(kb), _, _) => {
                            check(&kb, cfg.heads * per, m.kv_lora, &n("self_attn.kv_b_proj.weight"))?;
                            (0..kb.rows).flat_map(|r| kb.row(r)).collect()
                        }
                        (None, Some(k), Some(v)) => {
                            let name = n("self_attn.kv_b_proj.weight");
                            if k.len() != cfg.heads || v.len() != cfg.heads {
                                bail!("\"{name}\" split per head has {} and {} heads, the model has {}", k.len(), v.len(), cfg.heads);
                            }
                            let mut out = Vec::with_capacity(cfg.heads * per * m.kv_lora);
                            for (kh, vh) in k.iter().zip(&v) {
                                check(kh, m.kv_lora, m.nope, &name)?;
                                check(vh, m.v, m.kv_lora, &name)?;
                                // the key rows are stored turned: [latent, nope]
                                let kt: Vec<Vec<f32>> = (0..kh.rows).map(|r| kh.row(r)).collect();
                                for c in 0..m.nope {
                                    out.extend(kt.iter().map(|row| row[c]));
                                }
                                for r in 0..vh.rows {
                                    out.extend(vh.row(r));
                                }
                            }
                            out
                        }
                        _ => bail!("the model has no tensor \"{}\"", n("self_attn.kv_b_proj.weight")),
                    };
                    (p.k, p.v) = (none(), none());
                    if q_a.is_none() {
                        check(p.q.as_ref().ok_or_else(|| MlError(format!("the model has no tensor \"{}\"", n("self_attn.q_proj.weight"))))?, cfg.heads * qk, cfg.dim, &n("self_attn.q_proj.weight"))?;
                    }
                    Some(mla::MlaWeights { q_a, kv_a, kv_a_norm, kv_b })
                }
            };
            // side by side with one norm (Falcon 7B), the feed-forward part reads the attention's
            if cfg.parallel && p.ffn_norm.is_none() {
                (p.ffn_norm, p.ffn_norm_b) = (p.attn_norm.clone(), p.attn_norm_b.clone());
            }
            if !cfg.gated {
                p.up = none();
            }
            let l = Layer {
                attn_norm: want(p.attn_norm, &n("input_layernorm.weight"))?,
                attn_norm_b: p.attn_norm_b,
                ffn_norm_b: p.ffn_norm_b,
                q: want(p.q, &n("self_attn.q_proj.weight"))?,
                k: want(p.k, &n("self_attn.k_proj.weight"))?,
                v: want(p.v, &n("self_attn.v_proj.weight"))?,
                o: want(p.o, &n("self_attn.o_proj.weight"))?,
                q_bias: p.q_bias,
                k_bias: p.k_bias,
                v_bias: p.v_bias,
                o_bias: p.o_bias,
                q_norm: p.q_norm,
                k_norm: p.k_norm,
                ffn_norm: want(p.ffn_norm, &n(if cfg.sandwich { "pre_feedforward_layernorm.weight" } else { "post_attention_layernorm.weight" }))?,
                post_attn_norm: p.post_attn_norm,
                post_ffn_norm: p.post_ffn_norm,
                gate: want(p.gate, &n("mlp.gate_proj.weight"))?,
                up: want(p.up, &n("mlp.up_proj.weight"))?,
                down: want(p.down, &n("mlp.down_proj.weight"))?,
                gate_bias: p.gate_bias,
                down_bias: p.down_bias,
                moe,
                mla,
                ssm: None,
                rwkv: None,
            };
            check_len(&l.attn_norm, cfg.dim, &n("input_layernorm.weight"))?;
            check_len(&l.ffn_norm, cfg.dim, &n(if cfg.sandwich { "pre_feedforward_layernorm.weight" } else { "post_attention_layernorm.weight" }))?;
            if cfg.sandwich {
                for (v, s) in [(&l.post_attn_norm, "post_attention_layernorm.weight"), (&l.post_ffn_norm, "post_feedforward_layernorm.weight")] {
                    let name = n(s);
                    match v {
                        Some(v) => check_len(v, cfg.dim, &name)?,
                        None => bail!("the model has no tensor \"{name}\""),
                    }
                }
            }
            if let Some(m) = &cfg.mla {
                check(&l.o, cfg.dim, cfg.heads * m.v, &n("self_attn.o_proj.weight"))?;
            } else {
                check(&l.q, qd, cfg.dim, &n("self_attn.q_proj.weight"))?;
                check(&l.k, kd, cfg.dim, &n("self_attn.k_proj.weight"))?;
                check(&l.v, kd, cfg.dim, &n("self_attn.v_proj.weight"))?;
                check(&l.o, cfg.dim, qd, &n("self_attn.o_proj.weight"))?;
            }
            if l.moe.is_none() {
                check(&l.gate, cfg.ffn, cfg.dim, &n("mlp.gate_proj.weight"))?;
                if cfg.gated {
                    check(&l.up, cfg.ffn, cfg.dim, &n("mlp.up_proj.weight"))?;
                }
                check(&l.down, cfg.dim, cfg.ffn, &n("mlp.down_proj.weight"))?;
            }
            if cfg.layer_norm {
                for (b, s) in [(&l.attn_norm_b, "input_layernorm.bias"), (&l.ffn_norm_b, "post_attention_layernorm.bias")] {
                    let name = n(s);
                    match b {
                        Some(b) => check_len(b, cfg.dim, &name)?,
                        None => bail!("the model has no tensor \"{name}\""),
                    }
                }
            }
            let biases = [(&l.q_bias, qd, "q"), (&l.k_bias, kd, "k"), (&l.v_bias, kd, "v"), (&l.o_bias, cfg.dim, "o")];
            for (k, (b, len, which)) in biases.into_iter().enumerate() {
                let needed = match cfg.bias {
                    Bias::None => false,
                    Bias::Qkv => k < 3,
                    Bias::All => true,
                };
                let name = n(&format!("self_attn.{which}_proj.bias"));
                match b {
                    Some(b) => check_len(b, len, &name)?,
                    None if needed => bail!("the model has no tensor \"{name}\""),
                    None => {}
                }
            }
            // falcon-rw's feed-forward part has its biases with the others
            let ffn_biases = cfg.arch == "falcon" && cfg.bias == Bias::All;
            for (b, len, s) in [(&l.gate_bias, cfg.ffn, "mlp.gate_proj.bias"), (&l.down_bias, cfg.dim, "mlp.down_proj.bias")] {
                let name = n(s);
                match b {
                    Some(b) => check_len(b, len, &name)?,
                    None if ffn_biases => bail!("the model has no tensor \"{name}\""),
                    None => {}
                }
            }
            if cfg.qk_norm {
                check_len(l.q_norm.as_deref().ok_or_else(|| MlError(format!("the model has no tensor \"{}\"", n("self_attn.q_norm.weight"))))?, cfg.head_dim, &n("self_attn.q_norm.weight"))?;
                check_len(l.k_norm.as_deref().ok_or_else(|| MlError(format!("the model has no tensor \"{}\"", n("self_attn.k_norm.weight"))))?, cfg.head_dim, &n("self_attn.k_norm.weight"))?;
            }
            layers.push(l);
        }
        Ok(Decoder::assemble(cfg, embed, layers, norm, head))
    }

    /// Reads a GGUF file (llama.cpp's format): the shape from its metadata,
    /// each weight read by seeking to it and kept in the type it is stored in.
    pub fn from_gguf(path: &Path) -> Result<Decoder> {
        let f = GgufFile::open(path)?;
        Decoder::load_gguf(&f).map_err(|e| MlError(format!("{}: {e}", path.display())))
    }

    fn load_gguf(f: &GgufFile) -> Result<Decoder> {
        let (cfg, factors) = config_from_gguf(f)?;
        check_experts(&cfg)?;
        let ne = cfg.experts.map_or(0, |e| e.0);
        let (qd, kd) = (cfg.heads * cfg.head_dim, cfg.kv_heads * cfg.head_dim);
        let mat = |name: &str| f.tensor(name);
        let vec = |name: &str| -> Result<Option<Vec<f32>>> {
            match f.tensor(name)? {
                None => Ok(None),
                Some(m) if m.rows == 1 => Ok(Some(m.row(0))),
                Some(m) => bail!("\"{name}\" is {}x{}, a norm or bias is one row", m.rows, m.cols),
            }
        };
        let embed = mat("token_embd.weight")?;
        let norm = vec("output_norm.weight")?;
        let head = if cfg.tied { None } else { mat("output.weight")? };
        let mut parts = Vec::with_capacity(cfg.layers);
        for i in 0..cfg.layers {
            let n = |s: &str| format!("blk.{i}.{s}");
            let mut p = Parts {
                attn_norm: vec(&n("attn_norm.weight"))?,
                attn_norm_b: vec(&n("attn_norm.bias"))?,
                ffn_norm_b: vec(&n("ffn_norm.bias"))?,
                q: mat(&n("attn_q.weight"))?,
                k: mat(&n("attn_k.weight"))?,
                v: mat(&n("attn_v.weight"))?,
                o: mat(&n("attn_output.weight"))?,
                q_bias: vec(&n("attn_q.bias"))?,
                k_bias: vec(&n("attn_k.bias"))?,
                v_bias: vec(&n("attn_v.bias"))?,
                o_bias: vec(&n("attn_output.bias"))?,
                // no model llama.cpp runs has feed-forward biases (falcon-rw is not one of them)
                gate_bias: None,
                down_bias: None,
                q_norm: vec(&n("attn_q_norm.weight"))?,
                k_norm: vec(&n("attn_k_norm.weight"))?,
                ffn_norm: vec(&n("ffn_norm.weight"))?,
                post_attn_norm: vec(&n("post_attention_norm.weight"))?,
                post_ffn_norm: vec(&n("post_ffw_norm.weight"))?,
                gate: mat(&n("ffn_gate.weight"))?,
                up: mat(&n("ffn_up.weight"))?,
                down: mat(&n("ffn_down.weight"))?,
                router: None,
                experts: Vec::new(),
                router_bias: vec(&n("exp_probs_b.bias"))?,
                shared: [mat(&n("ffn_gate_shexp.weight"))?, mat(&n("ffn_up_shexp.weight"))?, mat(&n("ffn_down_shexp.weight"))?],
                q_a: mat(&n("attn_q_a.weight"))?,
                q_a_norm: vec(&n("attn_q_a_norm.weight"))?,
                q_b: mat(&n("attn_q_b.weight"))?,
                kv_a: mat(&n("attn_kv_a_mqa.weight"))?,
                kv_a_norm: vec(&n("attn_kv_a_norm.weight"))?,
                kv_b: mat(&n("attn_kv_b.weight"))?,
                k_b: f.tensor_stack(&n("attn_k_b.weight"))?,
                v_b: f.tensor_stack(&n("attn_v_b.weight"))?,
                ssm: ssm::SsmParts::default(),
                rwkv: rwkv::RwkvParts::default(),
            };
            if cfg.ssm.is_some() {
                // the converter stores A as -exp(A_log) already, and Mamba 2's per-head values as one column
                let all = |name: &str| -> Result<Option<Vec<f32>>> { Ok(f.tensor(name)?.map(|m| (0..m.rows).flat_map(|r| m.row(r)).collect())) };
                p.ssm = ssm::SsmParts {
                    in_proj: mat(&n("ssm_in.weight"))?,
                    in_b: vec(&n("ssm_in.bias"))?,
                    conv: all(&n("ssm_conv1d.weight"))?,
                    conv_b: vec(&n("ssm_conv1d.bias"))?,
                    x_proj: mat(&n("ssm_x.weight"))?,
                    dt_proj: mat(&n("ssm_dt.weight"))?,
                    dt_b: all(&n("ssm_dt.bias"))?,
                    a: all(&n("ssm_a"))?,
                    d: all(&n("ssm_d"))?,
                    norm: all(&n("ssm_norm.weight"))?,
                    out_proj: mat(&n("ssm_out.weight"))?,
                    out_b: vec(&n("ssm_out.bias"))?,
                };
            }
            if ne > 0 {
                p.router = mat(&n("ffn_gate_inp.weight"))?;
                p.experts = (0..ne).map(|_| ExpertParts::default()).collect();
                for (slot, which) in ["gate", "up", "down"].into_iter().enumerate() {
                    let name = n(&format!("ffn_{which}_exps.weight"));
                    if let Some(ms) = f.tensor_stack(&name)? {
                        fill_experts(&mut p.experts, slot, ms, &name)?;
                    }
                }
            }
            if cfg.sandwich {
                for (v, s) in [(&p.post_attn_norm, "post_attention_norm.weight"), (&p.post_ffn_norm, "post_ffw_norm.weight")] {
                    if v.is_none() {
                        bail!("the model has no tensor \"{}\"", n(s));
                    }
                }
            }
            // Phi-3 keeps queries, keys and values in one matrix, and gate and up in another
            if let Some(m) = mat(&n("attn_qkv.weight"))? {
                if m.rows != qd + 2 * kd {
                    bail!("\"{}\" has {} rows, the metadata says {}", n("attn_qkv.weight"), m.rows, qd + 2 * kd);
                }
                p.q = Some(m.rows_slice(0, qd));
                p.k = Some(m.rows_slice(qd, qd + kd));
                p.v = Some(m.rows_slice(qd + kd, qd + 2 * kd));
            }
            if p.gate.is_none()
                && let Some(m) = p.up.take_if(|m| m.rows == 2 * cfg.ffn)
            {
                p.gate = Some(m.rows_slice(0, cfg.ffn));
                p.up = Some(m.rows_slice(cfg.ffn, 2 * cfg.ffn));
            }
            // Falcon: attn_norm is the feed-forward side's norm when attn_norm_2 is the attention's (40B)
            if cfg.arch == "falcon" {
                if let Some(w) = vec(&n("attn_norm_2.weight"))? {
                    (p.ffn_norm, p.ffn_norm_b) = (p.attn_norm.take(), p.attn_norm_b.take());
                    (p.attn_norm, p.attn_norm_b) = (Some(w), vec(&n("attn_norm_2.bias"))?);
                }
                p.gate = p.up.take();
            }
            parts.push(p);
        }
        let norm_b = vec("output_norm.bias")?;
        let mut d = Decoder::build(cfg, embed, norm, head, parts, &gguf_name)?;
        d.set_norm_b(norm_b, "output_norm.bias")?;
        if let Some(fs) = factors {
            // the file's per-pair divisors of the rotation speed (Llama 3.1's scaling)
            let mut inv_freq = std::mem::take(&mut d.rope.inv_freq);
            for (v, s) in inv_freq.iter_mut().zip(fs) {
                *v /= s;
            }
            d.rope = RopeTables::new(inv_freq, d.rope.scale, d.rope.rows());
        }
        Ok(d)
    }

    /// The model from its parts, with the rotary tables made once.
    fn assemble(cfg: DecoderConfig, embed: Matrix, layers: Vec<Layer>, norm: Vec<f32>, head: Option<Matrix>) -> Decoder {
        let positions = cfg.context.min(ROPE_TABLE);
        let scale = cfg.rope.attention_factor();
        let rope = RopeTables::new(cfg.rope.inv_freq(), scale, positions);
        let rope_long = matches!(cfg.rope.scaling, RopeScaling::LongRope { .. }).then(|| RopeTables::new(cfg.rope.inv_freq_for(usize::MAX), scale, positions));
        let rope_local = cfg.rope_local.as_ref().map(|r| RopeTables::new(r.inv_freq(), r.attention_factor(), positions));
        Decoder { cfg, embed, layers, norm, norm_b: None, head, rope, rope_long, rope_local, text_only: false, vision: None, gpu: RwLock::new(None), lora: RwLock::new(None) }
    }
}

/// Which of the rotation tables a forward pass uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum RopeChoice {
    Model,
    Long,
    Cache,
}

/// What one query head needs to read the cache.
#[derive(Clone, Copy)]
struct Heads<'a> {
    heads: usize,
    /// Query heads per key/value head.
    group: usize,
    hd: usize,
    cap: usize,
    past: usize,
    window: Option<usize>,
    scale: f32,
    /// Scores become `softcap * tanh(s / softcap)` when it is not 0.
    softcap: f32,
    /// The pictures' positions (`[start, end)`): a picture's tokens see each
    /// other both ways, past the window too.
    spans: &'a [(usize, usize)],
    /// Each head's ALiBi slope (empty without ALiBi): the score of a key gains
    /// the slope times the key's position, times `scale`.
    alibi: &'a [f32],
}

/// Each picture's span of a pass's ids (`[start, end)`) and its tokens.
type Pictures<'a> = (&'a [(usize, usize)], &'a [picture::Seen]);

/// `x` rounded to the nearest bfloat16 (ties to even).
fn to_bf16(x: f32) -> f32 {
    let b = x.to_bits();
    f32::from_bits((b + 0x7fff + ((b >> 16) & 1)) & 0xffff_0000)
}

/// ALiBi's slope for each head, as BLOOM and Falcon make them: a geometric
/// series from 2^(-8/n) for the largest power of two n within the heads, and
/// the odd powers of the next series' ratio for the heads past it, each
/// rounded to bfloat16 as transformers keeps them.
fn alibi_slopes(heads: usize) -> Vec<f32> {
    let n = 1usize << heads.max(1).ilog2();
    let ratio = |n: usize| 2f64.powf(-8.0 / n as f64);
    let mut s: Vec<f32> = (1..=n).map(|i| ratio(n).powi(i as i32) as f32).collect();
    s.extend((0..(heads - n).min(n)).map(|i| ratio(2 * n).powi(2 * i as i32 + 1) as f32));
    s.into_iter().map(to_bf16).collect()
}
/// Attention of query `c` (new position `c / heads`, head `c % heads`) over
/// the cached keys and values it may see, into `out` (one head wide).
fn attend(c: usize, out: &mut [f32], q: &[f32], kc: &[f32], vc: &[f32], a: Heads) {
    let (i, h) = (c / a.heads, c % a.heads);
    let base = (h / a.group) * a.cap;
    let pos = a.past + i;
    let mut start = a.window.map_or(0, |w| (pos + 1).saturating_sub(w));
    let mut end = pos + 1;
    if let Some(&(lo, hi)) = a.spans.iter().find(|&&(lo, hi)| (lo..hi).contains(&pos)) {
        (start, end) = (start.min(lo), end.max(hi));
    }
    let qh = &q[c * a.hd..(c + 1) * a.hd];
    let hd = a.hd;
    SCORES.with(|s| {
        let mut s = s.borrow_mut();
        let sc = fit(&mut s, end - start);
        let mut m = f32::NEG_INFINITY;
        for (j, v) in sc.iter_mut().enumerate() {
            let at = (base + start + j) * hd;
            *v = dot(qh, &kc[at..at + hd]) * a.scale;
            if let Some(&slope) = a.alibi.get(h) {
                // transformers keeps slope times position in bfloat16
                *v += to_bf16(slope * (start + j) as f32) * a.scale;
            }
            if a.softcap != 0.0 {
                *v = a.softcap * (*v / a.softcap).tanh();
            }
            m = m.max(*v);
        }
        let mut sum = 0.0f32;
        for v in sc.iter_mut() {
            *v = (*v - m).exp();
            sum += *v;
        }
        out.fill(0.0);
        for (j, &p) in sc.iter().enumerate() {
            let p = p / sum;
            let at = (base + start + j) * hd;
            for (o, &x) in out.iter_mut().zip(&vc[at..at + hd]) {
                *o += p * x;
            }
        }
    });
}

impl Decoder {
    /// A cache with room for `cap` positions, all of it allocated now.
    ///
    /// Dynamic scaling stretches the rotation for the cache's whole length
    /// here, once. transformers instead stretches it at each forward pass for
    /// the length so far, so token by token each key keeps the rotation of the
    /// length at its own step; that costs a table per token and leaves the
    /// cache rotated inconsistently. Here every position of a cache of `cap`
    /// gets what transformers gives a single pass over `cap` positions, which
    /// is the same when the sequence fills the cache.
    pub fn new_cache(&self, cap: usize) -> DecoderCache {
        let rope = match self.cfg.rope.scaling {
            RopeScaling::Dynamic { original_context, .. } if cap > original_context => Some(RopeTables::new(self.cfg.rope.inv_freq_for(cap), self.rope.scale, cap.min(ROPE_TABLE))),
            _ => None,
        };
        if self.on_gpu() {
            let (gk, gv) = gpu::cache(self, cap);
            let grope = rope.as_ref().map(gpu::rope_tables);
            return DecoderCache { k: Vec::new(), v: Vec::new(), len: 0, cap, s: Scratch::default(), gk, gv, rope, grope, ssm: Vec::new(), rwkv: Vec::new(), shift: 0 };
        }
        if let Some(att) = self.cfg.rwkv {
            let rwkv = (0..self.layers.len()).map(|_| rwkv::RwkvState::new(self.cfg.dim, att)).collect();
            return DecoderCache { k: Vec::new(), v: Vec::new(), len: 0, cap, s: Scratch::default(), gk: Vec::new(), gv: Vec::new(), rope, grope: None, ssm: Vec::new(), rwkv, shift: 0 };
        }
        if let Some(s) = &self.cfg.ssm {
            let ssm = (0..self.layers.len()).map(|_| ssm::SsmState::new(s)).collect();
            return DecoderCache { k: Vec::new(), v: Vec::new(), len: 0, cap, s: Scratch::default(), gk: Vec::new(), gv: Vec::new(), rope, grope: None, ssm, rwkv: Vec::new(), shift: 0 };
        }
        // latent attention keeps one latent and one rotated key part a position, in `k`
        let (ksize, vsize) = match &self.cfg.mla {
            Some(m) => (cap * (m.kv_lora + m.rope), 0),
            None => (self.cfg.kv_heads * cap * self.cfg.head_dim, self.cfg.kv_heads * cap * self.cfg.head_dim),
        };
        let layers = self.layers.len();
        DecoderCache { k: (0..layers).map(|_| vec![0.0; ksize]).collect(), v: (0..layers).map(|_| vec![0.0; vsize]).collect(), len: 0, cap, s: Scratch::default(), gk: Vec::new(), gv: Vec::new(), rope, grope: None, ssm: Vec::new(), rwkv: Vec::new(), shift: 0 }
    }

    /// Which rotation positions up to `end` (exclusive) get: the cache's own
    /// (dynamic scaling), LongRoPE's long one past the trained length, or the
    /// model's. New positions take the one of the length they reach, while the
    /// keys already cached keep theirs, as transformers does.
    pub(super) fn rope_for<'a>(&'a self, own: Option<&'a RopeTables>, end: usize) -> (&'a RopeTables, RopeChoice) {
        if let Some(r) = own {
            return (r, RopeChoice::Cache);
        }
        match (&self.rope_long, self.cfg.rope.stretches_past()) {
            (Some(r), Some(old)) if end > old => (r, RopeChoice::Long),
            _ => (&self.rope, RopeChoice::Model),
        }
    }

    /// The adapter in use, if any.
    pub fn lora(&self) -> Option<Arc<lora::Lora>> {
        self.in_use().map(|u| u.lora.clone())
    }

    fn in_use(&self) -> Option<Arc<InUse>> {
        self.lora.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Adds an adapter to the projections (or takes it away with `None`), on
    /// the CPU or the GPU, wherever the model is.
    pub fn set_lora(&self, l: Option<lora::Lora>) -> Result<()> {
        if let Some(l) = &l
            && (l.layers.len() != self.cfg.layers || l.experts.len() != self.cfg.layers)
        {
            bail!("the adapter has {} blocks, the model {}", l.layers.len(), self.cfg.layers);
        }
        let used = l.map(|l| {
            let kv_b = self.layers.iter().zip(&l.layers).map(|(layer, ad)| match (&layer.mla, &ad[lora::KV_B]) {
                (Some(w), Some(p)) => {
                    let (r, cols) = (p.rank(), p.inputs);
                    let mut m = w.kv_b.clone();
                    for (o, row) in m.chunks_exact_mut(cols).enumerate() {
                        for k in 0..r {
                            let b = l.scale * p.b[o * r + k];
                            row.iter_mut().zip(&p.a[k * cols..(k + 1) * cols]).for_each(|(x, &a)| *x += b * a);
                        }
                    }
                    Some(m)
                }
                _ => None,
            });
            Arc::new(InUse { kv_b: kv_b.collect(), lora: Arc::new(l), gpu: std::sync::OnceLock::new() })
        });
        *self.lora.write().unwrap_or_else(|e| e.into_inner()) = used;
        Ok(())
    }

    fn gpu_weights(&self) -> Option<Arc<gpu::GpuWeights>> {
        self.gpu.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Whether inference runs on the GPU (the weights were moved there).
    pub fn on_gpu(&self) -> bool {
        self.gpu.read().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// Moves inference to `d`. The GPU gets a copy of every weight, made
    /// once here (f32 as f32, the kinds the GPU unpacks as stored); the CPU
    /// copy stays, so moving back frees only the GPU one. Without a GPU adapter
    /// the model stays on the CPU, as tensors do. Kinds of weights without a
    /// GPU kernel are refused for the GPU and stay on the CPU.
    pub fn to_device(&self, d: Device) -> Result<()> {
        if d != Device::Gpu {
            *self.gpu.write().unwrap_or_else(|e| e.into_inner()) = None;
            if let Some(v) = &self.vision {
                v.to_device(false)?;
            }
            return Ok(());
        }
        if let Some(why) = gpu::refusal(self) {
            bail!("{why}");
        }
        if !crate::gpu::available() || self.on_gpu() {
            return Ok(());
        }
        let w = gpu::upload_weights(self)?;
        // the picture part goes with it
        if let Some(v) = &self.vision {
            v.to_device(true)?;
        }
        *self.gpu.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(w));
        Ok(())
    }

    /// Runs `ids` (the positions after those in `cache`) through the model and
    /// keeps their keys and values. Returns the scores over the vocabulary of
    /// every new position (`all`) or of the last one.
    pub fn infer(&self, ids: &[u32], cache: &mut DecoderCache, all: bool) -> Result<Vec<f32>> {
        if all {
            self.infer_once(ids, cache, true, None)
        } else {
            self.prefill(ids, cache, PREFILL_CHUNK)
        }
    }

    /// The scores after `ids`, which go through `chunk` positions at a time:
    /// one pass holds a few rows of the feed-forward width for every position
    /// it takes, so a long prompt in one pass fills a small GPU.
    fn prefill(&self, ids: &[u32], cache: &mut DecoderCache, chunk: usize) -> Result<Vec<f32>> {
        if ids.len() <= chunk || cache.len + ids.len() > cache.cap {
            // one pass, or refused whole as one pass would be
            return self.infer_once(ids, cache, false, None);
        }
        let mut last = Vec::new();
        for part in ids.chunks(chunk.max(1)) {
            last = self.infer_once(part, cache, false, None)?;
        }
        Ok(last)
    }

    /// Like [`Decoder::infer`] with pictures: `pictures` holds each picture
    /// as the language model takes it ([`picture::Vision::see`]), in order,
    /// for the runs of the picture token in `ids`, which go through in one
    /// pass so that a picture's tokens see each other.
    pub fn infer_pictures(&self, ids: &[u32], pictures: &[picture::Seen], cache: &mut DecoderCache, all: bool) -> Result<Vec<f32>> {
        let Some(v) = &self.vision else { bail!("this model cannot see pictures") };
        let tok = v.cfg.image_token;
        if let Some(p) = pictures.iter().find(|p| p.tokens.len() != p.grid.0 * p.grid.1 * self.cfg.dim) {
            bail!("a picture of {} values is not {}×{} tokens of {}", p.tokens.len(), p.grid.0, p.grid.1, self.cfg.dim);
        }
        let mut spans = Vec::new();
        let mut runs = Vec::new();
        let mut i = 0;
        let mut next = pictures.iter();
        while i < ids.len() {
            if ids[i] != tok {
                i += 1;
                continue;
            }
            // pictures side by side are one run of the token, cut at each picture's size
            let lo = i;
            while i < ids.len() && ids[i] == tok {
                i += 1;
            }
            runs.push(i - lo);
            let mut at = lo;
            while at < i {
                let n = next.next().map_or(i - at, |p| p.grid.0 * p.grid.1);
                spans.push((at, (at + n).min(i)));
                at += n;
            }
        }
        let fits = spans.len() == pictures.len() && spans.iter().zip(pictures).all(|(&(lo, hi), p)| hi - lo == p.grid.0 * p.grid.1);
        if !fits {
            let want: Vec<usize> = pictures.iter().map(|p| p.grid.0 * p.grid.1).collect();
            bail!("the prompt's picture tokens come in runs of {runs:?}, which {} pictures of {want:?} tokens do not fill", pictures.len());
        }
        self.infer_once(ids, cache, all, Some((&spans, pictures)))
    }
    /// The spans of the pass's pictures (positions in the cache) whose
    /// tokens see each other both ways (Gemma 3's; LLaVA's and Qwen2-VL's see
    /// only the ones before).
    fn both_ways(&self, past: usize, pictures: Option<Pictures>) -> Vec<(usize, usize)> {
        match pictures {
            Some((sp, _)) if self.vision.as_ref().is_some_and(|v| v.cfg.both_ways()) => sp.iter().map(|&(lo, hi)| (past + lo, past + hi)).collect(),
            _ => Vec::new(),
        }
    }

    /// Qwen2-VL's rotation of `t` new positions after `past` (and the
    /// cache's `shift`): text goes on one position a token on all three
    /// axes; a picture's tokens take its time and their row and column; the
    /// text after a picture goes on past its longer side. The pairs of a head
    /// split into `sections` turn by time, row and column. Fills `cos` and
    /// `sin` (`t` rows of the rotation's pairs) and returns the shift after.
    #[allow(clippy::too_many_arguments)]
    fn mrope(&self, [s0, s1, _]: [usize; 3], past: usize, shift: i64, t: usize, pictures: Option<Pictures>, cos: &mut [f32], sin: &mut [f32]) -> i64 {
        let half = self.rope.inv_freq.len();
        let mut p = past as i64 + shift;
        let mut pos: Vec<[i64; 3]> = Vec::with_capacity(t);
        let mut i = 0;
        while i < t {
            let span = pictures.and_then(|(sp, pics)| sp.iter().zip(pics).find(|(r, _)| r.0 == i));
            if let Some((&(lo, hi), seen)) = span {
                // a picture's tokens row by row; the text after it goes on past its longer side
                let (rows, cols) = seen.grid;
                pos.extend((0..hi - lo).map(|k| [p, p + (k / cols) as i64, p + (k % cols) as i64]));
                p += rows.max(cols) as i64;
                i = hi;
            } else {
                pos.push([p; 3]);
                p += 1;
                i += 1;
            }
        }
        for (i, at) in pos.iter().enumerate() {
            for (j, &f) in self.rope.inv_freq.iter().enumerate() {
                let axis = if j < s0 { 0 } else if j < s0 + s1 { 1 } else { 2 };
                let a = at[axis] as f32 * f;
                (cos[i * half + j], sin[i * half + j]) = (a.cos() * self.rope.scale, a.sin() * self.rope.scale);
            }
        }
        p - (past + t) as i64
    }

    /// One pass; `pictures` puts each picture's tokens in its span of `ids`
    /// (positions within `ids`).
    fn infer_once(&self, ids: &[u32], cache: &mut DecoderCache, all: bool, pictures: Option<Pictures>) -> Result<Vec<f32>> {
        let c = &self.cfg;
        let (t, past) = (ids.len(), cache.len);
        if t == 0 || past + t > cache.cap {
            bail!("inference of {t} tokens after {past} with room for {}", cache.cap);
        }
        // a picture token may be past the vocabulary (llama.cpp's LLaVA has none of its own)
        let in_picture = |i: usize| pictures.is_some_and(|(sp, _)| sp.iter().any(|&(lo, hi)| (lo..hi).contains(&i)));
        if let Some((_, &id)) = ids.iter().enumerate().find(|&(i, &id)| id as usize >= c.vocab && !in_picture(i)) {
            bail!("token {id} is out of range for a vocabulary of {}", c.vocab);
        }
        if !cache.gk.is_empty() {
            let Some(w) = self.gpu_weights() else { bail!("the cache was made while the model was on the GPU; make a new one") };
            return Ok(gpu::infer(self, &w, ids, cache, all, pictures));
        }
        if c.rwkv.is_some() {
            return Ok(self.infer_rwkv(ids, cache, all));
        }
        if c.ssm.is_some() {
            return Ok(self.infer_ssm(ids, cache, all));
        }
        let (dim, hd) = (c.dim, c.head_dim);
        let (qd, kd) = (c.heads * hd, c.kv_heads * hd);
        let half = self.rope.inv_freq.len();
        let DecoderCache { k: kcache, v: vcache, cap, s, rope: own, shift, .. } = cache;
        let (r, _) = self.rope_for(own.as_ref(), past + t);
        let cap = *cap;

        let x = fit(&mut s.x, t * dim);
        for (i, (row, &id)) in x.chunks_exact_mut(dim).zip(ids).enumerate() {
            if in_picture(i) {
                continue;
            }
            self.embed.row_into(id as usize, row);
            if let Some(sc) = c.embed_scale {
                row.iter_mut().for_each(|v| *v *= sc);
            }
        }
        // a picture's tokens take the place of its ids' embeddings, unscaled
        if let Some((sp, pics)) = pictures {
            for (&(lo, hi), p) in sp.iter().zip(pics) {
                x[lo * dim..hi * dim].copy_from_slice(&p.tokens);
            }
        }
        let at_spans = self.both_ways(past, pictures);
        let spans = &at_spans[..];
        // the rotation of each new position: from the table, or made now past its end
        let (cos, sin): (&[f32], &[f32]) = if past + t <= r.rows() {
            (&r.cos[past * half..(past + t) * half], &r.sin[past * half..(past + t) * half])
        } else {
            r.fill(past, fit(&mut s.cos, t * half), fit(&mut s.sin, t * half));
            (&s.cos[..t * half], &s.sin[..t * half])
        };
        // Gemma 3's blocks with a window turn at their own speed
        let (cos_local, sin_local): (&[f32], &[f32]) = match &self.rope_local {
            None => (cos, sin),
            Some(r) if past + t <= r.rows() => (&r.cos[past * half..(past + t) * half], &r.sin[past * half..(past + t) * half]),
            Some(r) => {
                r.fill(past, fit(&mut s.cos_local, t * half), fit(&mut s.sin_local, t * half));
                (&s.cos_local[..t * half], &s.sin_local[..t * half])
            }
        };
        // Qwen2-VL: each new position's time, row and column, and its rotation from them
        let mut new_shift = *shift;
        let (cos, sin): (&[f32], &[f32]) = match c.mrope {
            None => (cos, sin),
            Some(sections) => {
                let (mc, ms) = (fit(&mut s.mcos, t * half), fit(&mut s.msin, t * half));
                new_shift = self.mrope(sections, past, *shift, t, pictures, mc, ms);
                (&s.mcos[..t * half], &s.msin[..t * half])
            }
        };
        let xn = fit(&mut s.xn, t * dim);
        let q = fit(&mut s.q, t * qd);
        let k = fit(&mut s.k, t * kd);
        let v = fit(&mut s.v, t * kd);
        let att = fit(&mut s.att, t * qd.max(c.mla.as_ref().map_or(0, |m| c.heads * m.v)));
        let o = fit(&mut s.o, t * dim);
        let side = fit(&mut s.side, if c.parallel { t * dim } else { 0 });
        let gate = fit(&mut s.gate, t * c.ffn);
        let up = fit(&mut s.up, if c.gated { t * c.ffn } else { 0 });
        let softcap = c.attn_softcap.unwrap_or(0.0);
        let slopes: Vec<f32> = if c.alibi { alibi_slopes(c.heads) } else { Vec::new() };
        let used = self.in_use();
        let lora = used.as_ref().map(|u| &*u.lora);
        for (li, l) in self.layers.iter().enumerate() {
            let heads = Heads { heads: c.heads, group: c.heads / c.kv_heads, hd, cap, past, window: c.window(li), scale: c.scale(), softcap, spans, alibi: &slopes };
            let (cos, sin) = if c.local_rope(li) { (cos_local, sin_local) } else { (cos, sin) };
            norm_rows(c, x, &l.attn_norm, l.attn_norm_b.as_deref(), xn);
            if let (Some(w), Some(m)) = (&l.mla, &c.mla) {
                let kv_b = used.as_ref().and_then(|u| u.kv_b[li].as_deref()).unwrap_or(&w.kv_b);
                let ad = |which: usize| lora.and_then(|l: &lora::Lora| l.layers[li][which].as_ref().map(|p| (p, l.scale)));
                let adapters = mla::Adapters { q: ad(0), q_a: ad(lora::Q_A), q_b: ad(lora::Q_B), kv_a: ad(lora::KV_A) };
                mla::attention(w, &l.q, c, m, xn, t, past, cos, sin, &mut kcache[li], &mut s.mla, q, att, kv_b, adapters);
            } else {
                l.q.matmul_t_into(xn, t, q);
                l.k.matmul_t_into(xn, t, k);
                l.v.matmul_t_into(xn, t, v);
                add_lora(lora, li, 0, xn, t, q, &mut s.lora_u);
                add_lora(lora, li, 1, xn, t, k, &mut s.lora_u);
                add_lora(lora, li, 2, xn, t, v, &mut s.lora_u);
                for (y, b) in [(&mut *q, &l.q_bias), (&mut *k, &l.k_bias), (&mut *v, &l.v_bias)] {
                    if let Some(b) = b {
                        add_rows(y, b);
                    }
                }
                if let (Some(qn), Some(kn)) = (&l.q_norm, &l.k_norm) {
                    rms_norm_in_place(q, qn, c.eps, c.norm_plus_one);
                    rms_norm_in_place(k, kn, c.eps, c.norm_plus_one);
                }
                for i in (0..t).filter(|_| !c.alibi) {
                    let (cs, sn) = (&cos[i * half..(i + 1) * half], &sin[i * half..(i + 1) * half]);
                    for head in q[i * qd..(i + 1) * qd].chunks_exact_mut(hd) {
                        rotate(head, cs, sn, c.rope.style);
                    }
                    for head in k[i * kd..(i + 1) * kd].chunks_exact_mut(hd) {
                        rotate(head, cs, sn, c.rope.style);
                    }
                }
                let (kc, vc) = (&mut kcache[li], &mut vcache[li]);
                for i in 0..t {
                    for h in 0..c.kv_heads {
                        let dst = (h * cap + past + i) * hd;
                        let src = i * kd + h * hd;
                        kc[dst..dst + hd].copy_from_slice(&k[src..src + hd]);
                        vc[dst..dst + hd].copy_from_slice(&v[src..src + hd]);
                    }
                }
                let (kc, vc, qr) = (&kc[..], &vc[..], &q[..]);
                if t * c.heads * (past + t) * hd >= PARALLEL_ATTENTION {
                    att.par_chunks_mut(hd).enumerate().for_each(|(ci, out)| attend(ci, out, qr, kc, vc, heads));
                } else {
                    att.chunks_mut(hd).enumerate().for_each(|(ci, out)| attend(ci, out, qr, kc, vc, heads));
                }
            }
            l.o.matmul_t_into(&att[..t * l.o.cols], t, o);
            add_lora(lora, li, 3, &att[..t * l.o.cols], t, o, &mut s.lora_u);
            if let Some(b) = &l.o_bias {
                add_rows(o, b);
            }
            if let Some(w) = &l.post_attn_norm {
                rms_norm_in_place(o, w, c.eps, c.norm_plus_one);
            }
            if c.parallel {
                // the feed-forward part reads the block's input too; both outputs join it at the end
                side.copy_from_slice(o);
            } else {
                x.iter_mut().zip(o.iter()).for_each(|(a, b)| *a += b);
            }

            norm_rows(c, x, &l.ffn_norm, l.ffn_norm_b.as_deref(), xn);
            if let Some(moe) = &l.moe {
                moe_forward(moe, c, xn, t, &mut s.moe, o, lora, li);
            } else if !c.gated {
                l.gate.matmul_t_into(xn, t, gate);
                add_lora(lora, li, 4, xn, t, gate, &mut s.lora_u);
                if let Some(b) = &l.gate_bias {
                    add_rows(gate, b);
                }
                activate_alone(c.act, gate);
                l.down.matmul_t_into(gate, t, o);
                add_lora(lora, li, 6, gate, t, o, &mut s.lora_u);
                if let Some(b) = &l.down_bias {
                    add_rows(o, b);
                }
            } else {
                l.gate.matmul_t_into(xn, t, gate);
                l.up.matmul_t_into(xn, t, up);
                add_lora(lora, li, 4, xn, t, gate, &mut s.lora_u);
                add_lora(lora, li, 5, xn, t, up, &mut s.lora_u);
                activate(c.act, gate, up);
                l.down.matmul_t_into(gate, t, o);
                add_lora(lora, li, 6, gate, t, o, &mut s.lora_u);
            }
            if let Some(w) = &l.post_ffn_norm {
                rms_norm_in_place(o, w, c.eps, c.norm_plus_one);
            }
            if c.parallel {
                x.iter_mut().zip(side.iter().zip(o.iter())).for_each(|(a, (at, f))| *a += at + f);
            } else {
                x.iter_mut().zip(o.iter()).for_each(|(a, b)| *a += b);
            }
        }
        cache.len += t;
        cache.shift = new_shift;
        let (rows, n) = if all { (&x[..], t) } else { (&x[(t - 1) * dim..], 1) };
        let xn = &mut xn[..n * dim];
        norm_rows(c, rows, &self.norm, self.norm_b.as_deref(), xn);
        let mut scores = self.head.as_ref().unwrap_or(&self.embed).matmul_t(xn, n);
        softcap_scores(&mut scores, c.final_softcap);
        Ok(scores)
    }

    /// [`Decoder::infer_once`] of a Mamba model: each block's norm and mixer,
    /// added back, carrying each block's state on in the cache.
    fn infer_ssm(&self, ids: &[u32], cache: &mut DecoderCache, all: bool) -> Vec<f32> {
        let c = &self.cfg;
        let (t, dim) = (ids.len(), c.dim);
        let Some(sc) = &c.ssm else { return Vec::new() };
        let fresh = cache.len == 0;
        let DecoderCache { s, ssm: states, .. } = cache;
        let x = fit(&mut s.x, t * dim);
        for (row, &id) in x.chunks_exact_mut(dim).zip(ids) {
            self.embed.row_into(id as usize, row);
        }
        let xn = fit(&mut s.xn, t * dim);
        let o = fit(&mut s.o, t * dim);
        for (l, st) in self.layers.iter().zip(states.iter_mut()) {
            let Some(w) = &l.ssm else { continue };
            norm_rows(c, x, &l.attn_norm, None, xn);
            ssm::forward(w, sc, c.eps, xn, t, st, fresh, &mut s.ssm, o);
            x.iter_mut().zip(o.iter()).for_each(|(a, b)| *a += b);
        }
        let (rows, n) = if all { (&x[..], t) } else { (&x[(t - 1) * dim..], 1) };
        let xn = &mut xn[..n * dim];
        norm_rows(c, rows, &self.norm, None, xn);
        let scores = self.head.as_ref().unwrap_or(&self.embed).matmul_t(xn, n);
        cache.len += t;
        scores
    }

    /// [`Decoder::infer_once`] of an RWKV model: each block's time and channel
    /// mixing, carrying each block's state on in the cache.
    fn infer_rwkv(&self, ids: &[u32], cache: &mut DecoderCache, all: bool) -> Vec<f32> {
        let c = &self.cfg;
        let (t, dim) = (ids.len(), c.dim);
        let fresh = cache.len == 0;
        let DecoderCache { s, rwkv: states, .. } = cache;
        let x = fit(&mut s.x, t * dim);
        for (row, &id) in x.chunks_exact_mut(dim).zip(ids) {
            self.embed.row_into(id as usize, row);
        }
        for (l, st) in self.layers.iter().zip(states.iter_mut()) {
            let Some(w) = &l.rwkv else { continue };
            rwkv::forward(w, c.eps, x, t, st, fresh, &mut s.rwkv);
        }
        let (rows, n) = if all { (&x[..], t) } else { (&x[(t - 1) * dim..], 1) };
        let xn = fit(&mut s.xn, n * dim);
        norm_rows(c, rows, &self.norm, self.norm_b.as_deref(), xn);
        let scores = self.head.as_ref().unwrap_or(&self.embed).matmul_t(xn, n);
        cache.len += t;
        scores
    }

    /// Scores (N, T, vocab) for token numbers (N, T), every position.
    pub fn logits(&self, ids: &Tensor) -> Result<Tensor> {
        let &[n, t] = ids.shape() else { bail!("a decoder takes token numbers (N, T), got {}", crate::tensor::fmt_shape(ids.shape())) };
        let mut out = Vec::with_capacity(n * t * self.cfg.vocab);
        if t > 0 {
            let mut cache = self.new_cache(t);
            for r in 0..n {
                cache.clear();
                let seq = super::to_ids(&ids.data()[r * t..(r + 1) * t])?;
                out.extend(self.infer(&seq, &mut cache, true)?);
            }
        }
        Tensor::new(&[n, t, self.cfg.vocab], out)
    }

    /// Number of weights (whatever type they are stored in).
    pub fn params(&self) -> usize {
        let m = |x: &Matrix| x.rows * x.cols;
        let v = |x: &Option<Vec<f32>>| x.as_ref().map_or(0, Vec::len);
        let mut n = m(&self.embed) + self.norm.len() + v(&self.norm_b) + self.head.as_ref().map_or(0, m);
        for l in &self.layers {
            n += [&l.q, &l.k, &l.v, &l.o, &l.gate, &l.up, &l.down].into_iter().map(m).sum::<usize>();
            n += l.attn_norm.len() + v(&l.attn_norm_b);
            // Falcon 7B's one norm, copied for the feed-forward side, counts once
            if !(self.cfg.parallel && l.ffn_norm == l.attn_norm && l.ffn_norm_b == l.attn_norm_b) {
                n += l.ffn_norm.len() + v(&l.ffn_norm_b);
            }
            n += [&l.q_bias, &l.k_bias, &l.v_bias, &l.o_bias, &l.q_norm, &l.k_norm, &l.post_attn_norm, &l.post_ffn_norm].into_iter().map(v).sum::<usize>();
            n += l.moe.as_ref().map_or(0, |e| e.matrices().map(m).sum::<usize>() + e.bias.as_ref().map_or(0, Vec::len));
            n += l.mla.as_ref().map_or(0, mla::MlaWeights::params);
            n += l.ssm.as_ref().map_or(0, ssm::SsmWeights::params);
            n += l.rwkv.as_ref().map_or(0, rwkv::RwkvWeights::params);
        }
        n
    }

    /// Bytes the weights take in memory.
    pub fn bytes(&self) -> usize {
        let f = |x: &Option<Vec<f32>>| x.as_ref().map_or(0, |v| v.len() * 4);
        let mut n = self.embed.bytes() + self.norm.len() * 4 + f(&self.norm_b) + self.head.as_ref().map_or(0, Matrix::bytes);
        for l in &self.layers {
            n += [&l.q, &l.k, &l.v, &l.o, &l.gate, &l.up, &l.down].into_iter().map(Matrix::bytes).sum::<usize>();
            n += (l.attn_norm.len() + l.ffn_norm.len()) * 4 + f(&l.attn_norm_b) + f(&l.ffn_norm_b);
            n += [&l.q_bias, &l.k_bias, &l.v_bias, &l.o_bias, &l.q_norm, &l.k_norm, &l.post_attn_norm, &l.post_ffn_norm].into_iter().map(f).sum::<usize>();
            n += l.moe.as_ref().map_or(0, |e| e.matrices().map(Matrix::bytes).sum::<usize>() + e.bias.as_ref().map_or(0, |b| b.len() * 4));
            n += l.mla.as_ref().map_or(0, mla::MlaWeights::bytes);
            n += l.ssm.as_ref().map_or(0, ssm::SsmWeights::bytes);
            n += l.rwkv.as_ref().map_or(0, rwkv::RwkvWeights::bytes);
        }
        n
    }

    /// The type most of the weights are stored in (that of the first block's projections).
    pub fn kind_name(&self) -> &'static str {
        self.layers.first().map_or(self.embed.kind_name(), |l| match (&l.ssm, &l.rwkv) {
            (Some(w), _) => w.in_proj.kind_name(),
            (_, Some(w)) => w.key.kind_name(),
            _ => l.q.kind_name(),
        })
    }

    /// The layer's name in a model summary: `Decoder(llama, 2 layers, f32)`.
    pub fn name(&self) -> String {
        format!("Decoder({}, {} layers, {})", self.cfg.arch, self.cfg.layers, self.kind_name())
    }

    /// One line about the model, for `LLM_Info$`.
    pub fn summary(&self) -> String {
        let c = &self.cfg;
        if c.rwkv.is_some() {
            return format!("{}: {} params, {:.1} MB, vocab {}, width {}, feed-forward {}", self.name(), self.params(), self.bytes() as f64 / 1e6, c.vocab, c.dim, c.ffn);
        }
        if let Some(s) = &c.ssm {
            let what = if s.v2() { format!("{} heads", s.heads) } else { format!("{} channels", s.inner) };
            return format!("{}: {} params, {:.1} MB, vocab {}, width {}, state {} of {what}", self.name(), self.params(), self.bytes() as f64 / 1e6, c.vocab, c.dim, s.state);
        }
        format!(
            "{}: {} params, {:.1} MB, vocab {}, width {}, {} heads ({} key/value), context {}",
            self.name(),
            self.params(),
            self.bytes() as f64 / 1e6,
            c.vocab,
            c.dim,
            c.heads,
            c.kv_heads,
            c.context
        ) + if self.text_only { ", text only" } else { "" } + if self.vision.is_some() { ", sees pictures" } else { "" }
    }
}

impl std::fmt::Debug for Decoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name())
    }
}

/// A decoder as the only layer of a model, so the model handles of `nn`
/// (`NN_Forward`, `NN_Summary`, ...) work on it.
pub fn model(d: Decoder) -> nn::Model {
    let mut m = nn::Model::new();
    m.add(nn::Layer::Decoder(Arc::new(d)));
    m.training = false;
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    pub(crate) const FAMILIES: [&str; 11] = ["llama", "mistral", "qwen2", "qwen3", "gemma", "gemma2", "gemma3", "phi3", "falcon", "falcon_new", "falcon_seq"];

    fn dir(fam: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/llm").join(format!("tiny_{fam}"))
    }

    fn parity(fam: &str) -> HashMap<String, Tensor> {
        crate::io::load_safetensors(&dir(fam).join("parity.safetensors")).unwrap().into_iter().collect()
    }

    fn max_diff(a: &[f32], b: &[f32]) -> f32 {
        assert_eq!(a.len(), b.len());
        a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
    }

    /// The prompt's first four positions at once, then one token at a time.
    fn cached(d: &Decoder, seq: &[u32]) -> Vec<f32> {
        let mut cache = d.new_cache(d.cfg.context);
        let mut rows = d.infer(&seq[..4], &mut cache, true).unwrap();
        for &t in &seq[4..] {
            rows.extend(d.infer(&[t], &mut cache, false).unwrap());
        }
        rows
    }

    #[test]
    fn every_family_matches_transformers() {
        for fam in FAMILIES {
            let p = parity(fam);
            let d = Decoder::from_hf(&dir(fam), None).unwrap_or_else(|e| panic!("{fam}: {e}"));
            // the Falcon fixtures are three shapes of one family
            assert_eq!(d.cfg.arch, fam.split('_').next().unwrap());
            let got = d.logits(&p["batch"]).unwrap();
            assert_eq!(got.shape(), p["batch_logits"].shape(), "{fam}");
            let diff = max_diff(got.data(), p["batch_logits"].data());
            assert!(diff <= 1e-4, "{fam}: batch logits differ by {diff}");
            let seq = super::super::to_ids(p["ids"].data()).unwrap();
            let diff = max_diff(&cached(&d, &seq), p["logits"].data());
            assert!(diff <= 1e-4, "{fam}: cached logits differ by {diff}");
        }
    }

    #[test]
    fn a_prompt_in_pieces_scores_as_one_pass() {
        for fam in FAMILIES {
            let p = parity(fam);
            let d = Decoder::from_hf(&dir(fam), None).unwrap();
            let seq = super::super::to_ids(p["ids"].data()).unwrap();
            let last = &p["logits"].data()[(seq.len() - 1) * d.cfg.vocab..];
            let mut cache = d.new_cache(d.cfg.context);
            let diff = max_diff(&d.prefill(&seq, &mut cache, 3).unwrap(), last);
            assert!(diff <= 1e-4, "{fam}: scores after a prompt in pieces differ by {diff}");
            assert_eq!(cache.len, seq.len());
            // the next token goes on from the cache the pieces filled
            assert!(d.infer(&[1], &mut cache, false).is_ok());
        }
    }

    #[test]
    fn sliding_window_is_applied() {
        let p = parity("mistral");
        let mut d = Decoder::from_hf(&dir("mistral"), None).unwrap();
        assert_eq!(d.cfg.sliding_window, Some(6));
        let seq = super::super::to_ids(p["ids"].data()).unwrap();
        assert_eq!(seq.len(), 12, "longer than the window, or the test proves nothing");
        let ids = Tensor::new(&[1, 12], p["ids"].data().to_vec()).unwrap();
        let diff = max_diff(d.logits(&ids).unwrap().data(), p["logits"].data());
        assert!(diff <= 1e-4, "windowed logits differ by {diff}");
        d.cfg.sliding_window = None;
        let diff = max_diff(d.logits(&ids).unwrap().data(), p["logits"].data());
        assert!(diff > 1e-3, "without the window the logits should change, they differ by only {diff}");
    }

    #[test]
    fn q8_0_load_stays_close() {
        let p = parity("llama");
        let exact = Decoder::from_hf(&dir("llama"), None).unwrap();
        let q = Decoder::from_hf(&dir("llama"), Some(WKind::Q8_0)).unwrap();
        assert_eq!(q.kind_name(), "q8_0");
        assert_eq!(q.params(), exact.params());
        assert!(q.bytes() < exact.bytes() * 2 / 3, "{} bytes against {}", q.bytes(), exact.bytes());
        let got = q.logits(&p["batch"]).unwrap();
        // the same weights through gguf-py's Q8_0: the quantization itself is exact
        let diff = max_diff(got.data(), p["q8_0_batch_logits"].data());
        assert!(diff <= 1e-4, "q8_0 logits differ from gguf-py's Q8_0 by {diff}");
        // and stays near the f32 model; these random weights are large (logits up
        // to about 6), so Q8_0 moves them by up to ~0.37, as it does in gguf-py
        let diff = max_diff(got.data(), p["batch_logits"].data());
        assert!(diff <= 0.5, "q8_0 logits differ from the f32 ones by {diff}");
        assert!(Decoder::from_hf(&dir("llama"), Some(WKind::Q4K)).is_err());
    }

    #[test]
    fn decoder_is_a_model_layer() {
        let p = parity("llama");
        let m = model(Decoder::from_hf(&dir("llama"), None).unwrap());
        let mut g = crate::autograd::Graph::new();
        let x = g.leaf(p["batch"].clone(), false);
        let y = m.forward_mode(&mut g, x, false).unwrap();
        assert_eq!(g.value(y).unwrap().shape(), &[2, 7, 101]);
        let diff = max_diff(g.value(y).unwrap().data(), p["batch_logits"].data());
        assert!(diff <= 1e-4, "{diff}");
        assert!(m.summary(&g).contains("Decoder(llama"), "{}", m.summary(&g));
        let nn::Layer::Decoder(d) = &m.layers[0] else { unreachable!() };
        assert!(d.summary().starts_with("Decoder(llama, 2 layers, f32)"), "{}", d.summary());
        assert_eq!(m.param_count(&g), d.params());
        let e = m.check_trainable().unwrap_err();
        assert!(e.0.contains("cannot be trained"), "{e}");
    }

    #[test]
    fn broken_folders_are_errors() {
        let tmp = std::env::temp_dir().join(format!("qbml-decoder-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        // a mixture of experts over dense weights names the router it lacks
        let mut cfg: Value = serde_json::from_str(&std::fs::read_to_string(dir("llama").join("config.json")).unwrap()).unwrap();
        cfg["model_type"] = "mixtral".into();
        cfg["num_local_experts"] = 4.into();
        cfg["num_experts_per_tok"] = 2.into();
        std::fs::write(tmp.join("config.json"), cfg.to_string()).unwrap();
        std::fs::copy(dir("llama").join("model.safetensors"), tmp.join("model.safetensors")).unwrap();
        let moe = Decoder::from_hf(&tmp, None).unwrap_err();
        // more experts used per token than there are
        cfg["num_experts_per_tok"] = 5.into();
        std::fs::write(tmp.join("config.json"), cfg.to_string()).unwrap();
        let too_many = Decoder::from_hf(&tmp, None).unwrap_err();
        // a tensor missing from the file is named
        cfg["model_type"] = "llama".into();
        cfg["num_hidden_layers"] = 3.into();
        std::fs::write(tmp.join("config.json"), cfg.to_string()).unwrap();
        std::fs::copy(dir("llama").join("model.safetensors"), tmp.join("model.safetensors")).unwrap();
        let missing = Decoder::from_hf(&tmp, None).unwrap_err();
        let _ = std::fs::remove_dir_all(&tmp);
        assert!(moe.0.contains("model.layers.0.block_sparse_moe.gate.weight"), "{moe}");
        assert!(too_many.0.contains("5 of 4 experts"), "{too_many}");
        assert!(missing.0.contains("model.layers.2."), "{missing}");
    }

    /// Logits of a prompt of 4 then one token at a time, in a cache with room
    /// for exactly the sequence.
    fn stepped(d: &Decoder, seq: &[u32], cache: &mut DecoderCache) -> Vec<f32> {
        let mut rows = d.infer(&seq[..4], cache, true).unwrap();
        for &t in &seq[4..] {
            rows.extend(d.infer(&[t], cache, false).unwrap());
        }
        rows
    }

    #[test]
    fn rope_scaling_matches_transformers() {
        for kind in ["linear", "dynamic", "yarn", "longrope"] {
            let fam = format!("llama_rope_{kind}");
            let p = parity(&fam);
            let seq = super::super::to_ids(p["ids"].data()).unwrap();
            assert_eq!(seq.len(), 40, "past the trained 16 positions, or the test proves nothing");
            let ids = Tensor::new(&[1, seq.len()], p["ids"].data().to_vec()).unwrap();
            let mut models = vec![("hf", Decoder::from_hf(&dir(&fam), None).unwrap_or_else(|e| panic!("{kind}: {e}")))];
            if matches!(kind, "linear" | "yarn") {
                let g = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/llm/gguf/tiny_llama_rope_{kind}.gguf"));
                models.push(("gguf", Decoder::from_gguf(&g).unwrap_or_else(|e| panic!("{kind} gguf: {e}"))));
            }
            // transformers' own token-by-token run of dynamic scaling gives each new
            // token a base from its own length while older keys keep theirs; here
            // every key is rotated for the whole cache (see `stretch`), which is
            // what transformers' one pass over the whole sequence gives
            let stepped_want = if kind == "dynamic" { p["logits"].data() } else { p["cached_logits"].data() };
            for (what, d) in &models {
                let diff = max_diff(d.logits(&ids).unwrap().data(), p["logits"].data());
                assert!(diff <= 1e-4, "{kind} {what}: one-shot logits differ by {diff}");
                let diff = max_diff(d.logits(&p["batch"]).unwrap().data(), p["batch_logits"].data());
                assert!(diff <= 1e-4, "{kind} {what}: batch logits differ by {diff}");
                let mut cache = d.new_cache(seq.len());
                let diff = max_diff(&stepped(d, &seq, &mut cache), stepped_want);
                assert!(diff <= 1e-4, "{kind} {what}: token-by-token logits differ by {diff}");
                // the same cache again, cleared: a short start is unscaled once more
                cache.clear();
                let diff = max_diff(&stepped(d, &seq, &mut cache), stepped_want);
                assert!(diff <= 1e-4, "{kind} {what}: token-by-token logits in a reused cache differ by {diff}");
            }
        }
    }

    /// YaRN on a real model against transformers. It needs the folder
    /// `make_fixtures.py real_yarn` writes (the whole model, so not in the
    /// repository) named by QBNEX_REAL_YARN:
    /// `cargo test -p qb-ml --release --lib real_model_with_yarn -- --ignored`.
    #[test]
    #[ignore]
    fn real_model_with_yarn_matches_transformers() {
        let dir = PathBuf::from(std::env::var("QBNEX_REAL_YARN").expect("QBNEX_REAL_YARN names the folder make_fixtures.py real_yarn writes"));
        let d = Decoder::from_hf(&dir, None).unwrap();
        assert!(matches!(d.cfg.rope.scaling, RopeScaling::Yarn { original_context: 32, .. }), "{:?}", d.cfg.rope.scaling);
        let p: HashMap<String, Tensor> = crate::io::load_safetensors(&dir.join("parity.safetensors")).unwrap().into_iter().collect();
        let seq = super::super::to_ids(p["ids"].data()).unwrap();
        assert!(seq.len() > 32, "past the trained 32 positions, or the test proves nothing");
        let want = p["logits"].data();
        let top = want.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        let vocab = d.cfg.vocab;
        let best = |rows: &[f32]| rows.chunks(vocab).map(|r| r.iter().enumerate().fold((0, f32::MIN), |b, (i, &v)| if v > b.1 { (i, v) } else { b }).0).collect::<Vec<_>>();
        let ids = Tensor::new(&[1, seq.len()], p["ids"].data().to_vec()).unwrap();
        let mut cache = d.new_cache(seq.len());
        for (what, got) in [("one pass", d.logits(&ids).unwrap().data().to_vec()), ("token by token", stepped(&d, &seq, &mut cache))] {
            let diff = max_diff(&got, want);
            eprintln!("{what}: logits up to {top:.1} differ by {diff:.2e}");
            assert!(diff <= 2e-3 * top, "{what}: logits differ by {diff}");
            assert_eq!(best(&got), best(want), "{what}: the most likely tokens differ");
        }
    }

    /// How long loading and generating take on the tiny models: the time the
    /// code itself costs, as the weights are next to nothing.
    fn mixtral_gguf() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/llm/gguf/tiny_mixtral_f32.gguf")
    }

    #[test]
    fn mixtral_matches_transformers() {
        let p = parity("mixtral");
        let seq = super::super::to_ids(p["ids"].data()).unwrap();
        let ids = Tensor::new(&[1, seq.len()], p["ids"].data().to_vec()).unwrap();
        let hf = Decoder::from_hf(&dir("mixtral"), None).unwrap_or_else(|e| panic!("{e}"));
        let gg = Decoder::from_gguf(&mixtral_gguf()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(hf.cfg.experts, Some((4, 2)));
        assert_eq!(gg.cfg.experts, Some((4, 2)));
        assert_eq!(hf.params(), gg.params());
        for (what, d) in [("hf", &hf), ("gguf", &gg)] {
            let got = d.logits(&p["batch"]).unwrap();
            assert_eq!(got.shape(), p["batch_logits"].shape(), "{what}");
            let diff = max_diff(got.data(), p["batch_logits"].data());
            assert!(diff <= 1e-4, "{what}: batch logits differ by {diff}");
            let diff = max_diff(d.logits(&ids).unwrap().data(), p["logits"].data());
            assert!(diff <= 1e-4, "{what}: one-shot logits differ by {diff}");
            let diff = max_diff(&cached(d, &seq), p["logits"].data());
            assert!(diff <= 1e-4, "{what}: token-by-token logits differ by {diff}");
        }
    }

    #[test]
    fn falcon_gguf_matches_transformers() {
        for fam in ["falcon", "falcon_new"] {
            let p = parity(fam);
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/llm/gguf/tiny_{fam}_f32.gguf"));
            let gg = Decoder::from_gguf(&path).unwrap_or_else(|e| panic!("{fam}: {e}"));
            let hf = Decoder::from_hf(&dir(fam), None).unwrap();
            assert_eq!((gg.cfg.arch.as_str(), gg.cfg.kv_heads, gg.params()), ("falcon", hf.cfg.kv_heads, hf.params()), "{fam}");
            let diff = max_diff(gg.logits(&p["batch"]).unwrap().data(), p["batch_logits"].data());
            assert!(diff <= 1e-4, "{fam}: batch logits differ by {diff}");
            let seq = super::super::to_ids(p["ids"].data()).unwrap();
            let diff = max_diff(&cached(&gg, &seq), p["logits"].data());
            assert!(diff <= 1e-4, "{fam}: token-by-token logits differ by {diff}");
        }
    }

    /// Mamba 1, FalconMamba (B, C and the step sizes normed) and Mamba 2 (two
    /// groups, whose gated norm is per group as in the reference Mamba 2).
    const MAMBA: [&str; 3] = ["mamba", "falcon_mamba", "mamba2"];

    #[test]
    fn mamba_matches_transformers() {
        for fam in MAMBA {
            let d = Decoder::from_hf(&dir(fam), None).unwrap_or_else(|e| panic!("{fam}: {e}"));
            assert_eq!(d.cfg.arch, fam);
            assert_parity(&d, fam, fam);
            // a prompt in pieces carries the state from piece to piece
            let p = parity(fam);
            let seq = super::super::to_ids(p["ids"].data()).unwrap();
            let mut cache = d.new_cache(seq.len() + 1);
            let diff = max_diff(&d.prefill(&seq, &mut cache, 5).unwrap(), &p["logits"].data()[(seq.len() - 1) * d.cfg.vocab..]);
            assert!(diff <= 1e-4, "{fam}: a prompt in pieces differs by {diff}");
            // the state does not grow with the sequence
            assert!(cache.k.is_empty() && cache.ssm.len() == d.cfg.layers, "{fam}");
            assert!(d.summary().contains("state"), "{}", d.summary());
        }
    }

    #[test]
    fn mamba_gguf_matches_transformers() {
        for fam in MAMBA {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/llm/gguf/tiny_{fam}_f32.gguf"));
            let gg = Decoder::from_gguf(&path).unwrap_or_else(|e| panic!("{fam}: {e}"));
            let hf = Decoder::from_hf(&dir(fam), None).unwrap();
            assert_eq!(gg.params(), hf.params(), "{fam}");
            assert_parity(&gg, fam, &format!("{fam} gguf"));
        }
    }

    /// RWKV-4 against transformers (whose rescaling every two blocks changes
    /// only rounding): all at once, cached, in pieces that carry the state on,
    /// and transformers' greedy answer; on the CPU only and not trained.
    #[test]
    fn rwkv_matches_transformers() {
        let d = Decoder::from_hf(&dir("rwkv"), None).unwrap();
        assert_eq!((d.cfg.arch.as_str(), d.cfg.rwkv, d.cfg.ffn), ("rwkv", Some(24), 56));
        assert_parity(&d, "rwkv", "rwkv");
        let p = parity("rwkv");
        let seq = super::super::to_ids(p["ids"].data()).unwrap();
        let mut cache = d.new_cache(seq.len() + 8);
        let diff = max_diff(&d.prefill(&seq, &mut cache, 5).unwrap(), &p["logits"].data()[(seq.len() - 1) * d.cfg.vocab..]);
        assert!(diff <= 1e-4, "a prompt in pieces differs by {diff}");
        assert!(cache.k.is_empty() && cache.rwkv.len() == d.cfg.layers);
        // greedy from the cache, one token at a time
        let want = super::super::to_ids(p["greedy"].data()).unwrap();
        let mut scores = d.infer(&seq, &mut d.new_cache(want.len()), false).unwrap();
        let mut cache = d.new_cache(want.len());
        d.infer(&seq, &mut cache, false).unwrap();
        let mut got = seq.clone();
        while got.len() < want.len() {
            let next = scores.iter().enumerate().fold((0, f32::NEG_INFINITY), |b, (i, &s)| if s > b.1 { (i, s) } else { b }).0 as u32;
            got.push(next);
            scores = d.infer(&[next], &mut cache, false).unwrap();
        }
        assert_eq!(got, want);
        assert!(d.summary().contains("feed-forward 56"), "{}", d.summary());
        assert!(gpu::refusal(&d).is_some_and(|why| why.contains("CPU")));
        let e = lora::Lora::new(&d, 4, 8.0, &["q_proj".to_string()], 1).unwrap_err();
        assert!(e.0.contains("cannot be trained yet"), "{e}");
    }

    #[test]
    fn mamba_stays_on_the_cpu_and_is_not_trained() {
        let d = Decoder::from_hf(&dir("mamba"), None).unwrap();
        assert!(gpu::refusal(&d).is_some_and(|why| why.contains("CPU")));
        let e = lora::Lora::new(&d, 4, 8.0, &["q_proj".to_string()], 1).unwrap_err();
        assert!(e.0.contains("cannot be trained yet"), "{e}");
    }

    /// falcon-rw: ALiBi in place of the rotation, over six heads (two slopes
    /// past the largest power of two), and a bias on every projection; not
    /// trained yet.
    #[test]
    fn falcon_rw_matches_transformers() {
        let d = Decoder::from_hf(&dir("falcon_rw"), None).unwrap();
        assert!(d.cfg.alibi && d.cfg.bias == Bias::All && !d.cfg.parallel);
        assert_parity(&d, "falcon_rw", "falcon_rw");
        let s = alibi_slopes(6);
        let want = [0.25, 0.0625, 0.015625, 0.00390625, 0.5, 0.125];
        assert!(s.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-7), "{s:?}");
        assert!(gpu::refusal(&d).is_none());
        let e = lora::Lora::new(&d, 4, 8.0, &["query_key_value".to_string()], 1).unwrap_err();
        assert!(e.0.contains("cannot be trained yet"), "{e}");
    }
    #[test]
    fn mixtral_greedy_generation_matches_transformers() {
        let p = parity("mixtral");
        let want = super::super::to_ids(p["greedy"].data()).unwrap();
        let prompt = super::super::to_ids(p["ids"].data()).unwrap();
        let hf = Decoder::from_hf(&dir("mixtral"), None).unwrap();
        let gg = Decoder::from_gguf(&mixtral_gguf()).unwrap();
        for (what, d) in [("hf", &hf), ("gguf", &gg)] {
            let mut cache = d.new_cache(d.cfg.context);
            let mut scores = d.infer(&prompt, &mut cache, false).unwrap();
            let mut seq = prompt.clone();
            while seq.len() < want.len() {
                let next = super::super::sample(&scores, super::super::Sampling { temperature: 0.0, ..Default::default() }).unwrap();
                seq.push(next);
                scores = d.infer(&[next], &mut cache, false).unwrap();
            }
            assert_eq!(seq, want, "{what}");
        }
    }

    /// Logits of the parity batch and of the ids fed token by token, against transformers.
    fn assert_parity(d: &Decoder, fam: &str, what: &str) {
        let p = parity(fam);
        let got = d.logits(&p["batch"]).unwrap();
        let diff = max_diff(got.data(), p["batch_logits"].data());
        assert!(diff <= 1e-4, "{what}: batch logits differ by {diff}");
        let seq = super::super::to_ids(p["ids"].data()).unwrap();
        let diff = max_diff(&cached(d, &seq), p["logits"].data());
        assert!(diff <= 1e-4, "{what}: cached logits differ by {diff}");
    }

    #[test]
    fn gemma2_matches_transformers() {
        let d = Decoder::from_hf(&dir("gemma2"), None).unwrap();
        assert!(d.cfg.sandwich && d.cfg.attn_softcap == Some(2.0) && d.cfg.final_softcap == Some(3.0));
        assert_eq!(d.cfg.local_layers, [true, false, true, false]);
        assert_eq!((d.cfg.window(0), d.cfg.window(1)), (Some(4), None));
        assert_eq!(d.cfg.scale(), 8f32.powf(-0.5));
        assert_parity(&d, "gemma2", "gemma2");
        // the prompt is longer than the window, so a block that ignored it would differ
        let mut all = Decoder::from_hf(&dir("gemma2"), None).unwrap();
        all.cfg.local_layers = vec![false; 4];
        let p = parity("gemma2");
        assert!(max_diff(all.logits(&p["batch"]).unwrap().data(), p["batch_logits"].data()) > 1e-3);
        let g = Decoder::from_gguf(&dir("gemma2").with_file_name("gguf").join("tiny_gemma2_f32.gguf")).unwrap();
        assert_eq!((g.cfg.local_layers.as_slice(), g.cfg.attn_softcap), (d.cfg.local_layers.as_slice(), Some(2.0)));
        assert_parity(&g, "gemma2", "gemma2 gguf");
    }

    #[test]
    fn gemma3_matches_transformers() {
        let d = Decoder::from_hf(&dir("gemma3"), None).unwrap();
        assert!(d.cfg.sandwich && d.cfg.qk_norm && d.cfg.attn_softcap.is_none());
        assert_eq!(d.cfg.local_layers, [true, true, true, true, true, false]);
        assert_eq!(d.cfg.rope_local.as_ref().map(|r| r.theta), Some(10000.0));
        assert_eq!((d.cfg.rope.theta, &d.cfg.rope.scaling), (1_000_000.0, &RopeScaling::Linear { factor: 2.0 }));
        assert_parity(&d, "gemma3", "gemma3");
        let g = Decoder::from_gguf(&dir("gemma3").with_file_name("gguf").join("tiny_gemma3_f32.gguf")).unwrap();
        assert_eq!(g.cfg.local_layers, d.cfg.local_layers);
        assert_parity(&g, "gemma3", "gemma3 gguf");
    }

    #[test]
    fn gemma3_sees_pictures_as_transformers_does() {
        let d = Decoder::from_hf(&dir("gemma3_vision"), None).unwrap();
        assert_eq!(d.cfg.arch, "gemma3");
        assert!(!d.text_only && d.summary().ends_with("sees pictures"), "{}", d.summary());
        // the older config (rope_local_base_freq, sliding_window_pattern) reads the same
        assert_eq!(d.cfg.local_layers, [true, true, true, true, true, false]);
        let p = parity("gemma3_vision");
        let v = d.vision.clone().unwrap();
        assert_eq!((v.cfg.tokens, v.cfg.image_token, v.cfg.boi, v.cfg.eoi), (4, 100, Some(98), Some(99)));
        let pics: Vec<crate::llm::decoder::picture::Seen> = p["pixels"].data().as_chunks::<{ 3 * 16 * 16 }>().0.iter().map(|x| v.seen(x).unwrap()).collect();
        let diff = max_diff(&pics.iter().flat_map(|p| p.tokens.iter().copied()).collect::<Vec<f32>>(), p["image_tokens"].data());
        assert!(diff <= 1e-4, "picture tokens differ by {diff}");
        let ids = super::super::to_ids(p["ids"].data()).unwrap();
        let mut cache = d.new_cache(32);
        let got = d.infer_pictures(&ids, &pics, &mut cache, true).unwrap();
        let diff = max_diff(&got, p["logits"].data());
        assert!(diff <= 1e-4, "logits with pictures differ by {diff}");
        // the text after the pictures, one token at a time over the cache
        let n = ids.len();
        let mut cache = d.new_cache(32);
        d.infer_pictures(&ids[..n - 2], &pics, &mut cache, false).unwrap();
        let mut rows = d.infer(&ids[n - 2..n - 1], &mut cache, true).unwrap();
        rows.extend(d.infer(&ids[n - 1..], &mut cache, true).unwrap());
        let diff = max_diff(&rows, &p["logits"].data()[(n - 2) * 101..]);
        assert!(diff <= 1e-4, "logits after the pictures differ by {diff}");
        let text = super::super::to_ids(p["text_ids"].data()).unwrap();
        let diff = max_diff(&cached(&d, &text), p["text_logits"].data());
        assert!(diff <= 1e-4, "text logits differ by {diff}");
        // a prompt and pictures that do not agree are refused
        let e = d.infer_pictures(&ids, &pics[..1], &mut d.new_cache(32), true).unwrap_err();
        assert!(e.0.contains("runs of [4, 4], which 1 pictures of [4] tokens"), "{e}");
        assert!(Decoder::from_hf(&dir("gemma3"), None).unwrap().vision.is_none());
    }

    /// Qwen2-VL: the processor's patches from the pictures themselves, the
    /// tower's tokens for two pictures of different shapes, the logits with
    /// the text placed by time, row and column, the steps after the pictures
    /// over the cache, transformers' greedy answer, and text alone.
    #[test]
    fn qwen2_vl_sees_pictures_as_transformers_does() {
        use picture::Seen;
        let d = Decoder::from_hf(&dir("qwen2_vl"), None).unwrap();
        assert_eq!((d.cfg.arch.as_str(), d.cfg.mrope, d.cfg.bias), ("qwen2_vl", Some([2, 1, 1]), Bias::Qkv));
        let p = parity("qwen2_vl");
        let v = d.vision.clone().unwrap();
        // preprocessor_config.json's limits (transformers 5 writes them as size)
        assert_eq!((v.cfg.image_token, v.cfg.boi, v.cfg.eoi, v.cfg.area), (100, Some(98), Some(99), (64, 4096)));
        let (a, b) = p["images"].data().split_at(32 * 32 * 3);
        let imgs = [crate::Tensor::new(&[32, 32, 3], a.to_vec()).unwrap(), crate::Tensor::new(&[16, 32, 3], b.to_vec()).unwrap()];
        let cut: Vec<(Vec<f32>, (usize, usize))> = imgs.iter().map(|i| v.patches(i).unwrap()).collect();
        assert_eq!((cut[0].1, cut[1].1), ((8, 8), (4, 8)));
        let all: Vec<f32> = cut.iter().flat_map(|c| c.0.iter().copied()).collect();
        let diff = max_diff(&all, p["pixels"].data());
        assert!(diff <= 1e-5, "patches differ from the processor's by {diff}");
        let pics: Vec<Seen> = imgs.iter().map(|i| v.see(i).unwrap()).collect();
        assert_eq!((pics[0].grid, pics[1].grid), ((4, 4), (2, 4)));
        let diff = max_diff(&pics.iter().flat_map(|p| p.tokens.iter().copied()).collect::<Vec<f32>>(), p["image_tokens"].data());
        assert!(diff <= 1e-4, "picture tokens differ by {diff}");
        let ids = super::super::to_ids(p["ids"].data()).unwrap();
        let got = d.infer_pictures(&ids, &pics, &mut d.new_cache(64), true).unwrap();
        let diff = max_diff(&got, p["logits"].data());
        assert!(diff <= 1e-4, "logits with pictures differ by {diff}");
        // after the pictures, one token at a time: the text goes on past each picture's longer side
        let n = ids.len();
        let mut cache = d.new_cache(64);
        d.infer_pictures(&ids[..n - 1], &pics, &mut cache, false).unwrap();
        let diff = max_diff(&d.infer(&ids[n - 1..], &mut cache, true).unwrap(), &p["logits"].data()[(n - 1) * 101..]);
        assert!(diff <= 1e-4, "logits after the pictures differ by {diff}");
        let want = super::super::to_ids(p["greedy"].data()).unwrap();
        let mut cache = d.new_cache(64);
        let mut scores = d.infer_pictures(&ids, &pics, &mut cache, false).unwrap();
        let mut seq = ids.clone();
        while seq.len() < want.len() {
            let next = scores.iter().enumerate().fold((0, f32::NEG_INFINITY), |b, (i, &s)| if s > b.1 { (i, s) } else { b }).0 as u32;
            seq.push(next);
            scores = d.infer(&[next], &mut cache, false).unwrap();
        }
        assert_eq!(seq, want);
        let text = super::super::to_ids(p["text_ids"].data()).unwrap();
        let diff = max_diff(&cached(&d, &text), p["text_logits"].data());
        assert!(diff <= 1e-4, "text logits differ by {diff}");
        // a picture whose size does not fit the prompt is refused
        let e = d.infer_pictures(&ids, &[pics[1].clone(), pics[0].clone()], &mut d.new_cache(64), true).unwrap_err();
        assert!(e.0.contains("runs of [16, 8], which 2 pictures of [8, 16] tokens"), "{e}");
    }

    /// Qwen2.5-VL: RMSNorms, the gated feed-forward part and attention within
    /// windows of 2×2 tokens (ragged at the second picture's 3×5 edge) but in
    /// block 1, the tokens back in the picture's order, then the language
    /// model as Qwen2-VL's.
    #[test]
    fn qwen2_5_vl_sees_pictures_as_transformers_does() {
        use picture::Seen;
        let d = Decoder::from_hf(&dir("qwen2_5_vl"), None).unwrap();
        assert_eq!((d.cfg.arch.as_str(), d.cfg.mrope), ("qwen2_5_vl", Some([2, 1, 1])));
        let p = parity("qwen2_5_vl");
        let v = d.vision.clone().unwrap();
        assert_eq!((v.cfg.window, v.cfg.full.as_slice(), v.cfg.dim, v.cfg.ffn), (16, &[1][..], 16, 24));
        let (a, b) = p["images"].data().split_at(32 * 32 * 3);
        let imgs = [crate::Tensor::new(&[32, 32, 3], a.to_vec()).unwrap(), crate::Tensor::new(&[24, 40, 3], b.to_vec()).unwrap()];
        let all: Vec<f32> = imgs.iter().flat_map(|i| v.patches(i).unwrap().0).collect();
        let diff = max_diff(&all, p["pixels"].data());
        assert!(diff <= 1e-5, "patches differ from the processor's by {diff}");
        let pics: Vec<Seen> = imgs.iter().map(|i| v.see(i).unwrap()).collect();
        assert_eq!((pics[0].grid, pics[1].grid), ((4, 4), (3, 5)));
        let diff = max_diff(&pics.iter().flat_map(|p| p.tokens.iter().copied()).collect::<Vec<f32>>(), p["image_tokens"].data());
        assert!(diff <= 1e-4, "picture tokens differ by {diff}");
        let ids = super::super::to_ids(p["ids"].data()).unwrap();
        let got = d.infer_pictures(&ids, &pics, &mut d.new_cache(64), true).unwrap();
        let diff = max_diff(&got, p["logits"].data());
        assert!(diff <= 1e-4, "logits with pictures differ by {diff}");
        let want = super::super::to_ids(p["greedy"].data()).unwrap();
        let mut cache = d.new_cache(64);
        let mut scores = d.infer_pictures(&ids, &pics, &mut cache, false).unwrap();
        let mut seq = ids.clone();
        while seq.len() < want.len() {
            let next = scores.iter().enumerate().fold((0, f32::NEG_INFINITY), |b, (i, &s)| if s > b.1 { (i, s) } else { b }).0 as u32;
            seq.push(next);
            scores = d.infer(&[next], &mut cache, false).unwrap();
        }
        assert_eq!(seq, want);
        // the windows: 3×5 tokens in windows of 2×2, row by row
        let (order, spans) = picture::windows(3, 5, 2);
        assert_eq!(order, [0, 1, 5, 6, 2, 3, 7, 8, 4, 9, 10, 11, 12, 13, 14]);
        assert_eq!(spans, [(0, 4), (4, 8), (8, 10), (10, 12), (12, 14), (14, 15)]);
    }

    #[test]
    fn llava_sees_pictures_as_transformers_does() {
        let d = Decoder::from_hf(&dir("llava"), None).unwrap();
        assert_eq!(d.cfg.arch, "llama");
        assert!(d.summary().ends_with("sees pictures"), "{}", d.summary());
        let p = parity("llava");
        let v = d.vision.clone().unwrap();
        // the patches come from the block before the last of three
        assert_eq!((v.cfg.tokens, v.cfg.image_token, v.cfg.boi, v.cfg.layers), (16, 100, None, 2));
        assert!(!v.cfg.both_ways());
        let pics: Vec<crate::llm::decoder::picture::Seen> = p["pixels"].data().as_chunks::<{ 3 * 16 * 16 }>().0.iter().map(|x| v.seen(x).unwrap()).collect();
        let diff = max_diff(&pics.iter().flat_map(|p| p.tokens.iter().copied()).collect::<Vec<f32>>(), p["image_tokens"].data());
        assert!(diff <= 1e-4, "picture tokens differ by {diff}");
        let ids = super::super::to_ids(p["ids"].data()).unwrap();
        let mut cache = d.new_cache(64);
        let got = d.infer_pictures(&ids, &pics, &mut cache, true).unwrap();
        let diff = max_diff(&got, p["logits"].data());
        assert!(diff <= 1e-4, "logits with pictures differ by {diff}");
        let n = ids.len();
        let mut cache = d.new_cache(64);
        d.infer_pictures(&ids[..n - 1], &pics, &mut cache, false).unwrap();
        let diff = max_diff(&d.infer(&ids[n - 1..], &mut cache, true).unwrap(), &p["logits"].data()[(n - 1) * 101..]);
        assert!(diff <= 1e-4, "logits after the pictures differ by {diff}");
    }

    fn deepseek(fam: &str) -> (Decoder, Decoder) {
        let hf = Decoder::from_hf(&dir(fam), None).unwrap_or_else(|e| panic!("{fam}: {e}"));
        let gg = Decoder::from_gguf(&dir(fam).with_file_name("gguf").join(format!("tiny_{fam}_f32.gguf"))).unwrap_or_else(|e| panic!("{fam} gguf: {e}"));
        assert_eq!(hf.cfg.mla, gg.cfg.mla, "{fam}");
        assert_eq!(hf.cfg.router, gg.cfg.router, "{fam}");
        assert_eq!((hf.cfg.experts, hf.cfg.dense_first, hf.cfg.expert_ffn, hf.cfg.shared_experts), (gg.cfg.experts, gg.cfg.dense_first, gg.cfg.expert_ffn, gg.cfg.shared_experts), "{fam}");
        assert_eq!(hf.params(), gg.params(), "{fam}");
        (hf, gg)
    }

    #[test]
    fn deepseek_v2_matches_transformers() {
        let (hf, gg) = deepseek("deepseek_v2");
        let m = hf.cfg.mla.as_ref().unwrap();
        assert_eq!((m.q_lora, m.kv_lora, m.nope, m.rope, m.v), (None, 16, 8, 4, 8));
        assert_eq!(hf.cfg.router, Router::Deepseek { sigmoid: false, groups: 4, keep: 2, norm: false, scale: 1.5 });
        assert_eq!((hf.cfg.experts, hf.cfg.dense_first), (Some((8, 2)), 1));
        assert!(hf.layers[0].moe.is_none() && hf.layers[1].moe.as_ref().is_some_and(|e| e.shared.is_some() && e.bias.is_none()));
        assert_parity(&hf, "deepseek_v2", "deepseek_v2");
        assert_parity(&gg, "deepseek_v2", "deepseek_v2 gguf");
    }

    #[test]
    fn deepseek_v3_matches_transformers() {
        let (hf, gg) = deepseek("deepseek_v3");
        let m = hf.cfg.mla.as_ref().unwrap();
        assert_eq!(m.q_lora, Some(24));
        assert_eq!(hf.cfg.router, Router::Deepseek { sigmoid: true, groups: 4, keep: 2, norm: true, scale: 2.5 });
        assert!(hf.layers[1].moe.as_ref().is_some_and(|e| e.bias.is_some()));
        assert_parity(&hf, "deepseek_v3", "deepseek_v3");
        // its file splits kv_b per head into key and value parts, as newer converters do
        assert_parity(&gg, "deepseek_v3", "deepseek_v3 gguf");
        let p = parity("deepseek_v3");
        let want = super::super::to_ids(p["greedy"].data()).unwrap();
        let prompt = super::super::to_ids(p["ids"].data()).unwrap();
        let mut cache = hf.new_cache(hf.cfg.context);
        let mut scores = hf.infer(&prompt, &mut cache, false).unwrap();
        let mut seq = prompt.clone();
        while seq.len() < want.len() {
            let next = super::super::sample(&scores, super::super::Sampling { temperature: 0.0, ..Default::default() }).unwrap();
            seq.push(next);
            scores = hf.infer(&[next], &mut cache, false).unwrap();
        }
        assert_eq!(seq, want);
    }

    #[test]
    fn deepseek_v3_with_yarn_matches_transformers() {
        let (hf, gg) = deepseek("deepseek_v3_yarn");
        assert!(matches!(hf.cfg.rope.scaling, RopeScaling::Yarn { original_context: 8, .. }));
        assert_eq!(hf.cfg.rope.scaling, gg.cfg.rope.scaling);
        assert!(hf.cfg.attn_scale.is_some());
        assert_parity(&hf, "deepseek_v3_yarn", "deepseek_v3_yarn");
        // mscale_all_dim as older converters store it (times 0.1) and as newer ones do
        assert_parity(&gg, "deepseek_v3_yarn", "deepseek_v3_yarn gguf");
        let new = Decoder::from_gguf(&dir("deepseek_v3_yarn").with_file_name("gguf").join("tiny_deepseek_v3_yarn_new_f32.gguf")).unwrap();
        let (a, b) = (new.cfg.attn_scale.unwrap(), hf.cfg.attn_scale.unwrap());
        assert!((a - b).abs() <= 1e-6 && (gg.cfg.attn_scale.unwrap() - b).abs() <= 1e-6, "{a} {b} {:?}", gg.cfg.attn_scale);
        assert_parity(&new, "deepseek_v3_yarn", "deepseek_v3_yarn gguf from a newer converter");
    }

    #[test]
    fn mla_cache_holds_the_latent_only() {
        let (d, _) = deepseek("deepseek_v2");
        let cache = d.new_cache(10);
        // a latent of 16 and a rotated key part of 4 a position, nothing per head
        assert!(cache.k.iter().all(|k| k.len() == 10 * 20) && cache.v.iter().all(Vec::is_empty));
        // latent attention runs on the GPU too
        assert!(gpu::refusal(&d).is_none());
    }

    #[test]
    fn tiny_models_load_and_decode_fast() {
        for fam in FAMILIES.into_iter().chain(["mixtral", "deepseek_v2", "deepseek_v3"]) {
            let t0 = std::time::Instant::now();
            let d = Decoder::from_hf(&dir(fam), None).unwrap();
            let load = t0.elapsed();
            let mut cache = d.new_cache(d.cfg.context);
            let mut scores = d.infer(&[1, 2, 3, 4], &mut cache, false).unwrap();
            let t1 = std::time::Instant::now();
            let mut n = 0;
            while cache.len < cache.cap {
                let next = super::super::sample(&scores, super::super::Sampling { temperature: 0.0, ..Default::default() }).unwrap();
                scores = d.infer(&[next], &mut cache, false).unwrap();
                n += 1;
            }
            let secs = t1.elapsed().as_secs_f64();
            eprintln!("tiny_{fam}: loaded in {:.2} ms, {n} tokens at {:.0} tokens/s", load.as_secs_f64() * 1e3, n as f64 / secs);
            assert!(load.as_millis() < 500, "tiny_{fam} took {load:?} to load");
        }
    }
}
