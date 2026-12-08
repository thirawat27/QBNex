//! `qb_ml_*` exported functions used by the BASIC modules
//! `compiler/stdlib/{tensor,nn,ml,vision}.bas`.
//!
//! Conventions (the same as qb-ext's):
//! - Text comes in as (pointer, length): BASIC passes `_OFFSET(s$)`, `LEN(s$)`.
//! - A tensor, model, optimizer or fitted classic model is a handle (a LONG,
//!   from 1). A call that fails returns 0 (or -1 for counts) and leaves a
//!   message read with [`qb_ml_error_len`] / [`qb_ml_error_copy`]; a call that
//!   works clears it.
//! - Text results go to a result buffer ([`qb_ml_result_len`] /
//!   [`qb_ml_result_copy`]); calls that make several tensors list their handles
//!   for [`qb_ml_handle`].
//! - Tensors live in one graph per thread; a tensor handle is its slot + 1.

use std::cell::RefCell;
use std::path::PathBuf;

use crate::autograd::{Graph, Unary};
use crate::backend::{self, Device};
use crate::nn::{self, Layer, Loss, Model, Optimizer};
use crate::tensor::{Tensor, checked_numel, fmt_shape, parse_dims, parse_shape};
use crate::{MlError, Result, bail, classic, io, rng, vision};

// The exports of the newer modules live in files of their own (ffi/<name>.rs);
// build.rs finds them there. They share this file's state through `run`.
pub mod detect;
pub mod device;
pub mod llm;
pub mod onnx;

#[derive(Default)]
struct State {
    g: Graph,
    models: Vec<Option<Model>>,
    opts: Vec<Option<Optimizer>>,
    fitted: Vec<Option<classic::Model>>,
    result: Vec<u8>,
    error: Vec<u8>,
    handles: Vec<i32>,
    count: i64,
    /// The scale and padding of the last letterboxed image (see `ffi/detect.rs`).
    detect_info: String,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Runs `f` on the state; an error becomes the message and `fail` is returned.
fn run<T>(fail: T, f: impl FnOnce(&mut State) -> Result<T>) -> T {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        match f(&mut s) {
            Ok(v) => {
                s.error.clear();
                v
            }
            Err(e) => {
                // a 0 handle comes from a call that failed before: keep that call's message,
                // which says what went wrong, instead of "handle 0 is not a tensor"
                if !(e.0.starts_with(BAD_HANDLE) && !s.error.is_empty()) {
                    s.error = e.0.into_bytes();
                }
                fail
            }
        }
    })
}

/// # Safety
/// `p` readable for `len` bytes when `len > 0`.
unsafe fn bytes<'a>(p: *const u8, len: i64) -> &'a [u8] {
    if len <= 0 || p.is_null() {
        &[]
    } else {
        // SAFETY: caller contract.
        unsafe { std::slice::from_raw_parts(p, len as usize) }
    }
}

/// # Safety
/// `p` readable for `len` bytes when `len > 0`.
unsafe fn text(p: *const u8, len: i64) -> String {
    String::from_utf8_lossy(unsafe { bytes(p, len) }).into_owned()
}

/// A file name as OPEN reads one: this system's separators.
fn user_path(s: &str) -> PathBuf {
    let fixed: String = s.chars().map(|c| if cfg!(windows) && c == '/' { '\\' } else if !cfg!(windows) && c == '\\' { '/' } else { c }).collect();
    PathBuf::from(fixed)
}

fn copy_out(src: &[u8], dst: *mut u8, cap: i64) -> i64 {
    let n = src.len().min(cap.max(0) as usize);
    if n > 0 && !dst.is_null() {
        // SAFETY: caller passes a buffer of at least `cap` bytes.
        unsafe { std::ptr::copy_nonoverlapping(src.as_ptr(), dst, n) };
    }
    n as i64
}

const BAD_HANDLE: &str = "tensor handle ";

fn slot(h: i32) -> Result<usize> {
    if h <= 0 {
        bail!("{BAD_HANDLE}{h} is not a tensor (the call that should have made it failed)");
    }
    Ok(h as usize - 1)
}

fn handle(id: usize) -> i32 {
    id as i32 + 1
}

impl State {
    fn t(&self, h: i32) -> Result<&Tensor> {
        self.g.value(slot(h)?)
    }

    fn new_t(&mut self, t: Tensor) -> i32 {
        handle(self.g.leaf(t, false))
    }

    fn text_result(&mut self, s: String) -> i64 {
        self.result = s.into_bytes();
        self.result.len() as i64
    }

    fn model(&self, h: i32) -> Result<&Model> {
        self.models.get((h - 1).max(0) as usize).and_then(Option::as_ref).ok_or_else(|| MlError(format!("model handle {h} is not a model")))
    }

    fn opt(&mut self, h: i32) -> Result<&mut Optimizer> {
        self.opts.get_mut((h - 1).max(0) as usize).and_then(Option::as_mut).ok_or_else(|| MlError(format!("optimizer handle {h} is not an optimizer")))
    }

    fn fitted(&self, h: i32) -> Result<&classic::Model> {
        self.fitted.get((h - 1).max(0) as usize).and_then(Option::as_ref).ok_or_else(|| MlError(format!("handle {h} is not a fitted model")))
    }
}

fn put<T>(v: &mut Vec<Option<T>>, x: T) -> i32 {
    if let Some(i) = v.iter().position(Option::is_none) {
        v[i] = Some(x);
        i as i32 + 1
    } else {
        v.push(Some(x));
        v.len() as i32
    }
}

/// Axis argument: values at or below `AXIS_ALL` mean "every value".
const AXIS_ALL: i32 = -1000;

// ------------------------------------------------------------ buffers

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_result_len() -> i64 {
    STATE.with(|s| s.borrow().result.len() as i64)
}

/// # Safety
/// `dst` writable for `cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_result_copy(dst: *mut u8, cap: i64) -> i64 {
    STATE.with(|s| copy_out(&s.borrow().result, dst, cap))
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_error_len() -> i64 {
    STATE.with(|s| s.borrow().error.len() as i64)
}

/// # Safety
/// `dst` writable for `cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_error_copy(dst: *mut u8, cap: i64) -> i64 {
    STATE.with(|s| copy_out(&s.borrow().error, dst, cap))
}

/// Handle `i` (from 0) of the last call that made several; 0 past the end.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_handle(i: i32) -> i32 {
    STATE.with(|s| s.borrow().handles.get(i.max(0) as usize).copied().unwrap_or(0))
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_handle_count() -> i32 {
    STATE.with(|s| s.borrow().handles.len() as i32)
}

// ------------------------------------------------------------ settings

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_seed(seed: i64) {
    rng::seed(seed as u64);
}

/// "auto", "cpu" or "gpu"; 1 = done. "gpu" places new tensors and models on
/// the GPU; without one it is "auto", which then runs everything on the CPU
/// with the same results.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_device(p: *const u8, l: i64) -> i32 {
    let s = unsafe { text(p, l) }.trim().to_ascii_lowercase();
    run(0, |_| {
        let d = match s.as_str() {
            "auto" | "" => Device::Auto,
            "cpu" => Device::Cpu,
            "gpu" | "cuda" => {
                if crate::gpu::available() {
                    Device::Gpu
                } else {
                    Device::Auto
                }
            }
            other => bail!("unknown device \"{other}\" (auto, cpu, gpu)"),
        };
        backend::set_device(d);
        Ok(1)
    })
}

/// The device in use: "cpu", "gpu" or "auto (gpu: NAME)" / "auto (cpu)".
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_device_name() -> i64 {
    run(-1, |s| {
        let gpu = crate::gpu::adapter_name();
        let txt = match backend::device() {
            Device::Cpu => "cpu".to_string(),
            Device::Gpu => format!("gpu ({})", gpu.unwrap_or_default()),
            Device::Auto => match gpu {
                Some(n) => format!("auto (gpu: {n})"),
                None => "auto (cpu)".to_string(),
            },
        };
        Ok(s.text_result(txt))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_gpu_available() -> i32 {
    i32::from(crate::gpu::available())
}

/// Tensors that exist.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_live() -> i32 {
    STATE.with(|s| s.borrow().g.live() as i32)
}

/// A point to free back to with [`qb_ml_release`].
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_mark() -> i64 {
    STATE.with(|s| s.borrow().g.mark() as i64)
}

/// Frees every tensor made since `mark` that is not kept; returns the count.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_release(mark: i64) -> i32 {
    STATE.with(|s| s.borrow_mut().g.collect(mark.max(0) as u64) as i32)
}

/// Turns recording for gradients on (1) or off (0); returns the previous setting.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_grad_enabled(on: i32) -> i32 {
    STATE.with(|s| i32::from(s.borrow_mut().g.set_grad_enabled(on != 0)))
}

// ------------------------------------------------------------ making tensors

/// A tensor from a literal: "[[1, 2], [3, 4]]" or "1, 2; 3, 4".
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_tensor(p: *const u8, l: i64) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |st| Ok(st.new_t(Tensor::parse(&s)?)))
}

/// `kind`: 0 zeros, 1 ones, 2 uniform [0,1), 3 normal, 4 full of `v`, 5 empty-like zeros.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_make(kind: i32, p: *const u8, l: i64, v: f64) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |st| {
        let shape = parse_dims(&s)?;
        if checked_numel(&shape).is_none() {
            bail!("shape {s} is too large");
        }
        let t = match kind {
            0 | 5 => Tensor::zeros(&shape),
            1 => Tensor::ones(&shape),
            2 => Tensor::rand(&shape),
            3 => Tensor::randn(&shape),
            4 => Tensor::full(&shape, v as f32),
            _ => bail!("unknown tensor kind {kind}"),
        };
        Ok(st.new_t(t))
    })
}

/// `kind`: 0 arange(a, b, c), 1 linspace(a, b, c values), 2 eye(a), 3 randperm(a).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_range(kind: i32, a: f64, b: f64, c: f64) -> i32 {
    run(0, |st| {
        let t = match kind {
            0 => Tensor::arange(a as f32, b as f32, c as f32)?,
            1 => Tensor::linspace(a as f32, b as f32, c.max(0.0) as usize),
            2 => {
                let n = a.max(0.0) as usize;
                if n.checked_mul(n).is_none() {
                    bail!("eye of {n} is too large");
                }
                Tensor::eye(n)
            }
            3 => Tensor::randperm(a.max(0.0) as usize),
            _ => bail!("unknown range kind {kind}"),
        };
        Ok(st.new_t(t))
    })
}

/// Whole numbers in [low, high).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_randint(low: i64, high: i64, p: *const u8, l: i64) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |st| Ok(st.new_t(Tensor::randint(low, high, &parse_dims(&s)?)?)))
}

/// A tensor from `count` values at `src` (`bytes` 4 = SINGLE, 8 = DOUBLE, 2 = INTEGER,
/// 1 = _UNSIGNED _BYTE, -4 = LONG) with the given shape ("" = a vector).
///
/// # Safety
/// `src` readable for `count * |bytes|` bytes; `p` for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_from_memory(src: *const u8, count: i64, bytes_per: i32, p: *const u8, l: i64) -> i32 {
    let s = unsafe { text(p, l) };
    let n = count.max(0) as usize;
    let width = bytes_per.unsigned_abs() as usize;
    if src.is_null() && n > 0 {
        return run(0, |_| bail!("no array given"));
    }
    // SAFETY: caller contract.
    let raw = unsafe { bytes(src, (n * width) as i64) };
    run(0, |st| {
        let vals: Vec<f32> = match bytes_per {
            4 => raw.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect(),
            8 => raw.as_chunks::<8>().0.iter().map(|b| f64::from_le_bytes(*b) as f32).collect(),
            2 => raw.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f32).collect(),
            1 => raw.iter().map(|&b| b as f32).collect(),
            -4 => raw.as_chunks::<4>().0.iter().map(|b| i32::from_le_bytes(*b) as f32).collect(),
            _ => bail!("unsupported element size {bytes_per}"),
        };
        let t = if s.trim().is_empty() { Tensor::from_vec(vals) } else { Tensor::from_vec(vals).reshape(&parse_shape(&s)?)? };
        Ok(st.new_t(t))
    })
}

/// Copies up to `count` values of a tensor to `dst` (4 = SINGLE, 8 = DOUBLE); returns the count.
///
/// # Safety
/// `dst` writable for `count * bytes` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_to_memory(h: i32, dst: *mut u8, count: i64, bytes_per: i32) -> i64 {
    run(-1, |st| {
        let t = st.t(h)?;
        let n = t.numel().min(count.max(0) as usize);
        if dst.is_null() && n > 0 {
            bail!("no array given");
        }
        let mut out = Vec::with_capacity(n * 8);
        match bytes_per {
            4 => t.data()[..n].iter().for_each(|v| out.extend_from_slice(&v.to_le_bytes())),
            8 => t.data()[..n].iter().for_each(|&v| out.extend_from_slice(&(v as f64).to_le_bytes())),
            _ => bail!("unsupported element size {bytes_per}"),
        }
        copy_out(&out, dst, out.len() as i64);
        Ok(n as i64)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_clone(h: i32) -> i32 {
    run(0, |st| {
        let t = st.t(h)?.clone();
        Ok(st.new_t(t))
    })
}

/// Same values, without the record of how they were computed.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_detach(h: i32) -> i32 {
    run(0, |st| Ok(handle(st.g.detach(slot(h)?)?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_free(h: i32) {
    if h > 0 {
        STATE.with(|s| s.borrow_mut().g.free(h as usize - 1));
    }
}

/// A kept tensor survives [`qb_ml_release`].
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_keep(h: i32, on: i32) -> i32 {
    run(0, |st| {
        st.g.set_keep(slot(h)?, on != 0)?;
        Ok(1)
    })
}

/// Frees every tensor, model and optimizer.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_reset() {
    STATE.with(|s| *s.borrow_mut() = State::default());
    llm::reset();
}

// ------------------------------------------------------------ reading

/// Shape as text: "(2, 3)".
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_shape(h: i32) -> i64 {
    run(-1, |st| {
        let s = fmt_shape(st.t(h)?.shape());
        Ok(st.text_result(s))
    })
}

/// Size of an axis (negative counts from the end); -1 on error.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_dim(h: i32, axis: i32) -> i64 {
    run(-1, |st| {
        let t = st.t(h)?;
        Ok(t.shape()[t.axis(axis as isize)?] as i64)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_ndim(h: i32) -> i32 {
    run(-1, |st| Ok(st.t(h)?.ndim() as i32))
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_numel(h: i32) -> i64 {
    run(-1, |st| Ok(st.t(h)?.numel() as i64))
}

/// NumPy-like text of the values.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_str(h: i32) -> i64 {
    run(-1, |st| {
        let s = st.t(h)?.to_text();
        Ok(st.text_result(s))
    })
}

/// Every value with the shape, as text the `dataframe` package also reads and writes: the
/// shape on the first line (`3, 2`), then one row of the last axis per line, values split by
/// commas, `NaN` for a missing value. Unlike [`qb_ml_str`] nothing is left out, and a value
/// reads back as the same number. The `dfai` module moves numbers between a tensor and a
/// frame this way, since a handle of one library means nothing to the other.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_values_text(h: i32) -> i64 {
    run(-1, |st| {
        let s = values_text(st.t(h)?);
        Ok(st.text_result(s))
    })
}

/// A tensor from the text of [`qb_ml_values_text`].
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_from_values_text(p: *const u8, l: i64) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |st| Ok(st.new_t(parse_values_text(&s)?)))
}

fn values_text(t: &Tensor) -> String {
    let mut out = t.shape().iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
    out.push('\n');
    let row = t.shape().last().copied().unwrap_or(1).max(1);
    for chunk in t.data().chunks(row) {
        // `{}` writes the shortest text that reads back as the same f32
        let line: Vec<String> = chunk.iter().map(|v| if v.is_nan() { "NaN".to_string() } else { format!("{v}") }).collect();
        out.push_str(&line.join(", "));
        out.push('\n');
    }
    out
}

fn parse_values_text(s: &str) -> Result<Tensor> {
    let s = s.trim_start_matches('\u{feff}');
    let (head, rest) = s.split_once('\n').unwrap_or((s, ""));
    let head = head.trim().trim_start_matches(['(', '[']).trim_end_matches([')', ']']);
    let shape: Vec<usize> = head
        .split(',')
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(|d| d.parse::<usize>().map_err(|_| MlError(format!("'{d}' is not a size in the shape line '{head}'"))))
        .collect::<Result<_>>()?;
    let data: Vec<f32> = rest
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|v| !v.is_empty())
        .map(|v| v.parse::<f64>().map(|x| x as f32).map_err(|_| MlError(format!("'{v}' is not a number"))))
        .collect::<Result<_>>()?;
    match checked_numel(&shape) {
        Some(n) if n == data.len() => Tensor::new(&shape, data),
        Some(n) => bail!("the shape ({head}) needs {n} values, the text has {}", data.len()),
        None => bail!("the shape ({head}) is too large"),
    }
}

/// The value of a one-element tensor.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_item(h: i32) -> f64 {
    run(f64::NAN, |st| Ok(st.t(h)?.item()? as f64))
}

/// The value at an index written "1, 2" (negative counts from the end).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_get(h: i32, p: *const u8, l: i64) -> f64 {
    let s = unsafe { text(p, l) };
    run(f64::NAN, |st| Ok(st.t(h)?.get(&parse_shape_signed(&s)?)? as f64))
}

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_set(h: i32, p: *const u8, l: i64, v: f64) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |st| {
        let idx = parse_shape_signed(&s)?;
        st.g.value_mut(slot(h)?)?.set(&idx, v as f32)?;
        Ok(1)
    })
}

/// Value `i` (from 0) in row-major order.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_at(h: i32, i: i64) -> f64 {
    run(f64::NAN, |st| {
        let t = st.t(h)?;
        t.data().get(i.max(0) as usize).filter(|_| i >= 0).map(|&v| v as f64).ok_or_else(|| MlError(format!("position {i} is outside the {} values", t.numel())))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_set_at(h: i32, i: i64, v: f64) -> i32 {
    run(0, |st| {
        let t = st.g.value_mut(slot(h)?)?;
        let n = t.numel();
        match t.data_mut().get_mut(i.max(0) as usize).filter(|_| i >= 0) {
            Some(x) => *x = v as f32,
            None => bail!("position {i} is outside the {n} values"),
        }
        Ok(1)
    })
}

/// Index text with negative parts allowed: "1, -1".
fn parse_shape_signed(s: &str) -> Result<Vec<isize>> {
    s.trim()
        .trim_start_matches(['(', '['])
        .trim_end_matches([')', ']'])
        .split([',', ' ', ';'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| p.parse::<isize>().map_err(|_| MlError(format!("bad index \"{s}\""))))
        .collect()
}

// ------------------------------------------------------------ operations

fn unary_by_name(name: &str, a: f32, b: f32) -> Result<Option<Unary>> {
    Ok(Some(match name {
        "neg" => Unary::Neg,
        "exp" => Unary::Exp,
        "log" => Unary::Log,
        "sqrt" => Unary::Sqrt,
        "abs" => Unary::Abs,
        "tanh" => Unary::Tanh,
        "sigmoid" => Unary::Sigmoid,
        "relu" => Unary::Relu,
        "leaky_relu" | "leakyrelu" => Unary::LeakyRelu(if a == 0.0 { 0.01 } else { a }),
        "elu" => Unary::Elu(if a == 0.0 { 1.0 } else { a }),
        "gelu" => Unary::Gelu,
        "silu" | "swish" => Unary::Silu,
        "softplus" => Unary::Softplus,
        "sin" => Unary::Sin,
        "cos" => Unary::Cos,
        "add" => Unary::AddS(a),
        "mul" => Unary::MulS(a),
        "pow" => Unary::PowS(a),
        "clip" => Unary::Clip(a, b),
        _ => return Ok(None),
    }))
}

/// An elementwise function by name. With gradients: neg exp log sqrt abs tanh
/// sigmoid relu leaky_relu(a) elu(a) gelu silu softplus sin cos add(a) mul(a)
/// pow(a) clip(a, b). Without: floor ceil round sign square_root_safe... see below.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_unary(h: i32, p: *const u8, l: i64, a: f64, b: f64) -> i32 {
    let name = unsafe { text(p, l) }.trim().to_ascii_lowercase();
    run(0, |st| {
        let x = slot(h)?;
        if let Some(u) = unary_by_name(&name, a as f32, b as f32)? {
            return Ok(handle(st.g.unary(x, u)?));
        }
        let v = st.g.value(x)?;
        let t = match name.as_str() {
            "floor" => v.map(f32::floor),
            "ceil" => v.map(f32::ceil),
            "round" => v.map(f32::round),
            "sign" => v.map(|x| if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 }),
            "isnan" => v.map(|x| if x.is_nan() { 1.0 } else { 0.0 }),
            "tan" => v.map(f32::tan),
            "atan" => v.map(f32::atan),
            "log10" => v.map(f32::log10),
            "log2" => v.map(f32::log2),
            "not" => v.map(|x| if x == 0.0 { 1.0 } else { 0.0 }),
            other => bail!("unknown function \"{other}\""),
        };
        Ok(st.new_t(t))
    })
}

/// Two tensors (broadcasting). With gradients: add sub mul div matmul. Without:
/// pow maximum minimum eq ne gt ge lt le (comparisons give 1 or 0).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_binary(a: i32, b: i32, p: *const u8, l: i64) -> i32 {
    let name = unsafe { text(p, l) }.trim().to_ascii_lowercase();
    run(0, |st| binary(st, slot(a)?, slot(b)?, &name))
}

fn binary(st: &mut State, x: usize, y: usize, name: &str) -> Result<i32> {
    let id = match name {
        "add" | "+" => st.g.add(x, y)?,
        "sub" | "-" => st.g.sub(x, y)?,
        "mul" | "*" => st.g.mul(x, y)?,
        "div" | "/" => st.g.div(x, y)?,
        "matmul" | "@" | "dot" => st.g.matmul(x, y)?,
        _ => {
            let (u, v) = (st.g.value(x)?, st.g.value(y)?);
            let bool_op = |f: fn(f32, f32) -> bool| u.zip_with(v, move |p, q| if f(p, q) { 1.0 } else { 0.0 });
            let t = match name {
                "pow" | "^" => u.pow(v)?,
                "maximum" | "max" => u.maximum(v)?,
                "minimum" | "min" => u.minimum(v)?,
                "eq" | "=" => bool_op(|p, q| p == q)?,
                "ne" | "<>" => bool_op(|p, q| p != q)?,
                "gt" | ">" => bool_op(|p, q| p > q)?,
                "ge" | ">=" => bool_op(|p, q| p >= q)?,
                "lt" | "<" => bool_op(|p, q| p < q)?,
                "le" | "<=" => bool_op(|p, q| p <= q)?,
                "and" => bool_op(|p, q| p != 0.0 && q != 0.0)?,
                "or" => bool_op(|p, q| p != 0.0 || q != 0.0)?,
                other => bail!("unknown operation \"{other}\""),
            };
            return Ok(st.new_t(t));
        }
    };
    Ok(handle(id))
}

/// A tensor and a number: the number becomes a one-element tensor.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_scalar_op(h: i32, v: f64, p: *const u8, l: i64, reversed: i32) -> i32 {
    let name = unsafe { text(p, l) }.trim().to_ascii_lowercase();
    run(0, |st| {
        let x = slot(h)?;
        let id = match (name.as_str(), reversed != 0) {
            ("add" | "+", _) => st.g.unary(x, Unary::AddS(v as f32))?,
            ("mul" | "*", _) => st.g.unary(x, Unary::MulS(v as f32))?,
            ("sub" | "-", false) => st.g.unary(x, Unary::AddS(-v as f32))?,
            ("div" | "/", false) => st.g.unary(x, Unary::MulS(1.0 / v as f32))?,
            ("pow" | "^", false) => st.g.unary(x, Unary::PowS(v as f32))?,
            _ => {
                // the number as a one-element tensor; kept in the graph while a
                // result recorded from it may still need it for backward
                let s = st.g.leaf(Tensor::scalar(v as f32), false);
                let (a, b) = if reversed != 0 { (s, x) } else { (x, s) };
                return binary(st, a, b, &name);
            }
        };
        Ok(handle(id))
    })
}

/// Reductions: sum mean max (with gradients), min var std argmax argmin cumsum
/// prod (without). `axis` at or below -1000 = every value.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_reduce(h: i32, p: *const u8, l: i64, axis: i32, keepdim: i32) -> i32 {
    let name = unsafe { text(p, l) }.trim().to_ascii_lowercase();
    run(0, |st| {
        let x = slot(h)?;
        let all = axis <= AXIS_ALL;
        let kd = keepdim != 0;
        match (name.as_str(), all) {
            ("sum", true) => return Ok(handle(st.g.sum(x)?)),
            ("sum", false) => return Ok(handle(st.g.sum_axis(x, axis as isize, kd)?)),
            ("mean", true) => return Ok(handle(st.g.mean(x)?)),
            ("mean", false) => return Ok(handle(st.g.mean_axis(x, axis as isize, kd)?)),
            ("max", false) => return Ok(handle(st.g.max_axis(x, axis as isize, kd)?)),
            _ => {}
        }
        let v = st.g.value(x)?;
        let t = if all {
            Tensor::scalar(match name.as_str() {
                "max" => v.max(),
                "min" => v.min(),
                "var" => v.var(0),
                "std" => v.var(0).sqrt(),
                "argmax" => v.argmax() as f32,
                "argmin" => v.argmin() as f32,
                "prod" => v.data().iter().product(),
                "cumsum" => return Ok({
                    let t = v.flatten().cumsum(0)?;
                    st.new_t(t)
                }),
                other => bail!("unknown reduction \"{other}\""),
            })
        } else {
            let ax = v.axis(axis as isize)?;
            match name.as_str() {
                "min" => v.min_axis(ax, kd)?,
                "var" => v.var_axis(ax, kd, 0)?,
                "std" => v.var_axis(ax, kd, 0)?.map(f32::sqrt),
                "argmax" => v.arg_axis(ax, kd, true)?,
                "argmin" => v.arg_axis(ax, kd, false)?,
                "cumsum" => v.cumsum(ax)?,
                "prod" => {
                    let logs = v.map(|x| x.abs().ln()).sum_axis(ax, kd)?.map(f32::exp);
                    let neg = v.map(|x| if x < 0.0 { 1.0 } else { 0.0 }).sum_axis(ax, kd)?;
                    let zero = v.map(|x| if x == 0.0 { 1.0 } else { 0.0 }).sum_axis(ax, kd)?;
                    let sign = neg.map(|n| if (n as i64) % 2 == 1 { -1.0 } else { 1.0 });
                    logs.mul(&sign)?.zip_with(&zero, |p, z| if z > 0.0 { 0.0 } else { p })?
                }
                other => bail!("unknown reduction \"{other}\""),
            }
        };
        Ok(st.new_t(t))
    })
}

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_reshape(h: i32, p: *const u8, l: i64) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |st| Ok(handle(st.g.reshape(slot(h)?, &parse_shape(&s)?)?)))
}

/// New axis order, e.g. "2, 0, 1".
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_permute(h: i32, p: *const u8, l: i64) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |st| Ok(handle(st.g.permute(slot(h)?, &parse_dims(&s)?)?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_transpose(h: i32, a: i32, b: i32) -> i32 {
    run(0, |st| Ok(handle(st.g.transpose(slot(h)?, a as isize, b as isize)?)))
}

/// `kind`: 0 flatten, 1 squeeze (`axis` <= -1000: every size-1 axis), 2 unsqueeze.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_axes(h: i32, kind: i32, axis: i32) -> i32 {
    run(0, |st| {
        let x = slot(h)?;
        let shape: Vec<isize> = {
            let t = st.g.value(x)?;
            match kind {
                0 => vec![-1],
                1 => t.squeeze(if axis <= AXIS_ALL { None } else { Some(axis as isize) })?.shape().iter().map(|&d| d as isize).collect(),
                2 => t.unsqueeze(axis as isize)?.shape().iter().map(|&d| d as isize).collect(),
                _ => bail!("unknown axis operation {kind}"),
            }
        };
        Ok(handle(st.g.reshape(x, &shape)?))
    })
}

/// Elements `start .. end` (end excluded) of an axis, every `step`th.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_slice(h: i32, axis: i32, start: i64, end: i64, step: i64) -> i32 {
    run(0, |st| Ok(handle(st.g.slice(slot(h)?, axis as isize, start as isize, end as isize, step.max(1) as usize)?)))
}

/// Rows of an axis picked by the whole numbers in tensor `idx`.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_select(h: i32, axis: i32, idx: i32) -> i32 {
    run(0, |st| {
        let ix: Vec<usize> = st.t(idx)?.data().iter().map(|&v| if v < 0.0 { usize::MAX } else { v as usize }).collect();
        Ok(handle(st.g.select(slot(h)?, axis as isize, &ix)?))
    })
}

/// Joins tensors (handles written "1, 2, 3") along an axis; `stack` 1 makes a new axis.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_concat(p: *const u8, l: i64, axis: i32, stack: i32) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |st| {
        let ids: Vec<usize> = parse_dims(&s)?.into_iter().map(|h| slot(h as i32)).collect::<Result<_>>()?;
        if stack != 0 {
            let ups: Vec<usize> = ids.iter().map(|&i| {
                let t = st.g.value(i)?;
                let mut sh: Vec<isize> = t.shape().iter().map(|&d| d as isize).collect();
                let ax = if axis < 0 { axis + sh.len() as i32 + 1 } else { axis };
                if ax < 0 || ax as usize > sh.len() {
                    bail!("axis {axis} is out of range for stack");
                }
                sh.insert(ax as usize, 1);
                st.g.reshape(i, &sh)
            }).collect::<Result<_>>()?;
            let ax = if axis < 0 { axis + st.g.value(ups[0])?.ndim() as i32 } else { axis };
            return Ok(handle(st.g.concat(&ups, ax as isize)?));
        }
        Ok(handle(st.g.concat(&ids, axis as isize)?))
    })
}

/// Softmax (or log-softmax) along an axis.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_softmax(h: i32, axis: i32, log: i32) -> i32 {
    run(0, |st| {
        let x = slot(h)?;
        Ok(handle(if log != 0 { st.g.log_softmax(x, axis as isize)? } else { st.g.softmax(x, axis as isize)? }))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_where(c: i32, a: i32, b: i32) -> i32 {
    run(0, |st| {
        let t = Tensor::where_(st.t(c)?, st.t(a)?, st.t(b)?)?;
        Ok(st.new_t(t))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_one_hot(h: i32, classes: i32) -> i32 {
    run(0, |st| {
        let t = st.t(h)?.one_hot(classes.max(0) as usize)?;
        Ok(st.new_t(t))
    })
}

// ------------------------------------------------------------ autograd

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_requires_grad(h: i32, on: i32) -> i32 {
    run(0, |st| {
        st.g.set_requires_grad(slot(h)?, on != 0)?;
        Ok(1)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_backward(h: i32) -> i32 {
    run(0, |st| {
        st.g.backward(slot(h)?)?;
        Ok(1)
    })
}

/// A new tensor holding the gradient (0 with a message when there is none yet).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_grad(h: i32) -> i32 {
    run(0, |st| {
        let g = st.g.grad(slot(h)?)?.cloned().ok_or_else(|| MlError("this tensor has no gradient yet (call Tensor_Backward first)".into()))?;
        Ok(st.new_t(g))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_zero_grad(h: i32) -> i32 {
    run(0, |st| {
        st.g.set_grad(slot(h)?, None)?;
        Ok(1)
    })
}

/// A loss of predictions against a target tensor: mse, l1, cross_entropy, bce.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_loss(pred: i32, target: i32, p: *const u8, l: i64) -> i32 {
    let name = unsafe { text(p, l) };
    run(0, |st| {
        let loss = Loss::parse(&name)?;
        let t = st.t(target)?.clone();
        Ok(handle(loss.apply(&mut st.g, slot(pred)?, &t)?))
    })
}

// ------------------------------------------------------------ models

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_model_new() -> i32 {
    run(0, |st| Ok(put(&mut st.models, Model::new())))
}

/// A number as BASIC's STR$ writes it: ".5", "1E-04", or with a D exponent ("1D-04").
fn basic_num(s: &str) -> Option<f64> {
    s.trim().replace(['D', 'd'], "e").parse().ok()
}

fn parse_layer(g: &mut Graph, spec: &str) -> Result<Layer> {
    let mut words = spec.split([' ', ',', '\t']).map(str::trim).filter(|w| !w.is_empty());
    let kind = words.next().unwrap_or("").to_ascii_lowercase();
    let mut nums: Vec<f64> = Vec::new();
    let mut named: Vec<(String, f64)> = Vec::new();
    for w in words {
        if let Some((k, v)) = w.split_once('=') {
            let v: f64 = basic_num(v).ok_or_else(|| MlError(format!("layer \"{spec}\": \"{w}\" is not a number")))?;
            named.push((k.to_ascii_lowercase(), v));
        } else {
            nums.push(basic_num(w).ok_or_else(|| MlError(format!("layer \"{spec}\": \"{w}\" is not a number")))?);
        }
    }
    let opt = |k: &str, d: f64| named.iter().find(|(n, _)| n == k).map_or(d, |p| p.1);
    let need = |n: usize, usage: &str| -> Result<()> {
        if nums.len() < n {
            bail!("layer \"{spec}\" needs {usage}");
        }
        Ok(())
    };
    let bias = opt("bias", 1.0) != 0.0;
    let u = |i: usize| nums[i].max(0.0) as usize;
    Ok(match kind.as_str() {
        "linear" | "dense" => {
            need(2, "inputs and outputs: \"linear 784 128\"")?;
            nn::linear(g, u(0), u(1), bias)?
        }
        "conv2d" | "conv" => {
            need(3, "in channels, out channels, kernel: \"conv2d 1 16 3 stride=1 pad=1\"")?;
            let stride = nums.get(3).copied().unwrap_or(opt("stride", 1.0)).max(1.0) as usize;
            let pad = nums.get(4).copied().unwrap_or(opt("pad", opt("padding", 0.0))).max(0.0) as usize;
            nn::conv2d(g, u(0), u(1), u(2), stride, pad, bias)?
        }
        "maxpool" | "maxpool2d" => {
            let k = nums.first().copied().unwrap_or(2.0).max(1.0) as usize;
            Layer::MaxPool2d { k, stride: nums.get(1).copied().unwrap_or(opt("stride", k as f64)).max(1.0) as usize }
        }
        "avgpool" | "avgpool2d" => {
            let k = nums.first().copied().unwrap_or(2.0).max(1.0) as usize;
            Layer::AvgPool2d { k, stride: nums.get(1).copied().unwrap_or(opt("stride", k as f64)).max(1.0) as usize }
        }
        "globalavgpool" | "global_avg_pool" | "gap" => Layer::GlobalAvgPool,
        "flatten" => Layer::Flatten,
        "softmax" => Layer::Softmax,
        "logsoftmax" | "log_softmax" => Layer::LogSoftmax,
        "dropout" => Layer::Dropout(nums.first().copied().unwrap_or(0.5) as f32),
        "batchnorm" | "batchnorm1d" | "batchnorm2d" | "bn" => {
            need(1, "the number of features: \"batchnorm 16\"")?;
            nn::batch_norm(g, u(0))
        }
        "layernorm" => {
            need(1, "the number of features: \"layernorm 64\"")?;
            nn::layer_norm(g, u(0))
        }
        "rnn" | "lstm" | "gru" => {
            need(2, "input size and hidden size: \"lstm 8 32 layers=2 bidirectional=1 dropout=0.1 last=1\"")?;
            let cell = match kind.as_str() {
                "rnn" => nn::rnn::Cell::Rnn { relu: opt("relu", 0.0) != 0.0 },
                "lstm" => nn::rnn::Cell::Lstm,
                _ => nn::rnn::Cell::Gru,
            };
            let layers = nums.get(2).copied().unwrap_or(opt("layers", 1.0)).max(0.0) as usize;
            let rnn = nn::rnn::recurrent(g, cell, u(0), u(1), layers, opt("bidirectional", 0.0) != 0.0, opt("dropout", 0.0) as f32, bias, opt("last", 0.0) != 0.0)?;
            Layer::Recurrent(rnn)
        }
        "laststep" | "last_step" => Layer::LastStep,
        "embedding" => {
            need(2, "count and size: \"embedding 1000 64\"")?;
            nn::embedding(g, u(0), u(1))
        }
        other => match unary_by_name(other, nums.first().copied().unwrap_or(0.0) as f32, 0.0)? {
            Some(a) if !matches!(a, Unary::AddS(_) | Unary::MulS(_) | Unary::PowS(_) | Unary::Clip(..) | Unary::Neg) => Layer::Act(a),
            _ => bail!(
                "unknown layer \"{other}\" (linear, conv2d, maxpool, avgpool, globalavgpool, flatten, dropout, batchnorm, layernorm, embedding, rnn, lstm, gru, laststep, relu, leaky_relu, elu, gelu, silu, sigmoid, tanh, softplus, softmax, logsoftmax)"
            ),
        },
    })
}

/// Adds a layer written like "linear 784 128", "conv2d 1 16 3 pad=1", "relu",
/// "dropout 0.2", "maxpool 2". Returns the layer's number (from 0).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_model_add(m: i32, p: *const u8, l: i64) -> i32 {
    let spec = unsafe { text(p, l) };
    run(-1, |st| {
        st.model(m)?;
        let layer = parse_layer(&mut st.g, &spec)?;
        let model = st.models[(m - 1) as usize].as_mut().expect("checked above");
        model.add(layer);
        Ok(model.layers.len() as i32 - 1)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_model_forward(m: i32, x: i32) -> i32 {
    run(0, |st| {
        let model = st.model(m)?.clone();
        Ok(handle(model.forward(&mut st.g, slot(x)?)?))
    })
}

/// Training mode (dropout on, batch statistics) = 1; evaluation = 0.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_model_train(m: i32, on: i32) -> i32 {
    run(0, |st| {
        st.model(m)?;
        st.models[(m - 1) as usize].as_mut().expect("checked").training = on != 0;
        Ok(1)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_model_summary(m: i32) -> i64 {
    run(-1, |st| {
        let s = st.model(m)?.summary(&st.g);
        Ok(st.text_result(s))
    })
}

/// Number of trainable values.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_model_param_count(m: i32) -> i64 {
    run(-1, |st| Ok(st.model(m)?.param_count(&st.g) as i64))
}

/// The model's own tensor named like "0.weight" (changes to it change the model).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_model_tensor(m: i32, p: *const u8, l: i64) -> i32 {
    let name = unsafe { text(p, l) }.trim().to_string();
    run(0, |st| {
        let model = st.model(m)?;
        let names: Vec<String> = model.state().iter().map(|s| s.0.clone()).collect();
        model
            .state()
            .into_iter()
            .find(|s| s.0 == name)
            .map(|s| handle(s.1))
            .ok_or_else(|| MlError(format!("the model has no tensor \"{name}\" ({})", names.join(", "))))
    })
}

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_model_save(m: i32, p: *const u8, l: i64) -> i32 {
    let path = user_path(&unsafe { text(p, l) });
    run(0, |st| {
        st.model(m)?.save(&st.g, &path)?;
        Ok(1)
    })
}

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_model_load(m: i32, p: *const u8, l: i64) -> i32 {
    let path = user_path(&unsafe { text(p, l) });
    run(0, |st| {
        let model = st.model(m)?.clone();
        model.load(&mut st.g, &path)?;
        Ok(1)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_model_free(m: i32) {
    run((), |st| {
        if let Some(model) = st.models.get_mut((m - 1).max(0) as usize).and_then(Option::take) {
            model.free(&mut st.g);
        }
        Ok(())
    });
    llm::model_freed(m);
}

/// An optimizer for a model's weights: sgd, momentum, nesterov, adam, adamw, rmsprop.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_optimizer(m: i32, p: *const u8, l: i64, lr: f64, weight_decay: f64) -> i32 {
    let kind = unsafe { text(p, l) };
    run(0, |st| {
        let model = st.model(m)?;
        model.check_trainable()?;
        let params = model.params().into_iter().map(|p| p.1).collect();
        let o = Optimizer::new(params, Optimizer::parse_kind(&kind)?, lr as f32, weight_decay as f32);
        Ok(put(&mut st.opts, o))
    })
}

/// An optimizer for tensors of your own (handles written "1, 2"); they are made to require gradients.
///
/// # Safety
/// `hp` readable for `hl` bytes, `p` for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_optimizer_for(hp: *const u8, hl: i64, p: *const u8, l: i64, lr: f64, weight_decay: f64) -> i32 {
    let hs = unsafe { text(hp, hl) };
    let kind = unsafe { text(p, l) };
    run(0, |st| {
        let ids: Vec<usize> = parse_dims(&hs)?.into_iter().map(|h| slot(h as i32)).collect::<Result<_>>()?;
        for &i in &ids {
            st.g.set_requires_grad(i, true)?;
            st.g.set_keep(i, true)?;
        }
        let o = Optimizer::new(ids, Optimizer::parse_kind(&kind)?, lr as f32, weight_decay as f32);
        Ok(put(&mut st.opts, o))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_opt_step(o: i32) -> i32 {
    run(0, |st| {
        let mut opt = st.opt(o)?.clone();
        let r = opt.step(&mut st.g);
        *st.opt(o)? = opt;
        r?;
        Ok(1)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_opt_zero_grad(o: i32) -> i32 {
    run(0, |st| {
        let opt = st.opt(o)?.clone();
        opt.zero_grad(&mut st.g)?;
        Ok(1)
    })
}

/// Sets the learning rate (`lr` >= 0) and returns the one in use.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_opt_lr(o: i32, lr: f64) -> f64 {
    run(f64::NAN, |st| {
        let opt = st.opt(o)?;
        if lr >= 0.0 {
            opt.lr = lr as f32;
        }
        Ok(opt.lr as f64)
    })
}

/// Scales the gradients so their joint length is at most `max`; returns the length before.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_opt_clip(o: i32, max: f64) -> f64 {
    run(f64::NAN, |st| {
        let params = st.opt(o)?.params.clone();
        Ok(nn::clip_grad_norm(&mut st.g, &params, max as f32)? as f64)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_opt_free(o: i32) {
    STATE.with(|s| {
        if let Some(slot) = s.borrow_mut().opts.get_mut((o - 1).max(0) as usize) {
            *slot = None;
        }
    });
}

/// One epoch of training in mini-batches; returns the mean loss (NaN on error).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_train_epoch(m: i32, o: i32, x: i32, y: i32, p: *const u8, l: i64, batch: i32, shuffle: i32) -> f64 {
    let loss = unsafe { text(p, l) };
    run(f64::NAN, |st| {
        let loss = Loss::parse(&loss)?;
        let model = st.model(m)?.clone();
        let (xt, yt) = (st.t(x)?.clone(), st.t(y)?.clone());
        let mut opt = st.opt(o)?.clone();
        let r = nn::train_epoch(&mut st.g, &model, &mut opt, &xt, &yt, loss, batch.max(1) as usize, shuffle != 0);
        *st.opt(o)? = opt;
        Ok(r? as f64)
    })
}

/// The model's outputs for every row (evaluation mode, no recording).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_predict(m: i32, x: i32, batch: i32) -> i32 {
    run(0, |st| {
        let model = st.model(m)?.clone();
        let xt = st.t(x)?.clone();
        let t = nn::predict(&mut st.g, &model, &xt, batch.max(1) as usize)?;
        Ok(st.new_t(t))
    })
}

/// Fraction of rows whose largest output is the target class (or whose single
/// output is above 0 for a 0/1 target).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_accuracy(pred: i32, y: i32) -> f64 {
    run(f64::NAN, |st| Ok(nn::accuracy(st.t(pred)?, st.t(y)?)? as f64))
}

// ------------------------------------------------------------ files

fn ext_of(p: &std::path::Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

/// Saves a tensor by the file's extension: .npy, .csv, .safetensors (named "tensor"),
/// or an image (.png, .bmp, .ppm, .pgm) from [H, W, C] values in 0..1.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_save(h: i32, p: *const u8, l: i64) -> i32 {
    let path = user_path(&unsafe { text(p, l) });
    run(0, |st| {
        let t = st.t(h)?;
        match ext_of(&path).as_str() {
            "npy" => io::save_npy(&path, t)?,
            "csv" | "txt" => io::save_csv(&path, t, &[])?,
            "safetensors" => io::save_safetensors(&path, &[("tensor".to_string(), t)])?,
            _ => vision::save(&path, t)?,
        }
        Ok(1)
    })
}

/// Loads a tensor by the file's extension: .npy, .csv (`header` 1 skips the first row),
/// .safetensors (the tensor named `name`, or the first), MNIST .idx / -ubyte files,
/// or an image (.png, .jpg, .bmp, .ppm, .pgm) as [H, W, C] in 0..1.
///
/// # Safety
/// `p` readable for `l` bytes, `np` for `nl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_load(p: *const u8, l: i64, header: i32, np: *const u8, nl: i64) -> i32 {
    let raw = unsafe { text(p, l) };
    let path = user_path(&raw);
    let name = unsafe { text(np, nl) }.trim().to_string();
    run(0, |st| {
        let lower = raw.to_ascii_lowercase();
        let t = match ext_of(&path).as_str() {
            "npy" => io::load_npy(&path)?,
            "csv" | "txt" | "tsv" => io::load_csv(&path, header != 0, if lower.ends_with(".tsv") { b'\t' } else { b',' })?.0,
            "safetensors" => {
                let all = io::load_safetensors(&path)?;
                let names: Vec<String> = all.iter().map(|a| a.0.clone()).collect();
                match all.into_iter().find(|(n, _)| name.is_empty() || *n == name) {
                    Some((_, t)) => t,
                    None => bail!("{}: no tensor \"{name}\" ({})", path.display(), names.join(", ")),
                }
            }
            "idx" | "idx1-ubyte" | "idx3-ubyte" => vision::load_idx(&path)?,
            _ if lower.ends_with("-ubyte") => vision::load_idx(&path)?,
            _ => vision::load(&path)?,
        };
        Ok(st.new_t(t))
    })
}

/// The names of the tensors in a safetensors file, one per line.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_safetensors_names(p: *const u8, l: i64) -> i64 {
    let path = user_path(&unsafe { text(p, l) });
    run(-1, |st| {
        let all = io::load_safetensors(&path)?;
        let s = all.iter().map(|(n, t)| format!("{n} {}", fmt_shape(t.shape()))).collect::<Vec<_>>().join("\n");
        Ok(st.text_result(s))
    })
}

/// The header row of a CSV file, as "a,b,c".
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_csv_header(p: *const u8, l: i64) -> i64 {
    let path = user_path(&unsafe { text(p, l) });
    run(-1, |st| {
        let names = io::load_csv(&path, true, b',')?.1;
        Ok(st.text_result(names.join(",")))
    })
}

// ------------------------------------------------------------ classic ML

/// Fits a classic model by name; the meaning of `a`..`d` depends on it:
/// linear; ridge(alpha); logistic(lr, epochs, l2); knn(k, classify);
/// kmeans(k, max_iter, n_init); pca(components); naive_bayes;
/// tree(max_depth, min_split, classify); forest(trees, max_depth, max_features, classify);
/// standard_scaler; minmax_scaler(lo, hi).
fn fit_classic(kind: &str, x: &Tensor, y: Option<&Tensor>, a: f64, b: f64, c: f64, d: f64) -> Result<classic::Model> {
    use classic::*;
    let need_y = || y.ok_or_else(|| MlError(format!("{kind} needs targets y")));
    let n = |v: f64| v.max(0.0) as usize;
    let flag = |v: f64| v != 0.0;
    let k = kind.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    Ok(match k.as_str() {
        "linear" | "linear_regression" => Model::LinearRegression(LinearRegression::fit(x, need_y()?)?),
        "ridge" => Model::Ridge(Ridge::fit(x, need_y()?, a as f32)?),
        "logistic" | "logistic_regression" => Model::LogisticRegression(LogisticRegression::fit(x, need_y()?, a as f32, n(b), c as f32)?),
        "knn" | "k_nearest" => Model::Knn(Knn::fit(x, need_y()?, n(a), flag(b))?),
        "kmeans" | "k_means" => Model::KMeans(KMeans::fit(x, n(a), n(b), n(c))?),
        "pca" => Model::Pca(Pca::fit(x, n(a))?),
        "naive_bayes" | "gaussian_nb" | "nb" => Model::GaussianNb(GaussianNb::fit(x, need_y()?)?),
        "tree" | "decision_tree" => Model::DecisionTree(DecisionTree::fit(x, need_y()?, n(a), n(b), flag(c))?),
        "forest" | "random_forest" => Model::RandomForest(RandomForest::fit(x, need_y()?, n(a), n(b), n(c), flag(d))?),
        "standard_scaler" | "standardize" => Model::StandardScaler(StandardScaler::fit(x)?),
        "minmax_scaler" | "minmax" => Model::MinMaxScaler(MinMaxScaler::fit(x, a as f32, b as f32)?),
        other => bail!(
            "unknown model \"{other}\" (linear, ridge, logistic, knn, kmeans, pca, naive_bayes, tree, forest, standard_scaler, minmax_scaler)"
        ),
    })
}

/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_fit(p: *const u8, l: i64, x: i32, y: i32, a: f64, b: f64, c: f64, d: f64) -> i32 {
    let kind = unsafe { text(p, l) };
    run(0, |st| {
        let xt = st.t(x)?.clone();
        let yt = if y > 0 { Some(st.t(y)?.clone()) } else { None };
        let m = fit_classic(&kind, &xt, yt.as_ref(), a, b, c, d)?;
        Ok(put(&mut st.fitted, m))
    })
}

/// `op`: 0 predict, 1 predict_proba, 2 transform, 3 inverse_transform.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_fitted_apply(h: i32, x: i32, op: i32) -> i32 {
    run(0, |st| {
        let m = st.fitted(h)?;
        let xt = st.t(x)?;
        let t = match op {
            0 => m.predict(xt)?,
            1 => m.predict_proba(xt)?,
            2 => m.transform(xt)?,
            3 => m.inverse_transform(xt)?,
            _ => bail!("unknown operation {op}"),
        };
        Ok(st.new_t(t))
    })
}

/// Accuracy for classifiers, R squared for regressors.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_fitted_score(h: i32, x: i32, y: i32) -> f64 {
    run(f64::NAN, |st| Ok(st.fitted(h)?.score(st.t(x)?, st.t(y)?)? as f64))
}

/// A learned value by name ("coef", "centroids", ...); `qb_ml_fitted_info` lists them.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_fitted_param(h: i32, p: *const u8, l: i64) -> i32 {
    let name = unsafe { text(p, l) }.trim().to_string();
    run(0, |st| {
        let params = st.fitted(h)?.params();
        let names: Vec<String> = params.iter().map(|p| p.0.clone()).collect();
        match params.into_iter().find(|p| p.0 == name) {
            Some((_, t)) => Ok(st.new_t(t)),
            None => bail!("no value \"{name}\" ({})", names.join(", ")),
        }
    })
}

/// "Kind: name1, name2, ..." of a fitted model.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_fitted_info(h: i32) -> i64 {
    run(-1, |st| {
        let m = st.fitted(h)?;
        let s = format!("{}: {}", m.kind(), m.params().iter().map(|p| p.0.clone()).collect::<Vec<_>>().join(", "));
        Ok(st.text_result(s))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_fitted_free(h: i32) {
    STATE.with(|s| {
        if let Some(slot) = s.borrow_mut().fitted.get_mut((h - 1).max(0) as usize) {
            *slot = None;
        }
    });
}

/// Splits rows into train and test parts; the four tensors are handles 0..3
/// (x_train, x_test, y_train, y_test).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_split(x: i32, y: i32, test_fraction: f64, shuffle: i32) -> i32 {
    run(0, |st| {
        let (xt, yt) = (st.t(x)?.clone(), st.t(y)?.clone());
        let (a, b, c, d) = classic::train_test_split(&xt, &yt, test_fraction as f32, shuffle != 0)?;
        st.handles = vec![st.new_t(a), st.new_t(b), st.new_t(c), st.new_t(d)];
        Ok(4)
    })
}

/// A score of predictions: accuracy, precision, recall, f1 (add _micro or
/// _weighted; macro otherwise), mse, rmse, mae, r2, log_loss, roc_auc.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_metric(p: *const u8, l: i64, y_true: i32, y_pred: i32) -> f64 {
    let name = unsafe { text(p, l) }.trim().to_ascii_lowercase();
    run(f64::NAN, |st| {
        let (t, pr) = (st.t(y_true)?, st.t(y_pred)?);
        let (base, avg) = match name.split_once('_') {
            Some((b, a)) if matches!(a, "macro" | "micro" | "weighted") => (b.to_string(), a.to_string()),
            _ => (name.clone(), "macro".to_string()),
        };
        let v = match base.as_str() {
            "accuracy" => classic::accuracy(t, pr)?,
            "precision" => classic::precision_recall_f1(t, pr, &avg)?.0,
            "recall" => classic::precision_recall_f1(t, pr, &avg)?.1,
            "f1" => classic::precision_recall_f1(t, pr, &avg)?.2,
            "mse" => classic::mse(t, pr)?,
            "rmse" => classic::rmse(t, pr)?,
            "mae" => classic::mae(t, pr)?,
            "r2" => classic::r2_score(t, pr)?,
            "log_loss" | "logloss" => classic::log_loss(t, pr)?,
            "roc_auc" | "auc" => classic::roc_auc(t, pr)?,
            other => bail!("unknown metric \"{other}\" (accuracy, precision, recall, f1, mse, rmse, mae, r2, log_loss, roc_auc)"),
        };
        Ok(v as f64)
    })
}

/// Rows = true class, columns = predicted class.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_confusion(y_true: i32, y_pred: i32, classes: i32) -> i32 {
    run(0, |st| {
        let t = classic::confusion_matrix(st.t(y_true)?, st.t(y_pred)?, classes.max(0) as usize)?;
        Ok(st.new_t(t))
    })
}

/// k-fold cross validation of a model kind (as [`qb_ml_fit`]); returns the mean
/// score and leaves every fold's score in the result text ("0.9,0.85,...").
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_cross_val(p: *const u8, l: i64, x: i32, y: i32, folds: i32, a: f64, b: f64, c: f64, d: f64) -> f64 {
    let kind = unsafe { text(p, l) };
    run(f64::NAN, |st| {
        let (xt, yt) = (st.t(x)?.clone(), st.t(y)?.clone());
        let scores = classic::cross_val_score(|xa, ya| fit_classic(&kind, xa, Some(ya), a, b, c, d), &xt, &yt, folds.max(2) as usize)?;
        let mean = scores.iter().map(|&s| s as f64).sum::<f64>() / scores.len().max(1) as f64;
        st.text_result(scores.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(","));
        Ok(mean)
    })
}

// ------------------------------------------------------------ vision

/// A number the last call counted (connected components); see [`qb_ml_vision`].
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_count() -> i64 {
    STATE.with(|s| s.borrow().count)
}

fn floats(s: &str) -> Result<Vec<f32>> {
    s.split([',', ' ', ';']).map(str::trim).filter(|p| !p.is_empty()).map(|p| p.parse::<f32>().map_err(|_| MlError(format!("\"{p}\" is not a number")))).collect()
}

fn color(s: &str) -> Result<([f32; 3], usize)> {
    let v = floats(s)?;
    if v.len() < 3 {
        bail!("a color is \"r, g, b\" in 0..1 (and optionally a thickness), got \"{s}\"");
    }
    Ok(([v[0], v[1], v[2]], v.get(3).copied().unwrap_or(1.0).max(1.0) as usize))
}

/// An image operation by name on an [H, W, C] image in 0..1. Numbers `a`..`e`
/// and `txt` depend on the operation (see `compiler/stdlib/vision.bas`).
///
/// # Safety
/// `p` readable for `l` bytes, `tp` for `tl` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_vision(h: i32, p: *const u8, l: i64, a: f64, b: f64, c: f64, d: f64, e: f64, tp: *const u8, tl: i64) -> i32 {
    let op = unsafe { text(p, l) }.trim().to_ascii_lowercase();
    let txt = unsafe { text(tp, tl) };
    run(0, |st| {
        use vision as v;
        let n = |x: f64| x.max(0.0) as usize;
        let i = |x: f64| x as isize;
        let f = |x: f64| x as f32;
        let img = st.t(h)?.clone();
        let out = match op.as_str() {
            "gray" | "grayscale" => v::grayscale(&img)?,
            "rgb" => v::to_rgb(&img)?,
            "hsv" => v::rgb_to_hsv(&img)?,
            "from_hsv" => v::hsv_to_rgb(&img)?,
            "brightness" => v::adjust_brightness(&img, f(a))?,
            "contrast" => v::adjust_contrast(&img, f(a))?,
            "invert" => v::invert(&img)?,
            "resize" => v::resize(&img, n(a), n(b), v::Interp::parse(if txt.trim().is_empty() { "bilinear" } else { txt.trim() })?)?,
            "crop" => v::crop(&img, n(a), n(b), n(c), n(d))?,
            "center_crop" => v::center_crop(&img, n(a), n(b))?,
            "pad" => v::pad(&img, n(a), n(b), n(c), n(d), f(e))?,
            "flip_h" | "flip_horizontal" => v::flip_horizontal(&img)?,
            "flip_v" | "flip_vertical" => v::flip_vertical(&img)?,
            "rotate90" => v::rotate90(&img, a as i32)?,
            "rotate" => v::rotate(&img, f(a), f(b))?,
            "filter" | "filter2d" => {
                let k = st.t(a as i32)?.clone();
                v::filter2d(&img, &k)?
            }
            "blur" | "gaussian_blur" => v::gaussian_blur(&img, f(a))?,
            "box_blur" => v::box_blur(&img, n(a))?,
            "median" | "median_blur" => v::median_blur(&img, n(a))?,
            "sharpen" => v::sharpen(&img, f(a))?,
            "sobel" => v::sobel(&img)?,
            "sobel_xy" => {
                let (gx, gy) = v::sobel_xy(&img)?;
                let hx = st.new_t(gx);
                let hy = st.new_t(gy);
                st.handles = vec![hx, hy];
                return Ok(hx);
            }
            "laplacian" => v::laplacian(&img)?,
            "canny" => v::canny(&img, f(a), f(b))?,
            "threshold" => v::threshold(&img, f(a))?,
            "otsu" => {
                let t = v::otsu_threshold(&img)?;
                v::threshold(&img, t)?
            }
            "adaptive_threshold" => v::adaptive_threshold(&img, n(a), f(b))?,
            "erode" => v::erode(&img, n(a))?,
            "dilate" => v::dilate(&img, n(a))?,
            "opening" => v::opening(&img, n(a))?,
            "closing" => v::closing(&img, n(a))?,
            "components" | "connected_components" => {
                let (labels, count) = v::connected_components(&img)?;
                st.count = count as i64;
                labels
            }
            "histogram" => v::histogram(&img, n(a).max(1))?,
            "equalize" | "equalize_hist" => v::equalize_hist(&img)?,
            "normalize" => {
                let (m, s) = txt.split_once(['|', '/']).ok_or_else(|| MlError("normalize needs \"means | stds\", e.g. \"0.485,0.456,0.406 | 0.229,0.224,0.225\"".into()))?;
                v::normalize(&img, &floats(m)?, &floats(s)?)?
            }
            "integral" => v::integral_image(&img)?,
            "draw_rect" | "rect" => {
                let (col, thick) = color(&txt)?;
                v::draw_rect(&img, i(a), i(b), n(c), n(d), col, thick)?
            }
            "draw_line" | "line" => v::draw_line(&img, i(a), i(b), i(c), i(d), color(&txt)?.0)?,
            "random_flip" => v::random_flip(&img, f(a))?,
            "random_crop" => v::random_crop(&img, n(a), n(b), n(c))?,
            "random_rotate" => v::random_rotate(&img, f(a))?,
            "color_jitter" => v::color_jitter(&img, f(a), f(b))?,
            "chw" | "to_chw" => v::to_chw(&img)?,
            "hwc" | "to_hwc" => v::to_hwc(&img)?,
            other => bail!("unknown image operation \"{other}\""),
        };
        Ok(st.new_t(out))
    })
}

/// The Otsu threshold of a gray image.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_otsu(h: i32) -> f64 {
    run(f64::NAN, |st| Ok(vision::otsu_threshold(st.t(h)?)? as f64))
}

/// [H, W, C] images (handles "1, 2, 3") of one size as an [N, C, H, W] batch.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_batch(p: *const u8, l: i64) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |st| {
        let hs = parse_dims(&s)?;
        let imgs: Vec<Tensor> = hs.iter().map(|&h| st.t(h as i32).cloned()).collect::<Result<_>>()?;
        let refs: Vec<&Tensor> = imgs.iter().collect();
        let t = vision::batch(&refs)?;
        Ok(st.new_t(t))
    })
}

/// Writes an image as `_RGB32` pixels (`&HAARRGGBB`) to `dst`, `cap` pixels at most;
/// returns the pixel count.
///
/// # Safety
/// `dst` writable for `cap * 4` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_to_rgba32(h: i32, dst: *mut u8, cap: i64) -> i64 {
    run(-1, |st| {
        let px = vision::to_rgba32(st.t(h)?)?;
        let n = px.len().min(cap.max(0) as usize);
        let bytes: Vec<u8> = px[..n].iter().flat_map(|p| p.to_le_bytes()).collect();
        copy_out(&bytes, dst, bytes.len() as i64);
        Ok(n as i64)
    })
}

/// An [H, W, 3] (or 4 with `alpha`) image from `w` x `h` `_RGB32` pixels at `src`.
///
/// # Safety
/// `src` readable for `w * h * 4` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_from_rgba32(src: *const u8, w: i32, h: i32, alpha: i32) -> i32 {
    let (w, hh) = (w.max(0) as usize, h.max(0) as usize);
    // SAFETY: caller contract.
    let raw = unsafe { bytes(src, (w * hh * 4) as i64) };
    run(0, |st| {
        if raw.len() != w * hh * 4 {
            bail!("no pixels given");
        }
        let px: Vec<u32> = raw.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
        let t = vision::from_rgba32(&px, w, hh, alpha != 0)?;
        Ok(st.new_t(t))
    })
}

/// Loads a dataset: "folder" (one subfolder per class, images resized to h x w),
/// "cifar10" (a binary batch file) or "idx" (an images file; labels separately).
/// Handles 0 and 1 are the images and the labels; the result text is the class
/// names, one per line.
///
/// # Safety
/// `kp` readable for `kl` bytes, `p` for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_dataset(kp: *const u8, kl: i64, p: *const u8, l: i64, h: i32, w: i32) -> i32 {
    let kind = unsafe { text(kp, kl) }.trim().to_ascii_lowercase();
    let path = user_path(&unsafe { text(p, l) });
    run(0, |st| {
        let (x, y, names) = match kind.as_str() {
            "folder" | "imagefolder" => vision::load_folder(&path, h.max(1) as usize, w.max(1) as usize)?,
            "cifar10" | "cifar" => {
                let (x, y) = vision::load_cifar10(&path)?;
                let names = ["airplane", "automobile", "bird", "cat", "deer", "dog", "frog", "horse", "ship", "truck"];
                (x, y, names.iter().map(|s| s.to_string()).collect())
            }
            other => bail!("unknown dataset kind \"{other}\" (folder, cifar10)"),
        };
        st.text_result(names.join("\n"));
        let hx = st.new_t(x);
        let hy = st.new_t(y);
        st.handles = vec![hx, hy];
        Ok(2)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Program-given sizes whose product does not fit a `usize` are errors, not a tensor
    /// whose shape claims more values than it holds.
    #[test]
    fn shapes_that_overflow_are_errors() {
        let s = "4611686018427387907, 4";
        for kind in 0..5 {
            assert_eq!(unsafe { qb_ml_make(kind, s.as_ptr(), s.len() as i64, 0.0) }, 0, "kind {kind}");
        }
        assert_eq!(unsafe { qb_ml_randint(0, 9, s.as_ptr(), s.len() as i64) }, 0);
        assert_eq!(qb_ml_range(2, 8589934592.0, 0.0, 0.0), 0);
        assert!(qb_ml_error_len() > 0);
    }

    fn result() -> String {
        let n = qb_ml_result_len();
        let mut buf = vec![0u8; n as usize];
        unsafe { qb_ml_result_copy(buf.as_mut_ptr(), n) };
        String::from_utf8(buf).unwrap()
    }

    /// The values text keeps every value and the shape, and reads back to the same tensor.
    #[test]
    fn values_text_round_trip() {
        let lit = "[[1, 2.5, -0.1], [0, 4, 6]]";
        let t = unsafe { qb_ml_tensor(lit.as_ptr(), lit.len() as i64) };
        assert!(qb_ml_values_text(t) > 0);
        let s = result();
        assert_eq!(s, "2, 3\n1, 2.5, -0.1\n0, 4, 6\n");
        let back = unsafe { qb_ml_from_values_text(s.as_ptr(), s.len() as i64) };
        assert!(back > 0);
        STATE.with(|st| {
            let st = st.borrow();
            assert_eq!(st.t(back).unwrap().shape(), [2, 3]);
            assert_eq!(st.t(back).unwrap().data(), st.t(t).unwrap().data());
        });
        // more values than qb_ml_str shows, and NaN, survive
        let big = format!("1500\n{}NaN\n", "1, ".repeat(1499));
        let b = unsafe { qb_ml_from_values_text(big.as_ptr(), big.len() as i64) };
        assert!(b > 0);
        assert!(qb_ml_values_text(b) > 0);
        assert_eq!(result().matches(", ").count(), 1499);
        assert!(result().ends_with("NaN\n"));
        let bad = "2, 2\n1, 2, 3\n";
        assert_eq!(unsafe { qb_ml_from_values_text(bad.as_ptr(), bad.len() as i64) }, 0);
        assert!(qb_ml_error_len() > 0);
    }
}
