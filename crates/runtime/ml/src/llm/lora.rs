//! LoRA adapters: small trained matrices added to a model's frozen
//! projections, `y = W·x + (alpha / r)·B·(A·x)`, so a model learns something
//! new without changing (or even unpacking) its own weights.
//!
//! The files are PEFT's: `adapter_model.safetensors` with
//! `base_model.model.model.layers.{i}.{self_attn|mlp}.{name}.lora_{A,B}.weight`
//! (A [r, inputs], B [outputs, r]) and `adapter_config.json` (`r`,
//! `lora_alpha`, `target_modules`, ...), so adapters trained here load in
//! transformers and adapters trained there load here.

use std::path::Path;

use serde_json::{Value, json};

use super::Decoder;
use crate::llm::arch::DecoderConfig;
use crate::rng::Rng;
use crate::tensor::Tensor;
use crate::{MlError, Result, bail};

/// How many projections an adapter can sit on.
pub const N: usize = 11;

/// The projections an adapter can sit on, in the order of [`Lora::layers`]:
/// a block's usual ones, then those of DeepSeek's latent attention (whose
/// queries go through `q_a_proj` and `q_b_proj`, or through `q_proj` alone,
/// and whose keys and values come from `kv_a_proj_with_mqa` and `kv_b_proj`).
pub const TARGETS: [&str; N] = ["q_proj", "k_proj", "v_proj", "o_proj", "gate_proj", "up_proj", "down_proj", "q_a_proj", "q_b_proj", "kv_a_proj_with_mqa", "kv_b_proj"];

/// Where latent attention's projections are in [`TARGETS`].
pub const Q_A: usize = 7;
pub const Q_B: usize = 8;
pub const KV_A: usize = 9;
pub const KV_B: usize = 10;

/// The feed-forward part's projections, by their place in [`TARGETS`].
fn is_ffn(which: usize) -> bool {
    (4..7).contains(&which)
}

/// Where each projection is in the checkpoint's names.
fn part(which: usize) -> &'static str {
    if is_ffn(which) { "mlp" } else { "self_attn" }
}

/// One adapter: `a` [r, inputs] and `b` [outputs, r], row-major.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    pub a: Vec<f32>,
    pub b: Vec<f32>,
    pub inputs: usize,
    pub outputs: usize,
}

impl Pair {
    /// The adapter's rank: the rows of A.
    pub fn rank(&self) -> usize {
        self.a.len() / self.inputs.max(1)
    }

    /// `y` [t, outputs] += `scale`·(x·Aᵀ)·Bᵀ for the `t` rows `x` [t, inputs];
    /// `u` gets x·Aᵀ [t, r].
    pub(crate) fn add(&self, x: &[f32], t: usize, scale: f32, y: &mut [f32], u: &mut Vec<f32>) {
        let r = self.rank();
        u.clear();
        u.resize(t * r, 0.0);
        for (xr, ur) in x.chunks_exact(self.inputs).zip(u.chunks_exact_mut(r)) {
            for (uv, ar) in ur.iter_mut().zip(self.a.chunks_exact(self.inputs)) {
                *uv = crate::llm::weights::dot(xr, ar);
            }
        }
        for (yr, ur) in y.chunks_exact_mut(self.outputs).zip(u.chunks_exact(r)) {
            for (yv, br) in yr.iter_mut().zip(self.b.chunks_exact(r)) {
                *yv += scale * crate::llm::weights::dot(ur, br);
            }
        }
    }
}

/// An adapter for every block of one model.
#[derive(Clone, Debug, PartialEq)]
pub struct Lora {
    /// The rank of the adapters made here (one loaded may have others per projection).
    pub rank: usize,
    pub alpha: f32,
    /// What B·A is multiplied by: alpha / rank (alpha / √rank with rsLoRA).
    pub scale: f32,
    /// Per block, an adapter per entry of [`TARGETS`] that has one.
    pub layers: Vec<[Option<Pair>; N]>,
}

/// Inputs and outputs of projection `which` of a block of `c`.
pub(crate) fn shape(c: &DecoderConfig, which: usize) -> (usize, usize) {
    let (qd, kd) = (c.heads * c.head_dim, c.kv_heads * c.head_dim);
    let mla = c.mla.as_ref();
    match which {
        0 => (c.dim, qd),
        1 | 2 => (c.dim, kd),
        // latent attention's heads give `v` values each, not a head's width
        3 => (mla.map_or(qd, |m| c.heads * m.v), c.dim),
        4 | 5 => (c.dim, c.ffn),
        6 => (c.ffn, c.dim),
        7 => (c.dim, mla.and_then(|m| m.q_lora).unwrap_or(0)),
        8 => (mla.and_then(|m| m.q_lora).unwrap_or(0), qd),
        9 => (c.dim, mla.map_or(0, |m| m.kv_lora + m.rope)),
        _ => (mla.map_or(0, |m| m.kv_lora), mla.map_or(0, |m| c.heads * (m.nope + m.v))),
    }
}

/// The projections model `d` has that an adapter can sit on: the attention's,
/// and the feed-forward part's unless it is a mixture of experts.
fn has(d: &Decoder, which: usize) -> bool {
    let c = &d.cfg;
    match (&c.mla, which) {
        _ if is_ffn(which) => c.experts.is_none(),
        (None, w) => w <= 3,
        (Some(m), 0) => m.q_lora.is_none(),
        (Some(m), 7 | 8) => m.q_lora.is_some(),
        (Some(_), w) => matches!(w, 3 | 9 | 10),
    }
}

/// What a new adapter sits on unless told otherwise: every projection of the attention.
pub fn default_targets(d: &Decoder) -> Vec<String> {
    (0..N).filter(|&w| !is_ffn(w) && has(d, w)).map(|w| TARGETS[w].to_string()).collect()
}

/// Refuses a projection the model does not have: in a mixture of experts the
/// feed-forward part is the experts, and latent attention has its own.
fn check_target(d: &Decoder, which: usize) -> Result<()> {
    if !has(d, which) {
        let these = (0..N).filter(|&w| has(d, w)).map(|w| TARGETS[w]).collect::<Vec<_>>().join(", ");
        if is_ffn(which) {
            bail!("{} has a mixture of experts instead of {}: adapters sit on {these}", d.cfg.arch, TARGETS[which]);
        }
        bail!("{} models have no {}: adapters sit on {these}", d.cfg.arch, TARGETS[which]);
    }
    Ok(())
}

/// What PEFT's `rank_pattern` or `alpha_pattern` says for module `name`
/// ("model.layers.3.self_attn.q_proj"): the value of a key the name ends with.
fn pattern(cfg: &Value, key: &str, name: &str) -> Option<f64> {
    cfg.get(key)?.as_object()?.iter().find_map(|(k, v)| {
        let at = name.strip_suffix(k.as_str())?;
        (at.is_empty() || at.ends_with('.')).then(|| v.as_f64()).flatten()
    })
}

impl Lora {
    /// A new adapter of `rank` on `targets` (names of [`TARGETS`]) for every
    /// block of `d`: A random as PEFT starts it (uniform within ±1/√inputs, the
    /// Kaiming bound PEFT uses), B zero, so the model starts out unchanged.
    pub fn new(d: &Decoder, rank: usize, alpha: f32, targets: &[String], seed: u64) -> Result<Lora> {
        if rank == 0 {
            bail!("the adapter's rank must be at least 1");
        }
        let mut on = [false; N];
        for t in targets {
            match TARGETS.iter().position(|n| n == t) {
                Some(i) => {
                    check_target(d, i)?;
                    on[i] = true;
                }
                None => bail!("unknown target \"{t}\"; these are: {}", TARGETS.join(", ")),
            }
        }
        let mut r = Rng::new(seed);
        let layers = (0..d.cfg.layers)
            .map(|_| {
                std::array::from_fn(|w| {
                    on[w].then(|| {
                        let (inputs, outputs) = shape(&d.cfg, w);
                        let bound = 1.0 / (inputs as f32).sqrt();
                        Pair { a: (0..rank * inputs).map(|_| (r.uniform() * 2.0 - 1.0) * bound).collect(), b: vec![0.0; outputs * rank], inputs, outputs }
                    })
                })
            })
            .collect();
        Ok(Lora { rank, alpha, scale: alpha / rank as f32, layers })
    }

    /// The names of the projections that have an adapter.
    pub fn targets(&self) -> Vec<&'static str> {
        (0..N).filter(|&w| self.layers.iter().any(|l| l[w].is_some())).map(|w| TARGETS[w]).collect()
    }

    /// Reads a PEFT adapter folder for `d`.
    pub fn load(dir: &Path, d: &Decoder) -> Result<Lora> {
        let at = |e: String| MlError(format!("{}: {e}", dir.display()));
        let cfg_file = dir.join("adapter_config.json");
        let text = std::fs::read_to_string(&cfg_file).map_err(|e| at(format!("{e} (an adapter folder has adapter_config.json and adapter_model.safetensors)")))?;
        let cfg: Value = serde_json::from_str(&text).map_err(|e| at(e.to_string()))?;
        if let Some(t) = cfg.get("peft_type").and_then(Value::as_str)
            && !t.eq_ignore_ascii_case("lora")
        {
            return Err(at(format!("a {t} adapter is not a LoRA adapter")));
        }
        let rank = cfg.get("r").and_then(Value::as_u64).filter(|&r| r > 0).ok_or_else(|| at("adapter_config.json has no \"r\"".into()))? as usize;
        let alpha = cfg.get("lora_alpha").and_then(Value::as_f64).unwrap_or(rank as f64) as f32;
        let rs = cfg.get("use_rslora").and_then(Value::as_bool) == Some(true);
        let scale = if rs { alpha / (rank as f32).sqrt() } else { alpha / rank as f32 };
        let tensors = crate::io::load_safetensors(&dir.join("adapter_model.safetensors")).map_err(|e| at(e.0))?;
        let c = &d.cfg;
        let (qd, kd) = (c.heads * c.head_dim, c.kv_heads * c.head_dim);
        let mut layers: Vec<[Option<Pair>; N]> = (0..c.layers).map(|_| Default::default()).collect();
        let mut a_of = std::collections::HashMap::new();
        let mut b_of = std::collections::HashMap::new();
        for (name, t) in tensors {
            // base_model.model.model.layers.{i}.{part}.{proj}.lora_{A,B}[.default].weight
            let Some(rest) = name.split_once("layers.").map(|(_, r)| r) else { continue };
            let Some((i, rest)) = rest.split_once('.') else { continue };
            let Ok(i) = i.parse::<usize>() else { continue };
            let rest = rest.replace(".default", "");
            let Some(rest) = rest.strip_suffix(".weight") else { continue };
            let Some((proj, ab)) = rest.rsplit_once('.') else { continue };
            let proj = proj.rsplit('.').next().unwrap_or(proj).to_string();
            match ab {
                "lora_A" => a_of.insert((i, proj), t),
                "lora_B" => b_of.insert((i, proj), t),
                _ => continue,
            };
        }
        for ((i, proj), a) in a_of {
            let Some(b) = b_of.remove(&(i, proj.clone())) else { return Err(at(format!("block {i} {proj} has lora_A and no lora_B"))) };
            if i >= c.layers {
                return Err(at(format!("the adapter has block {i}; the model has {}", c.layers)));
            }
            let (&[ar, ac], &[br, bc]) = (a.shape(), b.shape()) else { return Err(at(format!("block {i} {proj}: lora_A and lora_B are matrices"))) };
            let module = format!("model.layers.{i}.{}.{proj}", if proj.contains("proj") && (proj.starts_with("gate") || proj.starts_with("up") || proj.starts_with("down")) { "mlp" } else { "self_attn" });
            let r = pattern(&cfg, "rank_pattern", &module).map_or(rank, |r| r as usize);
            if ar != r || bc != r {
                return Err(at(format!("block {i} {proj}: rank {ar} and {bc}, adapter_config.json says {r}")));
            }
            // a projection with a rank or alpha of its own: its scale is folded into B
            let alpha_m = pattern(&cfg, "alpha_pattern", &module).map_or(alpha, |a| a as f32);
            let scale_m = if rs { alpha_m / (r as f32).sqrt() } else { alpha_m / r as f32 };
            let fold = if scale == 0.0 { 1.0 } else { scale_m / scale };
            // Phi-3 keeps queries, keys and values in one projection, and gate and up in another
            let pieces: Vec<(usize, usize, usize)> = match proj.as_str() {
                "qkv_proj" => vec![(0, 0, qd), (1, qd, qd + kd), (2, qd + kd, qd + 2 * kd)],
                "gate_up_proj" => vec![(4, 0, c.ffn), (5, c.ffn, 2 * c.ffn)],
                p => match TARGETS.iter().position(|n| *n == p) {
                    Some(w) => vec![(w, 0, br)],
                    None => return Err(at(format!("block {i}: adapters on \"{p}\" are not supported; these are: {}", TARGETS.join(", ")))),
                },
            };
            for (w, r0, r1) in pieces {
                check_target(d, w).map_err(|e| at(e.0))?;
                let (inputs, outputs) = shape(c, w);
                if ac != inputs || r1 - r0 != outputs || r1 > br {
                    return Err(at(format!("block {i} {proj}: lora_A is {ar}x{ac} and lora_B {br}x{bc}, the model needs {r}x{inputs} and {outputs}x{r}")));
                }
                let b = b.data()[r0 * r..r1 * r].iter().map(|v| v * fold).collect();
                layers[i][w] = Some(Pair { a: a.data().to_vec(), b, inputs, outputs });
            }
        }
        if let Some((i, p)) = b_of.into_keys().next() {
            return Err(at(format!("block {i} {p} has lora_B and no lora_A")));
        }
        Ok(Lora { rank, alpha, scale, layers })
    }

    /// Writes the adapter of model `d` as a PEFT folder; `base` names the
    /// model. Phi-3's checkpoints keep queries, keys and values in one
    /// `qkv_proj` and gate and up in one `gate_up_proj`, so for it the adapters
    /// of those parts are written as one each: their A one above the other and
    /// their B side by side, which adds up to the same.
    pub fn save(&self, dir: &Path, base: &str, d: &Decoder) -> Result<()> {
        let joined = d.cfg.arch == "phi3";
        std::fs::create_dir_all(dir).map_err(|e| MlError(format!("{}: {e}", dir.display())))?;
        let mut owned = Vec::new();
        // modules whose rank differs from `r`: PEFT reads theirs from rank_pattern,
        // with an alpha that keeps the scale
        let (mut ranks, mut alphas) = (serde_json::Map::new(), serde_json::Map::new());
        let mut names: Vec<&str> = Vec::new();
        let groups: Vec<(&str, Vec<usize>)> = if joined {
            vec![("qkv_proj", vec![0, 1, 2]), ("o_proj", vec![3]), ("gate_up_proj", vec![4, 5]), ("down_proj", vec![6])]
        } else {
            (0..N).map(|w| (TARGETS[w], vec![w])).collect()
        };
        for (i, l) in self.layers.iter().enumerate() {
            for (name, parts) in &groups {
                let present: Vec<&Pair> = parts.iter().filter_map(|&w| l[w].as_ref()).collect();
                let Some(first) = present.first() else { continue };
                let r: usize = present.iter().map(|p| p.rank()).sum();
                let outputs: usize = parts.iter().map(|&w| shape(&d.cfg, w).1).sum();
                let (mut a, mut b) = (Vec::with_capacity(r * first.inputs), vec![0.0f32; outputs * r]);
                let (mut row, mut col) = (0, 0);
                for &w in parts {
                    match &l[w] {
                        Some(p) => {
                            a.extend_from_slice(&p.a);
                            let pr = p.rank();
                            for o in 0..p.outputs {
                                b[(row + o) * r + col..(row + o) * r + col + pr].copy_from_slice(&p.b[o * pr..(o + 1) * pr]);
                            }
                            row += p.outputs;
                            col += pr;
                        }
                        None => row += shape(&d.cfg, w).1,
                    }
                }
                let at = format!("{}.{name}", part(parts[0]));
                let n = |ab: &str| format!("base_model.model.model.layers.{i}.{at}.lora_{ab}.weight");
                owned.push((n("A"), Tensor::new(&[r, first.inputs], a)?));
                owned.push((n("B"), Tensor::new(&[outputs, r], b)?));
                if r != self.rank {
                    ranks.insert(format!("model.layers.{i}.{at}"), json!(r));
                    alphas.insert(format!("model.layers.{i}.{at}"), json!(self.scale * r as f32));
                }
                if !names.contains(name) {
                    names.push(name);
                }
            }
        }
        let refs: Vec<(String, &Tensor)> = owned.iter().map(|(n, t)| (n.clone(), t)).collect();
        crate::io::save_safetensors(&dir.join("adapter_model.safetensors"), &refs)?;
        let cfg = json!({
            "peft_type": "LORA",
            "task_type": "CAUSAL_LM",
            "r": self.rank,
            "lora_alpha": self.alpha,
            "rank_pattern": ranks,
            "alpha_pattern": alphas,
            "lora_dropout": 0.0,
            "bias": "none",
            "fan_in_fan_out": false,
            "use_rslora": false,
            "target_modules": names,
            "base_model_name_or_path": base,
        });
        let text = serde_json::to_string_pretty(&cfg).map_err(|e| MlError(e.to_string()))?;
        std::fs::write(dir.join("adapter_config.json"), text).map_err(|e| MlError(format!("{}: {e}", dir.display())))
    }
}
