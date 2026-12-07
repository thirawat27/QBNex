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
}

const FAMILIES: &str = "llama, mistral, mixtral, qwen2, qwen3, gemma, phi3 (and gpt2 through its own loader)";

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

/// Reads a Hugging Face `config.json` (already parsed) of a supported family.
/// `file` only names the file in messages.
pub fn config_from_hf(cfg: &Value, file: &Path) -> Result<DecoderConfig> {
    let at = file.display();
    let Some(arch) = cfg.get("model_type").and_then(Value::as_str) else { bail!("{at}: no \"model_type\"") };
    if !matches!(arch, "llama" | "mistral" | "mixtral" | "qwen2" | "qwen3" | "gemma" | "phi3") {
        bail!("{at}: \"{arch}\" models are not supported; these are: {FAMILIES}");
    }
    let vocab = need(cfg, "vocab_size", file)?;
    let dim = need(cfg, "hidden_size", file)?;
    let layers = need(cfg, "num_hidden_layers", file)?;
    let heads = need(cfg, "num_attention_heads", file)?;
    let kv_heads = whole(cfg, "num_key_value_heads").unwrap_or(heads);
    let head_dim = whole(cfg, "head_dim").unwrap_or(dim / heads);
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

    // transformers 5 writes rope_parameters (theta and scaling together); older files rope_scaling + rope_theta
    let params = [cfg.get("rope_scaling"), cfg.get("rope_parameters")].into_iter().flatten().find(|v| v.is_object()).cloned().unwrap_or(Value::Null);
    let theta = num(cfg, "rope_theta").or_else(|| num(&params, "rope_theta")).unwrap_or(10000.0) as f32;
    let partial = num(cfg, "partial_rotary_factor").or_else(|| num(&params, "partial_rotary_factor")).unwrap_or(1.0);
    let kind = params.get("rope_type").or_else(|| params.get("type")).and_then(Value::as_str).unwrap_or("default");
    let factor = || -> Result<f32> {
        match num(&params, "factor") {
            Some(f) if f > 0.0 => Ok(f as f32),
            _ => bail!("{at}: rope scaling \"{kind}\" needs a positive \"factor\""),
        }
    };
    let scaling = match kind {
        "default" => RopeScaling::None,
        "linear" => RopeScaling::Linear { factor: factor()? },
        "llama3" => {
            let low = num(&params, "low_freq_factor").unwrap_or(1.0) as f32;
            let high = num(&params, "high_freq_factor").unwrap_or(4.0) as f32;
            if high <= low {
                bail!("{at}: llama3 rope scaling needs high_freq_factor above low_freq_factor");
            }
            let original = whole(&params, "original_max_position_embeddings").unwrap_or(8192);
            RopeScaling::Llama3 { factor: factor()?, low_freq_factor: low, high_freq_factor: high, original_context: original }
        }
        // dynamic stretches past max_position_embeddings itself (transformers ignores
        // original_max_position_embeddings for it)
        "dynamic" => RopeScaling::Dynamic { factor: factor()?, original_context: context },
        "yarn" | "longrope" => {
            // Phi-3 keeps the trained length outside the rope parameters, and that one wins
            let original = whole(cfg, "original_max_position_embeddings").or_else(|| whole(&params, "original_max_position_embeddings")).unwrap_or(context);
            if original == 0 {
                bail!("{at}: rope scaling \"{kind}\" has original_max_position_embeddings 0");
            }
            // without a factor both take how far the context was stretched
            let factor = match num(&params, "factor") {
                Some(f) if f > 0.0 => f,
                Some(_) => bail!("{at}: rope scaling \"{kind}\" needs a positive \"factor\""),
                None => context as f64 / original as f64,
            };
            let given = num(&params, "attention_factor");
            if kind == "yarn" {
                // 0 or a missing value means the default, as transformers' `or` does
                let beta = |key: &str, default: f64| num(&params, key).filter(|&b| b != 0.0).unwrap_or(default) as f32;
                RopeScaling::Yarn {
                    factor: factor as f32,
                    original_context: original,
                    beta_fast: beta("beta_fast", 32.0),
                    beta_slow: beta("beta_slow", 1.0),
                    truncate: params.get("truncate").and_then(Value::as_bool).unwrap_or(true),
                    attention_factor: given.unwrap_or_else(|| yarn_attention_factor(factor, num(&params, "mscale"), num(&params, "mscale_all_dim"))) as f32,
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
    let rope_dims = (head_dim as f64 * partial) as usize;
    if rope_dims == 0 || rope_dims > head_dim || !rope_dims.is_multiple_of(2) {
        bail!("{at}: partial_rotary_factor {partial} gives {rope_dims} rotating values of a head of {head_dim}");
    }
    check_scaling(&scaling, rope_dims).map_err(|e| MlError(format!("{at}: {e}")))?;

    let sliding_window = if cfg.get("use_sliding_window").and_then(Value::as_bool) == Some(false) { None } else { whole(cfg, "sliding_window").filter(|&w| w > 0) };
    let gemma = arch == "gemma";
    let tied = cfg.get("tie_word_embeddings").and_then(Value::as_bool).unwrap_or(gemma) || gemma;
    let bias = if arch == "qwen2" {
        Bias::Qkv
    } else if cfg.get("attention_bias").and_then(Value::as_bool) == Some(true) {
        Bias::All
    } else {
        Bias::None
    };
    let experts = if arch == "mixtral" { Some((need(cfg, "num_local_experts", file)?, need(cfg, "num_experts_per_tok", file)?)) } else { None };
    Ok(DecoderConfig {
        arch: arch.to_string(),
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
        qk_norm: arch == "qwen3",
        bias,
        sliding_window,
        tied,
        rope: Rope { theta, dims: rope_dims, style: RopeStyle::Neox, scaling },
        experts,
    })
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
        g2["model_type"] = "gemma2".into();
        let e = config_from_hf(&g2, file).unwrap_err();
        assert!(e.0.contains("gemma2"), "{e}");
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
