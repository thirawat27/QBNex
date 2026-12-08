//! The picture side of models that see pictures: a vision transformer and the
//! projector that turns its patches into tokens of the language model.
//!
//! A picture is cut into square patches; each is a row of the patch embedding
//! plus its position. The blocks are pre-norm (LayerNorm with bias),
//! attention without a mask, and a two-layer feed-forward.
//!
//! - Gemma 3 (SigLIP): the tanh GELU; after the last norm the patches are
//!   averaged in squares down to `tokens` of them, normed with an RMSNorm of
//!   `1 + w` and multiplied by the projection into the language model's width.
//!   The picture's tokens see each other both ways in the language model.
//! - LLaVA 1.5 (CLIP): a class token first and a norm before the blocks, the
//!   quick GELU, the patches read after the block `vision_feature_layer`
//!   names (the class token dropped), then two layers with a GELU between.
//! - Qwen2-VL: a picture keeps its shape (resized to whole squares of
//!   `merge` patches), patches of two copies of the picture in time, no
//!   position table but a rotation by each patch's row and column inside the
//!   attention, the quick GELU; then each square of `merge × merge` patches,
//!   normed, becomes one token through two layers with a GELU between. The
//!   language model places the tokens by time, row and column (M-RoPE).
//! - Qwen2.5-VL: Qwen2-VL's tower with RMSNorms, a gated feed-forward part
//!   (SiLU) and attention kept within windows of `window` pixels in all but a
//!   few blocks: the squares of patches are put window by window first, and
//!   the picture's tokens back in their order at the end.

use std::sync::{Arc, RwLock};

use rayon::prelude::*;
use serde_json::Value;

use super::{Act, MlError, RawTensor, Result, activate_alone, add_rows, bail, gelu_erf, layer_norm};
use crate::Tensor;
use crate::llm::Matrix;

#[path = "picture_gpu.rs"]
mod gpu;

/// Which kind of model the picture part belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Gemma3,
    Llava,
    Qwen2Vl,
}

/// The shape of the vision part, from `vision_config` and the model's own keys.
#[derive(Clone, Debug, PartialEq)]
pub struct VisionConfig {
    pub family: Family,
    pub dim: usize,
    pub ffn: usize,
    /// Blocks that run (LLaVA reads the patches before the last ones).
    pub layers: usize,
    pub heads: usize,
    /// The side of the picture in pixels.
    pub image: usize,
    /// The side of a patch in pixels.
    pub patch: usize,
    pub eps: f32,
    /// Tokens a picture becomes in the language model.
    pub tokens: usize,
    /// The id that stands for one picture token in the prompt; past the
    /// vocabulary when the tokenizer has none (llama.cpp's LLaVA).
    pub image_token: u32,
    /// The ids that open and close a picture (Gemma 3).
    pub boi: Option<u32>,
    pub eoi: Option<u32>,
    /// What each pixel value has taken away and is divided by, per channel.
    pub mean: [f32; 3],
    pub std: [f32; 3],
    /// Qwen2-VL: patches along a side of the square that becomes one token,
    /// copies of the picture in a patch, and the fewest and most pixels a
    /// picture is resized to (1, 1 and 0 for the others).
    pub merge: usize,
    pub temporal: usize,
    pub area: (usize, usize),
    /// Qwen2.5-VL: the side in pixels of the windows that most blocks'
    /// attention keeps within (0 when every block sees the whole picture),
    /// and the blocks that see it whole.
    pub window: usize,
    pub full: Vec<usize>,
}

/// A picture as the language model takes it: its tokens, rows of the
/// language model's width, laid out in `grid` (rows, columns).
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub tokens: Vec<f32>,
    pub grid: (usize, usize),
}

/// CLIP's normalization, which LLaVA's processor uses.
const CLIP_MEAN: [f32; 3] = [0.481_454_66, 0.457_827_5, 0.408_210_73];
const CLIP_STD: [f32; 3] = [0.268_629_54, 0.261_302_6, 0.275_777_1];

impl VisionConfig {
    /// A `config.json` of Gemma 3 or LLaVA (`vision_config` and the keys beside it).
    pub fn from_hf(v: &Value) -> Result<VisionConfig> {
        let vc = &v["vision_config"];
        let n = |o: &Value, k: &str, d: usize| o.get(k).and_then(Value::as_u64).map_or(d, |x| x as usize);
        if v["model_type"] == "qwen2_vl" || v["model_type"] == "qwen2_5_vl" {
            return Self::qwen2_vl(v);
        }
        let llava = v["model_type"] == "llava";
        let (image, patch) = (n(vc, "image_size", if llava { 336 } else { 224 }), n(vc, "patch_size", if llava { 14 } else { 16 }));
        let layers = n(vc, "num_hidden_layers", if llava { 24 } else { 12 });
        let c = if llava {
            if v.get("vision_feature_select_strategy").and_then(Value::as_str).is_some_and(|s| s != "default") {
                bail!("only LLaVA's \"default\" vision_feature_select_strategy is supported");
            }
            if v.get("vision_feature_layer").is_some_and(Value::is_array) {
                bail!("a LLaVA that reads several vision layers is not supported");
            }
            if v.get("projector_hidden_act").and_then(Value::as_str).is_some_and(|a| a != "gelu") {
                bail!("only a GELU between LLaVA's projector layers is supported");
            }
            if vc.get("hidden_act").and_then(Value::as_str).is_some_and(|a| a != "quick_gelu") {
                bail!("only CLIP's quick_gelu in the vision tower is supported");
            }
            // hidden_states[k] is the stream after k blocks; a negative k counts from the last
            let feature = v.get("vision_feature_layer").and_then(Value::as_i64).unwrap_or(-2);
            let run = if feature < 0 { layers as i64 + 1 + feature } else { feature };
            if run < 0 || run > layers as i64 {
                bail!("vision_feature_layer {feature} is not one of the tower's {layers} blocks");
            }
            let side = image / patch.max(1);
            VisionConfig {
                family: Family::Llava,
                dim: n(vc, "hidden_size", 1024),
                ffn: n(vc, "intermediate_size", 4096),
                layers: run as usize,
                heads: n(vc, "num_attention_heads", 16),
                image,
                patch,
                eps: vc.get("layer_norm_eps").and_then(Value::as_f64).unwrap_or(1e-5) as f32,
                tokens: side * side,
                image_token: n(v, "image_token_index", n(v, "image_token_id", 32_000)) as u32,
                boi: None,
                eoi: None,
                mean: CLIP_MEAN,
                std: CLIP_STD,
                merge: 1,
                temporal: 1,
                area: (0, 0),
                window: 0,
                full: Vec::new(),
            }
        } else {
            VisionConfig {
                family: Family::Gemma3,
                dim: n(vc, "hidden_size", 768),
                ffn: n(vc, "intermediate_size", 3072),
                layers,
                heads: n(vc, "num_attention_heads", 12),
                image,
                patch,
                eps: vc.get("layer_norm_eps").and_then(Value::as_f64).unwrap_or(1e-6) as f32,
                tokens: n(v, "mm_tokens_per_image", 256),
                image_token: n(v, "image_token_index", n(v, "image_token_id", 262_144)) as u32,
                boi: Some(n(v, "boi_token_index", 255_999) as u32),
                eoi: Some(n(v, "eoi_token_index", 256_000) as u32),
                mean: [0.5; 3],
                std: [0.5; 3],
                merge: 1,
                temporal: 1,
                area: (0, 0),
                window: 0,
                full: Vec::new(),
            }
        };
        c.check()?;
        Ok(c)
    }

    /// Qwen2-VL's `vision_config` (transformers' `Qwen2VLVisionConfig`) or
    /// Qwen2.5-VL's (`Qwen2_5_VLVisionConfig`) and the picture ids. The
    /// processor's limits on a picture's pixels are its own defaults until
    /// the folder's `preprocessor_config.json` says otherwise
    /// ([`VisionConfig::set_area`]).
    fn qwen2_vl(v: &Value) -> Result<VisionConfig> {
        let vc = &v["vision_config"];
        let n = |o: &Value, k: &str, d: usize| o.get(k).and_then(Value::as_u64).map_or(d, |x| x as usize);
        let newer = v["model_type"] == "qwen2_5_vl";
        let act = if newer { "silu" } else { "quick_gelu" };
        if vc.get("hidden_act").and_then(Value::as_str).is_some_and(|a| a != act) {
            bail!("only the {act} in the vision tower of {} is supported", if newer { "Qwen2.5-VL" } else { "Qwen2-VL" });
        }
        if n(vc, "in_channels", n(vc, "in_chans", 3)) != 3 {
            bail!("Qwen2-VL's vision tower must take three channels");
        }
        // Qwen2-VL's hidden_size is the language model's width; Qwen2.5-VL's is the tower's
        let (dim, ffn) = if newer {
            (n(vc, "hidden_size", 1280), n(vc, "intermediate_size", 3420))
        } else {
            let dim = n(vc, "embed_dim", 1280);
            (dim, (dim as f64 * vc.get("mlp_ratio").and_then(Value::as_f64).unwrap_or(4.0)) as usize)
        };
        let full = match vc.get("fullatt_block_indexes").and_then(Value::as_array) {
            Some(a) => a.iter().filter_map(Value::as_u64).map(|i| i as usize).collect(),
            None if newer => vec![7, 15, 23, 31],
            None => Vec::new(),
        };
        let text = v.get("text_config").unwrap_or(v);
        let c = VisionConfig {
            family: Family::Qwen2Vl,
            dim,
            ffn,
            layers: n(vc, "depth", 32),
            heads: n(vc, "num_heads", 16),
            image: 0,
            patch: n(vc, "patch_size", 14),
            eps: 1e-6,
            tokens: 0,
            image_token: n(v, "image_token_id", n(text, "image_token_id", 151_655)) as u32,
            boi: Some(n(v, "vision_start_token_id", n(text, "vision_start_token_id", 151_652)) as u32),
            eoi: Some(n(v, "vision_end_token_id", n(text, "vision_end_token_id", 151_653)) as u32),
            mean: CLIP_MEAN,
            std: CLIP_STD,
            merge: n(vc, "spatial_merge_size", 2),
            temporal: n(vc, "temporal_patch_size", 2),
            area: if newer { (56 * 56, 28 * 28 * 16384) } else { (56 * 56, 28 * 28 * 1280) },
            window: if newer { n(vc, "window_size", 112) } else { 0 },
            full,
        };
        c.check()?;
        Ok(c)
    }

    /// The fewest and most pixels a picture is resized to, from a
    /// `preprocessor_config.json` (`min_pixels` and `max_pixels`, or
    /// transformers 5's `size` with `shortest_edge` and `longest_edge`).
    pub fn set_area(&mut self, pre: &Value) {
        let n = |o: &Value, k: &str| o.get(k).and_then(Value::as_u64).map(|x| x as usize);
        let size = &pre["size"];
        if let Some(lo) = n(pre, "min_pixels").or_else(|| n(size, "shortest_edge")) {
            self.area.0 = lo;
        }
        if let Some(hi) = n(pre, "max_pixels").or_else(|| n(size, "longest_edge")) {
            self.area.1 = hi;
        }
    }

    fn check(&self) -> Result<()> {
        if self.family == Family::Qwen2Vl {
            if self.patch == 0 || self.merge == 0 || self.temporal == 0 || self.heads == 0 || !self.dim.is_multiple_of(self.heads) || !(self.dim / self.heads).is_multiple_of(4) {
                bail!("the vision part's sizes do not fit: width {} in {} heads (a multiple of 4 each), patches of {} merged {}×{}", self.dim, self.heads, self.patch, self.merge, self.merge);
            }
            if self.window != 0 && self.window < self.patch * self.merge {
                bail!("windows of {} pixels are smaller than one token's {} pixels", self.window, self.patch * self.merge);
            }
            return Ok(());
        }
        let side = self.image / self.patch.max(1);
        if self.patch == 0 || !self.image.is_multiple_of(self.patch) || self.heads == 0 || !self.dim.is_multiple_of(self.heads) {
            bail!("the vision part's sizes do not fit: pictures of {} in patches of {}, width {} in {} heads", self.image, self.patch, self.dim, self.heads);
        }
        if self.family == Family::Gemma3 {
            let per = (self.tokens as f64).sqrt() as usize;
            if per == 0 || per * per != self.tokens || !side.is_multiple_of(per) {
                bail!("{} tokens a picture do not come from {side}×{side} patches by averaging squares", self.tokens);
            }
        }
        Ok(())
    }

    /// Patches along a side.
    fn side(&self) -> usize {
        self.image / self.patch
    }

    /// Whether a picture's tokens see each other both ways in the language model.
    pub fn both_ways(&self) -> bool {
        self.family == Family::Gemma3
    }

    /// The text a chat format puts where a picture goes, as this model's
    /// processor writes it before the question's text.
    pub fn mark(&self) -> &'static str {
        match self.family {
            Family::Gemma3 => "<start_of_image>",
            Family::Llava => "<image>",
            Family::Qwen2Vl => QWEN_MARK,
        }
    }

    /// What a question with a picture starts with.
    pub fn lead(&self) -> &'static str {
        match self.family {
            Family::Gemma3 => "<start_of_image>",
            Family::Llava => "<image>\n",
            Family::Qwen2Vl => QWEN_MARK,
        }
    }

    /// The ids the mark of a picture of `n` tokens becomes: Gemma 3's
    /// processor writes a blank line (`gap`), the opening id, the picture
    /// token once for each of the picture's tokens, the closing id and a blank
    /// line; Qwen2-VL's the same without the blank lines; LLaVA's only the
    /// picture tokens.
    pub fn picture_ids(&self, gap: &[u32], n: usize) -> Vec<u32> {
        let gap = if self.family == Family::Gemma3 { gap } else { &[] };
        let mut out = Vec::with_capacity(n + 2 + 2 * gap.len());
        if let (Some(b), Some(e)) = (self.boi, self.eoi) {
            out.extend(gap);
            out.push(b);
            out.extend(std::iter::repeat_n(self.image_token, n));
            out.push(e);
            out.extend(gap);
        } else {
            out.extend(std::iter::repeat_n(self.image_token, n));
        }
        out
    }
}

/// Where a picture goes in a Qwen2-VL prompt, as its chat template writes it.
const QWEN_MARK: &str = "<|vision_start|><|image_pad|><|vision_end|>";

/// Qwen2-VL's processor's size for a picture of `h × w` pixels: the nearest
/// whole number of `factor`s each way (halves to even, as Python rounds),
/// scaled down or up keeping the shape when the area is past `area`.
pub fn smart_resize(h: usize, w: usize, factor: usize, area: (usize, usize)) -> Result<(usize, usize)> {
    if h == 0 || w == 0 || h.max(w) > 200 * h.min(w) {
        bail!("a picture of {h}×{w} pixels is too thin to read");
    }
    let f = factor as f64;
    let round = |x: f64| -> usize { ((x / f).round_ties_even() * f) as usize };
    let (mut hb, mut wb) = (round(h as f64).max(factor), round(w as f64).max(factor));
    let (hf, wf) = (h as f64, w as f64);
    if hb * wb > area.1 {
        let beta = (hf * wf / area.1 as f64).sqrt();
        hb = factor.max(((hf / beta / f).floor() * f) as usize);
        wb = factor.max(((wf / beta / f).floor() * f) as usize);
    } else if hb * wb < area.0 {
        let beta = (area.0 as f64 / (hf * wf)).sqrt();
        hb = ((hf * beta / f).ceil() * f) as usize;
        wb = ((wf * beta / f).ceil() * f) as usize;
    }
    Ok((hb, wb))
}

impl VisionConfig {
}

/// One block of the tower.
struct Block {
    /// The norms' weights and biases; no bias makes them RMSNorms (Qwen2.5-VL).
    ln1: (Vec<f32>, Vec<f32>),
    ln2: (Vec<f32>, Vec<f32>),
    /// q, k, v and the output, each with its bias.
    att: [(Matrix, Vec<f32>); 4],
    /// The feed-forward part: `fc2(act(fc1(x)))`, or with a gate (Qwen2.5-VL)
    /// `fc2(silu(gate(x)) · fc1(x))`.
    fc1: (Matrix, Vec<f32>),
    fc2: (Matrix, Vec<f32>),
    gate: Option<(Matrix, Vec<f32>)>,
}

/// A tensor of the vision part as stored: its axes (outermost first) and its
/// values as a matrix whose columns are the innermost axis.
struct Part {
    shape: Vec<usize>,
    m: Matrix,
}

/// The tensors of the vision part as they are read, by the names of Hugging
/// Face's checkpoints (the tower without "vision_model.").
#[derive(Default)]
pub struct VisionParts {
    tensors: Vec<(String, Part)>,
    /// Gemma 3's soft norm weight already holds the 1 (llama.cpp's files).
    soft_plus_one: bool,
}

impl VisionParts {
    /// Keeps a tensor of the vision part (`vision_tower.…` or `multi_modal_projector.…`).
    pub fn take(&mut self, t: RawTensor) -> Result<()> {
        let kind = super::kind_of(&t)?;
        let cols = t.shape.last().copied().unwrap_or(1);
        let rows = t.shape.iter().rev().skip(1).product::<usize>();
        let m = Matrix::new(kind, rows, cols, t.bytes).map_err(|e| MlError(format!("tensor \"{}\": {e}", t.name)))?;
        // newer checkpoints drop the tower's own "vision_model." and the "model." around it all
        let name = t.name.strip_prefix("model.").unwrap_or(&t.name).replacen("vision_tower.vision_model.", "vision_tower.", 1);
        self.tensors.push((name, Part { shape: t.shape, m }));
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.tensors.is_empty()
    }
}

/// How the tower's patches become the language model's tokens.
enum Projector {
    /// Gemma 3: average pooling, the soft RMSNorm and one projection
    /// (`[text width, dim]`, the file's `[dim, text width]` turned over).
    Gemma3 { soft_norm: Vec<f32>, proj: Matrix },
    /// LLaVA: two layers with a GELU between.
    Mlp { l1: (Matrix, Option<Vec<f32>>), l2: (Matrix, Option<Vec<f32>>) },
    /// Qwen2-VL: a LayerNorm on each patch, then each square of patches side
    /// by side through two layers with a GELU between.
    Merger { ln: (Vec<f32>, Vec<f32>), l1: (Matrix, Vec<f32>), l2: (Matrix, Vec<f32>) },
}

/// The vision tower and the projector, ready to turn pictures into tokens.
pub struct Vision {
    pub cfg: VisionConfig,
    /// `[dim, 3 · patch · patch]`: a patch's pixels channel by channel, row by row.
    patch: Matrix,
    patch_b: Option<Vec<f32>>,
    /// CLIP's class token, first in the sequence.
    class: Option<Vec<f32>>,
    /// `[positions, dim]`.
    pos: Vec<f32>,
    pre_ln: Option<(Vec<f32>, Vec<f32>)>,
    blocks: Vec<Block>,
    post_ln: Option<(Vec<f32>, Vec<f32>)>,
    proj: Projector,
    /// The tower's copy on the GPU, when it is there.
    gpu: RwLock<Option<Arc<gpu::GpuVision>>>,
}

impl std::fmt::Debug for Vision {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vision").field("cfg", &self.cfg).finish_non_exhaustive()
    }
}

impl Vision {
    /// Puts the tensors together; `text_dim` is the language model's width.
    pub fn build(cfg: VisionConfig, parts: VisionParts, text_dim: usize) -> Result<Vision> {
        if cfg.family == Family::Qwen2Vl {
            return Self::build_qwen(cfg, parts, text_dim);
        }
        let mut by_name: Tensors = parts.tensors.into_iter().collect();
        let m = &mut by_name;
        let (d, side) = (cfg.dim, cfg.side());
        let llava = cfg.family == Family::Llava;
        let pw = take(m, "vision_tower.embeddings.patch_embedding.weight")?;
        if pw.shape != [d, 3, cfg.patch, cfg.patch] {
            bail!("the patch embedding is {:?}, not [{d}, 3, {p}, {p}]", pw.shape, p = cfg.patch);
        }
        let patch = Matrix::from_f32(d, 3 * cfg.patch * cfg.patch, values(&pw));
        let patch_b = m.remove("vision_tower.embeddings.patch_embedding.bias").map(|b| sized(b, d, "the patch bias")).transpose()?;
        let class = if llava { Some(sized(take(m, "vision_tower.embeddings.class_embedding")?, d, "the class token")?) } else { None };
        let positions = side * side + usize::from(llava);
        let pos = sized(take(m, "vision_tower.embeddings.position_embedding.weight")?, positions * d, "the position table")?;
        let pre_ln = if llava { Some(ln(m, "vision_tower.pre_layrnorm", d)?) } else { None };
        let post_ln = if llava { None } else { Some(ln(m, "vision_tower.post_layernorm", d)?) };
        let mut blocks = Vec::with_capacity(cfg.layers);
        for i in 0..cfg.layers {
            let p = format!("vision_tower.encoder.layers.{i}.");
            let ln1 = ln(m, &format!("{p}layer_norm1"), d)?;
            let ln2 = ln(m, &format!("{p}layer_norm2"), d)?;
            let lin = |m: &mut Tensors, n: &str, rows: usize, cols: usize| -> Result<(Matrix, Vec<f32>)> {
                let w = take(m, &format!("{p}{n}.weight"))?;
                if w.shape != [rows, cols] {
                    bail!("\"{p}{n}.weight\" is {:?}, not [{rows}, {cols}]", w.shape);
                }
                Ok((w.m, sized(take(m, &format!("{p}{n}.bias"))?, rows, n)?))
            };
            // some converters name the feed-forward's two layers the other way round
            let up = format!("{p}mlp.fc1.weight");
            if m.get(&up).is_some_and(|w| w.shape == [d, cfg.ffn]) && cfg.ffn != d {
                for s in ["weight", "bias"] {
                    let (a, b) = (m.remove(&format!("{p}mlp.fc1.{s}")), m.remove(&format!("{p}mlp.fc2.{s}")));
                    if let (Some(a), Some(b)) = (a, b) {
                        m.insert(format!("{p}mlp.fc1.{s}"), b);
                        m.insert(format!("{p}mlp.fc2.{s}"), a);
                    }
                }
            }
            let att = [lin(m, "self_attn.q_proj", d, d)?, lin(m, "self_attn.k_proj", d, d)?, lin(m, "self_attn.v_proj", d, d)?, lin(m, "self_attn.out_proj", d, d)?];
            let fc1 = lin(m, "mlp.fc1", cfg.ffn, d)?;
            let fc2 = lin(m, "mlp.fc2", d, cfg.ffn)?;
            blocks.push(Block { ln1, ln2, att, fc1, fc2, gate: None });
        }
        let proj = if llava {
            let layer = |m: &mut Tensors, n: &str, rows: usize, cols: usize| -> Result<(Matrix, Option<Vec<f32>>)> {
                let w = take(m, &format!("multi_modal_projector.{n}.weight"))?;
                if w.shape != [rows, cols] {
                    bail!("the projector's {n} is {:?}, not [{rows}, {cols}]", w.shape);
                }
                let b = m.remove(&format!("multi_modal_projector.{n}.bias")).map(|b| sized(b, rows, n)).transpose()?;
                Ok((w.m, b))
            };
            Projector::Mlp { l1: layer(m, "linear_1", text_dim, d)?, l2: layer(m, "linear_2", text_dim, text_dim)? }
        } else {
            let mut soft_norm = sized(take(m, "multi_modal_projector.mm_soft_emb_norm.weight")?, d, "mm_soft_emb_norm")?;
            if parts.soft_plus_one {
                soft_norm.iter_mut().for_each(|w| *w -= 1.0);
            }
            let pt = take(m, "multi_modal_projector.mm_input_projection_weight")?;
            if pt.shape != [d, text_dim] {
                bail!("the projection is {:?}, not [{d}, {text_dim}]", pt.shape);
            }
            let pv = values(&pt);
            let mut turned = vec![0.0; pv.len()];
            for (i, row) in pv.chunks_exact(text_dim).enumerate() {
                for (j, &x) in row.iter().enumerate() {
                    turned[j * d + i] = x;
                }
            }
            Projector::Gemma3 { soft_norm, proj: Matrix::from_f32(text_dim, d, turned) }
        };
        Ok(Vision { cfg, patch, patch_b, class, pos, pre_ln, blocks, post_ln, proj, gpu: RwLock::new(None) })
    }

    /// The picture part kept apart by llama.cpp (an mmproj file, architecture
    /// "clip") with Gemma 3's projector ("gemma3") or LLaVA's ("mlp"). Gemma
    /// 3's picture marks are the language model's tokens `<start_of_image>`,
    /// `<end_of_image>` and `<image_soft_token>`; LLaVA's picture token is
    /// `<image>` when the tokenizer has one, else the id past its vocabulary
    /// (`text_vocab`).
    pub fn from_gguf(path: &std::path::Path, tok: &crate::llm::Tokenizer, text_dim: usize, text_vocab: usize) -> Result<Vision> {
        use crate::llm::gguf::MetaValue;
        let at = |e: String| MlError(format!("{}: {e}", path.display()));
        let f = crate::llm::gguf::GgufFile::open(path)?;
        let s = |k: &str| f.meta.get(k).and_then(MetaValue::as_str).map(str::to_string);
        if s("general.architecture").as_deref() != Some("clip") {
            return Err(at("not a picture part (mmproj) file: its architecture is not \"clip\"".into()));
        }
        let kind = s("clip.projector_type").or_else(|| s("clip.vision.projector_type")).unwrap_or_else(|| {
            // older LLaVA files only say they have its projector
            if f.meta.get("clip.has_llava_projector").and_then(MetaValue::as_bool) == Some(true) { "mlp".into() } else { String::new() }
        });
        let family = match kind.as_str() {
            "gemma3" => Family::Gemma3,
            "mlp" => Family::Llava,
            "qwen2vl_merger" | "qwen2.5vl_merger" => return Self::qwen_from_gguf(&f, tok, text_dim, kind == "qwen2.5vl_merger").map_err(|e| at(e.0)),
            other => return Err(at(format!("a picture part for \"{other}\" models; Gemma 3's (gemma3), LLaVA's (mlp), Qwen2-VL's (qwen2vl_merger) and Qwen2.5-VL's (qwen2.5vl_merger) are supported"))),
        };
        let n = |k: &str| f.meta.get(&format!("clip.vision.{k}")).and_then(MetaValue::as_u64).map(|v| v as usize).ok_or_else(|| at(format!("the file has no clip.vision.{k}")));
        let three = |k: &str, d: [f32; 3]| -> [f32; 3] {
            let v: Vec<f32> = f.meta.get(&format!("clip.vision.{k}")).and_then(MetaValue::as_array).map(|a| a.iter().filter_map(MetaValue::as_f64).map(|x| x as f32).collect()).unwrap_or_default();
            if v.len() == 3 { [v[0], v[1], v[2]] } else { d }
        };
        let (image, patch) = (n("image_size")?, n("patch_size")?);
        let side = image / patch.max(1);
        let id = |t: &str| tok.id_of(t).ok_or_else(|| at(format!("the language model's tokenizer has no {t}: is the mmproj file for this model?")));
        let (tokens, image_token, boi, eoi, mean, std) = match family {
            Family::Gemma3 => {
                let per = side / n("projector.scale_factor").unwrap_or(4).max(1);
                (per * per, id("<image_soft_token>")?, Some(id("<start_of_image>")?), Some(id("<end_of_image>")?), three("image_mean", [0.5; 3]), three("image_std", [0.5; 3]))
            }
            Family::Llava => (side * side, tok.id_of("<image>").unwrap_or(text_vocab as u32), None, None, three("image_mean", CLIP_MEAN), three("image_std", CLIP_STD)),
            Family::Qwen2Vl => return Err(at("Qwen2-VL's mmproj file is read apart".into())),
        };
        // llama.cpp keeps only the blocks LLaVA reads
        let blocks = f.tensor_names().iter().filter_map(|t| t.strip_prefix("v.blk.")?.split_once('.')?.0.parse::<usize>().ok()).max().map_or(0, |b| b + 1);
        let cfg = VisionConfig {
            family,
            dim: n("embedding_length")?,
            ffn: n("feed_forward_length")?,
            layers: n("block_count")?.min(blocks),
            heads: n("attention.head_count")?,
            image,
            patch,
            eps: f.meta.get("clip.vision.attention.layer_norm_epsilon").and_then(MetaValue::as_f64).unwrap_or(1e-6) as f32,
            tokens,
            image_token,
            boi,
            eoi,
            mean,
            std,
            merge: 1,
            temporal: 1,
            area: (0, 0),
            window: 0,
            full: Vec::new(),
        };
        cfg.check().map_err(|e| at(e.0))?;
        let mut parts = VisionParts { soft_plus_one: family == Family::Gemma3, ..VisionParts::default() };
        for name in f.tensor_names() {
            let Some(hf) = hf_of_gguf(name) else { continue };
            let shape = f.shape(name).unwrap_or_default();
            let Some(m) = f.tensor(name)? else { continue };
            parts.tensors.push((hf, Part { shape, m }));
        }
        Vision::build(cfg, parts, text_dim).map_err(|e| at(e.0))
    }

    /// Qwen2-VL's or Qwen2.5-VL's tower from its tensors (`visual.…`): the
    /// patch embedding (`[dim, 3, temporal, patch, patch]`, no bias), blocks
    /// with one fused `qkv` and the merger. Qwen2.5-VL's norms have no bias
    /// and its feed-forward part a gate.
    fn build_qwen(cfg: VisionConfig, parts: VisionParts, text_dim: usize) -> Result<Vision> {
        let mut by_name: Tensors = parts.tensors.into_iter().collect();
        let m = &mut by_name;
        let d = cfg.dim;
        let pw = take(m, "visual.patch_embed.proj.weight")?;
        let pl = 3 * cfg.temporal * cfg.patch * cfg.patch;
        if pw.shape != [d, 3, cfg.temporal, cfg.patch, cfg.patch] {
            bail!("the patch embedding is {:?}, not [{d}, 3, {}, {p}, {p}]", pw.shape, cfg.temporal, p = cfg.patch);
        }
        let patch = Matrix::from_f32(d, pl, values(&pw));
        let lin = |m: &mut Tensors, n: &str, rows: usize, cols: usize| -> Result<(Matrix, Vec<f32>)> {
            let w = take(m, &format!("{n}.weight"))?;
            if w.shape != [rows, cols] {
                bail!("\"{n}.weight\" is {:?}, not [{rows}, {cols}]", w.shape);
            }
            Ok((w.m, sized(take(m, &format!("{n}.bias"))?, rows, n)?))
        };
        let gated = m.contains_key("visual.blocks.0.mlp.gate_proj.weight");
        let mut blocks = Vec::with_capacity(cfg.layers);
        for i in 0..cfg.layers {
            let p = format!("visual.blocks.{i}.");
            let ln1 = norm(m, &format!("{p}norm1"), d)?;
            let ln2 = norm(m, &format!("{p}norm2"), d)?;
            // queries, keys and values are one matrix of 3·dim rows, in that order
            let (qkv, b) = lin(m, &format!("{p}attn.qkv"), 3 * d, d)?;
            let att = [0, 1, 2].map(|k| (qkv.rows_slice(k * d, (k + 1) * d), b[k * d..(k + 1) * d].to_vec()));
            let [q, k, v] = att;
            let o = lin(m, &format!("{p}attn.proj"), d, d)?;
            let block = if gated {
                let gate = lin(m, &format!("{p}mlp.gate_proj"), cfg.ffn, d)?;
                let fc1 = lin(m, &format!("{p}mlp.up_proj"), cfg.ffn, d)?;
                let fc2 = lin(m, &format!("{p}mlp.down_proj"), d, cfg.ffn)?;
                Block { ln1, ln2, att: [q, k, v, o], fc1, fc2, gate: Some(gate) }
            } else {
                let fc1 = lin(m, &format!("{p}mlp.fc1"), cfg.ffn, d)?;
                let fc2 = lin(m, &format!("{p}mlp.fc2"), d, cfg.ffn)?;
                Block { ln1, ln2, att: [q, k, v, o], fc1, fc2, gate: None }
            };
            blocks.push(block);
        }
        let wide = d * cfg.merge * cfg.merge;
        let proj = Projector::Merger { ln: norm(m, "visual.merger.ln_q", d)?, l1: lin(m, "visual.merger.mlp.0", wide, wide)?, l2: lin(m, "visual.merger.mlp.2", text_dim, wide)? };
        Ok(Vision { cfg, patch, patch_b: None, class: None, pos: Vec::new(), pre_ln: None, blocks, post_ln: None, proj, gpu: RwLock::new(None) })
    }

    /// [`Vision::encode`] with the tokens' layout (a square).
    pub fn seen(&self, pixels: &[f32]) -> Result<Seen> {
        let tokens = self.encode(pixels)?;
        let side = (self.cfg.tokens as f64).sqrt() as usize;
        Ok(Seen { tokens, grid: (side, self.cfg.tokens / side.max(1)) })
    }

    /// A picture as the language model takes it, from `vision::load`'s
    /// `[H, W, C]` in 0..1.
    pub fn see(&self, img: &Tensor) -> Result<Seen> {
        if self.cfg.family != Family::Qwen2Vl {
            return self.seen(&self.pixels(img)?);
        }
        let (patches, grid) = self.patches(img)?;
        Ok(Seen { tokens: self.encode_grid(&patches, grid)?, grid: (grid.0 / self.cfg.merge, grid.1 / self.cfg.merge) })
    }

    /// Qwen2-VL's processor on a picture: resized (bilinear, where it uses
    /// bicubic) to whole squares of merged patches, normalized, and cut into
    /// patches as it lays them out: square by square of `merge × merge`,
    /// each patch channel by channel, copy by copy in time, row by row. Also
    /// the patches along each side.
    pub fn patches(&self, img: &Tensor) -> Result<(Vec<f32>, (usize, usize))> {
        use crate::vision::{Interp, dims, resize, to_rgb};
        let c = &self.cfg;
        let rgb = to_rgb(img)?;
        let (h, w, _) = dims(&rgb)?;
        let (rh, rw) = smart_resize(h, w, c.patch * c.merge, c.area)?;
        let sized = resize(&rgb, rh, rw, Interp::Bilinear)?;
        let px = sized.data();
        let (p, mg, t) = (c.patch, c.merge, c.temporal);
        let (gh, gw) = (rh / p, rw / p);
        let pl = 3 * t * p * p;
        let mut out = vec![0.0; gh * gw * pl];
        let mut rows = out.chunks_exact_mut(pl);
        for br in 0..gh / mg {
            for bc in 0..gw / mg {
                for r in 0..mg {
                    for cc in 0..mg {
                        let row = rows.next().expect("as many rows as patches");
                        let (y0, x0) = ((br * mg + r) * p, (bc * mg + cc) * p);
                        for ch in 0..3 {
                            for k in 0..t {
                                for y in 0..p {
                                    for x in 0..p {
                                        let v = px[((y0 + y) * rw + x0 + x) * 3 + ch];
                                        row[((ch * t + k) * p + y) * p + x] = (v - c.mean[ch]) / c.std[ch];
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok((out, (gh, gw)))
    }

    /// Qwen2-VL's tokens of one picture from its patches in the processor's
    /// layout ([`Vision::patches`]) and the patches along each side.
    pub fn encode_grid(&self, patches: &[f32], (gh, gw): (usize, usize)) -> Result<Vec<f32>> {
        let c = &self.cfg;
        let (d, mg) = (c.dim, c.merge);
        let n = gh * gw;
        if c.family != Family::Qwen2Vl {
            bail!("only Qwen2-VL's tower takes a picture of any shape");
        }
        if n == 0 || !gh.is_multiple_of(mg) || !gw.is_multiple_of(mg) || patches.len() != n * self.patch.cols {
            bail!("{} values are not {gh}×{gw} patches of {} (in whole squares of {mg})", patches.len(), self.patch.cols);
        }
        // each patch turns by its row in the first half of every pair of a head's halves, by its column in the second
        let hd = d / c.heads;
        let (cos, sin) = self.turns(gh, gw);
        // Qwen2.5-VL: the squares window by window, and where each window's patches lie
        let per = mg * mg;
        let (order, spans) = if c.window == 0 { ((0..n / per).collect(), vec![(0, n / per)]) } else { windows(gh / mg, gw / mg, c.window / (c.patch * mg)) };
        let regroup = |x: &[f32], w: usize| -> Vec<f32> { order.iter().flat_map(|&u| x[u * per * w..(u + 1) * per * w].iter().copied()).collect() };
        let (patches, cos, sin) = (regroup(patches, self.patch.cols), regroup(&cos, hd / 2), regroup(&sin, hd / 2));
        let spans: Vec<(usize, usize)> = spans.iter().map(|&(lo, hi)| (lo * per, hi * per)).collect();
        let merged = match self.gpu_weights() {
            Some(g) => gpu::encode_grid(self, &g, &patches, n, &cos, &sin, &spans),
            None => self.tower_grid(&patches, n, &cos, &sin, &spans)?,
        };
        // the tokens back in the picture's order
        let tokens = n / per;
        let w = merged.len() / tokens.max(1);
        let mut out = vec![0.0; merged.len()];
        for (i, &u) in order.iter().enumerate() {
            out[u * w..(u + 1) * w].copy_from_slice(&merged[i * w..(i + 1) * w]);
        }
        Ok(out)
    }

    /// Qwen2-VL's tower and merger on the CPU over `n` patches already put
    /// window by window, with their rotation (`cos`, `sin`) and the windows'
    /// spans of patches: the tokens, window by window.
    fn tower_grid(&self, patches: &[f32], n: usize, cos: &[f32], sin: &[f32], spans: &[(usize, usize)]) -> Result<Vec<f32>> {
        let c = &self.cfg;
        let (d, per) = (c.dim, c.merge * c.merge);
        let hd = d / c.heads;
        let mut h = self.patch.matmul_t(patches, n);
        let turn = |x: &mut [f32]| {
            for (t, row) in x.chunks_exact_mut(d).enumerate() {
                let (cs, sn) = (&cos[t * hd / 2..(t + 1) * hd / 2], &sin[t * hd / 2..(t + 1) * hd / 2]);
                for head in row.chunks_exact_mut(hd) {
                    let (a, b) = head.split_at_mut(hd / 2);
                    for j in 0..hd / 2 {
                        let (x1, x2) = (a[j], b[j]);
                        a[j] = x1 * cs[j] - x2 * sn[j];
                        b[j] = x2 * cs[j] + x1 * sn[j];
                    }
                }
            }
        };
        let mut xn = vec![0.0; n * d];
        for (i, b) in self.blocks.iter().enumerate() {
            norm_rows(&h, &b.ln1, c.eps, &mut xn);
            let [mut q, mut k, v] = [0, 1, 2].map(|i| {
                let mut y = b.att[i].0.matmul_t(&xn, n);
                add_rows(&mut y, &b.att[i].1);
                y
            });
            turn(&mut q);
            turn(&mut k);
            let att = if c.window == 0 || c.full.contains(&i) {
                attention(&q, &k, &v, n, c.heads, hd)
            } else {
                // the patches of a window see only each other
                let mut att = vec![0.0; n * d];
                for &(lo, hi) in spans {
                    let r = lo * d..hi * d;
                    att[r.clone()].copy_from_slice(&attention(&q[r.clone()], &k[r.clone()], &v[r], hi - lo, c.heads, hd));
                }
                att
            };
            let mut o = b.att[3].0.matmul_t(&att, n);
            add_rows(&mut o, &b.att[3].1);
            h.iter_mut().zip(&o).for_each(|(x, &y)| *x += y);
            norm_rows(&h, &b.ln2, c.eps, &mut xn);
            let mut f = b.fc1.0.matmul_t(&xn, n);
            add_rows(&mut f, &b.fc1.1);
            match &b.gate {
                Some((gw, gb)) => {
                    let mut g = gw.matmul_t(&xn, n);
                    add_rows(&mut g, gb);
                    f.iter_mut().zip(&g).for_each(|(u, &g)| *u *= g / (1.0 + (-g).exp()));
                }
                None => f.iter_mut().for_each(|v| *v /= 1.0 + (-1.702 * *v).exp()),
            }
            let mut y = b.fc2.0.matmul_t(&f, n);
            add_rows(&mut y, &b.fc2.1);
            h.iter_mut().zip(&y).for_each(|(x, &y)| *x += y);
        }
        let Projector::Merger { ln, l1, l2 } = &self.proj else { bail!("Qwen2-VL's tower has no merger") };
        // the squares' patches follow each other, so a token is merge² rows side by side
        norm_rows(&h, ln, 1e-6, &mut xn);
        let tokens = n / per;
        let mut y = l1.0.matmul_t(&xn, tokens);
        add_rows(&mut y, &l1.1);
        y.iter_mut().for_each(|v| *v = gelu_erf(*v));
        let mut merged = l2.0.matmul_t(&y, tokens);
        add_rows(&mut merged, &l2.1);
        Ok(merged)
    }

    /// Gemma 3's patches after the last norm (`xn`) averaged in squares down
    /// to the picture's tokens, then normed by the soft RMSNorm.
    fn pooled(&self, xn: &[f32]) -> Vec<f32> {
        let c = &self.cfg;
        let (d, side) = (c.dim, c.side());
        let Projector::Gemma3 { soft_norm, .. } = &self.proj else { return Vec::new() };
        let per = (c.tokens as f64).sqrt() as usize;
        let k = side / per;
        let mut pooled = vec![0.0; c.tokens * d];
        for (t, row) in pooled.chunks_exact_mut(d).enumerate() {
            let (ty, tx) = (t / per * k, t % per * k);
            for y in ty..ty + k {
                for x in tx..tx + k {
                    row.iter_mut().zip(&xn[(y * side + x) * d..(y * side + x + 1) * d]).for_each(|(o, &v)| *o += v);
                }
            }
            let inv = 1.0 / (k * k) as f32;
            row.iter_mut().for_each(|v| *v *= inv);
        }
        for row in pooled.chunks_exact_mut(d) {
            let inv = 1.0 / (row.iter().map(|v| v * v).sum::<f32>() / d as f32 + c.eps).sqrt();
            row.iter_mut().zip(soft_norm).for_each(|(v, &g)| *v *= inv * (1.0 + g));
        }
        pooled
    }

    /// Moves the tower to the GPU (`true`, when there is one) or back to the
    /// CPU; the CPU's copy stays either way.
    pub fn to_device(&self, on_gpu: bool) -> Result<()> {
        if !on_gpu || !crate::gpu::available() {
            *self.gpu.write().unwrap_or_else(|e| e.into_inner()) = None;
            return Ok(());
        }
        if self.gpu_weights().is_none() {
            let g = gpu::to_gpu(self)?;
            *self.gpu.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(g));
        }
        Ok(())
    }

    /// Whether pictures go through the tower on the GPU.
    pub fn on_gpu(&self) -> bool {
        self.gpu_weights().is_some()
    }

    fn gpu_weights(&self) -> Option<Arc<gpu::GpuVision>> {
        self.gpu.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The rotation inside Qwen2-VL's tower of each of a picture's `gh × gw`
    /// patches in the processor's order: cos and sin of a head's half, its
    /// first half by the patch's row, its second by its column.
    fn turns(&self, gh: usize, gw: usize) -> (Vec<f32>, Vec<f32>) {
        let c = &self.cfg;
        let (hd, mg) = (c.dim / c.heads, c.merge);
        let q4 = hd / 4;
        let inv: Vec<f32> = (0..q4).map(|j| 1.0 / 10000f32.powf((2 * j) as f32 / (hd / 2) as f32)).collect();
        let n = gh * gw;
        let mut cos = vec![0.0; n * hd / 2];
        let mut sin = vec![0.0; n * hd / 2];
        let mut i = 0;
        for br in 0..gh / mg {
            for bc in 0..gw / mg {
                for r in 0..mg {
                    for cc in 0..mg {
                        let (y, x) = ((br * mg + r) as f32, (bc * mg + cc) as f32);
                        for (j, &f) in inv.iter().enumerate() {
                            let (a, b) = (y * f, x * f);
                            (cos[i * hd / 2 + j], sin[i * hd / 2 + j]) = (a.cos(), a.sin());
                            (cos[i * hd / 2 + q4 + j], sin[i * hd / 2 + q4 + j]) = (b.cos(), b.sin());
                        }
                        i += 1;
                    }
                }
            }
        }
        (cos, sin)
    }

    /// Qwen2-VL's mmproj file ("qwen2vl_merger"): llama.cpp splits the patch
    /// embedding into one per copy in time (`v.patch_embd.weight` and
    /// `.weight.1`) and `qkv` into `attn_q`, `attn_k` and `attn_v`; they are put
    /// back together here. Its `feed_forward_length` is the language model's
    /// width, so the feed-forward size comes from `ffn_up` (some files swap
    /// `ffn_up` and `ffn_down`). A picture's size is held to llama.cpp's 8 to
    /// 4096 tokens unless the file says otherwise. Qwen2.5-VL's
    /// ("qwen2.5vl_merger", `newer`) has norms without a bias, `ffn_gate`, and
    /// every `n_wa_pattern`th block seeing the whole picture, the others
    /// windows of `window_size` pixels (112 unless the file says otherwise).
    fn qwen_from_gguf(f: &crate::llm::gguf::GgufFile, tok: &crate::llm::Tokenizer, text_dim: usize, newer: bool) -> Result<Vision> {
        use crate::llm::gguf::MetaValue;
        let n = |k: &str| f.meta.get(&format!("clip.vision.{k}")).and_then(MetaValue::as_u64).map(|v| v as usize);
        let need = |k: &str| n(k).ok_or_else(|| MlError(format!("the file has no clip.vision.{k}")));
        let three = |k: &str| -> [f32; 3] {
            let v: Vec<f32> = f.meta.get(&format!("clip.vision.{k}")).and_then(MetaValue::as_array).map(|a| a.iter().filter_map(MetaValue::as_f64).map(|x| x as f32).collect()).unwrap_or_default();
            if v.len() == 3 { [v[0], v[1], v[2]] } else if k == "image_mean" { CLIP_MEAN } else { CLIP_STD }
        };
        let id = |t: &str| tok.id_of(t).ok_or_else(|| MlError(format!("the language model's tokenizer has no {t}: is the mmproj file for this model?")));
        let part = |name: &str| -> Result<Part> {
            let shape = f.shape(name).unwrap_or_default();
            let Some(m) = f.tensor(name)? else { bail!("the file has no tensor \"{name}\"") };
            Ok(Part { shape, m })
        };
        let (d, patch, merge) = (need("embedding_length")?, need("patch_size")?, n("spatial_merge_size").unwrap_or(2));
        let layers = f.tensor_names().iter().filter_map(|t| t.strip_prefix("v.blk.")?.split_once('.')?.0.parse::<usize>().ok()).max().map_or(0, |b| b + 1);
        let up = f.shape("v.blk.0.ffn_up.weight").unwrap_or_default();
        let swapped = up.len() == 2 && up[1] != d && up[0] == d;
        let ffn = if swapped { up[1] } else { up.first().copied().unwrap_or(0) };
        let side = (patch * merge).pow(2);
        let mut parts = VisionParts::default();
        let mut put = |name: String, p: Part| parts.tensors.push((name, p));
        // the two copies in time side by side again: [dim, 3, 2, patch, patch]
        let (p0, p1) = (values(&part("v.patch_embd.weight")?), values(&part("v.patch_embd.weight.1")?));
        let pp = patch * patch;
        let mut both = Vec::with_capacity(2 * p0.len());
        for (a, b) in p0.chunks_exact(pp).zip(p1.chunks_exact(pp)) {
            both.extend_from_slice(a);
            both.extend_from_slice(b);
        }
        put("visual.patch_embed.proj.weight".into(), Part { shape: vec![d, 3, 2, patch, patch], m: Matrix::from_f32(d * 3 * 2 * patch, patch, both) });
        let vec_part = |v: Vec<f32>| Part { shape: vec![v.len()], m: Matrix::from_f32(1, v.len(), v) };
        for i in 0..layers {
            let (g, h) = (format!("v.blk.{i}."), format!("visual.blocks.{i}."));
            let qkv: Vec<Part> = ["attn_q", "attn_k", "attn_v"].iter().map(|w| part(&format!("{g}{w}.weight"))).collect::<Result<_>>()?;
            let rows: Vec<Matrix> = qkv.into_iter().map(|p| Matrix::from_f32(p.m.rows, p.m.cols, values(&p))).collect();
            let fused = Matrix::concat_rows(&rows).ok_or_else(|| MlError(format!("{g}attn_q, attn_k and attn_v do not fit together")))?;
            put(format!("{h}attn.qkv.weight"), Part { shape: vec![fused.rows, fused.cols], m: fused });
            let bias: Vec<f32> = ["attn_q", "attn_k", "attn_v"].iter().map(|w| part(&format!("{g}{w}.bias")).map(|p| values(&p))).collect::<Result<Vec<_>>>()?.concat();
            put(format!("{h}attn.qkv.bias"), vec_part(bias));
            let (fc1, fc2) = if swapped { ("ffn_down", "ffn_up") } else { ("ffn_up", "ffn_down") };
            let ffn: &[(&str, &str)] = if newer { &[("ffn_gate", "mlp.gate_proj"), (fc1, "mlp.up_proj"), (fc2, "mlp.down_proj")] } else { &[(fc1, "mlp.fc1"), (fc2, "mlp.fc2")] };
            for &(from, to) in [("attn_out", "attn.proj"), ("ln1", "norm1"), ("ln2", "norm2")].iter().chain(ffn) {
                for s in ["weight", "bias"] {
                    // Qwen2.5-VL's norms have no bias
                    let name = format!("{g}{from}.{s}");
                    if s == "bias" && newer && from.starts_with("ln") && !f.has_tensor(&name) {
                        continue;
                    }
                    put(format!("{h}{to}.{s}"), part(&name)?);
                }
            }
        }
        for (from, to) in [("v.post_ln", "visual.merger.ln_q"), ("mm.0", "visual.merger.mlp.0"), ("mm.2", "visual.merger.mlp.2")] {
            for s in ["weight", "bias"] {
                let name = format!("{from}.{s}");
                if s == "bias" && newer && from == "v.post_ln" && !f.has_tensor(&name) {
                    continue;
                }
                put(format!("{to}.{s}"), part(&name)?);
            }
        }
        // the blocks that see the whole picture: listed, or every n_wa_pattern-th
        let full: Vec<usize> = match f.meta.get("clip.vision.wa_layer_indexes").and_then(MetaValue::as_array) {
            Some(a) => a.iter().filter_map(MetaValue::as_u64).map(|i| i as usize).collect(),
            None => match n("n_wa_pattern") {
                Some(k) if k > 0 => (0..layers).filter(|i| (i + 1) % k == 0).collect(),
                _ => Vec::new(),
            },
        };
        let cfg = VisionConfig {
            family: Family::Qwen2Vl,
            dim: d,
            ffn,
            layers,
            heads: need("attention.head_count")?,
            image: 0,
            patch,
            eps: f.meta.get("clip.vision.attention.layer_norm_epsilon").and_then(MetaValue::as_f64).unwrap_or(1e-6) as f32,
            tokens: 0,
            image_token: id("<|image_pad|>")?,
            boi: Some(id("<|vision_start|>")?),
            eoi: Some(id("<|vision_end|>")?),
            mean: three("image_mean"),
            std: three("image_std"),
            merge,
            temporal: 2,
            area: (n("image_min_pixels").unwrap_or(8 * side), n("image_max_pixels").unwrap_or(4096 * side)),
            window: if newer && !full.is_empty() { n("window_size").filter(|&w| w > 0).unwrap_or(112) } else { 0 },
            full,
        };
        cfg.check()?;
        Vision::build(cfg, parts, text_dim)
    }
    /// Weights of the vision part.
    pub fn params(&self) -> usize {
        let m = |m: &Matrix| m.rows * m.cols;
        let d = self.cfg.dim;
        let blocks: usize = self
            .blocks
            .iter()
            .map(|b| {
                let gate = b.gate.as_ref().map_or(0, |(w, bias)| m(w) + bias.len());
                b.att.iter().map(|(w, b)| m(w) + b.len()).sum::<usize>() + m(&b.fc1.0) + b.fc1.1.len() + m(&b.fc2.0) + b.fc2.1.len() + gate + b.ln1.0.len() + b.ln1.1.len() + b.ln2.0.len() + b.ln2.1.len()
            })
            .sum();
        let proj = match &self.proj {
            Projector::Gemma3 { soft_norm, proj } => soft_norm.len() + m(proj),
            Projector::Mlp { l1, l2 } => m(&l1.0) + m(&l2.0) + l1.1.as_ref().map_or(0, Vec::len) + l2.1.as_ref().map_or(0, Vec::len),
            Projector::Merger { ln, l1, l2 } => ln.0.len() + ln.1.len() + m(&l1.0) + l1.1.len() + m(&l2.0) + l2.1.len(),
        };
        let norms = 2 * d * (usize::from(self.pre_ln.is_some()) + usize::from(self.post_ln.is_some()));
        m(&self.patch) + self.patch_b.as_ref().map_or(0, Vec::len) + self.class.as_ref().map_or(0, Vec::len) + self.pos.len() + blocks + norms + proj
    }

    /// A picture (`[H, W, C]` in 0..1, as `vision::load` gives) as the tower
    /// takes it: three channels, resized (bilinear) to `image × image` for
    /// Gemma 3, or for LLaVA its shorter side to `image` and the middle cut
    /// out, then normalized, channel by channel.
    pub fn pixels(&self, img: &Tensor) -> Result<Vec<f32>> {
        use crate::vision::{Interp, center_crop, dims, resize, to_rgb};
        if self.cfg.family == Family::Qwen2Vl {
            bail!("Qwen2-VL cuts a picture into patches of its own shape (Vision::patches)");
        }
        let rgb = to_rgb(img)?;
        let s = self.cfg.image;
        let sized = match self.cfg.family {
            Family::Gemma3 | Family::Qwen2Vl => resize(&rgb, s, s, Interp::Bilinear)?,
            Family::Llava => {
                let (h, w, _) = dims(&rgb)?;
                let (nh, nw) = if h <= w { (s, (w * s).div_ceil(h).max(s)) } else { ((h * s).div_ceil(w).max(s), s) };
                center_crop(&resize(&rgb, nh, nw, Interp::Bilinear)?, s, s)?
            }
        };
        let hwc = sized.data();
        let mut out = vec![0.0; 3 * s * s];
        for (p, px) in hwc.as_chunks::<3>().0.iter().enumerate() {
            for ch in 0..3 {
                out[ch * s * s + p] = (px[ch] - self.cfg.mean[ch]) / self.cfg.std[ch];
            }
        }
        Ok(out)
    }

    /// The tokens of one picture (`[3, image, image]`, normalized), `tokens`
    /// rows of the language model's width.
    pub fn encode(&self, pixels: &[f32]) -> Result<Vec<f32>> {
        let c = &self.cfg;
        if c.family == Family::Qwen2Vl {
            bail!("Qwen2-VL's pictures go through encode_grid");
        }
        let (s, p, d, side) = (c.image, c.patch, c.dim, c.side());
        if pixels.len() != 3 * s * s {
            bail!("a picture of {} values is not 3×{s}×{s}", pixels.len());
        }
        let n = side * side;
        let pl = 3 * p * p;
        let mut cut = vec![0.0; n * pl];
        for (i, row) in cut.chunks_exact_mut(pl).enumerate() {
            let (py, px) = (i / side * p, i % side * p);
            for ch in 0..3 {
                for y in 0..p {
                    let src = ch * s * s + (py + y) * s + px;
                    row[(ch * p + y) * p..(ch * p + y + 1) * p].copy_from_slice(&pixels[src..src + p]);
                }
            }
        }
        if let Some(g) = self.gpu_weights() {
            return Ok(gpu::encode(self, &g, &cut, n));
        }
        let mut patches = self.patch.matmul_t(&cut, n);
        if let Some(b) = &self.patch_b {
            add_rows(&mut patches, b);
        }
        // CLIP's class token goes first
        let mut h = match &self.class {
            Some(cls) => [cls.as_slice(), &patches].concat(),
            None => patches,
        };
        let rows = h.len() / d;
        h.iter_mut().zip(&self.pos).for_each(|(x, &q)| *x += q);
        let mut xn = vec![0.0; rows * d];
        if let Some((w, b)) = &self.pre_ln {
            layer_norm(&h, w, Some(b), c.eps, &mut xn);
            std::mem::swap(&mut h, &mut xn);
        }
        let quick = c.family == Family::Llava;
        for b in &self.blocks {
            layer_norm(&h, &b.ln1.0, Some(&b.ln1.1), c.eps, &mut xn);
            let [q, k, v] = [0, 1, 2].map(|i| {
                let mut y = b.att[i].0.matmul_t(&xn, rows);
                add_rows(&mut y, &b.att[i].1);
                y
            });
            let att = attention(&q, &k, &v, rows, c.heads, d / c.heads);
            let mut o = b.att[3].0.matmul_t(&att, rows);
            add_rows(&mut o, &b.att[3].1);
            h.iter_mut().zip(&o).for_each(|(x, &y)| *x += y);
            layer_norm(&h, &b.ln2.0, Some(&b.ln2.1), c.eps, &mut xn);
            let mut f = b.fc1.0.matmul_t(&xn, rows);
            add_rows(&mut f, &b.fc1.1);
            if quick {
                f.iter_mut().for_each(|v| *v /= 1.0 + (-1.702 * *v).exp());
            } else {
                activate_alone(Act::GeluTanh, &mut f);
            }
            let mut y = b.fc2.0.matmul_t(&f, rows);
            add_rows(&mut y, &b.fc2.1);
            h.iter_mut().zip(&y).for_each(|(x, &y)| *x += y);
        }
        match &self.proj {
            Projector::Gemma3 { proj, .. } => {
                let Some((w, b)) = &self.post_ln else { bail!("Gemma 3's tower has no final norm") };
                layer_norm(&h, w, Some(b), c.eps, &mut xn);
                Ok(proj.matmul_t(&self.pooled(&xn), c.tokens))
            }
            Projector::Mlp { l1, l2 } => {
                // the patches without the class token
                let feats = &h[d..];
                let mut y = l1.0.matmul_t(feats, n);
                if let Some(b) = &l1.1 {
                    add_rows(&mut y, b);
                }
                y.iter_mut().for_each(|v| *v = gelu_erf(*v));
                let mut out = l2.0.matmul_t(&y, n);
                if let Some(b) = &l2.1 {
                    add_rows(&mut out, b);
                }
                Ok(out)
            }
            Projector::Merger { .. } => bail!("Qwen2-VL's pictures go through encode_grid"),
        }
    }
}

type Tensors = std::collections::HashMap<String, Part>;

fn take(m: &mut Tensors, n: &str) -> Result<Part> {
    m.remove(n).ok_or_else(|| MlError(format!("the model has no tensor \"{n}\"")))
}

/// Every value of a tensor, in order.
fn values(p: &Part) -> Vec<f32> {
    (0..p.m.rows).flat_map(|r| p.m.row(r)).collect()
}

/// A tensor that must hold `n` values (a norm, a bias, a table).
fn sized(p: Part, n: usize, what: &str) -> Result<Vec<f32>> {
    let v = values(&p);
    if v.len() != n {
        bail!("{what} has {} values, not {n}", v.len());
    }
    Ok(v)
}

/// A LayerNorm's weight and bias, `d` each.
fn ln(m: &mut Tensors, n: &str, d: usize) -> Result<(Vec<f32>, Vec<f32>)> {
    Ok((sized(take(m, &format!("{n}.weight"))?, d, n)?, sized(take(m, &format!("{n}.bias"))?, d, n)?))
}

/// A norm's weight and bias: a LayerNorm's, or an RMSNorm's weight and no bias.
fn norm(m: &mut Tensors, n: &str, d: usize) -> Result<(Vec<f32>, Vec<f32>)> {
    let w = sized(take(m, &format!("{n}.weight"))?, d, n)?;
    let b = m.remove(&format!("{n}.bias")).map(|b| sized(b, d, n)).transpose()?.unwrap_or_default();
    Ok((w, b))
}

/// `x`'s rows normed into `out`: a LayerNorm, or an RMSNorm when `b` is empty.
fn norm_rows(x: &[f32], (w, b): &(Vec<f32>, Vec<f32>), eps: f32, out: &mut [f32]) {
    if !b.is_empty() {
        return layer_norm(x, w, Some(b), eps, out);
    }
    let d = w.len();
    for (row, o) in x.chunks_exact(d).zip(out.chunks_exact_mut(d)) {
        let inv = 1.0 / (row.iter().map(|v| v * v).sum::<f32>() / d as f32 + eps).sqrt();
        o.iter_mut().zip(row.iter().zip(w)).for_each(|(o, (&v, &g))| *o = v * inv * g);
    }
}

/// Qwen2.5-VL's windows over a picture of `rows × cols` squares (each a
/// token), `side` squares a window: the squares window by window (windows
/// row by row, the squares of each row by row), and each window's first and
/// last square plus one in that order.
pub fn windows(rows: usize, cols: usize, side: usize) -> (Vec<usize>, Vec<(usize, usize)>) {
    let side = side.max(1);
    let mut order = Vec::with_capacity(rows * cols);
    let mut spans = Vec::new();
    for wr in 0..rows.div_ceil(side) {
        for wc in 0..cols.div_ceil(side) {
            let start = order.len();
            for r in wr * side..((wr + 1) * side).min(rows) {
                order.extend((wc * side..((wc + 1) * side).min(cols)).map(|c| r * cols + c));
            }
            spans.push((start, order.len()));
        }
    }
    (order, spans)
}

/// The Hugging Face name of a tensor of llama.cpp's picture part.
fn hf_of_gguf(name: &str) -> Option<String> {
    let fixed = match name {
        "v.patch_embd.weight" => "vision_tower.embeddings.patch_embedding.weight",
        "v.patch_embd.bias" => "vision_tower.embeddings.patch_embedding.bias",
        "v.class_embd" | "v.class_embd.weight" => "vision_tower.embeddings.class_embedding",
        "v.position_embd.weight" => "vision_tower.embeddings.position_embedding.weight",
        "v.pre_ln.weight" => "vision_tower.pre_layrnorm.weight",
        "v.pre_ln.bias" => "vision_tower.pre_layrnorm.bias",
        "v.post_ln.weight" => "vision_tower.post_layernorm.weight",
        "v.post_ln.bias" => "vision_tower.post_layernorm.bias",
        "mm.input_projection.weight" => "multi_modal_projector.mm_input_projection_weight",
        "mm.soft_emb_norm.weight" => "multi_modal_projector.mm_soft_emb_norm.weight",
        "mm.0.weight" => "multi_modal_projector.linear_1.weight",
        "mm.0.bias" => "multi_modal_projector.linear_1.bias",
        "mm.2.weight" => "multi_modal_projector.linear_2.weight",
        "mm.2.bias" => "multi_modal_projector.linear_2.bias",
        _ => "",
    };
    if !fixed.is_empty() {
        return Some(fixed.to_string());
    }
    let (i, rest) = name.strip_prefix("v.blk.")?.split_once('.')?;
    let (what, end) = rest.rsplit_once('.')?;
    let hf = match what {
        "ln1" => "layer_norm1",
        "ln2" => "layer_norm2",
        "attn_q" => "self_attn.q_proj",
        "attn_k" => "self_attn.k_proj",
        "attn_v" => "self_attn.v_proj",
        "attn_out" => "self_attn.out_proj",
        "ffn_up" => "mlp.fc1",
        "ffn_down" => "mlp.fc2",
        _ => return None,
    };
    Some(format!("vision_tower.encoder.layers.{i}.{hf}.{end}"))
}

/// Attention of every patch over every patch, head by head.
fn attention(q: &[f32], k: &[f32], v: &[f32], n: usize, heads: usize, hd: usize) -> Vec<f32> {
    let d = heads * hd;
    let scale = 1.0 / (hd as f32).sqrt();
    let mut out = vec![0.0; n * d];
    out.par_chunks_mut(hd).enumerate().for_each(|(c, o)| {
        let (i, h) = (c / heads, c % heads);
        let qh = &q[i * d + h * hd..i * d + (h + 1) * hd];
        let mut s: Vec<f32> = (0..n).map(|j| crate::llm::weights::dot(qh, &k[j * d + h * hd..j * d + (h + 1) * hd]) * scale).collect();
        let m = s.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let mut sum = 0.0;
        for x in s.iter_mut() {
            *x = (*x - m).exp();
            sum += *x;
        }
        for (j, &p) in s.iter().enumerate() {
            let p = p / sum;
            o.iter_mut().zip(&v[j * d + h * hd..j * d + (h + 1) * hd]).for_each(|(o, &x)| *o += p * x);
        }
    });
    out
}
