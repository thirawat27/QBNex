//! The picture side of Gemma 3: a SigLIP vision transformer and the projector
//! that turns its patches into tokens of the language model.
//!
//! A picture of `image × image` pixels is cut into square patches; each is a
//! row of the patch embedding plus its position. The blocks are pre-norm
//! (LayerNorm with bias), attention without a mask, and a feed-forward with
//! the tanh GELU. After the last norm the patches are averaged in squares down
//! to `tokens` of them, normed with an RMSNorm of `1 + w`, and multiplied by
//! the projection into the language model's width.

use rayon::prelude::*;
use serde_json::Value;

use super::{Act, MlError, RawTensor, Result, activate_alone, add_rows, bail, layer_norm};
use crate::Tensor;
use crate::llm::Matrix;

/// The shape of the vision part, from `vision_config` and the model's own keys.
#[derive(Clone, Debug, PartialEq)]
pub struct VisionConfig {
    pub dim: usize,
    pub ffn: usize,
    pub layers: usize,
    pub heads: usize,
    /// The side of the picture in pixels.
    pub image: usize,
    /// The side of a patch in pixels.
    pub patch: usize,
    pub eps: f32,
    /// Tokens a picture becomes in the language model.
    pub tokens: usize,
    /// The id that stands for one picture token in the prompt.
    pub image_token: u32,
    /// The ids that open and close a picture.
    pub boi: u32,
    pub eoi: u32,
    /// What each pixel value has taken away and is divided by, per channel.
    pub mean: [f32; 3],
    pub std: [f32; 3],
}

impl VisionConfig {
    /// Gemma 3's `config.json` (`vision_config` and the keys beside it).
    pub fn from_hf(v: &Value) -> Result<VisionConfig> {
        let vc = &v["vision_config"];
        let n = |o: &Value, k: &str, d: usize| o.get(k).and_then(Value::as_u64).map_or(d, |x| x as usize);
        let c = VisionConfig {
            dim: n(vc, "hidden_size", 768),
            ffn: n(vc, "intermediate_size", 3072),
            layers: n(vc, "num_hidden_layers", 12),
            heads: n(vc, "num_attention_heads", 12),
            image: n(vc, "image_size", 224),
            patch: n(vc, "patch_size", 16),
            eps: vc.get("layer_norm_eps").and_then(Value::as_f64).unwrap_or(1e-6) as f32,
            tokens: n(v, "mm_tokens_per_image", 256),
            image_token: n(v, "image_token_index", n(v, "image_token_id", 262_144)) as u32,
            boi: n(v, "boi_token_index", 255_999) as u32,
            eoi: n(v, "eoi_token_index", 256_000) as u32,
            mean: [0.5; 3],
            std: [0.5; 3],
        };
        c.check()?;
        Ok(c)
    }

    fn check(&self) -> Result<()> {
        let side = self.image / self.patch.max(1);
        let per = (self.tokens as f64).sqrt() as usize;
        if self.patch == 0 || !self.image.is_multiple_of(self.patch) || self.heads == 0 || !self.dim.is_multiple_of(self.heads) {
            bail!("the vision part's sizes do not fit: pictures of {} in patches of {}, width {} in {} heads", self.image, self.patch, self.dim, self.heads);
        }
        if per == 0 || per * per != self.tokens || !side.is_multiple_of(per) {
            bail!("{} tokens a picture do not come from {side}×{side} patches by averaging squares", self.tokens);
        }
        Ok(())
    }

    /// Patches along a side.
    fn side(&self) -> usize {
        self.image / self.patch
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

/// The tensors of the vision part as they are read, by the names of
/// Hugging Face's Gemma 3 (the tower without "vision_model.").
#[derive(Default)]
pub struct VisionParts {
    tensors: Vec<(String, Part)>,
    /// The soft norm's weight already holds the 1 (llama.cpp's files).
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
/// The vision tower and the projector, ready to turn pictures into tokens.
pub struct Vision {
    pub cfg: VisionConfig,
    /// `[dim, 3 · patch · patch]`: a patch's pixels channel by channel, row by row.
    patch: Matrix,
    patch_b: Vec<f32>,
    /// `[patches, dim]`.
    pos: Vec<f32>,
    blocks: Vec<Block>,
    post_ln: (Vec<f32>, Vec<f32>),
    soft_norm: Vec<f32>,
    /// `[text width, dim]`, the file's `[dim, text width]` turned over.
    proj: Matrix,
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
        let pw = take(m, "vision_tower.embeddings.patch_embedding.weight")?;
        if pw.shape != [d, 3, cfg.patch, cfg.patch] {
            bail!("the patch embedding is {:?}, not [{d}, 3, {p}, {p}]", pw.shape, p = cfg.patch);
        }
        let patch = Matrix::from_f32(d, 3 * cfg.patch * cfg.patch, values(&pw));
        let patch_b = sized(take(m, "vision_tower.embeddings.patch_embedding.bias")?, d, "the patch bias")?;
        let pos = sized(take(m, "vision_tower.embeddings.position_embedding.weight")?, side * side * d, "the position table")?;
        let post_ln = ln(m, "vision_tower.post_layernorm", d)?;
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
        let proj = Matrix::from_f32(text_dim, d, turned);
        Ok(Vision { cfg, patch, patch_b, pos, blocks, post_ln, soft_norm, proj })
    }

    /// The picture part of a Gemma 3 kept apart by llama.cpp (an mmproj
    /// file, architecture "clip" with the gemma3 projector). The picture
    /// marks are the language model's tokens `<start_of_image>`,
    /// `<end_of_image>` and `<image_soft_token>`.
    pub fn from_gguf(path: &std::path::Path, tok: &crate::llm::Tokenizer, text_dim: usize) -> Result<Vision> {
        let at = |e: String| MlError(format!("{}: {e}", path.display()));
        let f = crate::llm::gguf::GgufFile::open(path)?;
        let s = |k: &str| f.meta.get(k).and_then(crate::llm::gguf::MetaValue::as_str).map(str::to_string);
        if s("general.architecture").as_deref() != Some("clip") {
            return Err(at("not a picture part (mmproj) file: its architecture is not \"clip\"".into()));
        }
        let kind = s("clip.projector_type").or_else(|| s("clip.vision.projector_type")).unwrap_or_default();
        if kind != "gemma3" {
            return Err(at(format!("a picture part for \"{kind}\" models; only Gemma 3's (gemma3) is supported")));
        }
        let n = |k: &str| f.meta.get(&format!("clip.vision.{k}")).and_then(crate::llm::gguf::MetaValue::as_u64).map(|v| v as usize).ok_or_else(|| at(format!("the file has no clip.vision.{k}")));
        let three = |k: &str| -> [f32; 3] {
            let v: Vec<f32> = f.meta.get(&format!("clip.vision.{k}")).and_then(crate::llm::gguf::MetaValue::as_array).map(|a| a.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect()).unwrap_or_default();
            if v.len() == 3 { [v[0], v[1], v[2]] } else { [0.5; 3] }
        };
        let (image, patch) = (n("image_size")?, n("patch_size")?);
        let scale = n("projector.scale_factor").unwrap_or(4).max(1);
        let per = image / patch.max(1) / scale;
        let id = |t: &str| tok.id_of(t).ok_or_else(|| at(format!("the language model's tokenizer has no {t}: is the mmproj file for this model?")));
        let cfg = VisionConfig {
            dim: n("embedding_length")?,
            ffn: n("feed_forward_length")?,
            layers: n("block_count")?,
            heads: n("attention.head_count")?,
            image,
            patch,
            eps: f.meta.get("clip.vision.attention.layer_norm_epsilon").and_then(crate::llm::gguf::MetaValue::as_f64).unwrap_or(1e-6) as f32,
            tokens: per * per,
            image_token: id("<image_soft_token>")?,
            boi: id("<start_of_image>")?,
            eoi: id("<end_of_image>")?,
            mean: three("image_mean"),
            std: three("image_std"),
        };
        cfg.check().map_err(|e| at(e.0))?;
        let mut parts = VisionParts { soft_plus_one: true, ..VisionParts::default() };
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
        let blocks: usize = self.blocks.iter().map(|b| b.att.iter().map(|(w, b)| m(w) + b.len()).sum::<usize>() + m(&b.fc1.0) + b.fc1.1.len() + m(&b.fc2.0) + b.fc2.1.len() + 4 * self.cfg.dim).sum();
        m(&self.patch) + self.patch_b.len() + self.pos.len() + blocks + 2 * self.cfg.dim + self.soft_norm.len() + m(&self.proj)
    }

    /// A picture (`[H, W, C]` in 0..1, as `vision::load` gives) as the tower
    /// takes it: three channels, resized to `image × image` (bilinear),
    /// normalized, channel by channel.
    pub fn pixels(&self, img: &Tensor) -> Result<Vec<f32>> {
        let rgb = crate::vision::to_rgb(img)?;
        let s = self.cfg.image;
        let sized = crate::vision::resize(&rgb, s, s, crate::vision::Interp::Bilinear)?;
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
        let mut h = self.patch.matmul_t(&cut, n);
        add_rows(&mut h, &self.patch_b);
        h.iter_mut().zip(&self.pos).for_each(|(x, &q)| *x += q);
        let mut xn = vec![0.0; n * d];
        for b in &self.blocks {
            layer_norm(&h, &b.ln1.0, Some(&b.ln1.1), c.eps, &mut xn);
            let [q, k, v] = [0, 1, 2].map(|i| {
                let mut y = b.att[i].0.matmul_t(&xn, n);
                add_rows(&mut y, &b.att[i].1);
                y
            });
            let att = attention(&q, &k, &v, n, c.heads, d / c.heads);
            let mut o = b.att[3].0.matmul_t(&att, n);
            add_rows(&mut o, &b.att[3].1);
            h.iter_mut().zip(&o).for_each(|(x, &y)| *x += y);
            layer_norm(&h, &b.ln2.0, Some(&b.ln2.1), c.eps, &mut xn);
            let mut f = b.fc1.0.matmul_t(&xn, n);
            add_rows(&mut f, &b.fc1.1);
            activate_alone(Act::GeluTanh, &mut f);
            let mut y = b.fc2.0.matmul_t(&f, n);
            add_rows(&mut y, &b.fc2.1);
            h.iter_mut().zip(&y).for_each(|(x, &y)| *x += y);
        }
        layer_norm(&h, &self.post_ln.0, Some(&self.post_ln.1), c.eps, &mut xn);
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
            row.iter_mut().zip(&self.soft_norm).for_each(|(v, &g)| *v *= inv * (1.0 + g));
        }
        Ok(self.proj.matmul_t(&pooled, c.tokens))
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
        "v.position_embd.weight" => "vision_tower.embeddings.position_embedding.weight",
        "v.post_ln.weight" => "vision_tower.post_layernorm.weight",
        "v.post_ln.bias" => "vision_tower.post_layernorm.bias",
        "mm.input_projection.weight" => "multi_modal_projector.mm_input_projection_weight",
        "mm.soft_emb_norm.weight" => "multi_modal_projector.mm_soft_emb_norm.weight",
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
