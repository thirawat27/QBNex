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

use super::arch::{Act, Bias, DecoderConfig, RopeScaling, RopeStyle, config_from_hf};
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

/// One Transformer block: attention, then the gated feed-forward part.
pub struct Layer {
    attn_norm: Vec<f32>,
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
    /// The dense feed-forward part; 0x0 in a block of experts (`moe`).
    gate: Matrix,
    up: Matrix,
    down: Matrix,
    moe: Option<Moe>,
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
}

impl Moe {
    /// The router and every expert's matrices.
    fn matrices(&self) -> impl Iterator<Item = &Matrix> {
        std::iter::once(&self.router).chain(self.experts.iter().flat_map(|e| [&e.gate, &e.up, &e.down]))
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
    /// The output layer; `None` uses the token embedding (tied weights).
    head: Option<Matrix>,
    /// The rotation within the trained length (and past it, for the scalings
    /// that do not depend on the length).
    rope: RopeTables,
    /// LongRoPE's rotation for sequences longer than the trained length.
    rope_long: Option<RopeTables>,
    /// A copy of the weights on the GPU, made by [`Decoder::to_device`].
    gpu: RwLock<Option<Arc<gpu::GpuWeights>>>,
}

/// Positions whose rotary angles are computed at load. Longer contexts work
/// too: later positions get theirs once per forward pass, which costs a few
/// dozen sines next to millions of multiply-adds, while a table for a whole
/// 128k context would cost tens of megabytes and a slower load.
const ROPE_TABLE: usize = 8192;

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
}

impl DecoderCache {
    /// Forgets every position (the buffers stay).
    pub fn clear(&mut self) {
        self.len = 0;
    }
}

#[derive(Default)]
struct Scratch {
    x: Vec<f32>,
    xn: Vec<f32>,
    q: Vec<f32>,
    k: Vec<f32>,
    v: Vec<f32>,
    att: Vec<f32>,
    o: Vec<f32>,
    gate: Vec<f32>,
    up: Vec<f32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
    moe: MoeScratch,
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
}

#[derive(Default)]
struct ExpertBuf {
    x: Vec<f32>,
    gate: Vec<f32>,
    up: Vec<f32>,
    out: Vec<f32>,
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

fn rms_norm_in_place(x: &mut [f32], w: &[f32], eps: f32, plus_one: bool) {
    let n = w.len();
    for row in x.chunks_exact_mut(n) {
        let inv = 1.0 / (row.iter().map(|v| v * v).sum::<f32>() / n as f32 + eps).sqrt();
        for (v, &g) in row.iter_mut().zip(w) {
            *v = *v * inv * if plus_one { 1.0 + g } else { g };
        }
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
    }
}

/// The `k` experts a token's router scores choose and their weights:
/// softmax over all experts, the `k` most likely (on a tie the lower
/// number), their probabilities scaled to sum to 1 (`MixtralSparseMoeBlock`).
fn route(logits: &[f32], k: usize) -> ([usize; MAX_USED], [f32; MAX_USED]) {
    let mut probs = [0.0f32; MAX_EXPERTS];
    let p = &mut probs[..logits.len()];
    let m = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut sum = 0.0f32;
    for (d, &l) in p.iter_mut().zip(logits) {
        *d = (l - m).exp();
        sum += *d;
    }
    let (mut idx, mut w) = ([0usize; MAX_USED], [f32::NEG_INFINITY; MAX_USED]);
    for (e, &v) in p.iter().enumerate() {
        let v = v / sum;
        if v > w[k - 1] {
            let mut j = k - 1;
            while j > 0 && v > w[j - 1] {
                (w[j], idx[j]) = (w[j - 1], idx[j - 1]);
                j -= 1;
            }
            (w[j], idx[j]) = (v, e);
        }
    }
    let total: f32 = w[..k].iter().sum();
    w[..k].iter_mut().for_each(|v| *v /= total);
    (idx, w)
}

/// One expert on the tokens routed to it: `b.out` [tokens, width] holds
/// each token's output already times its weight.
fn run_expert(e: &Expert, act: Act, xn: &[f32], dim: usize, route: &[(u32, f32)], b: &mut ExpertBuf) {
    let (m, ffn) = (route.len(), e.gate.rows);
    let x = fit(&mut b.x, m * dim);
    for (row, &(i, _)) in x.chunks_exact_mut(dim).zip(route) {
        let at = i as usize * dim;
        row.copy_from_slice(&xn[at..at + dim]);
    }
    let (gate, up) = (fit(&mut b.gate, m * ffn), fit(&mut b.up, m * ffn));
    e.gate.matmul_t_into(x, m, gate);
    e.up.matmul_t_into(x, m, up);
    activate(act, gate, up);
    let out = fit(&mut b.out, m * dim);
    e.down.matmul_t_into(gate, m, out);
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

/// The feed-forward part of a block of experts for `t` normalized rows
/// `xn`, into `o` [t, width]. Experts are added in their order, as
/// transformers adds them.
fn moe_forward(moe: &Moe, c: &DecoderConfig, xn: &[f32], t: usize, s: &mut MoeScratch, o: &mut [f32]) {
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
        let (idx, w) = route(row, used);
        for (&e, &w) in idx[..used].iter().zip(&w[..used]) {
            routes[e].push((i as u32, w));
        }
    }
    o.fill(0.0);
    let routes = &s.routes[..n];
    let active = routes.iter().filter(|r| !r.is_empty()).count();
    let ffn = moe.experts[0].gate.rows;
    if active > 1 && t <= PARALLEL_EXPERT_TOKENS && t * used * 3 * ffn * dim >= PARALLEL_EXPERTS {
        s.bufs[..n].par_iter_mut().zip(&moe.experts).zip(routes).filter(|(_, r)| !r.is_empty()).for_each(|((b, e), r)| run_expert(e, act, xn, dim, r, b));
        for (b, r) in s.bufs.iter().zip(routes) {
            add_expert(o, &b.out, r, dim);
        }
    } else {
        let b = &mut s.bufs[0];
        for (e, r) in moe.experts.iter().zip(routes).filter(|(_, r)| !r.is_empty()) {
            run_expert(e, act, xn, dim, r, b);
            add_expert(o, &b.out, r, dim);
        }
    }
}

// ---------------------------------------------------------------- loading

/// Gate, up and down of one expert as the file hands them out.
type ExpertParts = [Option<Matrix>; 3];

/// The pieces of one block as the file hands them out, in any order.
#[derive(Default)]
struct Parts {
    attn_norm: Option<Vec<f32>>,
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
    gate: Option<Matrix>,
    up: Option<Matrix>,
    down: Option<Matrix>,
    router: Option<Matrix>,
    /// As many as the config has experts (none in a dense model).
    experts: Vec<ExpertParts>,
}

fn kind_of(t: &RawTensor) -> Result<WKind> {
    Ok(match t.dtype.as_str() {
        "F32" => WKind::F32,
        "F16" => WKind::F16,
        "BF16" => WKind::Bf16,
        d => bail!("tensor \"{}\" is {d}; decoder weights must be F32, F16 or BF16", t.name),
    })
}

fn matrix(t: RawTensor) -> Result<Matrix> {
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

fn vector(t: RawTensor) -> Result<Vec<f32>> {
    let kind = kind_of(&t)?;
    let &[n] = t.shape.as_slice() else { bail!("tensor \"{}\" has {} axes, a norm or bias has 1", t.name, t.shape.len()) };
    Ok(Matrix::new(kind, 1, n, t.bytes)?.row(0))
}

/// The matrix in the kind asked for at load (`quant`); rows that are not a
/// whole number of blocks stay as they are.
fn convert(m: Matrix, quant: Option<WKind>) -> Result<Matrix> {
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
        "post_attention_layernorm.weight" => "ffn_norm.weight",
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
        let v: Value = serde_json::from_str(&text).map_err(|e| MlError(format!("{}: {e}", cfg_file.display())))?;
        let cfg = config_from_hf(&v, &cfg_file)?;
        check_experts(&cfg).map_err(|e| MlError(format!("{}: {e}", cfg_file.display())))?;
        Decoder::load(cfg, &dir, quant).map_err(|e| MlError(format!("{}: {e}", dir.display())))
    }

    fn load(cfg: DecoderConfig, dir: &Path, quant: Option<WKind>) -> Result<Decoder> {
        let (qd, kd) = (cfg.heads * cfg.head_dim, cfg.kv_heads * cfg.head_dim);
        let ne = cfg.experts.map_or(0, |e| e.0);
        let mut parts: Vec<Parts> = (0..cfg.layers).map(|_| Parts { experts: (0..ne).map(|_| ExpertParts::default()).collect(), ..Parts::default() }).collect();
        let (mut embed, mut norm, mut head) = (None, None, None);
        for_each_safetensor(dir, |t| {
            let full = t.name.clone();
            let name = full.strip_prefix("model.").unwrap_or(&full);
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
                        "post_attention_layernorm.weight" => p.ffn_norm = Some(vector(t)?),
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
                            if ms.iter().any(|m| m.rows != 2 * cfg.ffn) {
                                bail!("\"{full}\" does not hold rows of 2 x {} per expert", cfg.ffn);
                            }
                            let gate = ms.iter().map(|m| convert(m.rows_slice(0, cfg.ffn), quant)).collect::<Result<Vec<_>>>()?;
                            let up = ms.iter().map(|m| convert(m.rows_slice(cfg.ffn, 2 * cfg.ffn), quant)).collect::<Result<Vec<_>>>()?;
                            fill_experts(&mut p.experts, 0, gate, &full)?;
                            fill_experts(&mut p.experts, 1, up, &full)?;
                        }
                        "mlp.experts.down_proj" if ne > 0 => {
                            let down = stack(t)?.into_iter().map(|m| convert(m, quant)).collect::<Result<Vec<_>>>()?;
                            fill_experts(&mut p.experts, 2, down, &full)?;
                        }
                        _ => {
                            let Some((e, w)) = what.strip_prefix("block_sparse_moe.experts.").and_then(|r| r.split_once('.')) else { return Ok(()) };
                            let slot = match w {
                                "w1.weight" => 0,
                                "w3.weight" => 1,
                                "w2.weight" => 2,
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
        Decoder::build(cfg, embed, norm, head, parts, &hf_name)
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
            let moe = match cfg.experts {
                None => None,
                Some((ne, _)) => {
                    let router = want(p.router.take(), &n("block_sparse_moe.gate.weight"))?;
                    check(&router, ne, cfg.dim, &n("block_sparse_moe.gate.weight"))?;
                    let mut experts = Vec::with_capacity(ne);
                    for (e, [gate, up, down]) in std::mem::take(&mut p.experts).into_iter().enumerate() {
                        let w = |s: &str| n(&format!("block_sparse_moe.experts.{e}.{s}"));
                        let x = Expert { gate: want(gate, &w("w1.weight"))?, up: want(up, &w("w3.weight"))?, down: want(down, &w("w2.weight"))? };
                        check(&x.gate, cfg.ffn, cfg.dim, &w("w1.weight"))?;
                        check(&x.up, cfg.ffn, cfg.dim, &w("w3.weight"))?;
                        check(&x.down, cfg.dim, cfg.ffn, &w("w2.weight"))?;
                        experts.push(x);
                    }
                    // a block of experts has no dense part
                    let none = || Some(Matrix::from_f32(0, 0, Vec::new()));
                    (p.gate, p.up, p.down) = (none(), none(), none());
                    Some(Moe { router, experts })
                }
            };
            let l = Layer {
                attn_norm: want(p.attn_norm, &n("input_layernorm.weight"))?,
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
                ffn_norm: want(p.ffn_norm, &n("post_attention_layernorm.weight"))?,
                gate: want(p.gate, &n("mlp.gate_proj.weight"))?,
                up: want(p.up, &n("mlp.up_proj.weight"))?,
                down: want(p.down, &n("mlp.down_proj.weight"))?,
                moe,
            };
            check_len(&l.attn_norm, cfg.dim, &n("input_layernorm.weight"))?;
            check_len(&l.ffn_norm, cfg.dim, &n("post_attention_layernorm.weight"))?;
            check(&l.q, qd, cfg.dim, &n("self_attn.q_proj.weight"))?;
            check(&l.k, kd, cfg.dim, &n("self_attn.k_proj.weight"))?;
            check(&l.v, kd, cfg.dim, &n("self_attn.v_proj.weight"))?;
            check(&l.o, cfg.dim, qd, &n("self_attn.o_proj.weight"))?;
            if l.moe.is_none() {
                check(&l.gate, cfg.ffn, cfg.dim, &n("mlp.gate_proj.weight"))?;
                check(&l.up, cfg.ffn, cfg.dim, &n("mlp.up_proj.weight"))?;
                check(&l.down, cfg.dim, cfg.ffn, &n("mlp.down_proj.weight"))?;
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
                q: mat(&n("attn_q.weight"))?,
                k: mat(&n("attn_k.weight"))?,
                v: mat(&n("attn_v.weight"))?,
                o: mat(&n("attn_output.weight"))?,
                q_bias: vec(&n("attn_q.bias"))?,
                k_bias: vec(&n("attn_k.bias"))?,
                v_bias: vec(&n("attn_v.bias"))?,
                o_bias: vec(&n("attn_output.bias"))?,
                q_norm: vec(&n("attn_q_norm.weight"))?,
                k_norm: vec(&n("attn_k_norm.weight"))?,
                ffn_norm: vec(&n("ffn_norm.weight"))?,
                gate: mat(&n("ffn_gate.weight"))?,
                up: mat(&n("ffn_up.weight"))?,
                down: mat(&n("ffn_down.weight"))?,
                router: None,
                experts: Vec::new(),
            };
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
            parts.push(p);
        }
        let mut d = Decoder::build(cfg, embed, norm, head, parts, &gguf_name)?;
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
        Decoder { cfg, embed, layers, norm, head, rope, rope_long, gpu: RwLock::new(None) }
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
struct Heads {
    heads: usize,
    /// Query heads per key/value head.
    group: usize,
    hd: usize,
    cap: usize,
    past: usize,
    window: Option<usize>,
    scale: f32,
}

/// Attention of query `c` (new position `c / heads`, head `c % heads`) over
/// the cached keys and values it may see, into `out` (one head wide).
fn attend(c: usize, out: &mut [f32], q: &[f32], kc: &[f32], vc: &[f32], a: Heads) {
    let (i, h) = (c / a.heads, c % a.heads);
    let base = (h / a.group) * a.cap;
    let pos = a.past + i;
    let start = a.window.map_or(0, |w| (pos + 1).saturating_sub(w));
    let qh = &q[c * a.hd..(c + 1) * a.hd];
    let hd = a.hd;
    SCORES.with(|s| {
        let mut s = s.borrow_mut();
        let sc = fit(&mut s, pos + 1 - start);
        let mut m = f32::NEG_INFINITY;
        for (j, v) in sc.iter_mut().enumerate() {
            let at = (base + start + j) * hd;
            *v = dot(qh, &kc[at..at + hd]) * a.scale;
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
            return DecoderCache { k: Vec::new(), v: Vec::new(), len: 0, cap, s: Scratch::default(), gk, gv, rope, grope };
        }
        let size = self.cfg.kv_heads * cap * self.cfg.head_dim;
        let layers = self.layers.len();
        DecoderCache { k: (0..layers).map(|_| vec![0.0; size]).collect(), v: (0..layers).map(|_| vec![0.0; size]).collect(), len: 0, cap, s: Scratch::default(), gk: Vec::new(), gv: Vec::new(), rope, grope: None }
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

    fn gpu_weights(&self) -> Option<Arc<gpu::GpuWeights>> {
        self.gpu.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Whether inference runs on the GPU (the weights were moved there).
    pub fn on_gpu(&self) -> bool {
        self.gpu.read().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// Moves inference to `d`. The GPU gets a copy of every weight as f32,
    /// made once here; the CPU copy stays, so moving back frees only the GPU
    /// one. Without a GPU adapter the model stays on the CPU, as tensors do.
    /// Quantized weights and mixtures of experts are refused for the GPU and
    /// stay on the CPU.
    pub fn to_device(&self, d: Device) -> Result<()> {
        if d != Device::Gpu {
            *self.gpu.write().unwrap_or_else(|e| e.into_inner()) = None;
            return Ok(());
        }
        if let Some(why) = gpu::refusal(self) {
            bail!("{why}");
        }
        if !crate::gpu::available() || self.on_gpu() {
            return Ok(());
        }
        let w = gpu::upload_weights(self)?;
        *self.gpu.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(w));
        Ok(())
    }

    /// Runs `ids` (the positions after those in `cache`) through the model and
    /// keeps their keys and values. Returns the scores over the vocabulary of
    /// every new position (`all`) or of the last one.
    pub fn infer(&self, ids: &[u32], cache: &mut DecoderCache, all: bool) -> Result<Vec<f32>> {
        let c = &self.cfg;
        let (t, past) = (ids.len(), cache.len);
        if t == 0 || past + t > cache.cap {
            bail!("inference of {t} tokens after {past} with room for {}", cache.cap);
        }
        if let Some(&id) = ids.iter().find(|&&id| id as usize >= c.vocab) {
            bail!("token {id} is out of range for a vocabulary of {}", c.vocab);
        }
        if !cache.gk.is_empty() {
            let Some(w) = self.gpu_weights() else { bail!("the cache was made while the model was on the GPU; make a new one") };
            return Ok(gpu::infer(self, &w, ids, cache, all));
        }
        let (dim, hd) = (c.dim, c.head_dim);
        let (qd, kd) = (c.heads * hd, c.kv_heads * hd);
        let half = self.rope.inv_freq.len();
        let DecoderCache { k: kcache, v: vcache, cap, s, rope: own, .. } = cache;
        let (r, _) = self.rope_for(own.as_ref(), past + t);
        let cap = *cap;

        let x = fit(&mut s.x, t * dim);
        for (row, &id) in x.chunks_exact_mut(dim).zip(ids) {
            self.embed.row_into(id as usize, row);
            if let Some(sc) = c.embed_scale {
                row.iter_mut().for_each(|v| *v *= sc);
            }
        }
        // the rotation of each new position: from the table, or made now past its end
        let (cos, sin): (&[f32], &[f32]) = if past + t <= r.rows() {
            (&r.cos[past * half..(past + t) * half], &r.sin[past * half..(past + t) * half])
        } else {
            r.fill(past, fit(&mut s.cos, t * half), fit(&mut s.sin, t * half));
            (&s.cos[..t * half], &s.sin[..t * half])
        };
        let xn = fit(&mut s.xn, t * dim);
        let q = fit(&mut s.q, t * qd);
        let k = fit(&mut s.k, t * kd);
        let v = fit(&mut s.v, t * kd);
        let att = fit(&mut s.att, t * qd);
        let o = fit(&mut s.o, t * dim);
        let gate = fit(&mut s.gate, t * c.ffn);
        let up = fit(&mut s.up, t * c.ffn);
        let heads = Heads { heads: c.heads, group: c.heads / c.kv_heads, hd, cap, past, window: c.sliding_window, scale: 1.0 / (hd as f32).sqrt() };

        for (li, l) in self.layers.iter().enumerate() {
            rms_norm(x, &l.attn_norm, c.eps, c.norm_plus_one, xn);
            l.q.matmul_t_into(xn, t, q);
            l.k.matmul_t_into(xn, t, k);
            l.v.matmul_t_into(xn, t, v);
            for (y, b) in [(&mut *q, &l.q_bias), (&mut *k, &l.k_bias), (&mut *v, &l.v_bias)] {
                if let Some(b) = b {
                    add_rows(y, b);
                }
            }
            if let (Some(qn), Some(kn)) = (&l.q_norm, &l.k_norm) {
                rms_norm_in_place(q, qn, c.eps, false);
                rms_norm_in_place(k, kn, c.eps, false);
            }
            for i in 0..t {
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
            l.o.matmul_t_into(att, t, o);
            if let Some(b) = &l.o_bias {
                add_rows(o, b);
            }
            x.iter_mut().zip(o.iter()).for_each(|(a, b)| *a += b);

            rms_norm(x, &l.ffn_norm, c.eps, c.norm_plus_one, xn);
            if let Some(moe) = &l.moe {
                moe_forward(moe, c, xn, t, &mut s.moe, o);
            } else {
                l.gate.matmul_t_into(xn, t, gate);
                l.up.matmul_t_into(xn, t, up);
                activate(c.act, gate, up);
                l.down.matmul_t_into(gate, t, o);
            }
            x.iter_mut().zip(o.iter()).for_each(|(a, b)| *a += b);
        }
        cache.len += t;
        let (rows, n) = if all { (&x[..], t) } else { (&x[(t - 1) * dim..], 1) };
        let xn = &mut xn[..n * dim];
        rms_norm(rows, &self.norm, c.eps, c.norm_plus_one, xn);
        Ok(self.head.as_ref().unwrap_or(&self.embed).matmul_t(xn, n))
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
        let mut n = m(&self.embed) + self.norm.len() + self.head.as_ref().map_or(0, m);
        for l in &self.layers {
            n += [&l.q, &l.k, &l.v, &l.o, &l.gate, &l.up, &l.down].into_iter().map(m).sum::<usize>();
            n += l.attn_norm.len() + l.ffn_norm.len();
            n += [&l.q_bias, &l.k_bias, &l.v_bias, &l.o_bias, &l.q_norm, &l.k_norm].into_iter().map(v).sum::<usize>();
            n += l.moe.as_ref().map_or(0, |e| e.matrices().map(m).sum());
        }
        n
    }

    /// Bytes the weights take in memory.
    pub fn bytes(&self) -> usize {
        let f = |x: &Option<Vec<f32>>| x.as_ref().map_or(0, |v| v.len() * 4);
        let mut n = self.embed.bytes() + self.norm.len() * 4 + self.head.as_ref().map_or(0, Matrix::bytes);
        for l in &self.layers {
            n += [&l.q, &l.k, &l.v, &l.o, &l.gate, &l.up, &l.down].into_iter().map(Matrix::bytes).sum::<usize>();
            n += (l.attn_norm.len() + l.ffn_norm.len()) * 4;
            n += [&l.q_bias, &l.k_bias, &l.v_bias, &l.o_bias, &l.q_norm, &l.k_norm].into_iter().map(f).sum::<usize>();
            n += l.moe.as_ref().map_or(0, |e| e.matrices().map(Matrix::bytes).sum());
        }
        n
    }

    /// The type most of the weights are stored in (that of the first block's projections).
    pub fn kind_name(&self) -> &'static str {
        self.layers.first().map_or(self.embed.kind_name(), |l| l.q.kind_name())
    }

    /// The layer's name in a model summary: `Decoder(llama, 2 layers, f32)`.
    pub fn name(&self) -> String {
        format!("Decoder({}, {} layers, {})", self.cfg.arch, self.cfg.layers, self.kind_name())
    }

    /// One line about the model, for `LLM_Info$`.
    pub fn summary(&self) -> String {
        let c = &self.cfg;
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
        )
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

    pub(crate) const FAMILIES: [&str; 6] = ["llama", "mistral", "qwen2", "qwen3", "gemma", "phi3"];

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
            assert_eq!(d.cfg.arch, fam);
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

    #[test]
    fn tiny_models_load_and_decode_fast() {
        for fam in FAMILIES.into_iter().chain(["mixtral"]) {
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
