//! The shape of a decoder-only language model (Llama and its relatives), read
//! from a Hugging Face `config.json`. Every family is described by the same
//! [`DecoderConfig`]; what sets one apart (biases, norms, rotary layout, ...)
//! is a field, so the inference code has no per-family branches.

use std::path::Path;

use serde_json::Value;

use crate::{MlError, Result, bail};

/// The activation inside the feed-forward block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// `x * sigmoid(x)` (Llama, Mistral, Qwen, Phi-3).
    Silu,
    /// GELU with the tanh approximation (Gemma).
    GeluTanh,
    /// GELU as `x * Φ(x)`, with the error function (Falcon).
    Gelu,
}

/// Which attention projections carry a bias.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bias {
    None,
    /// Queries, keys and values but not the output (Qwen2).
    Qkv,
    /// All four.
    All,
}

/// How a head's values are paired for the rotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RopeStyle {
    /// Value `i` with value `i + dims/2` (Hugging Face's `rotate_half`).
    Neox,
    /// Value `2i` with `2i + 1` (the original Llama layout, GGUF "llama").
    Interleaved,
}

/// How the rotation is stretched for contexts longer than the model was
/// trained on, as transformers' `modeling_rope_utils.py` defines each kind.
#[derive(Clone, Debug, PartialEq)]
pub enum RopeScaling {
    None,
    /// Positions divided by `factor`.
    Linear { factor: f32 },
    /// Llama 3.1's: long wavelengths slowed by `factor`, short ones kept, a smooth blend between.
    Llama3 { factor: f32, low_freq_factor: f32, high_freq_factor: f32, original_context: usize },
    /// NTK-aware: a sequence longer than `original_context` (the config's
    /// `max_position_embeddings`) gets a larger base, chosen from its length.
    Dynamic { factor: f32, original_context: usize },
    /// YaRN: each pair's speed blends between kept and divided by `factor`,
    /// by where its wavelength falls between `beta_fast` and `beta_slow`
    /// rotations over `original_context`; cos and sin are multiplied by `attention_factor`.
    Yarn { factor: f32, original_context: usize, beta_fast: f32, beta_slow: f32, truncate: bool, attention_factor: f32 },
    /// LongRoPE (Phi-3 128k): each pair's speed divided by its own factor,
    /// `short` while the sequence fits `original_context` and `long` past it;
    /// cos and sin are multiplied by `attention_factor`.
    LongRope { short: Vec<f32>, long: Vec<f32>, original_context: usize, attention_factor: f32 },
}

/// YaRN's attention factor when the config gives none (`get_mscale` in
/// transformers): the ratio of two when DeepSeek's `mscale` and `mscale_all_dim`
/// are both given and not zero, else `0.1 ln(factor) + 1`.
pub fn yarn_attention_factor(factor: f64, mscale: Option<f64>, mscale_all_dim: Option<f64>) -> f64 {
    let get = |m: f64| if factor <= 1.0 { 1.0 } else { 0.1 * m * factor.ln() + 1.0 };
    match (mscale, mscale_all_dim) {
        (Some(m), Some(a)) if m != 0.0 && a != 0.0 => get(m) / get(a),
        _ => get(1.0),
    }
}

/// Rotary position embedding.
#[derive(Clone, Debug, PartialEq)]
pub struct Rope {
    pub theta: f32,
    /// How many values of each head rotate (the rest pass through).
    pub dims: usize,
    pub style: RopeStyle,
    pub scaling: RopeScaling,
}

impl Rope {
    /// `theta ^ (2i / dims)` of each pair, as transformers computes it:
    /// exponents in f32, the power of a double base.
    fn powers(&self, theta: f64) -> impl Iterator<Item = f64> + '_ {
        (0..self.dims / 2).map(move |i| theta.powf(((2 * i) as f32 / self.dims as f32) as f64))
    }

    /// What cos and sin are multiplied by.
    pub fn attention_factor(&self) -> f32 {
        match self.scaling {
            RopeScaling::Yarn { attention_factor, .. } | RopeScaling::LongRope { attention_factor, .. } => attention_factor,
            _ => 1.0,
        }
    }

    /// The length past which the rotation speeds change with the sequence
    /// (dynamic and LongRoPE scaling), or `None` when they never do.
    pub fn stretches_past(&self) -> Option<usize> {
        match self.scaling {
            RopeScaling::Dynamic { original_context, .. } | RopeScaling::LongRope { original_context, .. } => Some(original_context),
            _ => None,
        }
    }

    /// The rotation speed of each pair (`dims / 2` of them) for a sequence of
    /// `len` positions. Only dynamic and LongRoPE scaling depend on `len`.
    pub fn inv_freq_for(&self, len: usize) -> Vec<f32> {
        match &self.scaling {
            RopeScaling::Dynamic { factor, original_context } => {
                let (f, old) = (*factor as f64, *original_context as f64);
                let len = len.max(*original_context) as f64;
                let d = self.dims as f64;
                let base = self.theta as f64 * ((f * len / old) - (f - 1.0)).powf(d / (d - 2.0));
                self.powers(base).map(|p| (1.0 / p) as f32).collect()
            }
            RopeScaling::LongRope { short, long, original_context, .. } => {
                let ext = if len > *original_context { long } else { short };
                self.powers(self.theta as f64).zip(ext).map(|(p, &e)| 1.0 / (e * p as f32)).collect()
            }
            _ => self.inv_freq(),
        }
    }

    /// The rotation speed of each pair (`dims / 2` of them), scaling applied,
    /// for a sequence within the trained length.
    pub fn inv_freq(&self) -> Vec<f32> {
        let base: Vec<f64> = self.powers(self.theta as f64).map(|p| 1.0 / p).collect();
        match self.scaling {
            RopeScaling::Dynamic { .. } | RopeScaling::LongRope { .. } => self.inv_freq_for(0),
            RopeScaling::Yarn { factor, original_context, beta_fast, beta_slow, truncate, .. } => {
                // in f32 as transformers does, but the correction range in double
                let pos: Vec<f32> = self.powers(self.theta as f64).map(|p| p as f32).collect();
                let (d, base_ln) = (self.dims as f64, (self.theta as f64).ln());
                let dim_at = |rot: f64| d * (original_context as f64 / (rot * 2.0 * std::f64::consts::PI)).ln() / (2.0 * base_ln);
                let (mut low, mut high) = (dim_at(beta_fast as f64), dim_at(beta_slow as f64));
                if truncate {
                    (low, high) = (low.floor(), high.ceil());
                }
                let (low, mut high) = (low.max(0.0) as f32, high.min(d - 1.0) as f32);
                if low == high {
                    high += 0.001;
                }
                pos.iter()
                    .enumerate()
                    .map(|(i, &p)| {
                        let ramp = ((i as f32 - low) / (high - low)).clamp(0.0, 1.0);
                        let keep = 1.0 - ramp;
                        (1.0 / (factor * p)) * (1.0 - keep) + (1.0 / p) * keep
                    })
                    .collect()
            }
            RopeScaling::None => base.iter().map(|&f| f as f32).collect(),
            RopeScaling::Linear { factor } => base.iter().map(|&f| (f / factor as f64) as f32).collect(),
            RopeScaling::Llama3 { factor, low_freq_factor, high_freq_factor, original_context } => {
                let (factor, low, high, old) = (factor as f64, low_freq_factor as f64, high_freq_factor as f64, original_context as f64);
                let low_wavelen = old / low;
                let high_wavelen = old / high;
                base.iter()
                    .map(|&f| {
                        let wavelen = 2.0 * std::f64::consts::PI / f;
                        let scaled = if wavelen > low_wavelen { f / factor } else { f };
                        let medium = wavelen >= high_wavelen && wavelen <= low_wavelen;
                        let out = if medium {
                            let smooth = (old / wavelen - low) / (high - low);
                            (1.0 - smooth) * scaled / factor + smooth * scaled
                        } else {
                            scaled
                        };
                        out as f32
                    })
                    .collect()
            }
        }
    }
}

/// Everything the decoder needs to know about a model's shape.
#[derive(Clone, Debug, PartialEq)]
pub struct DecoderConfig {
    /// The family as the config names it (`llama`, `qwen2`, ...).
    pub arch: String,
    pub vocab: usize,
    pub dim: usize,
    pub layers: usize,
    pub heads: usize,
    pub kv_heads: usize,
    pub head_dim: usize,
    /// Width inside the feed-forward block.
    pub ffn: usize,
    /// The longest sequence the model was made for.
    pub context: usize,
    pub eps: f32,
    /// RMSNorm multiplies by `1 + w` instead of `w` (Gemma).
    pub norm_plus_one: bool,
    pub act: Act,
    /// The token embedding is multiplied by this (Gemma: `sqrt(dim)`).
    pub embed_scale: Option<f32>,
    /// RMSNorm over each query and key head before the rotation (Qwen3).
    pub qk_norm: bool,
    pub bias: Bias,
    /// A position sees only the last this many positions (itself included).
    pub sliding_window: Option<usize>,
    /// The output layer is the token embedding.
    pub tied: bool,
    pub rope: Rope,
    /// (experts, experts used per token) of a mixture-of-experts model.
    pub experts: Option<(usize, usize)>,
    /// Norms after the attention and after the feed-forward part too, before
    /// each is added back (Gemma 2 and 3).
    pub sandwich: bool,
    /// Attention scores become `cap * tanh(s / cap)` (Gemma 2).
    pub attn_softcap: Option<f32>,
    /// The output scores become `cap * tanh(x / cap)` (Gemma 2).
    pub final_softcap: Option<f32>,
    /// What attention scores are multiplied by, when it is not `1 / sqrt(head_dim)`
    /// (Gemma: `query_pre_attn_scalar ^ -0.5`).
    pub attn_scale: Option<f32>,
    /// Which blocks see only the sliding window; empty when every block does
    /// (as long as there is a window).
    pub local_layers: Vec<bool>,
    /// The rotation of the blocks with a sliding window, when it differs from
    /// the others' (Gemma 3).
    pub rope_local: Option<Rope>,
    /// Multi-head latent attention (DeepSeek V2 and V3).
    pub mla: Option<Mla>,
    /// How a block of experts picks its experts.
    pub router: Router,
    /// The blocks before this one have a dense feed-forward part (DeepSeek).
    pub dense_first: usize,
    /// Width inside each expert (`ffn` for Mixtral).
    pub expert_ffn: usize,
    /// Experts every token goes through besides the chosen ones, as one
    /// feed-forward part of `shared_experts * expert_ffn` (DeepSeek).
    pub shared_experts: usize,
    /// The norms are LayerNorms with a bias (Falcon), not RMSNorms.
    pub layer_norm: bool,
    /// Attention and the feed-forward part read the same input and both are
    /// added to it (Falcon), instead of one after the other.
    pub parallel: bool,
    /// The feed-forward part is `down(act(gate) * up)`; without a gate it is
    /// `down(act(up))`, and that one matrix is kept as `gate` (Falcon).
    pub gated: bool,
    /// The blocks are state-space mixers instead of attention and a
    /// feed-forward part (Mamba); the cache keeps a state of fixed size.
    pub ssm: Option<Ssm>,
    /// The blocks are RWKV-4's time mixing and channel mixing of this width
    /// (`attention_hidden_size`), with LayerNorms; the cache keeps a state of fixed size.
    pub rwkv: Option<usize>,
    /// Positions come from a slope per head on the distance to each key
    /// (ALiBi, falcon-rw) instead of the rotation.
    pub alibi: bool,
    /// Qwen2-VL's rotation in three parts (`mrope_section`): of each head's
    /// rotating pairs, the first turn with a token's time, the next with its
    /// row and the last with its column. Text tokens have all three the same,
    /// so without pictures it is the usual rotation.
    pub mrope: Option<[usize; 3]>,
}

/// The shape of a Mamba block: `in_proj`, a causal convolution, the selective
/// scan over a state per channel (Mamba 1) or per head (Mamba 2), `out_proj`.
#[derive(Clone, Debug, PartialEq)]
pub struct Ssm {
    /// The width inside the block.
    pub inner: usize,
    /// The state each channel (Mamba 1) or each value of a head (Mamba 2) keeps.
    pub state: usize,
    /// How many positions the convolution reads, the current one included.
    pub conv: usize,
    /// Mamba 1: the width the step sizes are made from.
    pub dt_rank: usize,
    /// Mamba 2: its heads (0 for Mamba 1) and the groups that share B and C.
    pub heads: usize,
    pub groups: usize,
    /// FalconMamba: B, C and the step sizes' input are RMS-normed (without a
    /// weight) with this epsilon.
    pub bcdt_eps: Option<f32>,
    /// Mamba 2: the range the step sizes are clamped to.
    pub dt_limit: (f32, f32),
}

impl Ssm {
    /// Whether this is Mamba 2 (a state per head, a gated norm before `out_proj`).
    pub fn v2(&self) -> bool {
        self.heads > 0
    }

    /// The channels the convolution runs over: the input (Mamba 1), or the
    /// input with B and C (Mamba 2).
    pub fn conv_channels(&self) -> usize {
        if self.v2() { self.inner + 2 * self.groups * self.state } else { self.inner }
    }

    /// The rows of `in_proj`.
    pub fn in_rows(&self) -> usize {
        if self.v2() { 2 * self.inner + 2 * self.groups * self.state + self.heads } else { 2 * self.inner }
    }

    /// The values one block's state holds: the convolution's last inputs and the scan's state.
    pub fn state_len(&self) -> (usize, usize) {
        ((self.conv - 1) * self.conv_channels(), self.inner * self.state)
    }

    /// The sizes fit together: heads of whole values, groups of whole heads.
    pub fn check(&self) -> Result<()> {
        if self.inner == 0 || self.state == 0 || self.conv == 0 {
            bail!("a Mamba block of width {}, state {} and convolution {} is empty", self.inner, self.state, self.conv);
        }
        if self.v2() && (!self.inner.is_multiple_of(self.heads) || self.groups == 0 || !self.heads.is_multiple_of(self.groups)) {
            bail!("{} heads do not split a width of {} into {} groups", self.heads, self.inner, self.groups);
        }
        if !self.v2() && self.dt_rank == 0 {
            bail!("a Mamba block needs a time_step_rank above 0");
        }
        Ok(())
    }
}

/// A Mamba model's config: no attention, no rotation; `context` is only how
/// long a cache may get.
pub(crate) fn ssm_config(arch: &str, vocab: usize, dim: usize, layers: usize, eps: f32, tied: bool, ssm: Ssm) -> Result<DecoderConfig> {
    ssm.check()?;
    Ok(DecoderConfig {
        arch: arch.to_string(),
        vocab,
        dim,
        layers,
        heads: 1,
        kv_heads: 1,
        head_dim: 1,
        ffn: 0,
        context: SSM_CONTEXT,
        eps,
        norm_plus_one: false,
        act: Act::Silu,
        embed_scale: None,
        qk_norm: false,
        bias: Bias::None,
        sliding_window: None,
        tied,
        rope: Rope { theta: 10000.0, dims: 0, style: RopeStyle::Neox, scaling: RopeScaling::None },
        experts: None,
        sandwich: false,
        attn_softcap: None,
        final_softcap: None,
        attn_scale: None,
        local_layers: Vec::new(),
        rope_local: None,
        mla: None,
        router: Router::Softmax,
        dense_first: 0,
        expert_ffn: 0,
        shared_experts: 0,
        layer_norm: false,
        parallel: false,
        gated: true,
        ssm: Some(ssm),
        rwkv: None,
        alibi: false,
        mrope: None,
    })
}

/// How long a Mamba model's sequence may get: its state does not grow, so
/// this only bounds a cache's position count (what llama.cpp's converter writes too).
pub const SSM_CONTEXT: usize = 1 << 20;

/// DeepSeek's multi-head latent attention: keys and values come from a small
/// latent vector per position (what the cache keeps) and a key part that
/// rotates, shared by every head.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mla {
    /// The width queries are squeezed to first; `None` projects them directly (V2-Lite).
    pub q_lora: Option<usize>,
    pub kv_lora: usize,
    /// The parts of a query or key head that do not rotate and that do.
    pub nope: usize,
    pub rope: usize,
    /// The width of a value head.
    pub v: usize,
}

/// How a token's router scores choose experts and weigh them.
#[derive(Clone, Debug, PartialEq)]
pub enum Router {
    /// Softmax over all experts, the best `k`, their weights scaled to sum to 1 (Mixtral).
    Softmax,
    /// DeepSeek: softmax (V2) or sigmoid (V3) scores; the experts of the best
    /// `keep` of `groups` groups compete (a group scores its best expert, or
    /// with `sigmoid` its best two after the file's bias); the chosen weights
    /// are scaled to sum to 1 when `norm` and then multiplied by `scale`.
    Deepseek { sigmoid: bool, groups: usize, keep: usize, norm: bool, scale: f32 },
}

impl DecoderConfig {
    /// The sliding window of block `layer`, if it has one.
    pub fn window(&self, layer: usize) -> Option<usize> {
        if self.local_layers.is_empty() || self.local_layers.get(layer) == Some(&true) { self.sliding_window } else { None }
    }

    /// Whether block `layer` uses [`DecoderConfig::rope_local`].
    pub fn local_rope(&self, layer: usize) -> bool {
        self.rope_local.is_some() && self.local_layers.get(layer) == Some(&true)
    }

    /// What attention scores are multiplied by.
    pub fn scale(&self) -> f32 {
        self.attn_scale.unwrap_or_else(|| 1.0 / (self.head_dim as f32).sqrt())
    }
}

/// Which blocks of a Gemma model of `layers` blocks have a sliding window
/// when the config does not list them: every second one from the first
/// (Gemma 2), or all but every `pattern`-th (Gemma 3).
pub fn gemma_local_layers(arch: &str, layers: usize, pattern: Option<usize>) -> Vec<bool> {
    match arch {
        "gemma2" => (0..layers).map(|i| i % 2 == 0).collect(),
        _ => {
            let p = pattern.filter(|&p| p > 0).unwrap_or(6);
            (0..layers).map(|i| !(i + 1).is_multiple_of(p)).collect()
        }
    }
}

const FAMILIES: &str = "llama, mistral, mixtral, qwen2, qwen3, gemma, gemma2, gemma3, llava, qwen2_vl, qwen2_5_vl, phi3, deepseek_v2, deepseek_v3, falcon, mamba, falcon_mamba, mamba2, rwkv (and gpt2 through its own loader)";

fn num(cfg: &Value, key: &str) -> Option<f64> {
    cfg.get(key).and_then(Value::as_f64)
}

fn whole(cfg: &Value, key: &str) -> Option<usize> {
    cfg.get(key).and_then(Value::as_u64).map(|v| v as usize)
}

fn need(cfg: &Value, key: &str, file: &Path) -> Result<usize> {
    match whole(cfg, key) {
        Some(v) if v > 0 => Ok(v),
        Some(_) => bail!("{}: \"{key}\" is 0", file.display()),
        None => bail!("{}: no \"{key}\"", file.display()),
    }
}

/// What a scaling needs of the rotation: one LongRoPE factor per pair, and
/// more than two rotating values for dynamic scaling's exponent.
pub(crate) fn check_scaling(s: &RopeScaling, rope_dims: usize) -> Result<()> {
    match s {
        RopeScaling::LongRope { short, long, .. } => {
            for (key, v) in [("short_factor", short), ("long_factor", long)] {
                if v.len() != rope_dims / 2 {
                    bail!("longrope \"{key}\" has {} values, the rotation has {} pairs", v.len(), rope_dims / 2);
                }
                if v.iter().any(|&x| !(x > 0.0 && x.is_finite())) {
                    bail!("longrope \"{key}\" has a value that is not a positive number");
                }
            }
        }
        RopeScaling::Dynamic { .. } if rope_dims <= 2 => bail!("dynamic rope scaling needs more than 2 rotating values a head"),
        _ => {}
    }
    Ok(())
}

/// The defaults of Gemma 3's text config, for the keys a multimodal
/// checkpoint's `text_config` leaves out (transformers' `Gemma3TextConfig`).
const GEMMA3_TEXT_DEFAULTS: &[(&str, f64)] = &[
    ("vocab_size", 262208.0),
    ("hidden_size", 2304.0),
    ("intermediate_size", 9216.0),
    ("num_hidden_layers", 26.0),
    ("num_attention_heads", 8.0),
    ("num_key_value_heads", 4.0),
    ("head_dim", 256.0),
    ("max_position_embeddings", 131072.0),
    ("rms_norm_eps", 1e-6),
    ("query_pre_attn_scalar", 256.0),
    ("sliding_window", 4096.0),
    ("rope_local_base_freq", 10000.0),
    ("sliding_window_pattern", 6.0),
];

/// The defaults of Llama's config, for the keys a LLaVA checkpoint's
/// `text_config` leaves out (transformers' `LlamaConfig`).
const LLAMA_TEXT_DEFAULTS: &[(&str, f64)] = &[
    ("vocab_size", 32000.0),
    ("hidden_size", 4096.0),
    ("intermediate_size", 11008.0),
    ("num_hidden_layers", 32.0),
    ("num_attention_heads", 32.0),
    ("max_position_embeddings", 2048.0),
    ("rms_norm_eps", 1e-6),
    ("rope_theta", 10000.0),
];

/// Reads a Hugging Face `config.json` (already parsed) of a supported family.
/// `file` only names the file in messages.
pub fn config_from_hf(cfg: &Value, file: &Path) -> Result<DecoderConfig> {
    let at = file.display();
    let Some(arch) = cfg.get("model_type").and_then(Value::as_str) else { bail!("{at}: no \"model_type\"") };
    if arch == "gemma3" {
        // a model that also sees images: its language part, with the defaults filled in
        let Some(text) = cfg.get("text_config").and_then(Value::as_object) else { bail!("{at}: a gemma3 config needs \"text_config\"") };
        let mut text = text.clone();
        for (k, v) in GEMMA3_TEXT_DEFAULTS {
            if !text.contains_key(*k) {
                let v = if v.fract() == 0.0 && *v >= 1.0 { Value::from(*v as u64) } else { Value::from(*v) };
                text.insert((*k).to_string(), v);
            }
        }
        if !text.contains_key("rope_theta") && !text.contains_key("rope_parameters") {
            text.insert("rope_theta".into(), Value::from(1_000_000.0));
        }
        text.insert("model_type".into(), Value::from("gemma3_text"));
        return config_from_hf(&Value::Object(text), file);
    }
    if arch == "llava" {
        // a Llama that also sees pictures: its language part, with Llama's defaults filled in
        let Some(text) = cfg.get("text_config").and_then(Value::as_object) else { bail!("{at}: a llava config needs \"text_config\"") };
        let mut text = text.clone();
        let kind = text.get("model_type").and_then(Value::as_str).unwrap_or("llama").to_string();
        if kind == "llama" {
            for (k, v) in LLAMA_TEXT_DEFAULTS {
                if !text.contains_key(*k) {
                    let v = if v.fract() == 0.0 && *v >= 1.0 { Value::from(*v as u64) } else { Value::from(*v) };
                    text.insert((*k).to_string(), v);
                }
            }
        }
        if !text.contains_key("tie_word_embeddings") {
            text.insert("tie_word_embeddings".into(), cfg.get("tie_word_embeddings").cloned().unwrap_or(Value::Bool(false)));
        }
        text.insert("model_type".into(), Value::from(kind));
        return config_from_hf(&Value::Object(text), file);
    }
    if arch == "qwen2_vl" || arch == "qwen2_5_vl" {
        return qwen2_vl_from_hf(cfg, file);
    }
    if arch == "falcon" {
        return falcon_from_hf(cfg, file);
    }
    if matches!(arch, "mamba" | "falcon_mamba" | "mamba2") {
        return mamba_from_hf(arch, cfg, file);
    }
    if arch == "rwkv" {
        return rwkv_from_hf(cfg, file);
    }
    if !matches!(arch, "llama" | "mistral" | "mixtral" | "qwen2" | "qwen3" | "gemma" | "gemma2" | "gemma3_text" | "phi3" | "deepseek_v2" | "deepseek_v3") {
        bail!("{at}: \"{arch}\" models are not supported; these are: {FAMILIES}");
    }
    let deepseek = arch.starts_with("deepseek");
    let vocab = need(cfg, "vocab_size", file)?;
    let dim = need(cfg, "hidden_size", file)?;
    let layers = need(cfg, "num_hidden_layers", file)?;
    let heads = need(cfg, "num_attention_heads", file)?;
    let mla = if deepseek {
        Some(Mla {
            q_lora: whole(cfg, "q_lora_rank").filter(|&r| r > 0),
            kv_lora: need(cfg, "kv_lora_rank", file)?,
            nope: need(cfg, "qk_nope_head_dim", file)?,
            rope: need(cfg, "qk_rope_head_dim", file)?,
            v: need(cfg, "v_head_dim", file)?,
        })
    } else {
        None
    };
    // every head reads the one latent, so there are as many key/value heads as query heads
    let kv_heads = if deepseek { heads } else { whole(cfg, "num_key_value_heads").unwrap_or(heads) };
    let head_dim = match &mla {
        Some(m) => m.nope + m.rope,
        None => whole(cfg, "head_dim").unwrap_or(dim / heads),
    };
    let ffn = need(cfg, "intermediate_size", file)?;
    let context = need(cfg, "max_position_embeddings", file)?;
    if kv_heads == 0 || !heads.is_multiple_of(kv_heads) {
        bail!("{at}: {kv_heads} key/value heads do not divide {heads} heads");
    }
    if head_dim == 0 {
        bail!("{at}: the head size is 0");
    }
    let eps = num(cfg, "rms_norm_eps").unwrap_or(1e-6) as f32;
    // Gemma's config keeps the real activation in hidden_activation (hidden_act may be a stale "gelu")
    let act_name = cfg.get("hidden_activation").and_then(Value::as_str).or_else(|| cfg.get("hidden_act").and_then(Value::as_str)).unwrap_or("silu");
    let act = match act_name {
        "silu" | "swish" => Act::Silu,
        "gelu_pytorch_tanh" | "gelu" | "gelu_new" | "gelu_fast" => Act::GeluTanh,
        other => bail!("{at}: activation \"{other}\" is not supported"),
    };
    if cfg.get("mlp_bias").and_then(Value::as_bool) == Some(true) {
        bail!("{at}: feed-forward biases (mlp_bias) are not supported");
    }

    // transformers 5 writes rope_parameters (theta and scaling together; Gemma 3
    // one set per kind of block); older files rope_scaling + rope_theta
    let params = [cfg.get("rope_scaling"), cfg.get("rope_parameters")].into_iter().flatten().find(|v| v.is_object()).cloned().unwrap_or(Value::Null);
    let global = params.get("full_attention").filter(|v| v.is_object()).unwrap_or(&params);
    let theta = num(cfg, "rope_theta").or_else(|| num(global, "rope_theta")).unwrap_or(10000.0) as f32;
    let partial = num(cfg, "partial_rotary_factor").or_else(|| num(&params, "partial_rotary_factor")).unwrap_or(1.0);
    let rope_dims = match &mla {
        Some(m) => m.rope,
        None => (head_dim as f64 * partial) as usize,
    };
    if rope_dims == 0 || rope_dims > head_dim || !rope_dims.is_multiple_of(2) {
        bail!("{at}: partial_rotary_factor {partial} gives {rope_dims} rotating values of a head of {head_dim}");
    }
    // DeepSeek rotates neighbouring values (V3's rope_interleave reorders them first, the same pairs)
    let style = if deepseek { RopeStyle::Interleaved } else { RopeStyle::Neox };
    let rope = Rope { theta, dims: rope_dims, style, scaling: rope_scaling(cfg, global, context, rope_dims, file)? };

    let gemma = arch.starts_with("gemma");
    let gemma23 = matches!(arch, "gemma2" | "gemma3_text");
    let sliding_window = if cfg.get("use_sliding_window").and_then(Value::as_bool) == Some(false) { None } else { whole(cfg, "sliding_window").filter(|&w| w > 0) };
    let local_layers = match cfg.get("layer_types").and_then(Value::as_array) {
        Some(types) if sliding_window.is_some() => {
            if types.len() != layers {
                bail!("{at}: \"layer_types\" lists {} blocks, the model has {layers}", types.len());
            }
            types.iter().map(|t| t.as_str() == Some("sliding_attention")).collect()
        }
        _ if gemma23 => gemma_local_layers(arch, layers, whole(cfg, "sliding_window_pattern").or_else(|| whole(cfg, "_sliding_window_pattern"))),
        _ => Vec::new(),
    };
    let rope_local = if arch == "gemma3_text" {
        // the blocks with a window turn at their own speed, unscaled unless the file says otherwise
        match params.get("sliding_attention").filter(|v| v.is_object()) {
            Some(p) => Some(Rope { theta: num(p, "rope_theta").unwrap_or(10000.0) as f32, dims: rope_dims, style: RopeStyle::Neox, scaling: rope_scaling(cfg, p, context, rope_dims, file)? }),
            None => Some(Rope { theta: num(cfg, "rope_local_base_freq").unwrap_or(10000.0) as f32, dims: rope_dims, style: RopeStyle::Neox, scaling: RopeScaling::None }),
        }
    } else {
        None
    };
    let tied = cfg.get("tie_word_embeddings").and_then(Value::as_bool).unwrap_or(gemma) || gemma;
    let bias = if arch == "qwen2" {
        Bias::Qkv
    } else if cfg.get("attention_bias").and_then(Value::as_bool) == Some(true) {
        Bias::All
    } else {
        Bias::None
    };
    let experts = match arch {
        "mixtral" => Some((need(cfg, "num_local_experts", file)?, need(cfg, "num_experts_per_tok", file)?)),
        _ if deepseek => whole(cfg, "n_routed_experts").filter(|&n| n > 0).map(|n| (n, whole(cfg, "num_experts_per_tok").unwrap_or(1))),
        _ => None,
    };
    let router = if deepseek {
        let v3 = arch == "deepseek_v3";
        // V2's "greedy" picks among all experts; transformers' V2 never rescales the chosen weights
        let grouped = v3 || cfg.get("topk_method").and_then(Value::as_str) == Some("group_limited_greedy");
        let groups = if grouped { whole(cfg, "n_group").filter(|&g| g > 0).unwrap_or(1) } else { 1 };
        let keep = if grouped { whole(cfg, "topk_group").filter(|&g| g > 0).unwrap_or(groups) } else { 1 };
        if let Some((n, _)) = experts
            && (!n.is_multiple_of(groups) || keep > groups)
        {
            bail!("{at}: {n} experts do not split into {groups} groups of which {keep} are kept");
        }
        let norm = v3 && cfg.get("norm_topk_prob").and_then(Value::as_bool) == Some(true);
        Router::Deepseek { sigmoid: v3, groups, keep, norm, scale: num(cfg, "routed_scaling_factor").unwrap_or(1.0) as f32 }
    } else {
        Router::Softmax
    };
    // DeepSeek V3 scales the scores by YaRN's mscale twice (transformers' DeepseekV3Attention)
    let ds_scale = match (&mla, &rope.scaling) {
        (Some(_), s) if arch == "deepseek_v3" && *s != RopeScaling::None => {
            let all_dim = num(global, "mscale_all_dim").unwrap_or(0.0);
            let factor = num(global, "factor").unwrap_or(1.0);
            (all_dim != 0.0).then(|| {
                let m = if factor <= 1.0 { 1.0 } else { 0.1 * all_dim * factor.ln() + 1.0 };
                ((head_dim as f64).powf(-0.5) * m * m) as f32
            })
        }
        _ => None,
    };
    let cap = |key: &str| num(cfg, key).filter(|&c| c > 0.0).map(|c| c as f32);
    Ok(DecoderConfig {
        // one name for Gemma 3 whether the file holds only its text part or not, as in GGUF
        arch: if arch == "gemma3_text" { "gemma3".to_string() } else { arch.to_string() },
        vocab,
        dim,
        layers,
        heads,
        kv_heads,
        head_dim,
        ffn,
        context,
        eps,
        norm_plus_one: gemma,
        act,
        embed_scale: gemma.then(|| (dim as f32).sqrt()),
        qk_norm: matches!(arch, "qwen3" | "gemma3_text"),
        bias,
        sliding_window,
        tied,
        rope,
        experts,
        sandwich: gemma23,
        attn_softcap: if gemma23 { cap("attn_logit_softcapping") } else { None },
        final_softcap: if gemma23 { cap("final_logit_softcapping") } else { None },
        attn_scale: if gemma23 { num(cfg, "query_pre_attn_scalar").filter(|&s| s > 0.0).map(|s| s.powf(-0.5) as f32) } else { ds_scale },
        local_layers,
        rope_local,
        mla,
        router,
        dense_first: if deepseek { whole(cfg, "first_k_dense_replace").unwrap_or(0) } else { 0 },
        expert_ffn: if deepseek { need(cfg, "moe_intermediate_size", file)? } else { ffn },
        shared_experts: if deepseek { whole(cfg, "n_shared_experts").unwrap_or(0) } else { 0 },
        layer_norm: false,
        parallel: false,
        gated: true,
        ssm: None,
        rwkv: None,
        alibi: false,
        mrope: None,
    })
}

/// Mamba's, FalconMamba's and Mamba 2's `config.json` (transformers'
/// `MambaConfig`, `FalconMambaConfig` and `Mamba2Config` and their defaults).
fn mamba_from_hf(arch: &str, cfg: &Value, file: &Path) -> Result<DecoderConfig> {
    let at = file.display();
    let flag = |key: &str, default: bool| cfg.get(key).and_then(Value::as_bool).unwrap_or(default);
    let vocab = need(cfg, "vocab_size", file)?;
    let dim = need(cfg, "hidden_size", file)?;
    let layers = need(cfg, "num_hidden_layers", file)?;
    let v2 = arch == "mamba2";
    let inner = whole(cfg, "intermediate_size").filter(|&n| n > 0).unwrap_or(whole(cfg, "expand").unwrap_or(2) * dim);
    let state = whole(cfg, "state_size").filter(|&n| n > 0).unwrap_or(if v2 { 128 } else { 16 });
    let conv = whole(cfg, "conv_kernel").filter(|&n| n > 0).unwrap_or(4);
    if cfg.get("hidden_act").and_then(Value::as_str).is_some_and(|a| !matches!(a, "silu" | "swish")) {
        bail!("{at}: a Mamba activation other than silu is not supported");
    }
    let ssm = if v2 {
        if !flag("rms_norm", true) {
            bail!("{at}: Mamba 2 without its gated norm (rms_norm false) is not supported");
        }
        let heads = need(cfg, "num_heads", file)?;
        let head_dim = whole(cfg, "head_dim").filter(|&n| n > 0).unwrap_or(64);
        // transformers' mixer is expand x hidden_size wide, whatever the heads say
        if heads * head_dim != inner {
            bail!("{at}: {heads} heads of {head_dim} do not make a width of {inner}");
        }
        let limit = cfg.get("time_step_limit").and_then(Value::as_array);
        let bound = |i: usize, default: f32| limit.and_then(|a| a.get(i)).and_then(Value::as_f64).map_or(default, |v| v as f32);
        Ssm { inner, state, conv, dt_rank: 0, heads, groups: whole(cfg, "n_groups").filter(|&n| n > 0).unwrap_or(1), bcdt_eps: None, dt_limit: (bound(0, 0.0), bound(1, f32::INFINITY)) }
    } else {
        // "auto" (or nothing) is a sixteenth of the width, rounded up
        let dt_rank = whole(cfg, "time_step_rank").unwrap_or(dim.div_ceil(16));
        let bcdt_eps = (arch == "falcon_mamba").then(|| num(cfg, "mixer_rms_eps").unwrap_or(1e-6) as f32);
        Ssm { inner, state, conv, dt_rank, heads: 0, groups: 1, bcdt_eps, dt_limit: (0.0, f32::INFINITY) }
    };
    let eps = num(cfg, "layer_norm_epsilon").unwrap_or(1e-5) as f32;
    ssm_config(arch, vocab, dim, layers, eps, flag("tie_word_embeddings", !v2), ssm).map_err(|e| MlError(format!("{at}: {}", e.0)))
}

/// RWKV-4's `config.json` (transformers' `RwkvConfig` and its defaults). Its
/// `rescale_every` only halves the weights and the stream every few blocks to
/// keep float16 in range; in float32 the answer is the same without it.
fn rwkv_from_hf(cfg: &Value, file: &Path) -> Result<DecoderConfig> {
    let at = file.display();
    let vocab = need(cfg, "vocab_size", file)?;
    let dim = need(cfg, "hidden_size", file)?;
    let layers = need(cfg, "num_hidden_layers", file)?;
    let att = whole(cfg, "attention_hidden_size").filter(|&n| n > 0).unwrap_or(dim);
    let ffn = whole(cfg, "intermediate_size").filter(|&n| n > 0).unwrap_or(4 * dim);
    let eps = num(cfg, "layer_norm_epsilon").unwrap_or(1e-5) as f32;
    let tied = cfg.get("tie_word_embeddings").and_then(Value::as_bool).unwrap_or(false);
    if vocab == 0 || dim == 0 {
        bail!("{at}: an RWKV model needs a vocabulary and a width");
    }
    let mut c = ssm_config("rwkv", vocab, dim, layers, eps, tied, Ssm { inner: 1, state: 1, conv: 1, dt_rank: 1, heads: 0, groups: 1, bcdt_eps: None, dt_limit: (0.0, f32::INFINITY) })?;
    c.ssm = None;
    c.rwkv = Some(att);
    c.ffn = ffn;
    c.layer_norm = true;
    Ok(c)
}
/// Qwen2-VL's and Qwen2.5-VL's `config.json`: a Qwen2 whose rotation comes
/// in three parts. Older files keep the language model's keys beside
/// `vision_config`, transformers 5 under `text_config`.
fn qwen2_vl_from_hf(cfg: &Value, file: &Path) -> Result<DecoderConfig> {
    let at = file.display();
    let Some(top) = cfg.as_object() else { bail!("{at}: the config is not an object") };
    let mut text = top.clone();
    text.remove("vision_config");
    if let Some(inner) = cfg.get("text_config").and_then(Value::as_object) {
        text.extend(inner.clone());
    }
    text.remove("text_config");
    text.insert("model_type".into(), Value::from("qwen2"));
    let text = Value::Object(text);
    let mut c = config_from_hf(&text, file)?;
    let params = [text.get("rope_scaling"), text.get("rope_parameters")].into_iter().flatten().find(|v| v.is_object()).cloned().unwrap_or(Value::Null);
    let parts: Vec<usize> = params.get("mrope_section").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).map(|n| n as usize).collect()).unwrap_or_default();
    let &[t, h, w] = parts.as_slice() else { bail!("{at}: Qwen2-VL needs \"mrope_section\" of three numbers in its rope parameters") };
    if t + h + w != c.rope.dims / 2 {
        bail!("{at}: mrope_section {parts:?} does not add up to the {} rotating pairs of a head", c.rope.dims / 2);
    }
    c.arch = cfg["model_type"].as_str().unwrap_or("qwen2_vl").into();
    c.mrope = Some([t, h, w]);
    Ok(c)
}

/// Falcon's `config.json` (transformers' `FalconConfig` and its defaults; the
/// older files' `n_head`, `n_layer` and `n_head_kv` too).
fn falcon_from_hf(cfg: &Value, file: &Path) -> Result<DecoderConfig> {
    let at = file.display();
    let flag = |key: &str, default: bool| cfg.get(key).and_then(Value::as_bool).unwrap_or(default);
    let alias = |a: &str, b: &str| whole(cfg, a).or_else(|| whole(cfg, b));
    let vocab = need(cfg, "vocab_size", file)?;
    let dim = need(cfg, "hidden_size", file)?;
    let Some(layers) = alias("num_hidden_layers", "n_layer").filter(|&n| n > 0) else { bail!("{at}: no \"num_hidden_layers\"") };
    let Some(heads) = alias("num_attention_heads", "n_head").filter(|&n| n > 0) else { bail!("{at}: no \"num_attention_heads\"") };
    let new_arch = flag("new_decoder_architecture", false);
    let kv_heads = if new_arch || !flag("multi_query", true) { alias("num_kv_heads", "n_head_kv").unwrap_or(heads) } else { 1 };
    if kv_heads == 0 || !heads.is_multiple_of(kv_heads) || !dim.is_multiple_of(heads) {
        bail!("{at}: {kv_heads} key/value heads and a width of {dim} do not divide {heads} heads");
    }
    let parallel = flag("parallel_attn", true);
    if new_arch && !parallel {
        bail!("{at}: Falcon's new decoder architecture without parallel attention is not supported");
    }
    let act = match cfg.get("activation").and_then(Value::as_str).unwrap_or("gelu") {
        "gelu" => Act::Gelu,
        "gelu_pytorch_tanh" | "gelu_new" | "gelu_fast" => Act::GeluTanh,
        other => bail!("{at}: activation \"{other}\" is not supported"),
    };
    let head_dim = dim / heads;
    let context = whole(cfg, "max_position_embeddings").filter(|&n| n > 0).unwrap_or(2048);
    let params = [cfg.get("rope_scaling"), cfg.get("rope_parameters")].into_iter().flatten().find(|v| v.is_object()).cloned().unwrap_or(Value::Null);
    let theta = num(cfg, "rope_theta").or_else(|| num(&params, "rope_theta")).unwrap_or(10000.0) as f32;
    let rope = Rope { theta, dims: head_dim, style: RopeStyle::Neox, scaling: rope_scaling(cfg, &params, context, head_dim, file)? };
    Ok(DecoderConfig {
        arch: "falcon".to_string(),
        vocab,
        dim,
        layers,
        heads,
        kv_heads,
        head_dim,
        ffn: whole(cfg, "ffn_hidden_size").filter(|&n| n > 0).unwrap_or(4 * dim),
        context,
        eps: num(cfg, "layer_norm_epsilon").unwrap_or(1e-5) as f32,
        norm_plus_one: false,
        act,
        embed_scale: None,
        qk_norm: false,
        // falcon-rw: every projection, the feed-forward part's too, has a bias
        bias: if flag("bias", false) { Bias::All } else { Bias::None },
        sliding_window: None,
        tied: flag("tie_word_embeddings", true),
        rope,
        experts: None,
        sandwich: false,
        attn_softcap: None,
        final_softcap: None,
        attn_scale: None,
        local_layers: Vec::new(),
        rope_local: None,
        mla: None,
        router: Router::Softmax,
        dense_first: 0,
        expert_ffn: 0,
        shared_experts: 0,
        layer_norm: true,
        parallel,
        gated: false,
        ssm: None,
        rwkv: None,
        alibi: flag("alibi", false),
        mrope: None,
    })
}

/// The scaling of a rotation described by `params` (`rope_scaling`, or one set
/// of `rope_parameters`) for a model of `context` positions.
fn rope_scaling(cfg: &Value, params: &Value, context: usize, rope_dims: usize, file: &Path) -> Result<RopeScaling> {
    let at = file.display();
    let kind = params.get("rope_type").or_else(|| params.get("type")).and_then(Value::as_str).unwrap_or("default");
    let factor = || -> Result<f32> {
        match num(params, "factor") {
            Some(f) if f > 0.0 => Ok(f as f32),
            _ => bail!("{at}: rope scaling \"{kind}\" needs a positive \"factor\""),
        }
    };
    let scaling = match kind {
        // Qwen2-VL's rotation in parts is the plain one per part
        "default" | "mrope" => RopeScaling::None,
        "linear" => RopeScaling::Linear { factor: factor()? },
        "llama3" => {
            let low = num(params, "low_freq_factor").unwrap_or(1.0) as f32;
            let high = num(params, "high_freq_factor").unwrap_or(4.0) as f32;
            if high <= low {
                bail!("{at}: llama3 rope scaling needs high_freq_factor above low_freq_factor");
            }
            let original = whole(params, "original_max_position_embeddings").unwrap_or(8192);
            RopeScaling::Llama3 { factor: factor()?, low_freq_factor: low, high_freq_factor: high, original_context: original }
        }
        // dynamic stretches past max_position_embeddings itself (transformers ignores
        // original_max_position_embeddings for it)
        "dynamic" => RopeScaling::Dynamic { factor: factor()?, original_context: context },
        "yarn" | "longrope" => {
            // Phi-3 keeps the trained length outside the rope parameters, and that one wins
            let original = whole(cfg, "original_max_position_embeddings").or_else(|| whole(params, "original_max_position_embeddings")).unwrap_or(context);
            if original == 0 {
                bail!("{at}: rope scaling \"{kind}\" has original_max_position_embeddings 0");
            }
            // without a factor both take how far the context was stretched
            let factor = match num(params, "factor") {
                Some(f) if f > 0.0 => f,
                Some(_) => bail!("{at}: rope scaling \"{kind}\" needs a positive \"factor\""),
                None => context as f64 / original as f64,
            };
            let given = num(params, "attention_factor");
            if kind == "yarn" {
                // 0 or a missing value means the default, as transformers' `or` does
                let beta = |key: &str, default: f64| num(params, key).filter(|&b| b != 0.0).unwrap_or(default) as f32;
                RopeScaling::Yarn {
                    factor: factor as f32,
                    original_context: original,
                    beta_fast: beta("beta_fast", 32.0),
                    beta_slow: beta("beta_slow", 1.0),
                    truncate: params.get("truncate").and_then(Value::as_bool).unwrap_or(true),
                    attention_factor: given.unwrap_or_else(|| yarn_attention_factor(factor, num(params, "mscale"), num(params, "mscale_all_dim"))) as f32,
                }
            } else {
                let list = |key: &str| -> Result<Vec<f32>> {
                    match params.get(key).and_then(Value::as_array) {
                        Some(a) => a.iter().map(|v| v.as_f64().map(|x| x as f32).ok_or_else(|| MlError(format!("{at}: \"{key}\" holds {v}, not a number")))).collect(),
                        None => bail!("{at}: longrope rope scaling needs \"{key}\""),
                    }
                };
                let attention_factor = given.unwrap_or_else(|| if factor <= 1.0 { 1.0 } else { (1.0 + factor.ln() / (original as f64).ln()).sqrt() });
                RopeScaling::LongRope { short: list("short_factor")?, long: list("long_factor")?, original_context: original, attention_factor: attention_factor as f32 }
            }
        }
        t => bail!("{at}: rope scaling \"{t}\" is not supported; these are: linear, dynamic, llama3, yarn, longrope"),
    };
    check_scaling(&scaling, rope_dims).map_err(|e| MlError(format!("{at}: {e}")))?;
    Ok(scaling)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(rel: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("llm").join(rel)
    }

    fn read(rel: &str) -> DecoderConfig {
        let p = fixture(rel);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        config_from_hf(&v, &p).unwrap()
    }

    #[test]
    fn hf_configs_of_every_family() {
        let llama = read("configs/llama31.json");
        assert_eq!((llama.arch.as_str(), llama.heads, llama.kv_heads, llama.head_dim), ("llama", 32, 8, 128));
        assert_eq!(llama.bias, Bias::None);
        assert!(matches!(llama.rope.scaling, RopeScaling::Llama3 { original_context: 8192, .. }));
        assert_eq!(llama.rope.theta, 500000.0);
        assert!(!llama.tied && llama.experts.is_none() && llama.sliding_window.is_none());

        let qwen2 = read("configs/qwen2.json");
        assert_eq!(qwen2.bias, Bias::Qkv);
        assert!(qwen2.tied);
        assert_eq!(qwen2.sliding_window, None, "use_sliding_window: false turns the window off");
        assert_eq!(qwen2.head_dim, 64);

        let qwen3 = read("configs/qwen3.json");
        assert!(qwen3.qk_norm);
        assert_eq!(qwen3.head_dim, 128, "Qwen3 gives head_dim apart from hidden_size / heads");
        assert_eq!(qwen3.bias, Bias::None);

        let gemma = read("configs/gemma.json");
        assert!(gemma.norm_plus_one && gemma.embed_scale == Some((gemma.dim as f32).sqrt()));
        assert_eq!(gemma.act, Act::GeluTanh);
        assert!(gemma.tied, "Gemma always ties");
        assert_eq!(gemma.head_dim, 256);

        let phi3 = read("configs/phi3.json");
        assert_eq!(phi3.rope.dims, phi3.head_dim / 2);
        assert_eq!(phi3.act, Act::Silu);

        let mixtral = read("configs/mixtral.json");
        assert_eq!(mixtral.experts, Some((8, 2)));
        assert_eq!(mixtral.sliding_window, None);

        let mistral = read("configs/mistral.json");
        assert_eq!(mistral.sliding_window, Some(4096));
        assert_eq!(mistral.kv_heads, 8);

        // the tiny models transformers 5 wrote (rope_parameters instead of rope_scaling)
        let tiny = read("tiny_llama/config.json");
        assert!(matches!(tiny.rope.scaling, RopeScaling::Llama3 { original_context: 16, .. }));
        assert_eq!(read("tiny_phi3/config.json").rope.dims, 4);
    }

    #[test]
    fn llama3_rope_matches_transformers() {
        let cfg = read("configs/llama31.json");
        let want: Vec<f64> = serde_json::from_str(&std::fs::read_to_string(fixture("configs/llama31_inv_freq.json")).unwrap()).unwrap();
        let got = cfg.rope.inv_freq();
        assert_eq!(got.len(), 64);
        for (i, (&g, &w)) in got.iter().zip(&want).enumerate() {
            let rel = ((g as f64 - w) / w).abs();
            assert!(rel <= 1e-6, "pair {i}: {g} against transformers' {w} ({rel:e} apart)");
        }
    }

    #[test]
    fn scaled_rope_configs_read_like_transformers() {
        let yarn = read("tiny_llama_rope_yarn/config.json");
        let RopeScaling::Yarn { factor, original_context, attention_factor, .. } = yarn.rope.scaling else { panic!("{:?}", yarn.rope.scaling) };
        assert_eq!((factor, original_context), (4.0, 16));
        // mscale 1 over mscale_all_dim 0.5, as transformers printed when it made the fixture
        assert!((attention_factor - 1.064_821_6).abs() < 1e-6, "{attention_factor}");
        let long = read("tiny_llama_rope_longrope/config.json");
        assert!((long.rope.attention_factor() - 1.224_744_9).abs() < 1e-6, "{}", long.rope.attention_factor());
        assert_eq!(long.rope.stretches_past(), Some(16));
        assert_ne!(long.rope.inv_freq_for(16), long.rope.inv_freq_for(17), "the long factors start past 16");
        let dynamic = read("tiny_llama_rope_dynamic/config.json");
        assert_eq!(dynamic.rope.scaling, RopeScaling::Dynamic { factor: 4.0, original_context: 16 });
        assert_eq!(dynamic.rope.inv_freq_for(10), dynamic.rope.inv_freq_for(16));
        assert!(dynamic.rope.inv_freq_for(40)[3] < dynamic.rope.inv_freq_for(16)[3], "a longer sequence turns slower");
        assert_eq!(read("tiny_llama_rope_linear/config.json").rope.scaling, RopeScaling::Linear { factor: 4.0 });
    }

    #[test]
    fn unsupported_configs_name_what_is_missing() {
        let file = Path::new("config.json");
        let base = serde_json::json!({
            "model_type": "llama", "vocab_size": 10, "hidden_size": 8, "num_hidden_layers": 1,
            "num_attention_heads": 2, "intermediate_size": 16, "max_position_embeddings": 32,
        });
        assert!(config_from_hf(&base, file).is_ok());
        let mut g2 = base.clone();
        g2["model_type"] = "bloom".into();
        let e = config_from_hf(&g2, file).unwrap_err();
        assert!(e.0.contains("bloom") && e.0.contains("rwkv") && e.0.contains("gemma3") && e.0.contains("falcon"), "{e}");
        let mut other = base.clone();
        other["rope_scaling"] = serde_json::json!({"rope_type": "proportional", "factor": 4.0});
        let e = config_from_hf(&other, file).unwrap_err();
        assert!(e.0.contains("proportional") && e.0.contains("yarn, longrope"), "{e}");
        // a LongRoPE factor list must have one value per rotating pair
        let mut short = base.clone();
        short["rope_scaling"] = serde_json::json!({"rope_type": "longrope", "short_factor": [1.0], "long_factor": [1.0, 2.0]});
        let e = config_from_hf(&short, file).unwrap_err();
        assert!(e.0.contains("short_factor") && e.0.contains("2 pairs"), "{e}");
        let mut yarn = base.clone();
        yarn["rope_scaling"] = serde_json::json!({"rope_type": "yarn", "factor": 4.0, "original_max_position_embeddings": 8});
        let RopeScaling::Yarn { attention_factor, beta_fast, beta_slow, truncate, original_context: 8, .. } = config_from_hf(&yarn, file).unwrap().rope.scaling else { panic!("not yarn") };
        assert!((attention_factor as f64 - (0.1 * 4f64.ln() + 1.0)).abs() < 1e-6 && beta_fast == 32.0 && beta_slow == 1.0 && truncate);
        let mut old = base.clone();
        old["rope_scaling"] = serde_json::json!({"type": "linear", "factor": 2.0});
        assert_eq!(config_from_hf(&old, file).unwrap().rope.scaling, RopeScaling::Linear { factor: 2.0 });
        let mut odd = base;
        odd["num_key_value_heads"] = 3.into();
        assert!(config_from_hf(&odd, file).is_err());
    }
}
