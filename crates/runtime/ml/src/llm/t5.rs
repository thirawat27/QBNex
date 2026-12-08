//! T5 (the original, v1.1 and Flan-T5): an encoder that reads the whole input
//! both ways and a decoder that writes the answer, looking at its own tokens so
//! far and at the encoder's output (cross-attention). Positions are a learned
//! bias per head on each attention score, by a bucket of the distance (in each
//! stack's first block, shared by its others); norms are RMSNorms without a
//! bias; attention scores are not scaled. As transformers' `modeling_t5.py`.
//!
//! The original T5 ties its output layer to the embedding and scales the
//! decoder's output by `d_model^-0.5` first; v1.1 keeps an output layer of its
//! own (`tie_word_embeddings: false`) and does not scale.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

use super::decoder::{convert, matrix, vector};
use super::gguf::{GgufFile, t5_from_gguf};
use super::weights::{Matrix, WKind, dot};
use crate::backend::Device;
use crate::io::for_each_safetensor;
use crate::{MlError, Result, bail, nn};

#[path = "t5_gpu.rs"]
mod gpu;

/// The activation of the feed-forward part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FfAct {
    Relu,
    /// With the error function (transformers' "gelu").
    Gelu,
    /// With tanh ("gelu_new", what "gated-gelu" means).
    GeluTanh,
    Silu,
}

#[derive(Clone, Debug, PartialEq)]
pub struct T5Config {
    pub vocab: usize,
    pub dim: usize,
    /// The width of one head (`d_kv`), not always `dim / heads`.
    pub head_dim: usize,
    pub heads: usize,
    pub ffn: usize,
    pub enc_layers: usize,
    pub dec_layers: usize,
    pub buckets: usize,
    pub max_distance: usize,
    pub eps: f32,
    pub act: FfAct,
    /// `act(wi_0 x) * wi_1 x` (v1.1) instead of `act(wi x)`.
    pub gated: bool,
    /// The output layer is the embedding, and its input is scaled by `dim^-0.5`.
    pub tied: bool,
    /// The decoder's first token.
    pub start: u32,
    pub eos: u32,
}

impl T5Config {
    /// Reads a Hugging Face `config.json` of `model_type` "t5" (transformers'
    /// `T5Config` and its defaults); `file` only names it in messages.
    pub fn from_hf(cfg: &Value, file: &Path) -> Result<T5Config> {
        let at = file.display();
        let whole = |k: &str| cfg.get(k).and_then(Value::as_u64).map(|v| v as usize);
        let need = |k: &str| match whole(k) {
            Some(v) if v > 0 => Ok(v),
            _ => bail!("{at}: no \"{k}\" above 0"),
        };
        let proj = cfg.get("feed_forward_proj").and_then(Value::as_str).unwrap_or("relu");
        let (gated, act_name) = match proj.split_once('-') {
            Some(("gated", a)) => (true, a),
            Some(_) => bail!("{at}: feed_forward_proj \"{proj}\" is not supported"),
            None => (false, proj),
        };
        let act = match act_name {
            "relu" => FfAct::Relu,
            // transformers turns "gated-gelu" into gelu_new
            "gelu" if gated => FfAct::GeluTanh,
            "gelu" => FfAct::Gelu,
            "gelu_new" | "gelu_pytorch_tanh" => FfAct::GeluTanh,
            "silu" | "swish" => FfAct::Silu,
            other => bail!("{at}: the activation \"{other}\" is not supported"),
        };
        let enc_layers = need("num_layers")?;
        let c = T5Config {
            vocab: need("vocab_size")?,
            dim: need("d_model")?,
            head_dim: need("d_kv")?,
            heads: need("num_heads")?,
            ffn: need("d_ff")?,
            enc_layers,
            dec_layers: whole("num_decoder_layers").filter(|&n| n > 0).unwrap_or(enc_layers),
            buckets: whole("relative_attention_num_buckets").filter(|&n| n > 0).unwrap_or(32),
            max_distance: whole("relative_attention_max_distance").filter(|&n| n > 0).unwrap_or(128),
            eps: cfg.get("layer_norm_epsilon").and_then(Value::as_f64).unwrap_or(1e-6) as f32,
            act,
            gated,
            tied: cfg.get("tie_word_embeddings").and_then(Value::as_bool).unwrap_or(true),
            start: whole("decoder_start_token_id").unwrap_or(0) as u32,
            eos: whole("eos_token_id").unwrap_or(1) as u32,
        };
        if c.buckets < 4 {
            bail!("{at}: {} position buckets are too few", c.buckets);
        }
        Ok(c)
    }

    fn inner(&self) -> usize {
        self.heads * self.head_dim
    }
}

struct Attn {
    q: Matrix,
    k: Matrix,
    v: Matrix,
    o: Matrix,
}

struct Ff {
    wi: Matrix,
    /// The part multiplied in (v1.1); 0x0 without a gate.
    wi1: Matrix,
    wo: Matrix,
}

struct Block {
    attn_norm: Vec<f32>,
    attn: Attn,
    /// The decoder's cross-attention over the encoder's output.
    cross: Option<(Vec<f32>, Attn)>,
    ff_norm: Vec<f32>,
    ff: Ff,
}

/// A loaded T5.
pub struct T5 {
    pub cfg: T5Config,
    shared: Matrix,
    enc: Vec<Block>,
    dec: Vec<Block>,
    /// [bucket, head] of each stack.
    enc_bias: Vec<f32>,
    dec_bias: Vec<f32>,
    enc_norm: Vec<f32>,
    dec_norm: Vec<f32>,
    head: Option<Matrix>,
    /// The weights' copy on the GPU, when the model was moved there.
    gpu: std::sync::RwLock<Option<Arc<gpu::GpuT5>>>,
}

/// One input's encoding and the decoder's positions so far: the cross-attention's
/// keys and values (made once from the encoder's output) and the decoder's own.
pub struct T5Cache {
    enc_len: usize,
    cross_k: Vec<Vec<f32>>,
    cross_v: Vec<Vec<f32>>,
    self_k: Vec<Vec<f32>>,
    self_v: Vec<Vec<f32>>,
    /// Decoder positions held.
    pub len: usize,
    /// Decoder positions there is room for.
    pub cap: usize,
    /// The same on the GPU, when the model was there as the input was encoded
    /// (then the vectors above are empty).
    g: Option<gpu::GpuCache>,
}

/// The bucket of a key `rel` positions after the query (negative: before), as
/// transformers' `_relative_position_bucket`, its logarithm in f32.
fn bucket(rel: i64, bidirectional: bool, buckets: usize, max_distance: usize) -> usize {
    let mut nb = buckets as i64;
    let mut ret = 0i64;
    let n = if bidirectional {
        nb /= 2;
        if rel > 0 {
            ret += nb;
        }
        rel.abs()
    } else {
        (-rel).max(0)
    };
    let exact = nb / 2;
    if n < exact {
        return (ret + n) as usize;
    }
    let ratio = ((max_distance as f64) / (exact as f64)).ln() as f32;
    let large = exact + ((n as f32 / exact as f32).ln() / ratio * (nb - exact) as f32) as i64;
    (ret + large.min(nb - 1)) as usize
}

fn rms(x: &[f32], w: &[f32], eps: f32, out: &mut [f32]) {
    for (row, o) in x.chunks_exact(w.len()).zip(out.chunks_exact_mut(w.len())) {
        let ms = row.iter().map(|v| v * v).sum::<f32>() / w.len() as f32;
        let r = 1.0 / (ms + eps).sqrt();
        o.iter_mut().zip(row.iter().zip(w)).for_each(|(o, (&v, &g))| *o = g * (v * r));
    }
}

fn gelu_tanh(x: f32) -> f32 {
    0.5 * x * (1.0 + (0.797_884_6 * (x + 0.044715 * x * x * x)).tanh())
}

fn activate(act: FfAct, x: f32) -> f32 {
    match act {
        FfAct::Relu => x.max(0.0),
        FfAct::Gelu => super::decoder::gelu_erf(x),
        FfAct::GeluTanh => gelu_tanh(x),
        FfAct::Silu => x / (1.0 + (-x).exp()),
    }
}

/// Softmax attention of `tq` queries over `tk` keys, every head, scores not
/// scaled, plus `bias(query, key, head)`; a query sees keys `..=limit(query)`.
#[allow(clippy::too_many_arguments)]
fn attend(q: &[f32], k: &[f32], v: &[f32], tq: usize, tk: usize, heads: usize, hd: usize, bias: &dyn Fn(usize, usize, usize) -> f32, limit: &dyn Fn(usize) -> usize, out: &mut [f32]) {
    let inner = heads * hd;
    let mut s = vec![0.0f32; tk];
    for i in 0..tq {
        let last = limit(i).min(tk - 1);
        for h in 0..heads {
            let qh = &q[i * inner + h * hd..i * inner + (h + 1) * hd];
            let mut m = f32::NEG_INFINITY;
            for (j, sj) in s[..=last].iter_mut().enumerate() {
                *sj = dot(qh, &k[j * inner + h * hd..j * inner + (h + 1) * hd]) + bias(i, j, h);
                m = m.max(*sj);
            }
            let mut sum = 0.0f32;
            for sj in &mut s[..=last] {
                *sj = (*sj - m).exp();
                sum += *sj;
            }
            let o = &mut out[i * inner + h * hd..i * inner + (h + 1) * hd];
            o.fill(0.0);
            for (j, &p) in s[..=last].iter().enumerate() {
                let p = p / sum;
                o.iter_mut().zip(&v[j * inner + h * hd..j * inner + (h + 1) * hd]).for_each(|(a, &b)| *a += p * b);
            }
        }
    }
}

impl T5 {
    /// Reads a Hugging Face folder (`config.json` + safetensors).
    pub fn from_hf(dir: &Path, quant: Option<WKind>) -> Result<T5> {
        let dir: PathBuf = if dir.is_dir() { dir.to_path_buf() } else { dir.parent().map_or_else(PathBuf::new, Path::to_path_buf) };
        let file = dir.join("config.json");
        let text = std::fs::read_to_string(&file).map_err(|e| MlError(format!("{}: {e}", file.display())))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| MlError(format!("{}: {e}", file.display())))?;
        let cfg = T5Config::from_hf(&v, &file)?;
        T5::load(cfg, &dir, quant).map_err(|e| MlError(format!("{}: {e}", dir.display())))
    }

    fn load(cfg: T5Config, dir: &Path, quant: Option<WKind>) -> Result<T5> {
        let mut mats: HashMap<String, Matrix> = HashMap::new();
        let mut vecs: HashMap<String, Vec<f32>> = HashMap::new();
        for_each_safetensor(dir, |t| {
            let name = t.name.clone();
            if name.ends_with("layer_norm.weight") {
                vecs.insert(name, vector(t)?);
            } else if name.ends_with("relative_attention_bias.weight") {
                mats.insert(name, matrix(t)?);
            } else if name.ends_with(".weight") {
                mats.insert(name, convert(matrix(t)?, quant)?);
            }
            Ok(())
        })?;
        // the embedding is saved as "shared", or only as one stack's embed_tokens
        for alt in ["encoder.embed_tokens.weight", "decoder.embed_tokens.weight"] {
            if let Some(m) = mats.remove(alt) {
                mats.entry("shared.weight".into()).or_insert(m);
            }
        }
        T5::assemble(cfg, mats, vecs)
    }

    /// Reads a GGUF file of llama.cpp's "t5" architecture.
    pub fn from_gguf(path: &Path) -> Result<T5> {
        let f = GgufFile::open(path)?;
        T5::load_gguf(&f).map_err(|e| MlError(format!("{}: {e}", path.display())))
    }

    fn load_gguf(f: &GgufFile) -> Result<T5> {
        let cfg = t5_from_gguf(f)?;
        let mut mats = HashMap::new();
        let mut vecs = HashMap::new();
        for name in f.tensor_names() {
            let Some(hf) = hf_name(name, cfg.gated) else { continue };
            let Some(m) = f.tensor(name)? else { continue };
            if hf.ends_with("layer_norm.weight") {
                if m.rows != 1 {
                    bail!("\"{name}\" is {}x{}, a norm is one row", m.rows, m.cols);
                }
                vecs.insert(hf, m.row(0));
            } else {
                mats.insert(hf, m);
            }
        }
        T5::assemble(cfg, mats, vecs)
    }

    /// The model from its tensors under transformers' names.
    fn assemble(cfg: T5Config, mut mats: HashMap<String, Matrix>, mut vecs: HashMap<String, Vec<f32>>) -> Result<T5> {
        let mut take = |name: &str, rows: usize, cols: usize| -> Result<Matrix> {
            let m = mats.remove(name).ok_or_else(|| MlError(format!("the model has no tensor \"{name}\"")))?;
            if (m.rows, m.cols) != (rows, cols) {
                bail!("\"{name}\" is {}x{}, the model's settings say {rows}x{cols}", m.rows, m.cols);
            }
            Ok(m)
        };
        let mut norm = |name: &str| -> Result<Vec<f32>> {
            let v = vecs.remove(name).ok_or_else(|| MlError(format!("the model has no tensor \"{name}\"")))?;
            if v.len() != cfg.dim {
                bail!("\"{name}\" has {} values, the model's settings say {}", v.len(), cfg.dim);
            }
            Ok(v)
        };
        let (dim, inner, ffn) = (cfg.dim, cfg.inner(), cfg.ffn);
        let shared = take("shared.weight", cfg.vocab, dim)?;
        let blocks = |stack: &str, n: usize, cross: bool, take: &mut dyn FnMut(&str, usize, usize) -> Result<Matrix>, norm: &mut dyn FnMut(&str) -> Result<Vec<f32>>| -> Result<Vec<Block>> {
            let mut out = Vec::with_capacity(n);
            for i in 0..n {
                let p = |s: &str| format!("{stack}.block.{i}.layer.{s}");
                let attn = |l: &str, which: &str, take: &mut dyn FnMut(&str, usize, usize) -> Result<Matrix>| -> Result<Attn> {
                    let w = |x: &str| p(&format!("{l}.{which}.{x}.weight"));
                    Ok(Attn { q: take(&w("q"), inner, dim)?, k: take(&w("k"), inner, dim)?, v: take(&w("v"), inner, dim)?, o: take(&w("o"), dim, inner)? })
                };
                let self_attn = attn("0", "SelfAttention", take)?;
                let attn_norm = norm(&p("0.layer_norm.weight"))?;
                let cross_part = if cross { Some((norm(&p("1.layer_norm.weight"))?, attn("1", "EncDecAttention", take)?)) } else { None };
                let f = if cross { "2" } else { "1" };
                let ff = if cfg.gated {
                    Ff { wi: take(&p(&format!("{f}.DenseReluDense.wi_0.weight")), ffn, dim)?, wi1: take(&p(&format!("{f}.DenseReluDense.wi_1.weight")), ffn, dim)?, wo: take(&p(&format!("{f}.DenseReluDense.wo.weight")), dim, ffn)? }
                } else {
                    Ff { wi: take(&p(&format!("{f}.DenseReluDense.wi.weight")), ffn, dim)?, wi1: Matrix::from_f32(0, 0, Vec::new()), wo: take(&p(&format!("{f}.DenseReluDense.wo.weight")), dim, ffn)? }
                };
                out.push(Block { attn_norm, attn: self_attn, cross: cross_part, ff_norm: norm(&p(&format!("{f}.layer_norm.weight")))?, ff });
            }
            Ok(out)
        };
        let enc = blocks("encoder", cfg.enc_layers, false, &mut take, &mut norm)?;
        let dec = blocks("decoder", cfg.dec_layers, true, &mut take, &mut norm)?;
        let mut bias = |stack: &str| -> Result<Vec<f32>> {
            let m = take(&format!("{stack}.block.0.layer.0.SelfAttention.relative_attention_bias.weight"), cfg.buckets, cfg.heads)?;
            Ok((0..m.rows).flat_map(|r| m.row(r)).collect())
        };
        let (enc_bias, dec_bias) = (bias("encoder")?, bias("decoder")?);
        let (enc_norm, dec_norm) = (norm("encoder.final_layer_norm.weight")?, norm("decoder.final_layer_norm.weight")?);
        let head = if cfg.tied { None } else { Some(take("lm_head.weight", cfg.vocab, dim)?) };
        Ok(T5 { cfg, shared, enc, dec, enc_bias, dec_bias, enc_norm, dec_norm, head, gpu: std::sync::RwLock::new(None) })
    }

    fn gpu_weights(&self) -> Option<Arc<gpu::GpuT5>> {
        self.gpu.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Whether the model runs on the GPU.
    pub fn on_gpu(&self) -> bool {
        self.gpu.read().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// Moves the model to `d`: the GPU gets a copy of every weight (the CPU
    /// copy stays); without a GPU adapter the model stays on the CPU.
    pub fn to_device(&self, d: Device) -> Result<()> {
        if d != Device::Gpu {
            *self.gpu.write().unwrap_or_else(|e| e.into_inner()) = None;
            return Ok(());
        }
        if !crate::gpu::available() || self.on_gpu() {
            return Ok(());
        }
        let w = gpu::upload_t5(self)?;
        *self.gpu.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(w));
        Ok(())
    }

    /// The embedding rows of `ids`.
    fn embed(&self, ids: &[u32]) -> Result<Vec<f32>> {
        let dim = self.cfg.dim;
        let mut x = vec![0.0f32; ids.len() * dim];
        for (row, &id) in x.chunks_exact_mut(dim).zip(ids) {
            if id as usize >= self.cfg.vocab {
                bail!("token {id} is out of range for a vocabulary of {}", self.cfg.vocab);
            }
            self.shared.row_into(id as usize, row);
        }
        Ok(x)
    }

    fn feed_forward(&self, b: &Block, x: &mut [f32], t: usize) {
        let c = &self.cfg;
        let mut xn = vec![0.0f32; t * c.dim];
        rms(x, &b.ff_norm, c.eps, &mut xn);
        let mut h = b.ff.wi.matmul_t(&xn, t);
        if c.gated {
            let u = b.ff.wi1.matmul_t(&xn, t);
            h.iter_mut().zip(&u).for_each(|(a, &u)| *a = activate(c.act, *a) * u);
        } else {
            h.iter_mut().for_each(|a| *a = activate(c.act, *a));
        }
        let o = b.ff.wo.matmul_t(&h, t);
        x.iter_mut().zip(&o).for_each(|(a, b)| *a += b);
    }

    /// Runs the input through the encoder and makes a cache for the decoder,
    /// with room for `cap` decoder positions.
    pub fn encode(&self, ids: &[u32], cap: usize) -> Result<T5Cache> {
        if ids.is_empty() {
            bail!("T5 needs an input of at least one token");
        }
        let c = &self.cfg;
        let (t, dim, inner) = (ids.len(), c.dim, c.inner());
        let mut x = self.embed(ids)?;
        if let Some(w) = self.gpu_weights() {
            let g = gpu::encode(self, &w, ids, cap);
            return Ok(T5Cache { enc_len: t, cross_k: Vec::new(), cross_v: Vec::new(), self_k: Vec::new(), self_v: Vec::new(), len: 0, cap, g: Some(g) });
        }
        let mut xn = vec![0.0f32; t * dim];
        let mut att = vec![0.0f32; t * inner];
        // every block adds the same bias, from the first block's table
        let bias = |i: usize, j: usize, h: usize| self.enc_bias[bucket(j as i64 - i as i64, true, c.buckets, c.max_distance) * c.heads + h];
        for b in &self.enc {
            rms(&x, &b.attn_norm, c.eps, &mut xn);
            let (q, k, v) = (b.attn.q.matmul_t(&xn, t), b.attn.k.matmul_t(&xn, t), b.attn.v.matmul_t(&xn, t));
            attend(&q, &k, &v, t, t, c.heads, c.head_dim, &bias, &|_| usize::MAX, &mut att);
            let o = b.attn.o.matmul_t(&att, t);
            x.iter_mut().zip(&o).for_each(|(a, b)| *a += b);
            self.feed_forward(b, &mut x, t);
        }
        let mut out = vec![0.0f32; t * dim];
        rms(&x, &self.enc_norm, c.eps, &mut out);
        let (mut cross_k, mut cross_v) = (Vec::new(), Vec::new());
        for b in &self.dec {
            let Some((_, a)) = &b.cross else { continue };
            cross_k.push(a.k.matmul_t(&out, t));
            cross_v.push(a.v.matmul_t(&out, t));
        }
        let layers = self.dec.len();
        Ok(T5Cache { enc_len: t, cross_k, cross_v, self_k: vec![vec![0.0; cap * inner]; layers], self_v: vec![vec![0.0; cap * inner]; layers], len: 0, cap, g: None })
    }

    /// Runs decoder tokens `ids` (the positions after those in `cache`) and
    /// returns the scores of every new position (`all`) or of the last.
    pub fn decode(&self, ids: &[u32], cache: &mut T5Cache, all: bool) -> Result<Vec<f32>> {
        let c = &self.cfg;
        let (t, dim, inner, past) = (ids.len(), c.dim, c.inner(), cache.len);
        if t == 0 || past + t > cache.cap {
            bail!("decoding {t} tokens after {past} with room for {}", cache.cap);
        }
        let mut x = self.embed(ids)?;
        if let Some(g) = &cache.g {
            let Some(w) = self.gpu_weights() else { bail!("the input was encoded while the model was on the GPU; encode it again") };
            let scores = gpu::decode(self, &w, g, ids, past, cache.cap, cache.enc_len, all);
            cache.len += t;
            return Ok(scores);
        }
        let mut xn = vec![0.0f32; t * dim];
        let mut att = vec![0.0f32; t * inner];
        let bias = |i: usize, j: usize, h: usize| self.dec_bias[bucket(j as i64 - (past + i) as i64, false, c.buckets, c.max_distance) * c.heads + h];
        for (li, b) in self.dec.iter().enumerate() {
            rms(&x, &b.attn_norm, c.eps, &mut xn);
            let q = b.attn.q.matmul_t(&xn, t);
            let (k, v) = (b.attn.k.matmul_t(&xn, t), b.attn.v.matmul_t(&xn, t));
            cache.self_k[li][past * inner..(past + t) * inner].copy_from_slice(&k);
            cache.self_v[li][past * inner..(past + t) * inner].copy_from_slice(&v);
            let (kc, vc) = (&cache.self_k[li][..(past + t) * inner], &cache.self_v[li][..(past + t) * inner]);
            attend(&q, kc, vc, t, past + t, c.heads, c.head_dim, &bias, &|i| past + i, &mut att);
            let o = b.attn.o.matmul_t(&att, t);
            x.iter_mut().zip(&o).for_each(|(a, b)| *a += b);
            if let Some((n, a)) = &b.cross {
                rms(&x, n, c.eps, &mut xn);
                let q = a.q.matmul_t(&xn, t);
                attend(&q, &cache.cross_k[li], &cache.cross_v[li], t, cache.enc_len, c.heads, c.head_dim, &|_, _, _| 0.0, &|_| usize::MAX, &mut att);
                let o = a.o.matmul_t(&att, t);
                x.iter_mut().zip(&o).for_each(|(a, b)| *a += b);
            }
            self.feed_forward(b, &mut x, t);
        }
        cache.len += t;
        let (rows, n) = if all { (&x[..], t) } else { (&x[(t - 1) * dim..], 1) };
        let mut xn = vec![0.0f32; n * dim];
        rms(rows, &self.dec_norm, c.eps, &mut xn);
        if self.cfg.tied {
            let s = (dim as f32).powf(-0.5);
            xn.iter_mut().for_each(|v| *v *= s);
        }
        Ok(self.head.as_ref().unwrap_or(&self.shared).matmul_t(&xn, n))
    }

    /// Number of weights.
    pub fn params(&self) -> usize {
        let m = |x: &Matrix| x.rows * x.cols;
        let block = |b: &Block| {
            let a = |a: &Attn| m(&a.q) + m(&a.k) + m(&a.v) + m(&a.o);
            a(&b.attn) + b.attn_norm.len() + b.ff_norm.len() + m(&b.ff.wi) + m(&b.ff.wi1) + m(&b.ff.wo) + b.cross.as_ref().map_or(0, |(n, x)| n.len() + a(x))
        };
        m(&self.shared) + self.enc.iter().chain(&self.dec).map(block).sum::<usize>() + self.enc_bias.len() + self.dec_bias.len() + self.enc_norm.len() + self.dec_norm.len() + self.head.as_ref().map_or(0, m)
    }

    /// The kind of the weights (f32, q8_0, ...).
    pub fn kind_name(&self) -> String {
        self.shared.kind_name().to_string()
    }

    /// One line about the model, for `LLM_Info$`.
    pub fn summary(&self) -> String {
        let c = &self.cfg;
        format!("T5({} + {} layers, {}): {} params, vocab {}, width {}, {} heads of {}", c.enc_layers, c.dec_layers, self.shared.kind_name(), self.params(), c.vocab, c.dim, c.heads, c.head_dim)
    }
}

impl std::fmt::Debug for T5 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.summary())
    }
}

/// A T5 as the only layer of a model, so the model handles of `nn` work on it.
pub fn model(t: T5) -> nn::Model {
    let mut m = nn::Model::new();
    m.add(nn::Layer::Seq2Seq(Arc::new(t)));
    m.training = false;
    m
}

/// transformers' name of a tensor of llama.cpp's "t5" GGUF files (the
/// decoder's cross-attention bias is never used, as in transformers).
fn hf_name(gguf: &str, gated: bool) -> Option<String> {
    let simple = match gguf {
        "token_embd.weight" => Some("shared.weight"),
        "output.weight" => Some("lm_head.weight"),
        "enc.output_norm.weight" => Some("encoder.final_layer_norm.weight"),
        "dec.output_norm.weight" => Some("decoder.final_layer_norm.weight"),
        _ => None,
    };
    if let Some(s) = simple {
        return Some(s.to_string());
    }
    let (stack, rest) = if let Some(r) = gguf.strip_prefix("enc.blk.") { ("encoder", r) } else { ("decoder", gguf.strip_prefix("dec.blk.")?) };
    let (i, part) = rest.split_once('.')?;
    let part = part.strip_suffix(".weight")?;
    let ff = if stack == "encoder" { 1 } else { 2 };
    let local = match part {
        "attn_norm" => "0.layer_norm".to_string(),
        "attn_rel_b" => "0.SelfAttention.relative_attention_bias".to_string(),
        "cross_attn_norm" => "1.layer_norm".to_string(),
        "ffn_norm" => format!("{ff}.layer_norm"),
        "ffn_gate" => format!("{ff}.DenseReluDense.wi_0"),
        "ffn_up" => format!("{ff}.DenseReluDense.{}", if gated { "wi_1" } else { "wi" }),
        "ffn_down" => format!("{ff}.DenseReluDense.wo"),
        _ => {
            let (which, x) = if let Some(x) = part.strip_prefix("cross_attn_") { ("1.EncDecAttention", x) } else { ("0.SelfAttention", part.strip_prefix("attn_")?) };
            if !matches!(x, "q" | "k" | "v" | "o") {
                return None;
            }
            format!("{which}.{x}")
        }
    };
    Some(format!("{stack}.block.{i}.layer.{local}.weight"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tensor::Tensor;
    use std::collections::HashMap;

    fn dir(fam: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/llm").join(format!("tiny_{fam}"))
    }

    fn ids(t: &Tensor) -> Vec<u32> {
        t.data().iter().map(|&v| v as u32).collect()
    }

    #[test]
    fn t5_matches_transformers() {
        for fam in ["t5", "flan_t5"] {
            let p: HashMap<String, Tensor> = crate::io::load_safetensors(&dir(fam).join("parity.safetensors")).unwrap().into_iter().collect();
            let m = T5::from_hf(&dir(fam), None).unwrap_or_else(|e| panic!("{fam}: {e}"));
            let (enc, dec) = (ids(&p["enc"]), ids(&p["dec"]));
            // the decoder's tokens at once, then one at a time
            let mut cache = m.encode(&enc, dec.len()).unwrap();
            let got = m.decode(&dec, &mut cache, true).unwrap();
            let diff = got.iter().zip(p["logits"].data()).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
            assert!(diff <= 1e-4, "{fam}: logits differ by {diff}");
            let mut cache = m.encode(&enc, dec.len()).unwrap();
            let mut rows = Vec::new();
            for &t in &dec {
                rows.extend(m.decode(&[t], &mut cache, false).unwrap());
            }
            let diff = rows.iter().zip(p["logits"].data()).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
            assert!(diff <= 1e-4, "{fam}: token-by-token logits differ by {diff}");
            // greedy answer
            let want = ids(&p["greedy"]);
            let mut cache = m.encode(&enc, want.len()).unwrap();
            let mut seq = vec![m.cfg.start];
            let mut scores = m.decode(&seq, &mut cache, false).unwrap();
            while seq.len() < want.len() {
                let next = scores.iter().enumerate().fold((0, f32::NEG_INFINITY), |b, (i, &s)| if s > b.1 { (i, s) } else { b }).0 as u32;
                seq.push(next);
                scores = m.decode(&[next], &mut cache, false).unwrap();
            }
            assert_eq!(seq, want, "{fam}");
        }
    }

    /// llama.cpp's "t5" files give the same model as the folders (read with
    /// llama.cpp's fixed farthest bucket distance of 128), tied or not.
    #[test]
    fn t5_gguf_matches_the_folder() {
        for fam in ["t5", "flan_t5"] {
            let p: HashMap<String, Tensor> = crate::io::load_safetensors(&dir(fam).join("parity.safetensors")).unwrap().into_iter().collect();
            let mut hf = T5::from_hf(&dir(fam), None).unwrap();
            hf.cfg.max_distance = 128;
            let gg = T5::from_gguf(&dir(fam).join(format!("tiny_{fam}.gguf"))).unwrap_or_else(|e| panic!("{fam}: {e}"));
            assert_eq!(gg.cfg, hf.cfg, "{fam}");
            let (enc, dec) = (ids(&p["enc"]), ids(&p["dec"]));
            let a = hf.decode(&dec, &mut hf.encode(&enc, dec.len()).unwrap(), true).unwrap();
            let b = gg.decode(&dec, &mut gg.encode(&enc, dec.len()).unwrap(), true).unwrap();
            let diff = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
            assert!(diff <= 1e-5, "{fam}: GGUF differs by {diff}");
        }
    }

    /// LLM_Load reads a T5 folder and a T5 GGUF file; generation sends the
    /// prompt to the encoder and gives transformers' greedy answer; the model
    /// cannot be trained and takes no adapter.
    #[test]
    fn t5_loads_and_generates() {
        use crate::llm::{Sampling, generate, load::load_model, model_info};
        let p: HashMap<String, Tensor> = crate::io::load_safetensors(&dir("flan_t5").join("parity.safetensors")).unwrap().into_iter().collect();
        let mut g = crate::autograd::Graph::new();
        let loaded = load_model(&mut g, &dir("flan_t5"), "").unwrap();
        let want = ids(&p["greedy"]);
        // the parity input already ends with EOS, which is not added twice
        let got = generate(&mut g, &loaded.model, &ids(&p["enc"]), want.len() - 1, Sampling { temperature: 0.0, ..Sampling::default() }, &[]).unwrap();
        assert_eq!(got, want[1..], "folder");
        assert!(model_info(&g, &loaded.model).starts_with("t5: 2 + 3 layers"), "{}", model_info(&g, &loaded.model));
        assert!(loaded.model.check_trainable().is_err());
        let e = load_model(&mut g, &dir("flan_t5"), "lora=somewhere").err().unwrap();
        assert!(e.0.contains("not T5"), "{}", e.0);
        let gg = load_model(&mut g, &dir("flan_t5").join("tiny_flan_t5.gguf"), "cpu").unwrap();
        assert_eq!(generate(&mut g, &gg.model, &ids(&p["enc"]), 2, Sampling { temperature: 0.0, ..Sampling::default() }, &[]).unwrap().len(), 2);
    }

    #[test]
    fn buckets_match_transformers() {
        // transformers' _relative_position_bucket with 32 buckets and 128 as the farthest
        let both: Vec<usize> = [-200, -100, -20, -8, -7, -1, 0, 1, 7, 8, 20, 100, 200].iter().map(|&r| bucket(r, true, 32, 128)).collect();
        assert_eq!(both, [15, 15, 10, 8, 7, 1, 0, 17, 23, 24, 26, 31, 31]);
        let back: Vec<usize> = [-200, -100, -20, -16, -15, -1, 0, 5].iter().map(|&r| bucket(r, false, 32, 128)).collect();
        assert_eq!(back, [31, 30, 17, 16, 15, 1, 0, 0]);
    }
}
