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

/// The projections an adapter can sit on, in the order of [`Lora::layers`].
pub const TARGETS: [&str; 7] = ["q_proj", "k_proj", "v_proj", "o_proj", "gate_proj", "up_proj", "down_proj"];

/// Where each projection is in the checkpoint's names.
fn part(which: usize) -> &'static str {
    if which < 4 { "self_attn" } else { "mlp" }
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
    /// `y` [t, outputs] += `scale`·(x·Aᵀ)·Bᵀ for the `t` rows `x` [t, inputs];
    /// `u` gets x·Aᵀ [t, r].
    pub(crate) fn add(&self, x: &[f32], t: usize, r: usize, scale: f32, y: &mut [f32], u: &mut Vec<f32>) {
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
    pub rank: usize,
    pub alpha: f32,
    /// What B·A is multiplied by: alpha / rank (alpha / √rank with rsLoRA).
    pub scale: f32,
    /// Per block, an adapter per entry of [`TARGETS`] that has one.
    pub layers: Vec<[Option<Pair>; 7]>,
}

/// Inputs and outputs of projection `which` of a block of `c`.
fn shape(c: &DecoderConfig, which: usize) -> (usize, usize) {
    let (qd, kd) = (c.heads * c.head_dim, c.kv_heads * c.head_dim);
    match which {
        0 => (c.dim, qd),
        1 | 2 => (c.dim, kd),
        3 => (qd, c.dim),
        4 | 5 => (c.dim, c.ffn),
        _ => (c.ffn, c.dim),
    }
}

/// Refuses the models adapters are not made for here.
pub(crate) fn check_model(d: &Decoder) -> Result<()> {
    if d.cfg.mla.is_some() || d.cfg.experts.is_some() {
        bail!("adapters are for dense models; {} models are not one", d.cfg.arch);
    }
    Ok(())
}

impl Lora {
    /// A new adapter of `rank` on `targets` (names of [`TARGETS`]) for every
    /// block of `d`: A random as PEFT starts it (uniform within ±1/√inputs, the
    /// Kaiming bound PEFT uses), B zero, so the model starts out unchanged.
    pub fn new(d: &Decoder, rank: usize, alpha: f32, targets: &[String], seed: u64) -> Result<Lora> {
        check_model(d)?;
        if rank == 0 {
            bail!("the adapter's rank must be at least 1");
        }
        let mut on = [false; 7];
        for t in targets {
            match TARGETS.iter().position(|n| n == t) {
                Some(i) => on[i] = true,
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
        (0..7).filter(|&w| self.layers.iter().any(|l| l[w].is_some())).map(|w| TARGETS[w]).collect()
    }

    /// Reads a PEFT adapter folder for `d`.
    pub fn load(dir: &Path, d: &Decoder) -> Result<Lora> {
        check_model(d)?;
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
        let mut layers: Vec<[Option<Pair>; 7]> = (0..c.layers).map(|_| Default::default()).collect();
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
            if ar != rank || bc != rank {
                return Err(at(format!("block {i} {proj}: rank {ar} and {bc}, adapter_config.json says {rank}")));
            }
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
                let (inputs, outputs) = shape(c, w);
                if ac != inputs || r1 - r0 != outputs || r1 > br {
                    return Err(at(format!("block {i} {proj}: lora_A is {ar}x{ac} and lora_B {br}x{bc}, the model needs {rank}x{inputs} and {outputs}x{rank}")));
                }
                layers[i][w] = Some(Pair { a: a.data().to_vec(), b: b.data()[r0 * rank..r1 * rank].to_vec(), inputs, outputs });
            }
        }
        if let Some((i, p)) = b_of.into_keys().next() {
            return Err(at(format!("block {i} {p} has lora_B and no lora_A")));
        }
        Ok(Lora { rank, alpha, scale, layers })
    }

    /// Writes the adapter as a PEFT folder; `base` names the model it was trained on.
    pub fn save(&self, dir: &Path, base: &str) -> Result<()> {
        std::fs::create_dir_all(dir).map_err(|e| MlError(format!("{}: {e}", dir.display())))?;
        let mut owned = Vec::new();
        for (i, l) in self.layers.iter().enumerate() {
            for (w, p) in l.iter().enumerate() {
                let Some(p) = p else { continue };
                let n = |ab: &str| format!("base_model.model.model.layers.{i}.{}.{}.lora_{ab}.weight", part(w), TARGETS[w]);
                owned.push((n("A"), Tensor::new(&[self.rank, p.inputs], p.a.clone())?));
                owned.push((n("B"), Tensor::new(&[p.outputs, self.rank], p.b.clone())?));
            }
        }
        let refs: Vec<(String, &Tensor)> = owned.iter().map(|(n, t)| (n.clone(), t)).collect();
        crate::io::save_safetensors(&dir.join("adapter_model.safetensors"), &refs)?;
        let cfg = json!({
            "peft_type": "LORA",
            "task_type": "CAUSAL_LM",
            "r": self.rank,
            "lora_alpha": self.alpha,
            "lora_dropout": 0.0,
            "bias": "none",
            "fan_in_fan_out": false,
            "use_rslora": false,
            "target_modules": self.targets(),
            "base_model_name_or_path": base,
        });
        let text = serde_json::to_string_pretty(&cfg).map_err(|e| MlError(e.to_string()))?;
        std::fs::write(dir.join("adapter_config.json"), text).map_err(|e| MlError(format!("{}: {e}", dir.display())))
    }
}
