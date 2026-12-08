//! LoRA adapters: small trained matrices added to a model's frozen
//! projections, `y = W·x + (alpha / r)·B·(A·x)`, so a model learns something
//! new without changing (or even unpacking) its own weights.
//!
//! The files are PEFT's: `adapter_model.safetensors` with
//! `base_model.model.model.layers.{i}.{self_attn|mlp}.{name}.lora_{A,B}.weight`
//! (A [r, inputs], B [outputs, r]) and `adapter_config.json` (`r`,
//! `lora_alpha`, `target_modules`, ...), so adapters trained here load in
//! transformers and adapters trained there load here.
//!
//! The experts of a mixture keep gate and up in one matrix, and PEFT puts one
//! adapter on all of them (`target_parameters`: `mlp.experts.gate_up_proj`,
//! `mlp.experts.down_proj`): A [r·experts, inputs] holds each expert's rows
//! in turn, and B [outputs, r·experts] takes the experts in turn in its
//! columns. Here each expert has its own pair, joined and split on saving and
//! loading. `gate_proj`, `up_proj` and `down_proj` in a model with experts
//! mean the experts' (gate and up together), a shared expert's and those of
//! the blocks without experts.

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

/// Where an expert's adapters are in [`Lora::experts`]: on its joined gate
/// and up (B's rows are gate's, then up's), and on its down.
pub const GATE_UP: usize = 0;
pub const DOWN: usize = 1;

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
        self.add_rows(x, t, scale, 0, self.outputs, y, u);
    }

    /// [`Pair::add`] of the outputs `from..to` only, into `y` [t, to - from].
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_rows(&self, x: &[f32], t: usize, scale: f32, from: usize, to: usize, y: &mut [f32], u: &mut Vec<f32>) {
        let r = self.rank();
        u.clear();
        u.resize(t * r, 0.0);
        for (xr, ur) in x.chunks_exact(self.inputs).zip(u.chunks_exact_mut(r)) {
            for (uv, ar) in ur.iter_mut().zip(self.a.chunks_exact(self.inputs)) {
                *uv = crate::llm::weights::dot(xr, ar);
            }
        }
        for (yr, ur) in y.chunks_exact_mut(to - from).zip(u.chunks_exact(r)) {
            for (yv, br) in yr.iter_mut().zip(self.b[from * r..to * r].chunks_exact(r)) {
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
    /// Per block, the adapters ([`GATE_UP`], [`DOWN`]) of each expert of a
    /// mixture (none for a block without experts).
    pub experts: Vec<Vec<[Option<Pair>; 2]>>,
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

/// Inputs and outputs of projection `which` in block `li` of `d`, or `None`
/// when the block has none: in a block of experts the feed-forward
/// projections are its shared expert's.
pub(crate) fn shape_at(d: &Decoder, li: usize, which: usize) -> Option<(usize, usize)> {
    if !is_ffn(which) {
        return Some(shape(&d.cfg, which));
    }
    let l = &d.layers[li];
    let f = match &l.moe {
        None => l.gate.rows,
        Some(m) => m.shared.as_ref()?.gate.rows,
    };
    Some(if which == 6 { (f, d.cfg.dim) } else { (d.cfg.dim, f) })
}

/// Inputs and outputs of an expert's adapter `k` ([`GATE_UP`] or [`DOWN`]) in
/// block `li`, or `None` for a block without experts.
pub(crate) fn expert_shape(d: &Decoder, li: usize, k: usize) -> Option<(usize, usize)> {
    let f = d.layers[li].moe.as_ref()?.experts.first()?.gate.rows;
    Some(if k == GATE_UP { (d.cfg.dim, 2 * f) } else { (f, d.cfg.dim) })
}

/// The projections model `d` has that an adapter can sit on: the attention's
/// and the feed-forward part's (a mixture's experts, and its shared expert).
fn has(d: &Decoder, which: usize) -> bool {
    let c = &d.cfg;
    match (&c.mla, which) {
        // a feed-forward part without a gate keeps its one input matrix as gate_proj
        _ if which == 5 && !c.gated => false,
        _ if is_ffn(which) => true,
        (None, w) => w <= 3,
        (Some(m), 0) => m.q_lora.is_none(),
        (Some(m), 7 | 8) => m.q_lora.is_some(),
        (Some(_), w) => matches!(w, 3 | 9 | 10),
    }
}

/// For each row of Falcon's fused `query_key_value`, its row among the
/// queries, keys and values one after the other: the fused rows are groups of
/// a key head's queries, its key and its value.
fn falcon_rows(c: &DecoderConfig) -> Vec<usize> {
    let (hd, kv) = (c.head_dim, c.kv_heads);
    let g = c.heads / kv;
    let (qd, kd) = (c.heads * hd, kv * hd);
    (0..kv).flat_map(|i| (0..g * hd).map(move |j| i * g * hd + j).chain((0..hd).map(move |j| qd + i * hd + j)).chain((0..hd).map(move |j| qd + kd + i * hd + j))).collect()
}

/// Falcon's names of the projections ([`TARGETS`] places 0-2 together, 3, 4 and 6).
fn falcon_target(which: usize) -> &'static str {
    match which {
        0..=2 => "self_attention.query_key_value",
        3 => "self_attention.dense",
        4 => "mlp.dense_h_to_4h",
        _ => "mlp.dense_4h_to_h",
    }
}

/// What a new adapter sits on unless told otherwise: every projection of the attention.
pub fn default_targets(d: &Decoder) -> Vec<String> {
    (0..N).filter(|&w| !is_ffn(w) && has(d, w)).map(|w| TARGETS[w].to_string()).collect()
}

/// Refuses a projection the model does not have: latent attention has its own.
fn check_target(d: &Decoder, which: usize) -> Result<()> {
    if !has(d, which) {
        let these = (0..N).filter(|&w| has(d, w)).map(|w| TARGETS[w]).collect::<Vec<_>>().join(", ");
        bail!("{} models have no {}: adapters sit on {these}", d.cfg.arch, TARGETS[which]);
    }
    Ok(())
}

/// What PEFT's `rank_pattern` or `alpha_pattern` says for module `name`
/// ("model.layers.3.self_attn.q_proj"): the value of a key the name ends
/// with. A key may be the regular expression PEFT writes for a whole kind of
/// projection, `.*\.gate_up_proj`, which is read as the name it ends with.
fn pattern(cfg: &Value, key: &str, name: &str) -> Option<f64> {
    cfg.get(key)?.as_object()?.iter().find_map(|(k, v)| {
        let k = k.trim_start_matches("(.*\\.)?").trim_start_matches(".*\\.").trim_start_matches(".*").replace("\\.", ".");
        let at = name.strip_suffix(k.as_str())?;
        (at.is_empty() || at.ends_with('.')).then(|| v.as_f64()).flatten()
    })
}

/// Adapters sit on attention and feed-forward projections, which Mamba and RWKV models do not have.
fn untrainable(d: &Decoder) -> Result<()> {
    if d.cfg.ssm.is_some() || d.cfg.rwkv.is_some() {
        bail!("this kind of model ({}) cannot be trained yet", d.cfg.arch);
    }
    Ok(())
}

impl Lora {
    /// A new adapter of `rank` on `targets` (names of [`TARGETS`]) for every
    /// block of `d`: A random as PEFT starts it (uniform within ±1/√inputs, the
    /// Kaiming bound PEFT uses), B zero, so the model starts out unchanged.
    pub fn new(d: &Decoder, rank: usize, alpha: f32, targets: &[String], seed: u64) -> Result<Lora> {
        untrainable(d)?;
        // an adapter made elsewhere runs with ALiBi; learning one here is not written yet
        if d.cfg.alibi {
            bail!("Falcon with ALiBi positions (falcon-rw) cannot be trained yet");
        }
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
        // experts keep gate and up in one matrix, which has one adapter
        if d.layers.iter().any(|l| l.moe.is_some()) && on[4] != on[5] {
            bail!("{} keeps each expert's gate_proj and up_proj in one matrix: train both or neither", d.cfg.arch);
        }
        let mut r = Rng::new(seed);
        let mut pair = |rank: usize, (inputs, outputs): (usize, usize)| {
            let bound = 1.0 / (inputs as f32).sqrt();
            Pair { a: (0..rank * inputs).map(|_| (r.uniform() * 2.0 - 1.0) * bound).collect(), b: vec![0.0; outputs * rank], inputs, outputs }
        };
        let layers = (0..d.cfg.layers).map(|li| std::array::from_fn(|w| if on[w] { shape_at(d, li, w).map(|s| pair(rank, s)) } else { None })).collect();
        // an expert's joined gate and up get twice the rank (and alpha, so the
        // same scale): two adapters in one, as PEFT makes them from gate_proj and up_proj
        let experts = (0..d.cfg.layers)
            .map(|li| {
                let n = if on[4] || on[6] { d.layers[li].moe.as_ref().map_or(0, |m| m.experts.len()) } else { 0 };
                (0..n)
                    .map(|_| {
                        let gate_up = if on[4] { expert_shape(d, li, GATE_UP).map(|s| pair(2 * rank, s)) } else { None };
                        let down = if on[6] { expert_shape(d, li, DOWN).map(|s| pair(rank, s)) } else { None };
                        [gate_up, down]
                    })
                    .collect()
            })
            .collect();
        Ok(Lora { rank, alpha, scale: alpha / rank as f32, layers, experts })
    }

    /// The names of the projections that have an adapter.
    pub fn targets(&self) -> Vec<&'static str> {
        let on_experts = |k: usize| self.experts.iter().flatten().any(|e| e[k].is_some());
        (0..N).filter(|&w| self.layers.iter().any(|l| l[w].is_some()) || (is_ffn(w) && on_experts(if w == 6 { DOWN } else { GATE_UP }))).map(|w| TARGETS[w]).collect()
    }

    /// Reads a PEFT adapter folder for `d`.
    pub fn load(dir: &Path, d: &Decoder) -> Result<Lora> {
        untrainable(d)?;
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
        let mut experts: Vec<Vec<[Option<Pair>; 2]>> = (0..c.layers).map(|_| Vec::new()).collect();
        let mut a_of = std::collections::HashMap::new();
        let mut b_of = std::collections::HashMap::new();
        let falcon = c.arch == "falcon";
        for (name, t) in tensors {
            // base_model.model.model.layers.{i}.{module path}.lora_{A,B}[.default].weight
            // (Falcon's: base_model.model.transformer.h.{i}.{module path}...)
            let block = if falcon { name.split_once("transformer.h.") } else { name.split_once("layers.") };
            let Some(rest) = block.map(|(_, r)| r) else { continue };
            let Some((i, rest)) = rest.split_once('.') else { continue };
            let Ok(i) = i.parse::<usize>() else { continue };
            let rest = rest.replace(".default", "");
            let Some(rest) = rest.strip_suffix(".weight") else { continue };
            let Some((path, ab)) = rest.rsplit_once('.') else { continue };
            match ab {
                "lora_A" => a_of.insert((i, path.to_string()), t),
                "lora_B" => b_of.insert((i, path.to_string()), t),
                _ => continue,
            };
        }
        for ((i, path), a) in a_of {
            let proj = path.rsplit('.').next().unwrap_or(&path).to_string();
            let Some(b) = b_of.remove(&(i, path.clone())) else { return Err(at(format!("block {i} {path} has lora_A and no lora_B"))) };
            if i >= c.layers {
                return Err(at(format!("the adapter has block {i}; the model has {}", c.layers)));
            }
            let (&[ar, ac], &[br, bc]) = (a.shape(), b.shape()) else { return Err(at(format!("block {i} {path}: lora_A and lora_B are matrices"))) };
            let module = if falcon { format!("transformer.h.{i}.{path}") } else { format!("model.layers.{i}.{path}") };
            // PEFT nests the experts' two adapters (mlp.experts.base_layer and
            // mlp.experts, in the order of target_parameters): their shapes tell them apart
            if path == "mlp.experts" || path.starts_with("mlp.experts.") {
                let n = d.layers[i].moe.as_ref().map_or(0, |m| m.experts.len());
                let k = [GATE_UP, DOWN].into_iter().find(|&k| expert_shape(d, i, k) == Some((ac, br)));
                let Some(k) = k.filter(|_| n > 0 && ar % n == 0 && bc == ar) else {
                    return Err(at(format!("block {i} {path}: lora_A is {ar}x{ac} and lora_B {br}x{bc}, which fit none of the block's experts")));
                };
                let module = format!("model.layers.{i}.mlp.experts.{}", if k == GATE_UP { "gate_up_proj" } else { "down_proj" });
                let r = ar / n;
                let want = pattern(&cfg, "rank_pattern", &module).map_or(rank, |r| r as usize);
                if r != want {
                    return Err(at(format!("block {i} {path}: rank {r} per expert, adapter_config.json says {want}")));
                }
                let alpha_m = pattern(&cfg, "alpha_pattern", &module).map_or(alpha, |a| a as f32);
                let scale_m = if rs { alpha_m / (r as f32).sqrt() } else { alpha_m / r as f32 };
                let fold = if scale == 0.0 { 1.0 } else { scale_m / scale };
                let (ad, bd) = (a.data(), b.data());
                if experts[i].is_empty() {
                    experts[i] = (0..n).map(|_| Default::default()).collect();
                }
                for (e, slot) in experts[i].iter_mut().enumerate() {
                    let b = (0..br).flat_map(|o| (0..r).map(move |q| bd[o * bc + q * n + e] * fold)).collect();
                    slot[k] = Some(Pair { a: ad[e * r * ac..(e + 1) * r * ac].to_vec(), b, inputs: ac, outputs: br });
                }
                continue;
            }
            let r = pattern(&cfg, "rank_pattern", &module).map_or(rank, |r| r as usize);
            if ar != r || bc != r {
                return Err(at(format!("block {i} {proj}: rank {ar} and {bc}, adapter_config.json says {r}")));
            }
            // a projection with a rank or alpha of its own: its scale is folded into B
            let alpha_m = pattern(&cfg, "alpha_pattern", &module).map_or(alpha, |a| a as f32);
            let scale_m = if rs { alpha_m / (r as f32).sqrt() } else { alpha_m / r as f32 };
            let fold = if scale == 0.0 { 1.0 } else { scale_m / scale };
            // Falcon's fused rows put in the order of the queries, keys and values
            let mut bd = b.data().to_vec();
            if falcon && proj == "query_key_value" {
                let order = falcon_rows(c);
                if br != order.len() {
                    return Err(at(format!("block {i} {proj}: lora_B has {br} rows, the model needs {}", order.len())));
                }
                for (fr, &to) in order.iter().enumerate() {
                    bd[to * bc..(to + 1) * bc].copy_from_slice(&b.data()[fr * bc..(fr + 1) * bc]);
                }
            }
            // Phi-3 keeps queries, keys and values in one projection, and gate and up in another
            let pieces: Vec<(usize, usize, usize)> = match proj.as_str() {
                "qkv_proj" | "query_key_value" => vec![(0, 0, qd), (1, qd, qd + kd), (2, qd + kd, qd + 2 * kd)],
                "gate_up_proj" => vec![(4, 0, c.ffn), (5, c.ffn, 2 * c.ffn)],
                "dense" if falcon => vec![(3, 0, br)],
                "dense_h_to_4h" if falcon => vec![(4, 0, br)],
                "dense_4h_to_h" if falcon => vec![(6, 0, br)],
                p => match TARGETS.iter().position(|n| *n == p) {
                    Some(w) => vec![(w, 0, br)],
                    None => return Err(at(format!("block {i}: adapters on \"{p}\" are not supported; these are: {}", TARGETS.join(", ")))),
                },
            };
            for (w, r0, r1) in pieces {
                check_target(d, w).map_err(|e| at(e.0))?;
                let Some((inputs, outputs)) = shape_at(d, i, w) else { return Err(at(format!("block {i} has no {} for {path}", TARGETS[w]))) };
                if ac != inputs || r1 - r0 != outputs || r1 > br {
                    return Err(at(format!("block {i} {proj}: lora_A is {ar}x{ac} and lora_B {br}x{bc}, the model needs {r}x{inputs} and {outputs}x{r}")));
                }
                let b = bd[r0 * r..r1 * r].iter().map(|v| v * fold).collect();
                layers[i][w] = Some(Pair { a: a.data().to_vec(), b, inputs, outputs });
            }
        }
        if let Some((i, p)) = b_of.into_keys().next() {
            return Err(at(format!("block {i} {p} has lora_B and no lora_A")));
        }
        Ok(Lora { rank, alpha, scale, layers, experts })
    }

    /// Writes the adapter of model `d` as a PEFT folder; `base` names the
    /// model. Phi-3's checkpoints keep queries, keys and values in one
    /// `qkv_proj` and gate and up in one `gate_up_proj`, so for it the adapters
    /// of those parts are written as one each: their A one above the other and
    /// their B side by side, which adds up to the same.
    pub fn save(&self, dir: &Path, base: &str, d: &Decoder) -> Result<()> {
        let falcon = d.cfg.arch == "falcon";
        let joined = d.cfg.arch == "phi3";
        let order = if falcon { falcon_rows(&d.cfg) } else { Vec::new() };
        std::fs::create_dir_all(dir).map_err(|e| MlError(format!("{}: {e}", dir.display())))?;
        let mut owned = Vec::new();
        // modules whose rank differs from `r`: PEFT reads theirs from rank_pattern,
        // with an alpha that keeps the scale
        let (mut ranks, mut alphas) = (serde_json::Map::new(), serde_json::Map::new());
        let mut names: Vec<&str> = Vec::new();
        let groups: Vec<(&str, Vec<usize>)> = if falcon {
            vec![("query_key_value", vec![0, 1, 2]), ("dense", vec![3]), ("dense_h_to_4h", vec![4]), ("dense_4h_to_h", vec![6])]
        } else if joined {
            vec![("qkv_proj", vec![0, 1, 2]), ("o_proj", vec![3]), ("gate_up_proj", vec![4, 5]), ("down_proj", vec![6])]
        } else {
            (0..N).map(|w| (TARGETS[w], vec![w])).collect()
        };
        for (i, l) in self.layers.iter().enumerate() {
            for (name, parts) in &groups {
                let present: Vec<&Pair> = parts.iter().filter_map(|&w| l[w].as_ref()).collect();
                let Some(first) = present.first() else { continue };
                let r: usize = present.iter().map(|p| p.rank()).sum();
                let outputs: usize = parts.iter().map(|&w| shape_at(d, i, w).map_or(0, |s| s.1)).sum();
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
                        None => row += shape_at(d, i, w).map_or(0, |s| s.1),
                    }
                }
                // Falcon's fused rows go back in its own order
                if falcon && parts.len() == 3 {
                    let qkv = std::mem::take(&mut b);
                    b = order.iter().flat_map(|&from| qkv[from * r..(from + 1) * r].iter().copied()).collect();
                }
                // a block of experts' feed-forward adapters are its shared expert's
                let place = if is_ffn(parts[0]) && d.layers[i].moe.is_some() { "mlp.shared_experts" } else { part(parts[0]) };
                let at = if falcon { falcon_target(parts[0]).to_string() } else { format!("{place}.{name}") };
                let blocks = if falcon { "transformer.h" } else { "model.layers" };
                let n = |ab: &str| format!("base_model.model.{blocks}.{i}.{at}.lora_{ab}.weight");
                owned.push((n("A"), Tensor::new(&[r, first.inputs], a)?));
                owned.push((n("B"), Tensor::new(&[outputs, r], b)?));
                if r != self.rank {
                    ranks.insert(format!("{blocks}.{i}.{at}"), json!(r));
                    alphas.insert(format!("{blocks}.{i}.{at}"), json!(self.scale * r as f32));
                }
                if !names.contains(name) {
                    names.push(name);
                }
            }
        }
        // the experts' adapters joined as PEFT keeps them; with both, the first
        // of target_parameters (gate_up_proj) is nested inside the second
        let params: Vec<usize> = [GATE_UP, DOWN].into_iter().filter(|&k| self.experts.iter().flatten().any(|e| e[k].is_some())).collect();
        for (i, block) in self.experts.iter().enumerate() {
            for &k in &params {
                let Some(any) = block.iter().find_map(|e| e[k].as_ref()) else { continue };
                let (r, inputs, outputs) = (any.rank(), any.inputs, any.outputs);
                let zeros = (vec![0.0f32; r * inputs], vec![0.0f32; outputs * r]);
                let parts: Vec<(&[f32], &[f32])> = block.iter().map(|e| e[k].as_ref().map_or((&zeros.0[..], &zeros.1[..]), |p| (&p.a[..], &p.b[..]))).collect();
                if parts.iter().any(|(a, b)| a.len() != r * inputs || b.len() != outputs * r) {
                    bail!("block {i}: the experts' adapters have different ranks, which PEFT cannot hold in one");
                }
                let (a, b) = join_experts(&parts, r, inputs, outputs);
                let at = if k == GATE_UP && params.len() == 2 { "mlp.experts.base_layer" } else { "mlp.experts" };
                let n = |ab: &str| format!("base_model.model.model.layers.{i}.{at}.lora_{ab}.weight");
                owned.push((n("A"), Tensor::new(&[r * block.len(), inputs], a)?));
                owned.push((n("B"), Tensor::new(&[outputs, r * block.len()], b)?));
                if r != self.rank {
                    // PEFT's own key for every block's joined experts (or their down)
                    let key = if k == GATE_UP { ".*\\.gate_up_proj" } else { ".*\\.experts\\.down_proj" };
                    if ranks.get(key).is_some_and(|v| v != &json!(r)) {
                        bail!("the experts' adapters have different ranks in different blocks, which PEFT cannot hold");
                    }
                    ranks.insert(key.to_string(), json!(r));
                    alphas.insert(key.to_string(), json!(self.scale * r as f32));
                }
            }
        }
        let target_parameters: Vec<&str> = params.iter().map(|&k| if k == GATE_UP { "mlp.experts.gate_up_proj" } else { "mlp.experts.down_proj" }).collect();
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
            "target_parameters": target_parameters,
            "base_model_name_or_path": base,
        });
        let text = serde_json::to_string_pretty(&cfg).map_err(|e| MlError(e.to_string()))?;
        std::fs::write(dir.join("adapter_config.json"), text).map_err(|e| MlError(format!("{}: {e}", dir.display())))
    }
}

/// The adapters `parts` (A [r, inputs] and B [outputs, r] of each expert) as
/// PEFT keeps them: A [r·experts, inputs] with each expert's rows in turn, and
/// B [outputs, r·experts] whose column q·experts + e is expert e's column q.
pub(crate) fn join_experts(parts: &[(&[f32], &[f32])], r: usize, inputs: usize, outputs: usize) -> (Vec<f32>, Vec<f32>) {
    let n = parts.len();
    let a = parts.iter().flat_map(|(a, _)| a[..r * inputs].iter().copied()).collect();
    let mut b = vec![0.0f32; outputs * r * n];
    for (e, (_, pb)) in parts.iter().enumerate() {
        for o in 0..outputs {
            for q in 0..r {
                b[o * r * n + q * n + e] = pb[o * r + q];
            }
        }
    }
    (a, b)
}
