//! Loading any supported model from one path: a Hugging Face folder (GPT-2,
//! one of the decoder families or T5) or a GGUF file, with the tokenizer and chat
//! template that come with it, on the device the options ask for, and a
//! warning (never an error) when the model looks too big for the free memory.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::gguf::{self, GgufFile};
use super::t5::{self, T5};
use super::{Decoder, Tokenizer, WKind, decoder};
use crate::autograd::Graph;
use crate::backend::Device;
use crate::nn::Model;
use crate::{MlError, Result, bail};

/// A loaded model, its tokenizer when its files have one, and a warning for the program.
pub struct Loaded {
    pub model: Model,
    pub tokenizer: Option<Tokenizer>,
    pub warning: Option<String>,
}

/// Where a model should run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Want {
    Auto,
    Cpu,
    Gpu,
}

/// Positions of key/value cache counted in the memory estimate. A reply runs
/// on a cache as long as the prompt and the reply, not the whole context of a
/// long-context model, so a 128k context would only make a false alarm.
const ESTIMATE_POSITIONS: usize = 4096;

/// Below this many parameters "auto" keeps a model on the CPU: each token on
/// the GPU costs a fixed half millisecond of launches and copies, while the
/// CPU reads a model this small in less, so the GPU would only slow it down.
const SMALL_MODEL_PARAMS: usize = 4_000_000;

/// Reads the model at `path` with `options` (words: `q8_0`, `cpu`, `gpu`,
/// `auto`, and last `lora=folder`: an adapter to add, and `mmproj=file`: the
/// picture part of a GGUF model kept in its own file; their paths may have spaces).
pub fn load_model(g: &mut Graph, path: &Path, options: &str) -> Result<Loaded> {
    let mut quant = None;
    let mut want = Want::Auto;
    let (options, paths) = path_options(options, &["lora=", "mmproj="]);
    let [adapter, mmproj] = paths;
    for w in options.split([' ', ',', '\t']).map(str::trim).filter(|w| !w.is_empty()) {
        match w.to_ascii_lowercase().as_str() {
            "q8_0" | "q8" => quant = Some(WKind::Q8_0),
            "cpu" => want = Want::Cpu,
            "gpu" => want = Want::Gpu,
            "auto" | "" => want = Want::Auto,
            other => bail!("unknown option \"{other}\": use q8_0 (quantize while loading), cpu, gpu, lora=folder or mmproj=file"),
        }
    }
    if !path.exists() {
        bail!("model file not found: {}", path.display());
    }
    let is_gguf = path.is_file() && path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("gguf"));
    let mut warning;
    let mut params = None;
    let (model, tokenizer) = if is_gguf {
        if quant.is_some() {
            bail!("q8_0 is for Hugging Face folders; a GGUF file keeps the type it was saved in (download a q8_0 file instead)");
        }
        let f = GgufFile::open(path)?;
        warning = memory_warning(gguf_estimate(&f, path));
        let mut tok = gguf::tokenizer_from_gguf(&f);
        if let Ok(t) = &mut tok {
            t.set_chat_template(gguf::chat_template_from_gguf(&f));
        }
        let arch = f.meta.get("general.architecture").and_then(gguf::MetaValue::as_str).unwrap_or_default().to_string();
        if arch == "clip" {
            bail!("{} is the picture part of a model (mmproj): load the model's own file with \"mmproj=\" and this file", path.display());
        }
        let is_t5 = arch == "t5";
        drop(f);
        if is_t5 {
            no_adapter(adapter.as_deref())?;
            no_pictures(mmproj.as_deref())?;
            let t = T5::from_gguf(path)?;
            let (vocab, eos) = (t.cfg.vocab, t.cfg.eos);
            params = Some(t.params());
            (t5::model(t), attach(fits(tok, vocab), &mut warning).map(|t| with_eos(t, eos)))
        } else {
            let mut d = Decoder::from_gguf(path)?;
            add_adapter(&d, adapter.as_deref())?;
            if let Some(p) = mmproj.as_deref() {
                let Ok(t) = &tok else { bail!("the picture part needs the model's tokenizer, which could not be read") };
                d.vision = Some(std::sync::Arc::new(super::decoder::picture::Vision::from_gguf(p, t, d.cfg.dim, d.cfg.vocab)?));
            }
            let vocab = d.cfg.vocab;
            params = Some(d.params());
            let model = decoder::model(d);
            (model, attach(fits(tok, vocab), &mut warning))
        }
    } else {
        if mmproj.is_some() {
            bail!("mmproj= is for GGUF files; a Hugging Face folder keeps its picture part in its own weights");
        }
        let dir: PathBuf = if path.is_dir() { path.to_path_buf() } else { path.parent().map_or_else(PathBuf::new, Path::to_path_buf) };
        let cfg_file = dir.join("config.json");
        let text = std::fs::read_to_string(&cfg_file).map_err(|e| MlError(format!("{}: {e} (a model folder needs config.json and model.safetensors)", cfg_file.display())))?;
        let cfg: Value = serde_json::from_str(&text).map_err(|e| MlError(format!("{}: {e}", cfg_file.display())))?;
        let gpt2 = cfg.get("model_type").and_then(Value::as_str).is_none_or(|t| t == "gpt2");
        if gpt2 && quant.is_some() {
            bail!("q8_0 is not available for GPT-2 models (only for the decoder families)");
        }
        warning = memory_warning(hf_estimate(&cfg, &dir, quant.is_some(), gpt2));
        if gpt2 && adapter.is_some() {
            bail!("adapters are for the decoder families, not GPT-2 models");
        }
        let mut eos = None;
        let (model, vocab) = if gpt2 {
            (super::load_gpt2(g, &dir)?, cfg.get("vocab_size").and_then(Value::as_u64).map(|v| v as usize))
        } else if cfg.get("model_type").and_then(Value::as_str) == Some("t5") {
            no_adapter(adapter.as_deref())?;
            let t = T5::from_hf(&dir, quant)?;
            let v = t.cfg.vocab;
            eos = Some(t.cfg.eos);
            params = Some(t.params());
            (t5::model(t), Some(v))
        } else {
            let d = Decoder::from_hf(&dir, quant)?;
            add_adapter(&d, adapter.as_deref())?;
            let v = d.cfg.vocab;
            params = Some(d.params());
            (decoder::model(d), Some(v))
        };
        let has_tok = ["tokenizer.json", "vocab.json"].iter().any(|f| dir.join(f).exists());
        let tok = if has_tok { Some(fits(Tokenizer::load(&dir), vocab.unwrap_or(usize::MAX))) } else { None };
        (model, tok.and_then(|t| attach(t, &mut warning)).map(|t| match eos {
            Some(e) => with_eos(t, e),
            None => t,
        }))
    };
    place(g, &model, want, params)?;
    Ok(Loaded { model, tokenizer, warning })
}

/// Adds the adapter in folder `dir` (if one was asked for) to `d`.
fn add_adapter(d: &Decoder, dir: Option<&Path>) -> Result<()> {
    let Some(dir) = dir else { return Ok(()) };
    if dir.as_os_str().is_empty() {
        bail!("lora= needs the adapter's folder");
    }
    d.set_lora(Some(super::decoder::lora::Lora::load(dir, d)?))
}

/// The options before the first of `keys` (`name=path`), and each key's path:
/// what follows it up to the next key, so a path may hold spaces.
fn path_options<'a, const N: usize>(options: &'a str, keys: &[&str; N]) -> (&'a str, [Option<PathBuf>; N]) {
    let lower = options.to_ascii_lowercase();
    let mut at: Vec<(usize, usize)> = keys.iter().enumerate().filter_map(|(k, key)| lower.find(key).map(|i| (i, k))).collect();
    at.sort_unstable();
    let mut out: [Option<PathBuf>; N] = std::array::from_fn(|_| None);
    for (n, &(i, k)) in at.iter().enumerate() {
        let end = at.get(n + 1).map_or(options.len(), |&(j, _)| j);
        out[k] = Some(PathBuf::from(options[i + keys[k].len()..end].trim().trim_end_matches(',').trim()));
    }
    (&options[..at.first().map_or(options.len(), |&(i, _)| i)], out)
}

/// T5 sees no pictures.
fn no_pictures(file: Option<&Path>) -> Result<()> {
    if file.is_some() {
        bail!("mmproj= is for models that see pictures, not T5 models");
    }
    Ok(())
}

/// T5 takes no adapter yet.
fn no_adapter(dir: Option<&Path>) -> Result<()> {
    if dir.is_some() {
        bail!("adapters are for the decoder families, not T5 models");
    }
    Ok(())
}

/// A tokenizer whose files name no end-of-text token gets the model's, so an
/// answer stops there.
fn with_eos(mut t: Tokenizer, eos: u32) -> Tokenizer {
    if t.eos().is_none() && (eos as usize) < t.vocab_size() {
        t.eos_named = Some(eos);
    }
    t
}

/// A tokenizer with more tokens than the model has rows would make tokens the
/// model cannot read, which fails only in the middle of a chat; it is refused
/// here instead, so the loader's warning names the cause.
fn fits(t: Result<Tokenizer>, vocab: usize) -> Result<Tokenizer> {
    let t = t?;
    if t.vocab_size() > vocab {
        bail!("it has {} tokens but the model only {vocab}", t.vocab_size());
    }
    Ok(t)
}

/// The tokenizer, or nothing and a warning that says why it is missing.
fn attach(t: Result<Tokenizer>, warning: &mut Option<String>) -> Option<Tokenizer> {
    match t {
        Ok(t) => Some(t),
        Err(e) => {
            let w = format!("the model's tokenizer could not be read ({e}): pass a tokenizer to the functions that take one");
            *warning = Some(warning.take().map_or(w.clone(), |old| format!("{old}; {w}")));
            None
        }
    }
}

/// Moves the model where `want` says. "auto" uses the GPU when there is one
/// and the device setting allows it, and quietly stays on the CPU when the
/// model cannot go there (a kind of weights the GPU does not unpack, or latent
/// attention) or is so small (`params` below [`SMALL_MODEL_PARAMS`]) that the CPU is faster.
fn place(g: &mut Graph, model: &Model, want: Want, params: Option<usize>) -> Result<()> {
    match want {
        Want::Cpu => model.to(g, Device::Cpu),
        Want::Gpu => {
            if !crate::gpu::available() {
                bail!("no GPU is available here (or this build has no GPU support): load without \"gpu\" to run on the CPU");
            }
            model.to(g, Device::Gpu)
        }
        Want::Auto => {
            if params.is_some_and(|p| p < SMALL_MODEL_PARAMS) {
                return Ok(());
            }
            if crate::backend::device() != Device::Cpu && crate::gpu::available() && model.to(g, Device::Gpu).is_err() {
                model.to(g, Device::Cpu)?;
            }
            Ok(())
        }
    }
}

/// Bytes a GGUF model needs: its file (the weights in the type they are
/// stored in) and a key/value cache.
fn gguf_estimate(f: &GgufFile, path: &Path) -> Option<u64> {
    let weights = std::fs::metadata(path).ok()?.len();
    let (cfg, _) = gguf::config_from_gguf(f).ok()?;
    Some(weights + kv_bytes(cfg.layers, cfg.kv_heads * cfg.head_dim, cfg.context))
}

/// Bytes a Hugging Face model needs: the tensors as their safetensors
/// headers describe them (Q8_0 when quantized while loading) and a key/value cache.
fn hf_estimate(cfg: &Value, dir: &Path, q8: bool, gpt2: bool) -> Option<u64> {
    let (bytes, elements) = safetensors_size(dir)?;
    let weights = if q8 { elements * 34 / 32 } else { bytes };
    let num = |k: &str| cfg.get(k).and_then(Value::as_u64).map(|v| v as usize);
    let kv = if gpt2 {
        kv_bytes(num("n_layer")?, num("n_embd")?, num("n_positions").or(num("n_ctx"))?)
    } else {
        let c = super::config_from_hf(cfg, &dir.join("config.json")).ok()?;
        kv_bytes(c.layers, c.kv_heads * c.head_dim, c.context)
    };
    Some(weights + kv)
}

fn kv_bytes(layers: usize, width: usize, context: usize) -> u64 {
    (2 * layers * width * context.min(ESTIMATE_POSITIONS) * 4) as u64
}

/// (bytes, values) of every tensor of a folder's safetensors files, from their headers alone.
fn safetensors_size(dir: &Path) -> Option<(u64, u64)> {
    let single = dir.join("model.safetensors");
    let files: Vec<PathBuf> = if single.exists() {
        vec![single]
    } else {
        let index: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("model.safetensors.index.json")).ok()?).ok()?;
        let mut names: Vec<&str> = index["weight_map"].as_object()?.values().filter_map(Value::as_str).collect();
        names.sort_unstable();
        names.dedup();
        names.into_iter().map(|n| dir.join(n)).collect()
    };
    let (mut bytes, mut values) = (0u64, 0u64);
    for f in files {
        use std::io::Read;
        let mut file = std::fs::File::open(f).ok()?;
        let mut len = [0u8; 8];
        file.read_exact(&mut len).ok()?;
        let n = u64::from_le_bytes(len);
        if n > 100 << 20 {
            return None;
        }
        let mut h = vec![0u8; n as usize];
        file.read_exact(&mut h).ok()?;
        let header: Value = serde_json::from_slice(&h).ok()?;
        for (name, t) in header.as_object()? {
            if name == "__metadata__" {
                continue;
            }
            let off = t["data_offsets"].as_array()?;
            bytes += off.get(1)?.as_u64()?.saturating_sub(off.first()?.as_u64()?);
            values += t["shape"].as_array()?.iter().map(|d| d.as_u64().unwrap_or(0)).product::<u64>();
        }
    }
    Some((bytes, values))
}

/// The warning for a model that needs more memory than is free; nothing when
/// it fits or the free memory cannot be read.
fn memory_warning(need: Option<u64>) -> Option<String> {
    let need = need?;
    let free = free_memory()?;
    (need > free).then(|| format!("this model needs about {:.1} GB of memory, only {:.1} GB is free: try a smaller or a q4 model", need as f64 / 1e9, free as f64 / 1e9))
}

/// Physical memory the system can give a program now, in bytes.
#[cfg(all(windows, not(target_arch = "wasm32")))]
pub fn free_memory() -> Option<u64> {
    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
    }
    let mut s = MemoryStatusEx {
        length: std::mem::size_of::<MemoryStatusEx>() as u32,
        memory_load: 0,
        total_phys: 0,
        avail_phys: 0,
        total_page_file: 0,
        avail_page_file: 0,
        total_virtual: 0,
        avail_virtual: 0,
        avail_extended_virtual: 0,
    };
    // SAFETY: the buffer is a MEMORYSTATUSEX with its length set, as the call requires.
    let ok = unsafe { GlobalMemoryStatusEx(&mut s) };
    (ok != 0 && s.avail_phys > 0).then_some(s.avail_phys)
}

/// Physical memory the system can give a program now, in bytes (`MemAvailable`).
#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn free_memory() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = text.lines().find(|l| l.starts_with("MemAvailable:"))?;
    let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kb * 1024)
}

/// Free memory is not read on this system (macOS counts reclaimable pages in
/// ways a single number misleads about), so the warning is skipped.
#[cfg(not(any(all(windows, not(target_arch = "wasm32")), target_os = "linux", target_os = "android")))]
pub fn free_memory() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_memory_is_read_or_skipped() {
        if let Some(b) = free_memory() {
            assert!(b > 1 << 20, "{b} bytes free");
        }
        assert_eq!(memory_warning(Some(0)), None);
        if free_memory().is_some() {
            let w = memory_warning(Some(u64::MAX / 2)).unwrap();
            assert!(w.contains("try a smaller or a q4 model"), "{w}");
        }
    }

    fn fixture(rel: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/llm").join(rel)
    }

    #[test]
    fn options_take_paths_with_spaces() {
        let (rest, [a, b]) = path_options("cpu, q8_0 lora=my adapter, mmproj=C:/a b/pic.gguf", &["lora=", "mmproj="]);
        assert_eq!(rest, "cpu, q8_0 ");
        assert_eq!((a.unwrap(), b.unwrap()), (PathBuf::from("my adapter"), PathBuf::from("C:/a b/pic.gguf")));
        let (rest, [a, b]) = path_options("MMPROJ=x.gguf lora=y", &["lora=", "mmproj="]);
        assert_eq!((rest, a.unwrap(), b.unwrap()), ("", PathBuf::from("y"), PathBuf::from("x.gguf")));
        assert_eq!(path_options("gpu", &["lora="]), ("gpu", [None]));
    }

    /// The picture part from llama.cpp's mmproj file gives the same tokens
    /// and scores as the Hugging Face folder, which matches transformers.
    #[test]
    fn gemma3_gguf_sees_pictures_with_its_mmproj() {
        let mut g = Graph::new();
        let (text, mm) = (fixture("gguf/tiny_gemma3_vision_f32.gguf"), fixture("gguf/tiny_gemma3_mmproj_f32.gguf"));
        let opts = format!("cpu mmproj={}", mm.display());
        let l = load_model(&mut g, &text, &opts).unwrap();
        let d = super::super::decoder_of(&l.model).unwrap();
        let v = d.vision.clone().expect("the picture part");
        assert_eq!((v.cfg.tokens, v.cfg.image_token, v.cfg.boi, v.cfg.eoi, v.cfg.dim), (4, 100, Some(98), Some(99), 16));
        let p: std::collections::HashMap<String, crate::Tensor> = crate::io::load_safetensors(&fixture("tiny_gemma3_vision/parity.safetensors")).unwrap().into_iter().collect();
        let pics: Vec<crate::llm::decoder::picture::Seen> = p["pixels"].data().as_chunks::<{ 3 * 16 * 16 }>().0.iter().map(|x| v.seen(x).unwrap()).collect();
        let diff = pics.iter().flat_map(|p| p.tokens.iter().copied()).collect::<Vec<f32>>().iter().zip(p["image_tokens"].data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(diff <= 1e-4, "picture tokens differ by {diff}");
        let ids = super::super::to_ids(p["ids"].data()).unwrap();
        let got = d.infer_pictures(&ids, &pics, &mut d.new_cache(32), true).unwrap();
        let diff = got.iter().zip(p["logits"].data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(diff <= 1e-4, "logits differ by {diff}");
        // the picture part alone, or with a folder, is refused with the reason
        let e = load_model(&mut g, &mm, "cpu").err().unwrap();
        assert!(e.0.contains("picture part of a model (mmproj)"), "{e}");
        let e = load_model(&mut g, &fixture("tiny_gemma3_vision"), &opts).err().unwrap();
        assert!(e.0.contains("mmproj= is for GGUF files"), "{e}");
        let e = load_model(&mut g, &fixture("gguf/tiny_gemma3_f32.gguf"), &opts).err().unwrap();
        assert!(e.0.contains("no <image_soft_token>"), "{e}");
    }

    /// llama.cpp's Qwen2-VL: the language part's rotation in parts from
    /// rope.dimension_sections, the picture part put back together from the
    /// split patch embedding and qkv, the same tokens and scores as the folder.
    #[test]
    fn qwen2_vl_gguf_sees_pictures_with_its_mmproj() {
        use crate::llm::decoder::picture::Seen;
        let mut g = Graph::new();
        let opts = format!("cpu mmproj={}", fixture("gguf/tiny_qwen2_vl_mmproj_f32.gguf").display());
        let l = load_model(&mut g, &fixture("gguf/tiny_qwen2_vl_f32.gguf"), &opts).unwrap();
        let d = super::super::decoder_of(&l.model).unwrap();
        assert_eq!((d.cfg.arch.as_str(), d.cfg.mrope), ("qwen2_vl", Some([2, 1, 1])));
        let v = d.vision.clone().expect("the picture part");
        assert_eq!((v.cfg.image_token, v.cfg.boi, v.cfg.eoi, v.cfg.ffn, v.cfg.merge, v.cfg.area), (100, Some(98), Some(99), 32, 2, (64, 4096)));
        let p: std::collections::HashMap<String, crate::Tensor> = crate::io::load_safetensors(&fixture("tiny_qwen2_vl/parity.safetensors")).unwrap().into_iter().collect();
        let (a, b) = p["pixels"].data().split_at(64 * 96);
        let pics = [Seen { tokens: v.encode_grid(a, (8, 8)).unwrap(), grid: (4, 4) }, Seen { tokens: v.encode_grid(b, (4, 8)).unwrap(), grid: (2, 4) }];
        let all: Vec<f32> = pics.iter().flat_map(|s| s.tokens.iter().copied()).collect();
        let diff = all.iter().zip(p["image_tokens"].data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(diff <= 1e-4, "picture tokens differ by {diff}");
        let ids = super::super::to_ids(p["ids"].data()).unwrap();
        let got = d.infer_pictures(&ids, &pics, &mut d.new_cache(64), true).unwrap();
        let diff = got.iter().zip(p["logits"].data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(diff <= 1e-4, "logits differ by {diff}");
    }

    /// llama.cpp's Qwen2.5-VL: norms without a bias, the gated feed-forward
    /// part, and the windows from n_wa_pattern and window_size.
    #[test]
    fn qwen2_5_vl_gguf_sees_pictures_with_its_mmproj() {
        use crate::llm::decoder::picture::Seen;
        let mut g = Graph::new();
        let opts = format!("cpu mmproj={}", fixture("gguf/tiny_qwen2_5_vl_mmproj_f32.gguf").display());
        let l = load_model(&mut g, &fixture("gguf/tiny_qwen2_5_vl_f32.gguf"), &opts).unwrap();
        let d = super::super::decoder_of(&l.model).unwrap();
        let v = d.vision.clone().expect("the picture part");
        assert_eq!((v.cfg.window, v.cfg.full.as_slice(), v.cfg.ffn, v.cfg.area), (16, &[1][..], 24, (64, 4096)));
        let p: std::collections::HashMap<String, crate::Tensor> = crate::io::load_safetensors(&fixture("tiny_qwen2_5_vl/parity.safetensors")).unwrap().into_iter().collect();
        let (a, b) = p["pixels"].data().split_at(64 * 96);
        let pics = [Seen { tokens: v.encode_grid(a, (8, 8)).unwrap(), grid: (4, 4) }, Seen { tokens: v.encode_grid(b, (6, 10)).unwrap(), grid: (3, 5) }];
        let all: Vec<f32> = pics.iter().flat_map(|s| s.tokens.iter().copied()).collect();
        let diff = all.iter().zip(p["image_tokens"].data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(diff <= 1e-4, "picture tokens differ by {diff}");
        let ids = super::super::to_ids(p["ids"].data()).unwrap();
        let got = d.infer_pictures(&ids, &pics, &mut d.new_cache(64), true).unwrap();
        let diff = got.iter().zip(p["logits"].data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(diff <= 1e-4, "logits differ by {diff}");
    }

    /// llama.cpp's LLaVA: the language part has no picture token, so the
    /// pictures stand at the id just past its vocabulary.
    #[test]
    fn llava_gguf_sees_pictures_with_its_mmproj() {
        let mut g = Graph::new();
        let opts = format!("cpu mmproj={}", fixture("gguf/tiny_llava_mmproj_f32.gguf").display());
        let l = load_model(&mut g, &fixture("gguf/tiny_llava_f32.gguf"), &opts).unwrap();
        let d = super::super::decoder_of(&l.model).unwrap();
        let v = d.vision.clone().expect("the picture part");
        assert_eq!((v.cfg.tokens, v.cfg.image_token, v.cfg.boi, v.cfg.layers, v.cfg.dim), (16, 101, None, 2, 16));
        let p: std::collections::HashMap<String, crate::Tensor> = crate::io::load_safetensors(&fixture("tiny_llava/parity.safetensors")).unwrap().into_iter().collect();
        let pics: Vec<crate::llm::decoder::picture::Seen> = p["pixels"].data().as_chunks::<{ 3 * 16 * 16 }>().0.iter().map(|x| v.seen(x).unwrap()).collect();
        let diff = pics.iter().flat_map(|p| p.tokens.iter().copied()).collect::<Vec<f32>>().iter().zip(p["image_tokens"].data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(diff <= 1e-4, "picture tokens differ by {diff}");
        let ids: Vec<u32> = super::super::to_ids(p["ids"].data()).unwrap().into_iter().map(|i| if i == 100 { 101 } else { i }).collect();
        let got = d.infer_pictures(&ids, &pics, &mut d.new_cache(64), true).unwrap();
        let diff = got.iter().zip(p["logits"].data()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(diff <= 1e-4, "logits differ by {diff}");
    }
}