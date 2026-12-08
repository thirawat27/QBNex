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

use rayon::prelude::*;
use serde_json::Value;

use super::{Act, MlError, RawTensor, Result, activate_alone, add_rows, bail, gelu_erf, layer_norm};
use crate::Tensor;
use crate::llm::Matrix;

/// Which kind of model the picture part belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Gemma3,
    Llava,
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
}

/// CLIP's normalization, which LLaVA's processor uses.
const CLIP_MEAN: [f32; 3] = [0.481_454_66, 0.457_827_5, 0.408_210_73];
const CLIP_STD: [f32; 3] = [0.268_629_54, 0.261_302_6, 0.275_777_1];

impl VisionConfig {
    /// A `config.json` of Gemma 3 or LLaVA (`vision_config` and the keys beside it).
    pub fn from_hf(v: &Value) -> Result<VisionConfig> {
        let vc = &v["vision_config"];
        let n = |o: &Value, k: &str, d: usize| o.get(k).and_then(Value::as_u64).map_or(d, |x| x as usize);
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
            }
        };
        c.check()?;
        Ok(c)
    }

    fn check(&self) -> Result<()> {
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
        }
    }

    /// What a question with a picture starts with.
    pub fn lead(&self) -> &'static str {
        match self.family {
            Family::Gemma3 => "<start_of_image>",
            Family::Llava => "<image>\n",
        }
    }

    /// The ids a picture's mark becomes: Gemma 3's processor writes a blank
    /// line (`gap`), the opening id, the picture token once for each of the
    /// picture's tokens, the closing id and a blank line; LLaVA's only the
    /// picture tokens.
    pub fn picture_ids(&self, gap: &[u32]) -> Vec<u32> {
        let mut out = Vec::with_capacity(self.tokens + 2 + 2 * gap.len());
        if let (Some(b), Some(e)) = (self.boi, self.eoi) {
            out.extend(gap);
            out.push(b);
            out.extend(std::iter::repeat_n(self.image_token, self.tokens));
            out.push(e);
            out.extend(gap);
        } else {
            out.extend(std::iter::repeat_n(self.image_token, self.tokens));
        }
        out
    }
}

/// One block of the tower.
struct Block {
    ln1: (Vec<f32>, Vec<f32>),
    ln2: (Vec<f32>, Vec<f32>),
    /// q, k, v and the output, each with its bias.
    att: [(Matrix, Vec<f32>); 4],
    fc1: (Matrix, Vec<f32>),
    fc2: (Matrix, Vec<f32>),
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
}

impl std::fmt::Debug for Vision {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vision").field("cfg", &self.cfg).finish_non_exhaustive()
    }
}

impl Vision {
    /// Puts the tensors together; `text_dim` is the language model's width.
    pub fn build(cfg: VisionConfig, parts: VisionParts, text_dim: usize) -> Result<Vision> {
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
            blocks.push(Block { ln1, ln2, att, fc1, fc2 });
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
        Ok(Vision { cfg, patch, patch_b, class, pos, pre_ln, blocks, post_ln, proj })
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
            other => return Err(at(format!("a picture part for \"{other}\" models; Gemma 3's (gemma3) and LLaVA's (mlp) are supported"))),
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

    /// Weights of the vision part.
    pub fn params(&self) -> usize {
        let m = |m: &Matrix| m.rows * m.cols;
        let d = self.cfg.dim;
        let blocks: usize = self.blocks.iter().map(|b| b.att.iter().map(|(w, b)| m(w) + b.len()).sum::<usize>() + m(&b.fc1.0) + b.fc1.1.len() + m(&b.fc2.0) + b.fc2.1.len() + 4 * d).sum();
        let proj = match &self.proj {
            Projector::Gemma3 { soft_norm, proj } => soft_norm.len() + m(proj),
            Projector::Mlp { l1, l2 } => m(&l1.0) + m(&l2.0) + l1.1.as_ref().map_or(0, Vec::len) + l2.1.as_ref().map_or(0, Vec::len),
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
        let rgb = to_rgb(img)?;
        let s = self.cfg.image;
        let sized = match self.cfg.family {
            Family::Gemma3 => resize(&rgb, s, s, Interp::Bilinear)?,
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
            Projector::Gemma3 { soft_norm, proj } => {
                let Some((w, b)) = &self.post_ln else { bail!("Gemma 3's tower has no final norm") };
                layer_norm(&h, w, Some(b), c.eps, &mut xn);
                // average squares of patches down to the picture's tokens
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
                Ok(proj.matmul_t(&pooled, c.tokens))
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
