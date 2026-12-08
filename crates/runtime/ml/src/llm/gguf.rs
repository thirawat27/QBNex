//! GGUF files (llama.cpp's model format): the header, the metadata and the
//! list of tensors are read when the file is opened; each tensor's bytes are
//! read only when it is asked for, by seeking to them, and stay in the type
//! the file stores them in.
//!
//! Layout as `ggml/docs/gguf.md` describes it, little-endian: `"GGUF"`, a
//! version, the tensor and metadata counts, the metadata, the tensor list,
//! then the tensor data from the next multiple of `general.alignment`.
//! Every count, length and offset is checked against the size of the file
//! before anything is allocated for it, so a damaged or hostile file is an
//! error, never a huge allocation or a panic.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::arch::{Act, Bias, DecoderConfig, Mla, Rope, RopeScaling, RopeStyle, Router, Ssm, gemma_local_layers, ssm_config, yarn_attention_factor};
use super::t5::{FfAct, T5Config};
use super::weights::{Matrix, WKind, kind_from_ggml};
use super::{Kind, Split, Tokenizer, spm};
use crate::{MlError, Result, bail};

/// The longest string the metadata may hold (a chat template or a token is far shorter).
const MAX_STRING: u64 = 16 << 20;
/// The most values one metadata array may hold (vocabularies are a few hundred thousand).
const MAX_ARRAY: u64 = 1 << 28;
/// The longest tensor name (ggml's `GGML_MAX_NAME`).
const MAX_NAME: u64 = 64;
const MAX_DIMS: u32 = 4;
const DEFAULT_ALIGNMENT: u64 = 32;

/// One metadata value. Integers of every width become [`MetaValue::U64`]
/// (unsigned) or [`MetaValue::I64`] (signed), and f32/f64 become [`MetaValue::F64`].
#[derive(Clone, Debug, PartialEq)]
pub enum MetaValue {
    U64(u64),
    I64(i64),
    F64(f64),
    Bool(bool),
    Str(String),
    Array(Vec<MetaValue>),
}

impl MetaValue {
    /// A whole number that is not negative, whatever width the file stored.
    pub fn as_u64(&self) -> Option<u64> {
        match *self {
            MetaValue::U64(v) => Some(v),
            MetaValue::I64(v) => u64::try_from(v).ok(),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            MetaValue::F64(v) => Some(v),
            MetaValue::U64(v) => Some(v as f64),
            MetaValue::I64(v) => Some(v as f64),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            MetaValue::Bool(b) => Some(b),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            MetaValue::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[MetaValue]> {
        match self {
            MetaValue::Array(a) => Some(a),
            _ => None,
        }
    }
}

/// Where one tensor is and what it holds.
#[derive(Clone, Debug)]
struct TensorInfo {
    name: String,
    /// Innermost axis first (the reverse of PyTorch's order).
    dims: Vec<u64>,
    ggml_type: u32,
    /// From the start of the data section.
    offset: u64,
}

/// An open GGUF file: its metadata in memory, its tensors still on disk.
pub struct GgufFile {
    pub meta: HashMap<String, MetaValue>,
    pub version: u32,
    tensors: Vec<TensorInfo>,
    index: HashMap<String, usize>,
    /// Where the tensor data starts in the file.
    data_start: u64,
    path: PathBuf,
    file: Mutex<File>,
}

impl std::fmt::Debug for GgufFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GgufFile({}, {} keys, {} tensors)", self.path.display(), self.meta.len(), self.tensors.len())
    }
}

/// A buffered reader that knows how many bytes the file has left.
struct Reader {
    r: BufReader<File>,
    pos: u64,
    size: u64,
}

impl Reader {
    fn left(&self) -> u64 {
        self.size - self.pos
    }

    fn fill<const N: usize>(&mut self) -> Result<[u8; N]> {
        if (N as u64) > self.left() {
            bail!("the file ends at byte {} in the middle of a value", self.size);
        }
        let mut b = [0u8; N];
        self.r.read_exact(&mut b).map_err(|e| MlError(format!("reading byte {}: {e}", self.pos)))?;
        self.pos += N as u64;
        Ok(b)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.fill::<1>()?[0])
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.fill()?))
    }

    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.fill()?))
    }

    /// A length-prefixed UTF-8 string of at most `max` bytes.
    fn string(&mut self, max: u64, what: &str) -> Result<String> {
        let at = self.pos;
        let n = self.u64()?;
        if n > max {
            bail!("{what} at byte {at} claims {n} bytes, more than the {max} allowed");
        }
        if n > self.left() {
            bail!("{what} at byte {at} claims {n} bytes but the file has only {} left", self.left());
        }
        let mut b = vec![0u8; n as usize];
        self.r.read_exact(&mut b).map_err(|e| MlError(format!("reading byte {}: {e}", self.pos)))?;
        self.pos += n;
        String::from_utf8(b).map_err(|_| MlError(format!("{what} at byte {at} is not UTF-8")))
    }

    fn value(&mut self, ty: u32, depth: u32) -> Result<MetaValue> {
        Ok(match ty {
            0 => MetaValue::U64(self.u8()? as u64),
            1 => MetaValue::I64(self.u8()? as i8 as i64),
            2 => MetaValue::U64(u16::from_le_bytes(self.fill()?) as u64),
            3 => MetaValue::I64(i16::from_le_bytes(self.fill()?) as i64),
            4 => MetaValue::U64(self.u32()? as u64),
            5 => MetaValue::I64(i32::from_le_bytes(self.fill()?) as i64),
            6 => MetaValue::F64(f32::from_le_bytes(self.fill()?) as f64),
            7 => MetaValue::Bool(self.u8()? != 0),
            8 => MetaValue::Str(self.string(MAX_STRING, "a string")?),
            9 => {
                if depth > 2 {
                    bail!("metadata arrays are nested too deeply");
                }
                let at = self.pos;
                let inner = self.u32()?;
                let n = self.u64()?;
                let least = min_size(inner).ok_or_else(|| MlError(format!("the array at byte {at} holds values of unknown type {inner}")))?;
                if n > MAX_ARRAY {
                    bail!("the array at byte {at} claims {n} values, more than the {MAX_ARRAY} allowed");
                }
                if n * least > self.left() {
                    bail!("the array at byte {at} claims {n} values but the file has only {} bytes left", self.left());
                }
                let mut v = Vec::with_capacity(n as usize);
                for _ in 0..n {
                    v.push(self.value(inner, depth + 1)?);
                }
                MetaValue::Array(v)
            }
            10 => MetaValue::U64(self.u64()?),
            11 => MetaValue::I64(i64::from_le_bytes(self.fill()?)),
            12 => MetaValue::F64(f64::from_le_bytes(self.fill()?)),
            t => bail!("metadata value of unknown type {t} at byte {}", self.pos),
        })
    }
}

/// The fewest bytes a value of metadata type `t` takes.
fn min_size(t: u32) -> Option<u64> {
    Some(match t {
        0 | 1 | 7 => 1,
        2 | 3 => 2,
        4..=6 => 4,
        8 | 10..=12 => 8,
        9 => 12,
        _ => return None,
    })
}

/// Bytes of a tensor of `kind` with these dims, when they make whole blocks.
fn byte_size(kind: WKind, dims: &[u64]) -> Option<u64> {
    let (n, size) = kind.block();
    let (n, size) = (n as u64, size as u64);
    if !dims[0].is_multiple_of(n) {
        return None;
    }
    dims[1..].iter().try_fold((dims[0] / n).checked_mul(size)?, |acc, &d| acc.checked_mul(d))
}

impl GgufFile {
    /// Reads the header, the metadata and the tensor list (not the tensors).
    pub fn open(path: &Path) -> Result<GgufFile> {
        GgufFile::read(path).map_err(|e| MlError(format!("{}: {e}", path.display())))
    }

    fn read(path: &Path) -> Result<GgufFile> {
        let file = File::open(path).map_err(|e| MlError(e.to_string()))?;
        let size = file.metadata().map_err(|e| MlError(e.to_string()))?.len();
        let mut r = Reader { r: BufReader::with_capacity(1 << 16, file.try_clone().map_err(|e| MlError(e.to_string()))?), pos: 0, size };
        if size < 24 || &r.fill::<4>()? != b"GGUF" {
            bail!("not a GGUF file (it does not start with \"GGUF\")");
        }
        let version = r.u32()?;
        if !matches!(version, 2 | 3) {
            bail!("GGUF version {version} is not supported (2 and 3 are)");
        }
        let tensor_count = r.u64()?;
        let kv_count = r.u64()?;
        // a key-value pair takes at least 8 + 4 + 1 bytes, a tensor entry 8 + 4 + 8 + 4 + 8
        if kv_count.saturating_mul(13) > r.left() || tensor_count.saturating_mul(32) > r.left() {
            bail!("the header claims {tensor_count} tensors and {kv_count} metadata entries, more than {size} bytes can hold");
        }
        let mut meta = HashMap::with_capacity(kv_count as usize);
        for _ in 0..kv_count {
            let key = r.string(MAX_STRING, "a metadata key")?;
            let ty = r.u32()?;
            let v = r.value(ty, 0).map_err(|e| MlError(format!("metadata \"{key}\": {e}")))?;
            meta.insert(key, v);
        }
        let alignment = match meta.get("general.alignment") {
            None => DEFAULT_ALIGNMENT,
            Some(v) => match v.as_u64() {
                Some(a) if a > 0 && a.is_multiple_of(8) => a,
                _ => bail!("general.alignment is {v:?}; it must be a positive multiple of 8"),
            },
        };
        let mut tensors = Vec::with_capacity(tensor_count as usize);
        let mut index = HashMap::with_capacity(tensor_count as usize);
        for i in 0..tensor_count {
            let name = r.string(MAX_NAME, "a tensor name")?;
            let n_dims = r.u32()?;
            if n_dims == 0 || n_dims > MAX_DIMS {
                bail!("tensor \"{name}\" has {n_dims} axes (1 to {MAX_DIMS} are allowed)");
            }
            let mut dims = Vec::with_capacity(n_dims as usize);
            for _ in 0..n_dims {
                let d = r.u64()?;
                if d == 0 {
                    bail!("tensor \"{name}\" has an axis of length 0");
                }
                dims.push(d);
            }
            let ggml_type = r.u32()?;
            let offset = r.u64()?;
            if !offset.is_multiple_of(alignment) {
                bail!("tensor \"{name}\" starts at {offset}, not a multiple of the alignment {alignment}");
            }
            if index.insert(name.clone(), i as usize).is_some() {
                bail!("tensor \"{name}\" is listed twice");
            }
            tensors.push(TensorInfo { name, dims, ggml_type, offset });
        }
        let data_start = r.pos.div_ceil(alignment) * alignment;
        if data_start > size {
            bail!("the tensor data would start at byte {data_start}, past the end of the file ({size} bytes)");
        }
        let data_len = size - data_start;
        for t in &tensors {
            // a type this reader does not know is reported when the tensor is asked for
            let Ok(kind) = kind_from_ggml(t.ggml_type) else { continue };
            let Some(bytes) = byte_size(kind, &t.dims) else {
                bail!("tensor \"{}\" of {:?} is not a whole number of {} blocks", t.name, t.dims, kind.name());
            };
            if t.offset.checked_add(bytes).is_none_or(|end| end > data_len) {
                bail!("tensor \"{}\" ({bytes} bytes at {}) runs past the end of the file; it may be cut short", t.name, t.offset);
            }
        }
        Ok(GgufFile { meta, version, tensors, index, data_start, path: path.to_path_buf(), file: Mutex::new(file) })
    }

    /// The names of the tensors in the order the file lists them.
    pub fn tensor_names(&self) -> Vec<&str> {
        self.tensors.iter().map(|t| t.name.as_str()).collect()
    }

    /// Whether the file has a tensor of this name.
    pub fn has_tensor(&self, name: &str) -> bool {
        self.index.contains_key(name)
    }

    /// A tensor's axes, outermost first (PyTorch's order).
    pub fn shape(&self, name: &str) -> Option<Vec<usize>> {
        self.index.get(name).map(|&i| self.tensors[i].dims.iter().rev().map(|&d| d as usize).collect())
    }

    /// One tensor as a [`Matrix`] in the type the file stores it: the
    /// innermost axis is the columns, the others together the rows (a
    /// vector is one row). `None` when the file has no tensor of that name.
    pub fn tensor(&self, name: &str) -> Result<Option<Matrix>> {
        let Some(&i) = self.index.get(name) else { return Ok(None) };
        let t = &self.tensors[i];
        let at = |e: String| MlError(format!("{}: tensor \"{name}\": {e}", self.path.display()));
        let kind = kind_from_ggml(t.ggml_type).map_err(|e| at(e.0))?;
        // checked at open for every tensor of a known type
        let bytes = byte_size(kind, &t.dims).ok_or_else(|| at("not whole blocks".into()))? as usize;
        let cols = t.dims[0] as usize;
        let rows = t.dims[1..].iter().product::<u64>() as usize;
        let mut data = vec![0u8; bytes];
        {
            let mut f = self.file.lock().unwrap_or_else(|p| p.into_inner());
            f.seek(SeekFrom::Start(self.data_start + t.offset)).map_err(|e| at(e.to_string()))?;
            f.read_exact(&mut data).map_err(|e| at(e.to_string()))?;
        }
        Matrix::new(kind, rows, cols, data).map(Some).map_err(|e| at(e.0))
    }

    /// A tensor of 3 axes whose outermost is the expert (`ffn_gate_exps`,
    /// ...) as one [`Matrix`] per expert, each in the type the file stores
    /// it. `None` when the file has no tensor of that name.
    pub fn tensor_stack(&self, name: &str) -> Result<Option<Vec<Matrix>>> {
        let Some(&i) = self.index.get(name) else { return Ok(None) };
        let t = &self.tensors[i];
        let at = |e: String| MlError(format!("{}: tensor \"{name}\": {e}", self.path.display()));
        let &[cols, rows, n] = t.dims.as_slice() else { return Err(at(format!("has {} axes, a stack of experts has 3", t.dims.len()))) };
        let (cols, rows, n) = (cols as usize, rows as usize, n as usize);
        let kind = kind_from_ggml(t.ggml_type).map_err(|e| at(e.0))?;
        let one = byte_size(kind, &t.dims[..2]).ok_or_else(|| at("not whole blocks".into()))? as usize;
        let mut data = vec![0u8; one * n];
        {
            let mut f = self.file.lock().unwrap_or_else(|p| p.into_inner());
            f.seek(SeekFrom::Start(self.data_start + t.offset)).map_err(|e| at(e.to_string()))?;
            f.read_exact(&mut data).map_err(|e| at(e.to_string()))?;
        }
        (0..n).map(|e| Matrix::new(kind, rows, cols, data[e * one..(e + 1) * one].to_vec()).map_err(|e| at(e.0))).collect::<Result<Vec<_>>>().map(Some)
    }

    fn get(&self, key: &str) -> Option<&MetaValue> {
        self.meta.get(key)
    }

    fn str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(MetaValue::as_str)
    }

    fn whole(&self, key: &str) -> Result<Option<usize>> {
        match self.get(key) {
            None => Ok(None),
            Some(v) => match v.as_u64() {
                Some(n) => Ok(Some(n as usize)),
                None => bail!("\"{key}\" is {v:?}, not a whole number"),
            },
        }
    }

    fn need(&self, key: &str) -> Result<usize> {
        match self.whole(key)? {
            Some(n) if n > 0 => Ok(n),
            Some(_) => bail!("\"{key}\" is 0"),
            None => bail!("no \"{key}\" in the metadata"),
        }
    }

    fn token_id(&self, key: &str, vocab: usize) -> Result<Option<u32>> {
        match self.whole(key)? {
            Some(i) if i >= vocab => bail!("\"{key}\" is {i}, past the {vocab} tokens"),
            i => Ok(i.map(|i| i as u32)),
        }
    }
}

/// The model's shape from the metadata, and the rotation-speed factors of a
/// `rope_freqs` tensor (what llama.cpp's converter writes for Llama 3.1's
/// rope scaling) when the file has one.
pub(crate) fn config_from_gguf(f: &GgufFile) -> Result<(DecoderConfig, Option<Vec<f32>>)> {
    let Some(arch) = f.str("general.architecture") else { bail!("no \"general.architecture\" in the metadata") };
    if !matches!(arch, "llama" | "mistral" | "qwen2" | "qwen2vl" | "qwen3" | "gemma" | "gemma2" | "gemma3" | "phi3" | "deepseek2" | "falcon" | "mamba" | "mamba2") {
        bail!("\"{arch}\" models are not supported; these are: llama, mistral, qwen2, qwen2vl, qwen3, gemma, gemma2, gemma3, phi3, deepseek2, falcon, mamba, mamba2");
    }
    let k = |s: &str| format!("{arch}.{s}");
    if arch.starts_with("mamba") {
        return Ok((mamba_from_gguf(f, arch)?, None));
    }
    let falcon = arch == "falcon";
    let deepseek = arch == "deepseek2";
    let dim = f.need(&k("embedding_length"))?;
    let layers = f.need(&k("block_count"))?;
    let ffn = f.need(&k("feed_forward_length"))?;
    let heads = f.need(&k("attention.head_count"))?;
    // newer converters write the latent's sizes as key/value lengths and the heads' as *_mla
    let (key_len, value_len) = if deepseek {
        (f.whole(&k("attention.key_length_mla"))?.or(f.whole(&k("attention.key_length"))?), f.whole(&k("attention.value_length_mla"))?.or(f.whole(&k("attention.value_length"))?))
    } else {
        (f.whole(&k("attention.key_length"))?, None)
    };
    let kv_heads = if deepseek { heads } else { f.whole(&k("attention.head_count_kv"))?.unwrap_or(heads) };
    let head_dim = key_len.unwrap_or(dim / heads);
    let context = f.need(&k("context_length"))?;
    if kv_heads == 0 || !heads.is_multiple_of(kv_heads) {
        bail!("{kv_heads} key/value heads do not divide {heads} heads");
    }
    if head_dim == 0 {
        bail!("the head size is 0");
    }
    let Some(vocab) = f.shape("token_embd.weight").map(|s| s[0]) else { bail!("the model has no tensor \"token_embd.weight\"") };
    let eps_key = if falcon { "attention.layer_norm_epsilon" } else { "attention.layer_norm_rms_epsilon" };
    let eps = f.get(&k(eps_key)).and_then(MetaValue::as_f64).unwrap_or(1e-5) as f32;
    let theta = f.get(&k("rope.freq_base")).and_then(MetaValue::as_f64).unwrap_or(10000.0) as f32;
    let rope_dims = f.whole(&k("rope.dimension_count"))?.unwrap_or(head_dim);
    if rope_dims == 0 || rope_dims > head_dim || !rope_dims.is_multiple_of(2) {
        bail!("{rope_dims} rotating values of a head of {head_dim}");
    }
    let real = |key: &str| f.get(&k(key)).and_then(MetaValue::as_f64);
    let factor = |kind: &str| match real("rope.scaling.factor") {
        Some(x) if x > 0.0 => Ok(x),
        _ => bail!("{kind} rope scaling needs a positive \"{}\"", k("rope.scaling.factor")),
    };
    // DeepSeek's scores are scaled by the square of 1 + m ln(factor), m its mscale_all_dim times 0.1
    let mut ds_mscale = None;
    // the keys llama.cpp's converter writes (gguf-py's Keys.Rope)
    let scaling = match f.str(&k("rope.scaling.type")) {
        None | Some("none") => RopeScaling::None,
        Some("linear") => RopeScaling::Linear { factor: factor("linear")? as f32 },
        Some("yarn") => {
            let factor = factor("yarn")?;
            let original = f.whole(&k("rope.scaling.original_context_length"))?.filter(|&n| n > 0).unwrap_or(context);
            let attention_factor = if deepseek {
                // llama.cpp cancels YaRN's own factor on cos and sin for DeepSeek and scales
                // the scores instead, as transformers does when mscale equals mscale_all_dim.
                // Older converters store 0.1 mscale_all_dim, newer ones mscale_all_dim itself:
                // DeepSeek's are 0.707 and 1, so a value under 0.3 is the older kind
                if let Some(m) = real("rope.scaling.yarn_log_multiplier").filter(|&m| m != 0.0) {
                    let m = if m.abs() < 0.3 { m } else { 0.1 * m };
                    ds_mscale = Some(if factor <= 1.0 { 1.0 } else { 1.0 + m * factor.ln() });
                }
                real("rope.scaling.yarn_attn_factor").unwrap_or(1.0)
            } else {
                match (real("rope.scaling.yarn_attn_factor"), real("rope.scaling.yarn_log_multiplier")) {
                    (Some(a), _) => a,
                    (None, Some(m)) if m != 0.0 => bail!("yarn rope scaling with \"{}\" and no \"{}\" is not supported", k("rope.scaling.yarn_log_multiplier"), k("rope.scaling.yarn_attn_factor")),
                    _ => yarn_attention_factor(factor, None, None),
                }
            };
            let beta = |key: &str, default: f64| real(key).filter(|&b| b != 0.0).unwrap_or(default) as f32;
            RopeScaling::Yarn {
                factor: factor as f32,
                original_context: original,
                beta_fast: beta("rope.scaling.yarn_beta_fast", 32.0),
                beta_slow: beta("rope.scaling.yarn_beta_slow", 1.0),
                truncate: f.get(&k("rope.scaling.yarn_truncate")).and_then(MetaValue::as_bool).unwrap_or(true),
                attention_factor: attention_factor as f32,
            }
        }
        Some(t) => bail!("rope scaling \"{t}\" is not supported in GGUF files; these are: linear, yarn"),
    };
    let factors = match f.tensor("rope_freqs.weight")? {
        None => None,
        Some(m) if m.rows == 1 && m.cols == rope_dims / 2 => Some(m.row(0)),
        Some(m) => bail!("\"rope_freqs.weight\" has {}x{} values, the rotation has {} pairs", m.rows, m.cols, rope_dims / 2),
    };
    let experts = match f.whole(&k("expert_count"))? {
        Some(n) if n > 0 => Some((n, f.need(&k("expert_used_count"))?)),
        _ => None,
    };
    let mla = if deepseek {
        let rope = rope_dims;
        Some(Mla {
            q_lora: f.whole(&k("attention.q_lora_rank"))?.filter(|&r| r > 0),
            kv_lora: f.need(&k("attention.kv_lora_rank"))?,
            nope: head_dim.checked_sub(rope).filter(|&n| n > 0).ok_or_else(|| MlError(format!("keys of {head_dim} values have no part that does not rotate")))?,
            rope,
            v: value_len.ok_or_else(|| MlError(format!("no \"{}\" in the metadata", k("attention.value_length"))))?,
        })
    } else {
        None
    };
    let router = if deepseek {
        // llama.cpp's gating function: 1 softmax, 2 sigmoid
        let sigmoid = f.whole(&k("expert_gating_func"))? == Some(2);
        let groups = f.whole(&k("expert_group_count"))?.filter(|&g| g > 0).unwrap_or(1);
        let keep = f.whole(&k("expert_group_used_count"))?.filter(|&g| g > 0).unwrap_or(groups);
        if let Some((n, _)) = experts
            && (!n.is_multiple_of(groups) || keep > groups)
        {
            bail!("{n} experts do not split into {groups} groups of which {keep} are kept");
        }
        let norm = f.get(&k("expert_weights_norm")).and_then(MetaValue::as_bool).unwrap_or(false);
        Router::Deepseek { sigmoid, groups, keep, norm, scale: real("expert_weights_scale").unwrap_or(1.0) as f32 }
    } else {
        Router::Softmax
    };
    let gemma = arch.starts_with("gemma");
    let gemma23 = matches!(arch, "gemma2" | "gemma3");
    let sliding_window = f.whole(&k("attention.sliding_window"))?.filter(|&w| w > 0);
    // which blocks have the window: the file's list or pattern, else what llama.cpp assumes
    let local_layers = match f.get(&k("attention.sliding_window_pattern")) {
        Some(v) if v.as_array().is_some() => {
            let a = v.as_array().unwrap_or_default();
            if a.len() != layers {
                bail!("\"{}\" lists {} blocks, the model has {layers}", k("attention.sliding_window_pattern"), a.len());
            }
            a.iter().map(|x| x.as_bool().unwrap_or(false)).collect()
        }
        Some(v) if gemma23 => gemma_local_layers(arch, layers, v.as_u64().map(|n| n as usize)),
        _ if gemma23 => gemma_local_layers(arch, layers, None),
        _ => Vec::new(),
    };
    // llama.cpp keeps no query_pre_attn_scalar: the 27B models use width / heads, the others the head size
    let attn_scale = match real("attention.scale") {
        Some(s) if s > 0.0 => Some(s as f32),
        _ if gemma23 => {
            let big = (arch == "gemma2" && layers == 46) || (arch == "gemma3" && layers == 62);
            let q = if big { dim / heads } else { head_dim };
            Some((q as f32).powf(-0.5))
        }
        _ => ds_mscale.map(|m| ((head_dim as f64).powf(-0.5) * m * m) as f32),
    };
    let cap = |key: &str| real(key).filter(|&c| c > 0.0).map(|c| c as f32);
    // Gemma 3's blocks with a window turn at their own, unscaled speed
    let rope_local = (arch == "gemma3").then(|| Rope { theta: real("rope.freq_base_swa").unwrap_or(10000.0) as f32, dims: rope_dims, style: RopeStyle::Neox, scaling: RopeScaling::None });
    let bias = if f.has_tensor("blk.0.attn_output.bias") {
        Bias::All
    } else if matches!(arch, "qwen2" | "qwen2vl") || f.has_tensor("blk.0.attn_q.bias") {
        Bias::Qkv
    } else {
        Bias::None
    };
    // llama.cpp rotates neighbouring values for these (its converter reorders the
    // rows of Llama's query and key matrices to match; DeepSeek's already are) and halves for the others
    let style = if matches!(arch, "llama" | "mistral" | "deepseek2") { RopeStyle::Interleaved } else { RopeStyle::Neox };
    // Qwen2-VL's rotation in parts: time, row and column, then a fourth part llama.cpp keeps for others
    let mrope = if arch == "qwen2vl" {
        let parts: Vec<usize> = f.get(&k("rope.dimension_sections")).and_then(MetaValue::as_array).map(|a| a.iter().filter_map(MetaValue::as_u64).map(|n| n as usize).collect()).unwrap_or_default();
        let [t, h, w] = parts.get(..3).and_then(|p| <[usize; 3]>::try_from(p).ok()).ok_or_else(|| MlError(format!("\"{}\" needs three numbers", k("rope.dimension_sections"))))?;
        if t + h + w + parts.get(3).copied().unwrap_or(0) != rope_dims / 2 || parts.get(3).is_some_and(|&x| x != 0) {
            bail!("rope sections {parts:?} do not split the {} rotating pairs of a head into time, row and column", rope_dims / 2);
        }
        Some([t, h, w])
    } else {
        None
    };
    let cfg = DecoderConfig {
        arch: if arch == "qwen2vl" { "qwen2_vl".to_string() } else { arch.to_string() },
        vocab,
        dim,
        layers,
        heads,
        kv_heads,
        head_dim,
        ffn,
        context,
        eps,
        // llama.cpp's converter has already added 1 to Gemma's norm weights
        norm_plus_one: false,
        act: if gemma {
            Act::GeluTanh
        } else if falcon {
            Act::Gelu
        } else {
            Act::Silu
        },
        embed_scale: gemma.then(|| (dim as f32).sqrt()),
        qk_norm: matches!(arch, "qwen3" | "gemma3"),
        bias,
        sliding_window,
        tied: !f.has_tensor("output.weight"),
        rope: Rope { theta, dims: rope_dims, style, scaling },
        experts,
        sandwich: gemma23,
        attn_softcap: if gemma23 { cap("attn_logit_softcapping") } else { None },
        final_softcap: if gemma23 { cap("final_logit_softcapping") } else { None },
        attn_scale,
        local_layers,
        rope_local,
        mla,
        router,
        dense_first: if deepseek { f.whole(&k("leading_dense_block_count"))?.unwrap_or(0) } else { 0 },
        expert_ffn: if deepseek { f.need(&k("expert_feed_forward_length"))? } else { ffn },
        shared_experts: if deepseek { f.whole(&k("expert_shared_count"))?.unwrap_or(0) } else { 0 },
        // llama.cpp's Falcon is always side by side, with LayerNorms and no gate
        layer_norm: falcon,
        parallel: falcon,
        gated: !falcon,
        ssm: None,
        rwkv: None,
        alibi: false,
        mrope,
    };
    Ok((cfg, factors))
}

/// The shape of a Mamba (1 or 2) file, from the keys llama.cpp's converter
/// writes. FalconMamba is "mamba" with `ssm.dt_b_c_rms`; llama.cpp norms B, C
/// and the step sizes with the blocks' epsilon, and Mamba 2's heads are
/// `ssm.time_step_rank`.
fn mamba_from_gguf(f: &GgufFile, arch: &str) -> Result<DecoderConfig> {
    let k = |s: &str| format!("{arch}.{s}");
    let dim = f.need(&k("embedding_length"))?;
    let layers = f.need(&k("block_count"))?;
    let Some(vocab) = f.shape("token_embd.weight").map(|s| s[0]) else { bail!("the model has no tensor \"token_embd.weight\"") };
    let eps = f.get(&k("attention.layer_norm_rms_epsilon")).and_then(MetaValue::as_f64).unwrap_or(1e-5) as f32;
    let v2 = arch == "mamba2";
    let rank = f.need(&k("ssm.time_step_rank"))?;
    let ssm = Ssm {
        inner: f.need(&k("ssm.inner_size"))?,
        state: f.need(&k("ssm.state_size"))?,
        conv: f.need(&k("ssm.conv_kernel"))?,
        dt_rank: if v2 { 0 } else { rank },
        heads: if v2 { rank } else { 0 },
        groups: if v2 { f.whole(&k("ssm.group_count"))?.filter(|&g| g > 0).unwrap_or(1) } else { 1 },
        bcdt_eps: f.get(&k("ssm.dt_b_c_rms")).and_then(MetaValue::as_bool).unwrap_or(false).then_some(eps),
        dt_limit: (0.0, f32::INFINITY),
    };
    ssm_config(arch, vocab, dim, layers, eps, !f.has_tensor("output.weight"), ssm)
}

/// The shape of a T5 file (llama.cpp's "t5"): a gated feed-forward (Flan-T5,
/// v1.1) is gelu_new and an ungated one ReLU, as llama.cpp runs them; the
/// farthest distance of the position buckets is llama.cpp's fixed 128; no
/// output layer means the original T5's tied, scaled one.
pub(crate) fn t5_from_gguf(f: &GgufFile) -> Result<T5Config> {
    let arch = f.str("general.architecture").unwrap_or("");
    if arch != "t5" {
        bail!("the file holds a \"{arch}\" model, not a T5");
    }
    let k = |s: &str| format!("t5.{s}");
    let Some(vocab) = f.shape("token_embd.weight").map(|s| s[0]) else { bail!("the model has no tensor \"token_embd.weight\"") };
    let dim = f.need(&k("embedding_length"))?;
    let heads = f.need(&k("attention.head_count"))?;
    let enc_layers = f.need(&k("block_count"))?;
    let gated = f.has_tensor("enc.blk.0.ffn_gate.weight");
    let eps = f.get(&k("attention.layer_norm_rms_epsilon")).or_else(|| f.get(&k("attention.layer_norm_epsilon"))).and_then(MetaValue::as_f64).unwrap_or(1e-6) as f32;
    Ok(T5Config {
        vocab,
        dim,
        head_dim: f.whole(&k("attention.key_length"))?.filter(|&d| d > 0).unwrap_or(dim / heads),
        heads,
        ffn: f.need(&k("feed_forward_length"))?,
        enc_layers,
        dec_layers: f.whole(&k("decoder_block_count"))?.filter(|&n| n > 0).unwrap_or(enc_layers),
        buckets: f.whole(&k("attention.relative_buckets_count"))?.filter(|&n| n >= 4).unwrap_or(32),
        max_distance: 128,
        eps,
        act: if gated { FfAct::GeluTanh } else { FfAct::Relu },
        gated,
        tied: !f.has_tensor("output.weight"),
        start: f.whole(&k("decoder_start_token_id"))?.unwrap_or(0) as u32,
        eos: f.token_id("tokenizer.ggml.eos_token_id", vocab)?.unwrap_or(1),
    })
}

fn strings<'a>(f: &'a GgufFile, key: &str) -> Result<Option<Vec<&'a str>>> {
    let Some(v) = f.get(key) else { return Ok(None) };
    let Some(a) = v.as_array() else { bail!("\"{key}\" is not an array") };
    a.iter().map(|x| x.as_str().ok_or_else(|| MlError(format!("\"{key}\" holds a value that is not a string")))).collect::<Result<Vec<_>>>().map(Some)
}

fn numbers(f: &GgufFile, key: &str, n: usize) -> Result<Option<Vec<f64>>> {
    let Some(v) = f.get(key) else { return Ok(None) };
    let Some(a) = v.as_array() else { bail!("\"{key}\" is not an array") };
    if a.len() != n {
        bail!("\"{key}\" has {} values for {n} tokens", a.len());
    }
    a.iter().map(|x| x.as_f64().ok_or_else(|| MlError(format!("\"{key}\" holds a value that is not a number")))).collect::<Result<Vec<_>>>().map(Some)
}

/// The tokenizer stored in the file: `tokenizer.ggml.model` "llama"
/// (SentencePiece, merges by score) or "gpt2" (byte-level BPE with a merge
/// list, its split chosen by `tokenizer.ggml.pre` as llama.cpp chooses it).
pub fn tokenizer_from_gguf(f: &GgufFile) -> Result<Tokenizer> {
    tokenizer(f).map_err(|e| MlError(format!("{}: {e}", f.path.display())))
}

fn tokenizer(f: &GgufFile) -> Result<Tokenizer> {
    let Some(model) = f.str("tokenizer.ggml.model") else { bail!("the file holds no tokenizer (no \"tokenizer.ggml.model\")") };
    let Some(tokens) = strings(f, "tokenizer.ggml.tokens")? else { bail!("no \"tokenizer.ggml.tokens\" in the metadata") };
    let n = tokens.len();
    let types: Vec<i32> = numbers(f, "tokenizer.ggml.token_type", n)?.map_or_else(|| vec![1; n], |v| v.into_iter().map(|x| x as i32).collect());
    let bos = f.token_id("tokenizer.ggml.bos_token_id", n)?;
    let eos = f.token_id("tokenizer.ggml.eos_token_id", n)?;
    let eot = f.token_id("tokenizer.ggml.eot_token_id", n)?;
    let add_bos = f.get("tokenizer.ggml.add_bos_token").and_then(MetaValue::as_bool);
    let mut t = match model {
        "llama" => {
            let scores = numbers(f, "tokenizer.ggml.scores", n)?.unwrap_or_else(|| vec![0.0; n]);
            let pieces = tokens.iter().zip(scores).zip(&types).map(|((p, s), &ty)| (p.to_string(), s as f32, ty)).collect();
            Tokenizer::spm_from_scores(pieces, bos, eos, add_bos.unwrap_or(true))?
        }
        "gpt2" => {
            let pre = f.str("tokenizer.ggml.pre").unwrap_or("default");
            let split = match pre {
                "llama3" | "llama-v3" | "llama-bpe" => Split::Llama3,
                "qwen2" | "deepseek-r1-qwen" => Split::Qwen2,
                "gpt-2" | "default" => Split::Gpt2,
                x => bail!("unknown pre-tokenizer type \"{x}\""),
            };
            let mut vocab = HashMap::with_capacity(n);
            for (i, p) in tokens.iter().enumerate() {
                vocab.entry(p.to_string()).or_insert(i as u32);
            }
            let merges = strings(f, "tokenizer.ggml.merges")?.unwrap_or_default();
            let merges = merges
                .iter()
                .enumerate()
                .map(|(i, m)| m.split_once(' ').map(|(a, b)| (a.to_string(), b.to_string())).ok_or_else(|| MlError(format!("merge {} \"{m}\" is not two tokens", i + 1))))
                .collect::<Result<Vec<_>>>()?;
            // control and user-defined tokens are matched whole in the text
            let specials: Vec<String> = tokens.iter().zip(&types).filter(|(_, ty)| matches!(ty, 3 | 4)).map(|(p, _)| p.to_string()).collect();
            let mut t = Tokenizer::bpe(vocab, merges, &specials)?;
            t.split = split;
            t.bos = bos;
            t.add_bos = bos.is_some() && add_bos.unwrap_or(false);
            t.eos_named = eos;
            t
        }
        // SentencePiece's Unigram, as T5 and its kin use it
        "t5" => {
            let scores = numbers(f, "tokenizer.ggml.scores", n)?.unwrap_or_else(|| vec![0.0; n]);
            let pieces = tokens.iter().zip(scores).zip(&types).map(|((p, s), &ty)| (p.to_string(), s as f32, ty)).collect();
            let flag = |k: &str, or: bool| f.get(k).and_then(MetaValue::as_bool).unwrap_or(or);
            let mut sp = spm::Spm {
                prepend: if flag("tokenizer.ggml.add_space_prefix", true) { spm::Prepend::Forced } else { spm::Prepend::Never },
                split_words: true,
                squeeze: flag("tokenizer.ggml.remove_extra_whitespaces", true),
                ..spm::Spm::default()
            };
            if let Some(v) = f.get("tokenizer.ggml.precompiled_charsmap") {
                let Some(a) = v.as_array() else { bail!("\"tokenizer.ggml.precompiled_charsmap\" is not an array") };
                let bytes: Vec<u8> = a.iter().map(|x| x.as_f64().map(|b| b as i64 as u8)).collect::<Option<_>>().ok_or_else(|| MlError("\"tokenizer.ggml.precompiled_charsmap\" holds a value that is not a byte".into()))?;
                if !bytes.is_empty() {
                    sp.charsmap = Some(std::sync::Arc::new(spm::Charsmap::parse(&bytes).map_err(MlError)?));
                }
            }
            Tokenizer::unigram_from_scores(pieces, sp, eos)?
        }
        m => bail!("tokenizer model \"{m}\" is not supported (\"llama\", \"gpt2\" and \"t5\" are)"),
    };
    debug_assert!(matches!(t.kind, Kind::Bpe | Kind::Spm));
    if let Some(e) = eot.filter(|&e| Some(e) != eos) {
        t.extra_stops.push(e);
    }
    Ok(t)
}

/// The chat template the file carries (`tokenizer.chat_template`), if any.
pub fn chat_template_from_gguf(f: &GgufFile) -> Option<String> {
    f.str("tokenizer.chat_template").map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::decoder::Decoder;
    use crate::tensor::Tensor;
    use serde_json::Value;

    fn fixture(rel: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/llm").join(rel)
    }

    fn max_diff(a: &[f32], b: &[f32]) -> f32 {
        assert_eq!(a.len(), b.len());
        a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("qbml-gguf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    const FILES: [(&str, &str); 4] = [("tiny_llama_f32.gguf", "llama"), ("tiny_llama_q8_0.gguf", "llama"), ("tiny_llama_q4_0.gguf", "llama"), ("tiny_qwen2_f16.gguf", "qwen2")];

    #[test]
    fn gguf_models_match_their_references() {
        for (file, arch) in FILES {
            let path = fixture(&format!("gguf/{file}"));
            let t0 = std::time::Instant::now();
            let f = GgufFile::open(&path).unwrap();
            let opened = t0.elapsed();
            drop(f);
            let t1 = std::time::Instant::now();
            let d = Decoder::from_gguf(&path).unwrap_or_else(|e| panic!("{e}"));
            let loaded = t1.elapsed();
            eprintln!("{file}: open {:.3} ms, open+load {:.3} ms, {}", opened.as_secs_f64() * 1e3, loaded.as_secs_f64() * 1e3, d.summary());
            assert_eq!(d.cfg.arch, arch);
            let style = if arch == "llama" { RopeStyle::Interleaved } else { RopeStyle::Neox };
            assert_eq!(d.cfg.rope.style, style, "{file}");
            let stem = file.trim_start_matches("tiny_").trim_end_matches(".gguf");
            let p: HashMap<String, Tensor> = crate::io::load_safetensors(&fixture(&format!("gguf/parity_{stem}.safetensors"))).unwrap().into_iter().collect();
            let got = d.logits(&p["batch"]).unwrap();
            assert_eq!(got.shape(), p["batch_logits"].shape(), "{file}");
            let diff = max_diff(got.data(), p["batch_logits"].data());
            assert!(diff <= 1e-4, "{file}: batch logits differ by {diff}");
            let seq = crate::llm::to_ids(p["ids"].data()).unwrap();
            let mut cache = d.new_cache(d.cfg.context);
            let mut rows = d.infer(&seq[..4], &mut cache, true).unwrap();
            for &t in &seq[4..] {
                rows.extend(d.infer(&[t], &mut cache, false).unwrap());
            }
            let diff = max_diff(&rows, p["logits"].data());
            assert!(diff <= 1e-4, "{file}: cached logits differ by {diff}");
        }
        // the weights stay in the file's type
        assert_eq!(Decoder::from_gguf(&fixture("gguf/tiny_llama_q4_0.gguf")).unwrap().kind_name(), "q4_0");
    }

    fn ids_of(v: &Value) -> Vec<u32> {
        v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect()
    }

    fn encodings(dir: &str) -> Vec<Value> {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(fixture(dir).join("encodings.json")).unwrap()).unwrap();
        v.as_array().unwrap().clone()
    }

    #[test]
    fn gguf_tokenizers_match() {
        let spm = tokenizer_from_gguf(&GgufFile::open(&fixture("gguf/tiny_llama_f32.gguf")).unwrap()).unwrap();
        assert_eq!((spm.kind(), spm.split(), spm.bos(), spm.add_bos(), spm.eos()), (Kind::Spm, Split::Metaspace, Some(1), true, Some(2)));
        let cases = encodings("tok_spm_scores");
        assert!(cases.len() >= 15);
        for c in &cases {
            let text = c["text"].as_str().unwrap();
            let got = spm.encode(text).unwrap();
            assert_eq!(got, ids_of(&c["ids"]), "spm: encoding {text:?}");
            assert_eq!(spm.decode(&got).unwrap(), c["decoded"].as_str().unwrap(), "spm: decoding {text:?}");
        }
        let qwen = tokenizer_from_gguf(&GgufFile::open(&fixture("gguf/tiny_qwen2_f16.gguf")).unwrap()).unwrap();
        assert_eq!((qwen.kind(), qwen.split(), qwen.bos(), qwen.add_bos()), (Kind::Bpe, Split::Qwen2, None, false));
        assert_eq!(qwen.eos(), qwen.id_of("<|im_end|>"));
        let cases = encodings("tok_qwen2");
        assert!(cases.len() >= 15);
        for c in &cases {
            let text = c["text"].as_str().unwrap();
            let got = qwen.encode(text).unwrap();
            assert_eq!(got, ids_of(&c["ids"]), "qwen2: encoding {text:?}");
            assert_eq!(qwen.encode_prompt(text).unwrap(), ids_of(&c["prompt_ids"]), "qwen2: prompt {text:?}");
            assert_eq!(qwen.decode(&got).unwrap(), c["decoded"].as_str().unwrap(), "qwen2: decoding {text:?}");
        }
        // a pre-tokenizer llama.cpp does not know is refused by name
        let mut f = GgufFile::open(&fixture("gguf/tiny_qwen2_f16.gguf")).unwrap();
        f.meta.insert("tokenizer.ggml.pre".into(), MetaValue::Str("mystery".into()));
        let e = tokenizer_from_gguf(&f).unwrap_err();
        assert!(e.0.contains("unknown pre-tokenizer type \"mystery\""), "{e}");
    }

    #[test]
    fn gguf_metadata_and_template() {
        let want: Value = serde_json::from_str(&std::fs::read_to_string(fixture("gguf/meta.json")).unwrap()).unwrap();
        let qwen = GgufFile::open(&fixture("gguf/tiny_qwen2_f16.gguf")).unwrap();
        let template = chat_template_from_gguf(&qwen).unwrap();
        assert_eq!(template, want["tiny_qwen2_f16.gguf"]["tokenizer.chat_template"].as_str().unwrap());
        assert!(template.contains("<|im_start|>assistant"));
        assert_eq!(qwen.meta["general.architecture"], MetaValue::Str("qwen2".into()));
        let llama = GgufFile::open(&fixture("gguf/tiny_llama_f32.gguf")).unwrap();
        assert_eq!(llama.meta["general.architecture"], MetaValue::Str("llama".into()));
        assert_eq!(llama.meta["general.architecture"].as_str(), want["tiny_llama_f32.gguf"]["general.architecture"].as_str());
        assert_eq!(chat_template_from_gguf(&llama), None);
        assert!(matches!(llama.version, 2 | 3));
        assert_eq!(llama.meta["llama.block_count"].as_u64(), Some(2));
        assert!((llama.meta["llama.attention.layer_norm_rms_epsilon"].as_f64().unwrap() - 1e-6).abs() < 1e-9);
        let names = llama.tensor_names();
        assert!(names.contains(&"token_embd.weight") && names.contains(&"blk.1.ffn_down.weight"), "{names:?}");
        // as many rows as the 400 tokens of the tokenizer the file carries
        assert_eq!(llama.shape("token_embd.weight"), Some(vec![400, 32]));
        assert!(llama.tensor("no.such.tensor").unwrap().is_none());
        let m = llama.tensor("blk.0.attn_k.weight").unwrap().unwrap();
        assert_eq!((m.kind, m.rows, m.cols), (WKind::F32, 16, 32));
    }

    #[test]
    fn gguf_expert_stacks_split_per_expert() {
        let f = GgufFile::open(&fixture("gguf/tiny_mixtral_f32.gguf")).unwrap();
        assert_eq!(f.shape("blk.0.ffn_down_exps.weight"), Some(vec![4, 32, 48]));
        let down = f.tensor_stack("blk.0.ffn_down_exps.weight").unwrap().unwrap();
        assert_eq!(down.len(), 4);
        assert!(down.iter().all(|m| (m.kind, m.rows, m.cols) == (WKind::F32, 32, 48)));
        // the same bytes as the whole tensor read flat, expert after expert
        let flat = f.tensor("blk.0.ffn_down_exps.weight").unwrap().unwrap();
        assert_eq!((flat.rows, flat.cols), (4 * 32, 48));
        for (e, m) in down.iter().enumerate() {
            assert_eq!(m.row(5), flat.row(e * 32 + 5), "expert {e}");
        }
        assert!(f.tensor_stack("no.such.tensor").unwrap().is_none());
        let e = f.tensor_stack("blk.0.ffn_gate_inp.weight").unwrap_err();
        assert!(e.0.contains("2 axes"), "{e}");
    }

    /// A GGUF header with one metadata entry `key` whose bytes are `value` (type `ty`).
    fn one_entry(key: &str, ty: u32, value: &[u8]) -> Vec<u8> {
        let mut b = b"GGUF".to_vec();
        b.extend(3u32.to_le_bytes());
        b.extend(0u64.to_le_bytes());
        b.extend(1u64.to_le_bytes());
        b.extend((key.len() as u64).to_le_bytes());
        b.extend(key.as_bytes());
        b.extend(ty.to_le_bytes());
        b.extend(value);
        b.extend([0u8; 32]);
        b
    }

    #[test]
    fn gguf_truncated_file_is_an_error() {
        let bytes = std::fs::read(fixture("gguf/tiny_llama_q8_0.gguf")).unwrap();
        let cut = tmp("cut.gguf");
        std::fs::write(&cut, &bytes[..bytes.len() * 7 / 10]).unwrap();
        let e = Decoder::from_gguf(&cut).unwrap_err();
        assert!(e.0.contains("past the end of the file"), "{e}");
        // cut inside the metadata
        std::fs::write(&cut, &bytes[..200]).unwrap();
        assert!(GgufFile::open(&cut).is_err());
        // a string claiming 2^40 bytes, an array claiming 2^40 values: refused before anything is allocated
        let huge = tmp("huge.gguf");
        std::fs::write(&huge, one_entry("key", 8, &(1u64 << 40).to_le_bytes())).unwrap();
        let e = GgufFile::open(&huge).unwrap_err();
        assert!(e.0.contains("1099511627776 bytes"), "{e}");
        let mut arr = 8u32.to_le_bytes().to_vec();
        arr.extend((1u64 << 40).to_le_bytes());
        std::fs::write(&huge, one_entry("key", 9, &arr)).unwrap();
        let e = GgufFile::open(&huge).unwrap_err();
        assert!(e.0.contains("1099511627776 values"), "{e}");
        // an array within the limit but longer than the file
        let mut arr = 4u32.to_le_bytes().to_vec();
        arr.extend(1000u64.to_le_bytes());
        std::fs::write(&huge, one_entry("key", 9, &arr)).unwrap();
        assert!(GgufFile::open(&huge).is_err());
        // an alignment that is not a multiple of 8
        std::fs::write(&huge, one_entry("general.alignment", 4, &12u32.to_le_bytes())).unwrap();
        let e = GgufFile::open(&huge).unwrap_err();
        assert!(e.0.contains("general.alignment"), "{e}");
        assert!(GgufFile::open(&fixture("gguf/meta.json")).unwrap_err().0.contains("not a GGUF file"));
        let _ = std::fs::remove_file(&cut);
        let _ = std::fs::remove_file(&huge);
    }

    #[test]
    fn gguf_unknown_quant_type_names_it() {
        let mut bytes = std::fs::read(fixture("gguf/tiny_llama_q8_0.gguf")).unwrap();
        let name = b"blk.0.attn_q.weight";
        let at = bytes.windows(name.len()).position(|w| w == name).unwrap() + name.len();
        let dims = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let ty = at + 4 + 8 * dims;
        assert_eq!(u32::from_le_bytes(bytes[ty..ty + 4].try_into().unwrap()), 8, "the q8_0 file stores it as Q8_0");
        // TQ1_0 (ternary weights) has no reader here
        bytes[ty..ty + 4].copy_from_slice(&34u32.to_le_bytes());
        let p = tmp("tq1.gguf");
        std::fs::write(&p, bytes).unwrap();
        let e = Decoder::from_gguf(&p).unwrap_err();
        let _ = std::fs::remove_file(&p);
        assert!(e.0.contains("TQ1_0"), "{e}");
        assert!(e.0.contains("blk.0.attn_q.weight"), "{e}");
    }
}
