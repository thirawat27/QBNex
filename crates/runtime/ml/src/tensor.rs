//! N-dimensional `f32` arrays (row-major, contiguous), like NumPy's `ndarray`.
//!
//! A tensor of shape `[]` is a scalar. Binary operations broadcast the way
//! NumPy does: shapes are aligned on the right and a size of 1 stretches.
//! Axes may be negative (`-1` is the last one).
//!
//! A tensor lives on the CPU or on the GPU ([`Tensor::to_device`]). Its values
//! are kept in up to two copies, each made when first needed: a host copy
//! (what [`Tensor::data`] returns; for a GPU tensor it is read back once and
//! kept) and a GPU buffer (uploaded once when a GPU kernel needs it).
//! [`Tensor::data_mut`] makes the host copy the only one. An operation runs on
//! the GPU when one of its inputs is placed there and it has a kernel; its
//! result is then a GPU tensor. Operations without a kernel read the values
//! back and run on the CPU.

use std::sync::{Arc, OnceLock};

use crate::autograd::Unary;
use crate::backend::Device;
use crate::gpu::{self, Buf, kernels as k};
use crate::{MlError, Result, bail, rng};

pub struct Tensor {
    shape: Vec<usize>,
    /// Shared between clones and reshapes; copied when one of them changes it.
    host: OnceLock<Arc<Vec<f32>>>,
    dev: OnceLock<Arc<Buf>>,
    /// Placed on the GPU: operations on it run there.
    gpu: bool,
}

impl Clone for Tensor {
    fn clone(&self) -> Self {
        let host = OnceLock::new();
        if let Some(h) = self.host.get() {
            let _ = host.set(h.clone());
        }
        let dev = OnceLock::new();
        if let Some(d) = self.dev.get() {
            let _ = dev.set(d.clone());
        }
        Tensor { shape: self.shape.clone(), host, dev, gpu: self.gpu }
    }
}

impl Drop for Tensor {
    fn drop(&mut self) {
        // large values go back to the pool for the next tensor of their size
        if let Some(h) = self.host.take()
            && let Ok(v) = Arc::try_unwrap(h)
        {
            crate::pool::give(v);
        }
    }
}

impl std::fmt::Debug for Tensor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tensor").field("shape", &self.shape).field("device", &self.device()).field("data", &self.data()).finish()
    }
}

impl PartialEq for Tensor {
    fn eq(&self, other: &Self) -> bool {
        self.shape == other.shape && self.data() == other.data()
    }
}

/// Row-major strides of `shape`.
pub fn strides(shape: &[usize]) -> Vec<usize> {
    let mut s = vec![1; shape.len()];
    for i in (0..shape.len().saturating_sub(1)).rev() {
        s[i] = s[i + 1] * shape[i + 1];
    }
    s
}

pub fn numel(shape: &[usize]) -> usize {
    shape.iter().product()
}

/// [`numel`] of a shape that comes from outside (a file, a program): `None`
/// when the product does not fit a `usize`.
pub fn checked_numel(shape: &[usize]) -> Option<usize> {
    shape.iter().try_fold(1usize, |n, &d| n.checked_mul(d))
}

/// The shape two shapes broadcast to.
pub fn broadcast_shape(a: &[usize], b: &[usize]) -> Result<Vec<usize>> {
    let n = a.len().max(b.len());
    let mut out = vec![0; n];
    for i in 0..n {
        let da = if i + a.len() >= n { a[i + a.len() - n] } else { 1 };
        let db = if i + b.len() >= n { b[i + b.len() - n] } else { 1 };
        out[i] = if da == db {
            da
        } else if da == 1 {
            db
        } else if db == 1 {
            da
        } else {
            bail!("shapes {} and {} do not broadcast", fmt_shape(a), fmt_shape(b));
        };
    }
    Ok(out)
}

/// `(2, 3)` style text of a shape.
pub fn fmt_shape(s: &[usize]) -> String {
    let parts: Vec<String> = s.iter().map(|d| d.to_string()).collect();
    if s.len() == 1 { format!("({},)", parts[0]) } else { format!("({})", parts.join(", ")) }
}

/// Reads a shape written as `"2,3"`, `"(2, 3)"`, `"2x3"` or `"2 3"`; `-1` is allowed
/// (one size inferred by [`Tensor::reshape`]). An empty text is a scalar shape.
pub fn parse_shape(text: &str) -> Result<Vec<isize>> {
    let t = text.trim().trim_start_matches(['(', '[']).trim_end_matches([')', ']']);
    let mut out = Vec::new();
    for part in t.split([',', 'x', 'X', ' ', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        match part.parse::<isize>() {
            Ok(v) if v >= -1 => out.push(v),
            _ => bail!("bad shape \"{text}\": \"{part}\" is not a size"),
        }
    }
    Ok(out)
}

/// A shape with no `-1`.
pub fn parse_dims(text: &str) -> Result<Vec<usize>> {
    parse_shape(text)?
        .into_iter()
        .map(|d| if d < 0 { Err(MlError(format!("bad shape \"{text}\": -1 is not allowed here"))) } else { Ok(d as usize) })
        .collect()
}

/// Splits `n` into the parts before, at and after `axis` of `shape`.
pub(crate) fn split_axis(shape: &[usize], axis: usize) -> (usize, usize, usize) {
    (numel(&shape[..axis]), shape[axis], numel(&shape[axis + 1..]))
}

/// Joins neighbouring axes that a strided read walks as one (and drops axes of
/// size 1): `(shape, strides)` of the same walk with as few axes as possible.
fn collapse(shape: &[usize], st: &[usize]) -> (Vec<usize>, Vec<usize>) {
    let mut ds: Vec<usize> = Vec::new();
    let mut ss: Vec<usize> = Vec::new();
    for (&d, &s) in shape.iter().zip(st) {
        if d == 1 {
            continue;
        }
        match (ds.last_mut(), ss.last()) {
            (Some(ld), Some(&ls)) if ls == s * d => {
                *ld *= d;
                *ss.last_mut().expect("same length") = s;
            }
            _ => {
                ds.push(d);
                ss.push(s);
            }
        }
    }
    (ds, ss)
}

/// Broadcast strides of `s` within an `n`-axis result (0 where it stretches).
fn broadcast_strides(s: &[usize], n: usize) -> Vec<usize> {
    let st = strides(s);
    (0..n)
        .map(|i| {
            if i + s.len() < n {
                0
            } else {
                let k = i + s.len() - n;
                if s[k] == 1 { 0 } else { st[k] }
            }
        })
        .collect()
}

/// Binary operations with a GPU kernel (the code is the kernel's).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Bin {
    Add = 0,
    Sub = 1,
    Mul = 2,
    Div = 3,
    Pow = 4,
    Max = 5,
    Min = 6,
    Eq = 7,
}

impl Bin {
    fn apply(self, a: f32, b: f32) -> f32 {
        match self {
            Bin::Add => a + b,
            Bin::Sub => a - b,
            Bin::Mul => a * b,
            Bin::Div => a / b,
            Bin::Pow => a.powf(b),
            Bin::Max => a.max(b),
            Bin::Min => a.min(b),
            Bin::Eq => {
                if a == b {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }
}

/// The value dropout keeps or zeroes at position `i` for `seed`: a counter-based
/// draw, so the CPU and the GPU make the same mask.
fn dropout_draw(i: u32, seed: u64) -> f32 {
    fn hash(x: u32) -> u32 {
        let mut v = x;
        v ^= v >> 16;
        v = v.wrapping_mul(0x7feb_352d);
        v ^= v >> 15;
        v = v.wrapping_mul(0x846c_a68b);
        v ^= v >> 16;
        v
    }
    let h = hash(hash(i ^ seed as u32).wrapping_add((seed >> 32) as u32));
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

impl Tensor {
    // ------------------------------------------------------------------ making

    fn cpu(shape: Vec<usize>, data: Vec<f32>) -> Tensor {
        let host = OnceLock::new();
        let _ = host.set(Arc::new(data));
        Tensor { shape, host, dev: OnceLock::new(), gpu: false }
    }

    /// A GPU tensor holding `b`.
    pub(crate) fn from_buf(shape: &[usize], b: Arc<Buf>) -> Tensor {
        let dev = OnceLock::new();
        let _ = dev.set(b);
        Tensor { shape: shape.to_vec(), host: OnceLock::new(), dev, gpu: true }
    }

    pub fn new(shape: &[usize], data: Vec<f32>) -> Result<Tensor> {
        let Some(n) = checked_numel(shape) else { bail!("shape {} is too large", fmt_shape(shape)) };
        if n != data.len() {
            bail!("shape {} needs {n} values, got {}", fmt_shape(shape), data.len());
        }
        Ok(Tensor::cpu(shape.to_vec(), data))
    }

    pub fn scalar(v: f32) -> Tensor {
        Tensor::cpu(vec![], vec![v])
    }

    pub fn from_vec(data: Vec<f32>) -> Tensor {
        Tensor::cpu(vec![data.len()], data)
    }

    pub fn full(shape: &[usize], v: f32) -> Tensor {
        let mut data = crate::pool::dirty(numel(shape));
        data.fill(v);
        Tensor::cpu(shape.to_vec(), data)
    }

    /// [`Tensor::full`] made directly on the GPU when `on_gpu` (and there is one).
    pub fn full_on(shape: &[usize], v: f32, on_gpu: bool) -> Tensor {
        let n = numel(shape);
        if on_gpu && n > 0 && n <= gpu::max_elems() && gpu::available() {
            return Tensor::from_buf(shape, k::fill(n, v));
        }
        Tensor::full(shape, v)
    }

    pub fn zeros(shape: &[usize]) -> Tensor {
        Tensor::full(shape, 0.0)
    }

    pub fn ones(shape: &[usize]) -> Tensor {
        Tensor::full(shape, 1.0)
    }

    /// `start, start + step, ...` below `stop` (above it for a negative step).
    pub fn arange(start: f32, stop: f32, step: f32) -> Result<Tensor> {
        if step == 0.0 || !step.is_finite() {
            bail!("arange step must not be 0");
        }
        let n = ((stop - start) / step).ceil().max(0.0) as usize;
        if n > 1 << 30 {
            bail!("arange would make {n} values");
        }
        Ok(Tensor::from_vec((0..n).map(|i| start + step * i as f32).collect()))
    }

    /// `n` evenly spaced values from `start` to `stop`, both included.
    pub fn linspace(start: f32, stop: f32, n: usize) -> Tensor {
        if n == 1 {
            return Tensor::from_vec(vec![start]);
        }
        let d = (stop - start) / (n.max(2) - 1) as f32;
        Tensor::from_vec((0..n).map(|i| start + d * i as f32).collect())
    }

    /// The `n` x `n` identity matrix.
    pub fn eye(n: usize) -> Tensor {
        let mut t = Tensor::zeros(&[n, n]);
        let d = t.data_mut();
        for i in 0..n {
            d[i * n + i] = 1.0;
        }
        t
    }

    /// Uniform values in [0, 1).
    pub fn rand(shape: &[usize]) -> Tensor {
        let data = rng::with(|r| (0..numel(shape)).map(|_| r.uniform()).collect());
        Tensor::cpu(shape.to_vec(), data)
    }

    /// Standard normal values.
    pub fn randn(shape: &[usize]) -> Tensor {
        let data = rng::with(|r| (0..numel(shape)).map(|_| r.normal()).collect());
        Tensor::cpu(shape.to_vec(), data)
    }

    /// Whole numbers in [low, high).
    pub fn randint(low: i64, high: i64, shape: &[usize]) -> Result<Tensor> {
        if high <= low {
            bail!("randint needs high > low");
        }
        let Some(n) = checked_numel(shape) else { bail!("shape {} is too large", fmt_shape(shape)) };
        let span = high.abs_diff(low) as usize;
        let data = rng::with(|r| (0..n).map(|_| low.wrapping_add_unsigned(r.below(span) as u64) as f32).collect());
        Ok(Tensor::cpu(shape.to_vec(), data))
    }

    /// A random order of `0 .. n`.
    pub fn randperm(n: usize) -> Tensor {
        let mut idx: Vec<usize> = (0..n).collect();
        rng::with(|r| r.shuffle(&mut idx));
        Tensor::from_vec(idx.into_iter().map(|i| i as f32).collect())
    }

    /// An inverted-dropout mask: `1 / (1 - p)` where kept, 0 for a fraction `p`.
    /// One number is drawn from this thread's generator (so `Tensor_Seed`
    /// repeats it) and every position's draw comes from it and the position,
    /// the same on the CPU and on the GPU (`on_gpu`).
    pub fn dropout_mask(shape: &[usize], p: f32, on_gpu: bool) -> Tensor {
        let seed = rng::with(|r| r.next_u64());
        let keep = 1.0 / (1.0 - p);
        let n = numel(shape);
        if on_gpu && n > 0 && n <= gpu::max_elems() && gpu::available() {
            return Tensor::from_buf(shape, k::dropout(n, seed, p, keep));
        }
        let data = (0..n).map(|i| if dropout_draw(i as u32, seed) >= p { keep } else { 0.0 }).collect();
        Tensor::cpu(shape.to_vec(), data)
    }

    /// Reads a literal: `"[[1, 2], [3, 4]]"` (nested brackets give the shape),
    /// `"1, 2; 3, 4"` (rows split by `;`) or `"1 2 3"`.
    pub fn parse(text: &str) -> Result<Tensor> {
        let t = text.trim();
        if t.starts_with('[') {
            let mut shape: Vec<Option<usize>> = Vec::new();
            let mut counts: Vec<usize> = Vec::new();
            let mut data = Vec::new();
            let mut depth = 0usize;
            let mut num = String::new();
            let flush = |num: &mut String, data: &mut Vec<f32>, counts: &mut Vec<usize>| -> Result<()> {
                let s = num.trim();
                if !s.is_empty() {
                    data.push(parse_num(s)?);
                    if let Some(c) = counts.last_mut() {
                        *c += 1;
                    }
                }
                num.clear();
                Ok(())
            };
            for ch in t.chars() {
                match ch {
                    '[' => {
                        if let Some(c) = counts.last_mut() {
                            *c += 1;
                        }
                        depth += 1;
                        counts.push(0);
                    }
                    ']' => {
                        flush(&mut num, &mut data, &mut counts)?;
                        if depth == 0 {
                            bail!("unbalanced ] in tensor literal");
                        }
                        let n = counts.pop().unwrap_or(0);
                        let level = depth - 1;
                        if shape.len() <= level {
                            shape.resize(level + 1, None);
                        }
                        match shape[level] {
                            None => shape[level] = Some(n),
                            Some(m) if m != n => bail!("ragged tensor literal: rows of {m} and {n} values"),
                            Some(_) => {}
                        }
                        depth -= 1;
                    }
                    ',' => flush(&mut num, &mut data, &mut counts)?,
                    c if c.is_whitespace() => {
                        if !num.trim().is_empty() {
                            flush(&mut num, &mut data, &mut counts)?;
                        }
                    }
                    c => num.push(c),
                }
            }
            if depth != 0 {
                bail!("unbalanced [ in tensor literal");
            }
            let shape: Vec<usize> = shape.into_iter().map(|d| d.unwrap_or(0)).collect();
            return Tensor::new(&shape, data).map_err(|_| MlError("ragged tensor literal".into()));
        }
        let rows: Vec<&str> = t.split(';').map(str::trim).filter(|r| !r.is_empty()).collect();
        let mut data = Vec::new();
        let mut width = None;
        for r in &rows {
            let vals: Vec<f32> =
                r.split([',', ' ', '\t']).map(str::trim).filter(|s| !s.is_empty()).map(parse_num).collect::<Result<_>>()?;
            if *width.get_or_insert(vals.len()) != vals.len() {
                bail!("rows of a tensor literal must have the same length");
            }
            data.extend(vals);
        }
        if rows.len() > 1 {
            let w = width.unwrap_or(0);
            Tensor::new(&[rows.len(), w], data)
        } else {
            Ok(Tensor::from_vec(data))
        }
    }

    // ---------------------------------------------------------------- devices

    /// Where the tensor lives: [`Device::Gpu`] or [`Device::Cpu`].
    pub fn device(&self) -> Device {
        if self.gpu { Device::Gpu } else { Device::Cpu }
    }

    pub fn is_gpu(&self) -> bool {
        self.gpu
    }

    /// The same values on `d` (like PyTorch's `.to(device)`). `Gpu` without a
    /// GPU, and `Auto`, give a CPU tensor. Small tensors moved to the GPU keep
    /// their host copy (index lists and targets are read on both sides).
    pub fn to_device(&self, d: Device) -> Tensor {
        match d {
            Device::Gpu if gpu::available() => {
                if self.gpu {
                    return self.clone();
                }
                let mut t = self.clone();
                t.gpu = true;
                if t.numel() > 0 && t.numel() <= gpu::max_elems() {
                    let _ = t.buf();
                    if t.numel() > 1 << 16 {
                        t.host = OnceLock::new();
                    }
                }
                t
            }
            _ => {
                if !self.gpu && self.host.get().is_some() {
                    return self.clone();
                }
                Tensor::cpu(self.shape.clone(), self.data().to_vec())
            }
        }
    }

    /// [`Tensor::to_device`] that hands the tensor back untouched (no copy)
    /// when it is already on `d`.
    pub fn into_device(self, d: Device) -> Tensor {
        let want_gpu = d == Device::Gpu && gpu::available();
        if want_gpu == self.gpu && (self.gpu || self.host.get().is_some()) {
            return self;
        }
        self.to_device(d)
    }

    /// Placed on the GPU without copying anything yet (the first GPU kernel
    /// that reads it uploads it).
    pub(crate) fn placed_on_gpu(mut self) -> Tensor {
        if gpu::available() {
            self.gpu = true;
        }
        self
    }

    /// The GPU copy, uploaded on first use.
    pub(crate) fn buf(&self) -> &Arc<Buf> {
        self.dev.get_or_init(|| gpu::upload(self.host.get().expect("a tensor holds its values on the CPU or the GPU").as_slice()))
    }

    /// Whether the tensor lives on the GPU in exactly the buffer `b`.
    pub(crate) fn is_view_of(&self, b: &Arc<Buf>) -> bool {
        self.gpu && self.dev.get().is_some_and(|d| Arc::ptr_eq(d, b))
    }

    /// Whether an operation on `ts` runs on the GPU: one of them is placed there
    /// and every one is non-empty and fits in a GPU buffer.
    pub(crate) fn gpu_ok(ts: &[&Tensor]) -> bool {
        ts.iter().any(|t| t.gpu) && ts.iter().all(|t| t.numel() > 0 && t.numel() <= gpu::max_elems())
    }

    /// Whether a GPU result of `n` values fits.
    fn fits(n: usize) -> bool {
        n > 0 && n <= gpu::max_elems()
    }

    /// The same storage under another shape (no copy on the GPU).
    fn share(&self, shape: Vec<usize>) -> Tensor {
        if let Some(d) = self.dev.get() {
            let dev = OnceLock::new();
            let _ = dev.set(d.clone());
            let host = OnceLock::new();
            if !self.gpu
                && let Some(h) = self.host.get()
            {
                let _ = host.set(h.clone());
            }
            return Tensor { shape, host, dev, gpu: self.gpu };
        }
        self.data();
        let host = OnceLock::new();
        let _ = host.set(self.host.get().expect("filled by data()").clone());
        Tensor { shape, host, dev: OnceLock::new(), gpu: self.gpu }
    }

    // ---------------------------------------------------------------- reading

    pub fn shape(&self) -> &[usize] {
        &self.shape
    }

    /// The values (read back from the GPU once, when the tensor lives there).
    pub fn data(&self) -> &[f32] {
        self.host.get_or_init(|| Arc::new(gpu::download(self.dev.get().expect("a tensor holds its values on the CPU or the GPU"))))
    }

    /// The values to change in place; the host copy becomes the only one (a
    /// GPU tensor uploads it again when a kernel next needs it).
    pub fn data_mut(&mut self) -> &mut [f32] {
        self.data();
        self.dev = OnceLock::new();
        Arc::make_mut(self.host.get_mut().expect("filled by data()")).as_mut_slice()
    }

    pub fn into_data(self) -> Vec<f32> {
        self.data();
        let mut t = self;
        Arc::unwrap_or_clone(t.host.take().expect("filled by data()"))
    }

    pub fn numel(&self) -> usize {
        numel(&self.shape)
    }

    pub fn ndim(&self) -> usize {
        self.shape.len()
    }

    /// The value of a one-element tensor.
    pub fn item(&self) -> Result<f32> {
        if self.numel() != 1 {
            bail!("item needs one value, the tensor has {} (shape {})", self.numel(), fmt_shape(&self.shape));
        }
        Ok(self.data()[0])
    }

    /// An axis number; negative counts from the end.
    pub fn axis(&self, a: isize) -> Result<usize> {
        let n = self.shape.len() as isize;
        let ax = if a < 0 { a + n } else { a };
        if ax < 0 || ax >= n.max(1) || (n == 0) {
            bail!("axis {a} is out of range for shape {}", fmt_shape(&self.shape));
        }
        Ok(ax as usize)
    }

    /// Flat position of an index; each part may be negative.
    pub fn offset(&self, index: &[isize]) -> Result<usize> {
        if index.len() != self.shape.len() {
            bail!("index has {} parts, the tensor has {} axes", index.len(), self.shape.len());
        }
        let st = strides(&self.shape);
        let mut off = 0;
        for (k, (&i, &d)) in index.iter().zip(&self.shape).enumerate() {
            let j = if i < 0 { i + d as isize } else { i };
            if j < 0 || j >= d as isize {
                bail!("index {i} is out of range for axis {k} of size {d}");
            }
            off += j as usize * st[k];
        }
        Ok(off)
    }

    pub fn get(&self, index: &[isize]) -> Result<f32> {
        Ok(self.data()[self.offset(index)?])
    }

    pub fn set(&mut self, index: &[isize], v: f32) -> Result<()> {
        let o = self.offset(index)?;
        self.data_mut()[o] = v;
        Ok(())
    }

    // ------------------------------------------------------------- reshaping

    /// Same values, another shape; one size may be -1.
    pub fn reshape(&self, shape: &[isize]) -> Result<Tensor> {
        let mut out = Vec::with_capacity(shape.len());
        let mut infer = None;
        let mut known = 1usize;
        for (i, &d) in shape.iter().enumerate() {
            if d == -1 {
                if infer.is_some() {
                    bail!("reshape allows only one -1");
                }
                infer = Some(i);
                out.push(0);
            } else if d < 0 {
                bail!("bad size {d} in reshape");
            } else {
                known = known.saturating_mul(d as usize);
                out.push(d as usize);
            }
        }
        if let Some(i) = infer {
            if known == 0 || !self.numel().is_multiple_of(known) {
                bail!("cannot reshape {} values to {:?}", self.numel(), shape);
            }
            out[i] = self.numel() / known;
        }
        if checked_numel(&out) != Some(self.numel()) {
            bail!("cannot reshape shape {} ({} values) to {}", fmt_shape(&self.shape), self.numel(), fmt_shape(&out));
        }
        Ok(self.share(out))
    }

    pub fn reshape_dims(&self, shape: &[usize]) -> Result<Tensor> {
        let s: Vec<isize> = shape.iter().map(|&d| d as isize).collect();
        self.reshape(&s)
    }

    /// One axis: `[2, 3, 4]` -> `[24]`.
    pub fn flatten(&self) -> Tensor {
        self.share(vec![self.numel()])
    }

    /// Reorders the axes: `perm[i]` is the old axis that becomes axis `i`.
    pub fn permute(&self, perm: &[usize]) -> Result<Tensor> {
        let n = self.ndim();
        let mut seen = vec![false; n];
        if perm.len() != n || perm.iter().any(|&p| p >= n || std::mem::replace(&mut seen[p], true)) {
            bail!("permute needs each of the {n} axes once, got {perm:?}");
        }
        let new_shape: Vec<usize> = perm.iter().map(|&p| self.shape[p]).collect();
        let old_st = strides(&self.shape);
        let src_st: Vec<usize> = perm.iter().map(|&p| old_st[p]).collect();
        if Tensor::gpu_ok(&[self]) {
            let (ds, ss) = collapse(&new_shape, &src_st);
            if ds.len() <= 1 && ss.first().is_none_or(|&s| s == 1) {
                return Ok(self.share(new_shape));
            }
            if ds.len() <= 6 {
                return Ok(Tensor::from_buf(&new_shape, k::gather(self.buf(), &ds, &ss)));
            }
        }
        let src = self.data();
        if n >= 2 && perm[n - 1] == n - 2 && perm[n - 2] == n - 1 && perm[..n - 2].iter().enumerate().all(|(i, &p)| i == p) {
            // a matrix transpose, or a stack of them (attention's keys): blocked, one matrix at a time
            let (r, c) = (self.shape[n - 2], self.shape[n - 1]);
            return Ok(Tensor::cpu(new_shape, crate::cpu::transpose_stack(src, r, c)));
        }
        // trailing axes that stay in place (heads split from or joined to the
        // features, a convolution's channels) move as contiguous runs
        let keep = (0..n).take_while(|&i| perm[n - 1 - i] == n - 1 - i).count();
        if keep > 0 && keep < n && self.numel() > 0 {
            let run = numel(&self.shape[n - keep..]);
            let lead = n - keep;
            return Ok(Tensor::cpu(new_shape.clone(), crate::cpu::gather_runs(src, &new_shape[..lead], &src_st[..lead], run)));
        }
        let mut data = Vec::with_capacity(self.numel());
        let mut idx = vec![0usize; n];
        for _ in 0..self.numel() {
            let off: usize = idx.iter().zip(&src_st).map(|(i, s)| i * s).sum();
            data.push(src[off]);
            for k in (0..n).rev() {
                idx[k] += 1;
                if idx[k] < new_shape[k] {
                    break;
                }
                idx[k] = 0;
            }
        }
        Ok(Tensor::cpu(new_shape, data))
    }

    /// Swaps two axes.
    pub fn transpose(&self, a: isize, b: isize) -> Result<Tensor> {
        let (a, b) = (self.axis(a)?, self.axis(b)?);
        let mut perm: Vec<usize> = (0..self.ndim()).collect();
        perm.swap(a, b);
        self.permute(&perm)
    }

    /// Matrix transpose (the last two axes); a vector stays as it is.
    pub fn t(&self) -> Result<Tensor> {
        if self.ndim() < 2 { Ok(self.clone()) } else { self.transpose(-2, -1) }
    }

    /// A new axis of size 1 at `axis` (0 ..= ndim).
    pub fn unsqueeze(&self, axis: isize) -> Result<Tensor> {
        let n = self.ndim() as isize + 1;
        let ax = if axis < 0 { axis + n } else { axis };
        if ax < 0 || ax >= n {
            bail!("axis {axis} is out of range for unsqueeze");
        }
        let mut s = self.shape.clone();
        s.insert(ax as usize, 1);
        Ok(self.share(s))
    }

    /// Drops axes of size 1 (`None`: all of them).
    pub fn squeeze(&self, axis: Option<isize>) -> Result<Tensor> {
        let s = match axis {
            Some(a) => {
                let ax = self.axis(a)?;
                let mut s = self.shape.clone();
                if s[ax] == 1 {
                    s.remove(ax);
                }
                s
            }
            None => self.shape.iter().copied().filter(|&d| d != 1).collect(),
        };
        Ok(self.share(s))
    }

    /// The values repeated to `shape` (broadcasting).
    pub fn broadcast_to(&self, shape: &[usize]) -> Result<Tensor> {
        if broadcast_shape(&self.shape, shape)? != shape {
            bail!("shape {} does not broadcast to {}", fmt_shape(&self.shape), fmt_shape(shape));
        }
        if self.shape == shape {
            return Ok(self.clone());
        }
        if Tensor::gpu_ok(&[self]) && Tensor::fits(numel(shape)) {
            let (ds, ss) = collapse(shape, &broadcast_strides(&self.shape, shape.len()));
            if ds.len() <= 6 {
                return Ok(Tensor::from_buf(shape, k::gather(self.buf(), &ds, &ss)));
            }
        }
        // each output row is a copy of a source row or one repeated value
        let total = numel(shape);
        let (ds, ss) = collapse(shape, &broadcast_strides(&self.shape, shape.len()));
        let src = self.data();
        if total == 0 || ds.is_empty() {
            return Tensor::new(shape, vec![src.first().copied().unwrap_or(0.0); total]);
        }
        let m = ds.len();
        let (last, ls) = (ds[m - 1], ss[m - 1]);
        let data = crate::cpu::rows(total / last, last, |r, out| {
            let (mut off, mut rest) = (0, r);
            for k in (0..m - 1).rev() {
                off += rest % ds[k] * ss[k];
                rest /= ds[k];
            }
            match ls {
                0 => out.fill(src[off]),
                1 => out.copy_from_slice(&src[off..off + last]),
                _ => out.iter_mut().enumerate().for_each(|(j, o)| *o = src[off + j * ls]),
            }
        });
        Tensor::new(shape, data)
    }

    /// Sums a broadcast result back down to `shape` (the gradient of broadcasting).
    pub fn sum_to_shape(&self, shape: &[usize]) -> Result<Tensor> {
        if self.shape == shape {
            return Ok(self.clone());
        }
        let mut t = self.clone();
        if Tensor::gpu_ok(&[self]) && t.ndim() > shape.len() {
            // the extra leading axes as one, summed in one go
            let lead = t.ndim() - shape.len();
            let mut s = vec![numel(&t.shape[..lead])];
            s.extend_from_slice(&t.shape[lead..]);
            t = t.share(s).sum_axis(0, false)?;
        }
        while t.ndim() > shape.len() {
            t = t.sum_axis(0, false)?;
        }
        for (i, &d) in shape.iter().enumerate() {
            if d == 1 && t.shape[i] != 1 {
                t = t.sum_axis(i, true)?;
            }
        }
        if t.shape != shape {
            bail!("cannot sum shape {} to {}", fmt_shape(&self.shape), fmt_shape(shape));
        }
        Ok(t)
    }

    // ----------------------------------------------------------- elementwise

    pub fn map(&self, f: impl Fn(f32) -> f32) -> Tensor {
        Tensor::cpu(self.shape.clone(), self.data().iter().map(|&x| f(x)).collect())
    }

    /// [`Tensor::map`] on all cores for a large tensor.
    pub fn par_map(&self, f: impl Fn(f32) -> f32 + Sync) -> Tensor {
        Tensor::cpu(self.shape.clone(), crate::cpu::map(self.data(), f))
    }

    /// An elementwise function (on the GPU for a GPU tensor).
    pub fn unary(&self, u: Unary) -> Tensor {
        if Tensor::gpu_ok(&[self]) {
            let (op, a, b) = u.code();
            return Tensor::from_buf(&self.shape, k::unary(self.buf(), self.numel(), op, a, b));
        }
        if u == Unary::Gelu {
            return Tensor::cpu(self.shape.clone(), crate::cpu::gelu(self.data()));
        }
        self.par_map(|x| u.apply(x))
    }

    /// `f(a, b)` over the broadcast shape of the two tensors.
    pub fn zip_with(&self, other: &Tensor, f: impl Fn(f32, f32) -> f32 + Sync) -> Result<Tensor> {
        let (sd, od) = (self.data(), other.data());
        if self.shape == other.shape {
            return Ok(Tensor::cpu(self.shape.clone(), crate::cpu::zip(sd, od, f)));
        }
        if other.numel() == 1 {
            let b = od[0];
            let shape = broadcast_shape(&self.shape, &other.shape)?;
            return Ok(Tensor::cpu(shape, crate::cpu::map(sd, |a| f(a, b))));
        }
        if self.numel() == 1 {
            let a = sd[0];
            let shape = broadcast_shape(&self.shape, &other.shape)?;
            return Ok(Tensor::cpu(shape, crate::cpu::map(od, |b| f(a, b))));
        }
        let shape = broadcast_shape(&self.shape, &other.shape)?;
        let total = numel(&shape);
        if total == 0 {
            return Ok(Tensor::cpu(shape, Vec::new()));
        }
        let (dims, ca, cb) = broadcast_plan(&self.shape, &other.shape, &shape);
        let m = dims.len();
        // the last axis runs as a tight loop, one output row at a time
        let last = dims[m - 1];
        let (la, lb) = (ca[m - 1], cb[m - 1]);
        let data = crate::cpu::rows(total / last, last, |r, out| {
            let (mut oa, mut ob, mut rest) = (0, 0, r);
            for k in (0..m - 1).rev() {
                let i = rest % dims[k];
                rest /= dims[k];
                oa += i * ca[k];
                ob += i * cb[k];
            }
            match (la, lb) {
                (1, 1) => {
                    for ((o, &x), &y) in out.iter_mut().zip(&sd[oa..oa + last]).zip(&od[ob..ob + last]) {
                        *o = f(x, y);
                    }
                }
                (1, 0) => {
                    let y = od[ob];
                    for (o, &x) in out.iter_mut().zip(&sd[oa..oa + last]) {
                        *o = f(x, y);
                    }
                }
                (0, 1) => {
                    let x = sd[oa];
                    for (o, &y) in out.iter_mut().zip(&od[ob..ob + last]) {
                        *o = f(x, y);
                    }
                }
                _ => {
                    for (j, o) in out.iter_mut().enumerate() {
                        *o = f(sd[oa + j * la], od[ob + j * lb]);
                    }
                }
            }
        });
        Ok(Tensor::cpu(shape, data))
    }

    /// A binary operation: the GPU kernel when either side is on the GPU, else [`Tensor::zip_with`].
    fn binary(&self, other: &Tensor, op: Bin) -> Result<Tensor> {
        self.binary_s(other, op as u32, 0.0, move |a, b| op.apply(a, b))
    }

    /// The kernel's operation `code` (with its scalar `s`) or `f` on the CPU.
    fn binary_s(&self, other: &Tensor, code: u32, s: f32, f: impl Fn(f32, f32) -> f32 + Sync) -> Result<Tensor> {
        if Tensor::gpu_ok(&[self, other]) {
            let shape = broadcast_shape(&self.shape, &other.shape)?;
            let n = numel(&shape);
            if Tensor::fits(n) {
                let (a, b) = (self.buf(), other.buf());
                if self.shape == other.shape {
                    return Ok(Tensor::from_buf(&shape, k::binary(a, b, n, code, s, 0, None)));
                }
                if other.numel() == 1 {
                    return Ok(Tensor::from_buf(&shape, k::binary(a, b, n, code, s, 1, None)));
                }
                if self.numel() == 1 {
                    return Ok(Tensor::from_buf(&shape, k::binary(a, b, n, code, s, 2, None)));
                }
                let (dims, ca, cb) = broadcast_plan(&self.shape, &other.shape, &shape);
                if dims.len() <= 6 {
                    return Ok(Tensor::from_buf(&shape, k::binary(a, b, n, code, s, 3, Some((&dims, &ca, &cb)))));
                }
            }
        }
        self.zip_with(other, f)
    }

    pub fn add(&self, o: &Tensor) -> Result<Tensor> {
        self.binary(o, Bin::Add)
    }
    pub fn sub(&self, o: &Tensor) -> Result<Tensor> {
        self.binary(o, Bin::Sub)
    }
    pub fn mul(&self, o: &Tensor) -> Result<Tensor> {
        self.binary(o, Bin::Mul)
    }
    pub fn div(&self, o: &Tensor) -> Result<Tensor> {
        self.binary(o, Bin::Div)
    }
    pub fn pow(&self, o: &Tensor) -> Result<Tensor> {
        self.binary(o, Bin::Pow)
    }
    pub fn maximum(&self, o: &Tensor) -> Result<Tensor> {
        self.binary(o, Bin::Max)
    }
    pub fn minimum(&self, o: &Tensor) -> Result<Tensor> {
        self.binary(o, Bin::Min)
    }
    /// 1 where the values are equal, else 0.
    pub fn eq_mask(&self, o: &Tensor) -> Result<Tensor> {
        self.binary(o, Bin::Eq)
    }
    pub fn add_scalar(&self, s: f32) -> Tensor {
        self.unary(Unary::AddS(s))
    }
    pub fn mul_scalar(&self, s: f32) -> Tensor {
        self.unary(Unary::MulS(s))
    }

    /// In place `self += o * s` (same shape), for optimizers and gradients.
    pub fn add_scaled_(&mut self, o: &Tensor, s: f32) -> Result<()> {
        if self.shape != o.shape {
            bail!("shapes {} and {} differ", fmt_shape(&self.shape), fmt_shape(&o.shape));
        }
        if Tensor::gpu_ok(&[self, o]) {
            let gpu = self.gpu;
            *self = self.binary_s(o, 8, s, |a, b| a + b * s)?;
            self.gpu |= gpu;
            return Ok(());
        }
        let shared = self.host.get_mut().is_none_or(|h| Arc::get_mut(h).is_none());
        if shared && !self.gpu {
            // one pass into a new buffer instead of a copy and then a pass
            let data = crate::cpu::zip(self.data(), o.data(), |a, b| a + b * s);
            *self = Tensor::cpu(self.shape.clone(), data);
        } else {
            crate::cpu::update(self.data_mut(), o.data(), |a, b| a + b * s);
        }
        Ok(())
    }

    /// 1 where `cond` is not 0, else 0.
    pub fn where_(cond: &Tensor, a: &Tensor, b: &Tensor) -> Result<Tensor> {
        if Tensor::gpu_ok(&[cond, a, b]) {
            let shape = broadcast_shape(&broadcast_shape(cond.shape(), a.shape())?, b.shape())?;
            if Tensor::fits(numel(&shape)) {
                // each side spread to the result's shape (no copy when it has it already)
                let (c2, a2, b2) = (cond.broadcast_to(&shape)?, a.broadcast_to(&shape)?, b.broadcast_to(&shape)?);
                return Ok(Tensor::from_buf(&shape, k::select(c2.buf(), a2.buf(), b2.buf(), numel(&shape))));
            }
        }
        let sel = cond.zip_with(a, |c, x| if c != 0.0 { x } else { f32::NAN })?;
        let shape = broadcast_shape(sel.shape(), b.shape())?;
        let sel = sel.broadcast_to(&shape)?;
        let cb = cond.to_device(Device::Cpu).broadcast_to(&shape)?;
        let bb = b.to_device(Device::Cpu).broadcast_to(&shape)?;
        let data = sel.data().iter().zip(cb.data()).zip(bb.data()).map(|((&x, &c), &y)| if c != 0.0 { x } else { y }).collect();
        Ok(Tensor::cpu(shape, data))
    }

    pub fn clip(&self, lo: f32, hi: f32) -> Tensor {
        self.unary(Unary::Clip(lo, hi))
    }

    // ------------------------------------------------------------- reductions

    /// Folds `axis` with `f`, starting from `init`.
    fn fold_axis(&self, axis: usize, keepdim: bool, init: f32, f: impl Fn(f32, f32) -> f32 + Sync) -> Tensor {
        let (outer, n, inner) = split_axis(&self.shape, axis);
        let data = crate::cpu::fold(self.data(), outer, n, inner, init, f);
        Tensor::cpu(self.reduced_shape(axis, keepdim), data)
    }

    fn reduced_shape(&self, axis: usize, keepdim: bool) -> Vec<usize> {
        let mut shape = self.shape.clone();
        if keepdim {
            shape[axis] = 1;
        } else {
            shape.remove(axis);
        }
        shape
    }

    /// The GPU fold of `axis` (`op` a reduce code of [`k`]), or `None` to use the CPU.
    fn reduce_gpu(&self, axis: usize, keepdim: bool, op: u32, scale: f32) -> Option<Tensor> {
        if !Tensor::gpu_ok(&[self]) {
            return None;
        }
        let (outer, n, inner) = split_axis(&self.shape, axis);
        let b = k::reduce(self.buf(), outer, n, inner, op, scale);
        Some(Tensor::from_buf(&self.reduced_shape(axis, keepdim), b))
    }

    pub fn sum(&self) -> f32 {
        // pairwise-ish: sum in f64 to keep large sums accurate
        self.data().iter().map(|&x| x as f64).sum::<f64>() as f32
    }

    /// The sum of every value as a one-value tensor (stays on the GPU for a GPU tensor).
    pub fn sum_all(&self) -> Tensor {
        self.sum_all_scaled(k::SUM, 1.0)
    }

    /// `scale` times the sum (`op` SUM) or the sum of squares (`op` SUM_SQUARES), as a tensor of shape [].
    pub(crate) fn sum_all_scaled(&self, op: u32, scale: f32) -> Tensor {
        if Tensor::gpu_ok(&[self]) {
            return Tensor::from_buf(&[], k::reduce(self.buf(), 1, self.numel(), 1, op, scale));
        }
        let s: f64 = if op == k::SUM_SQUARES {
            self.data().iter().map(|&x| (x * x) as f64).sum()
        } else {
            self.data().iter().map(|&x| x as f64).sum()
        };
        Tensor::scalar(s as f32 * scale)
    }

    /// From a sum of squares, the factor that scales the gradients down to a
    /// length of at most `max` (1 when they are already short enough).
    pub(crate) fn clip_coef(&self, max: f32) -> Tensor {
        if Tensor::gpu_ok(&[self]) {
            return Tensor::from_buf(&self.shape, k::unary(self.buf(), self.numel(), 19, max, 0.0));
        }
        self.map(|v| {
            let r = v.sqrt();
            if r > max && r > 0.0 { max / r } else { 1.0 }
        })
    }

    pub fn mean(&self) -> f32 {
        if self.numel() == 0 { f32::NAN } else { self.sum() / self.numel() as f32 }
    }

    pub fn max(&self) -> f32 {
        self.data().iter().copied().fold(f32::NEG_INFINITY, f32::max)
    }

    pub fn min(&self) -> f32 {
        self.data().iter().copied().fold(f32::INFINITY, f32::min)
    }

    pub fn sum_axis(&self, axis: usize, keepdim: bool) -> Result<Tensor> {
        if axis >= self.ndim() {
            bail!("axis {axis} is out of range for shape {}", fmt_shape(&self.shape));
        }
        if let Some(t) = self.reduce_gpu(axis, keepdim, k::SUM, 1.0) {
            return Ok(t);
        }
        Ok(self.fold_axis(axis, keepdim, 0.0, |a, b| a + b))
    }

    pub fn mean_axis(&self, axis: usize, keepdim: bool) -> Result<Tensor> {
        let n = self.shape.get(axis).copied().unwrap_or(1).max(1) as f32;
        if axis < self.ndim()
            && let Some(t) = self.reduce_gpu(axis, keepdim, k::SUM, 1.0 / n)
        {
            return Ok(t);
        }
        Ok(self.sum_axis(axis, keepdim)?.mul_scalar(1.0 / n))
    }

    pub fn max_axis(&self, axis: usize, keepdim: bool) -> Result<Tensor> {
        if axis >= self.ndim() {
            bail!("axis {axis} is out of range");
        }
        if let Some(t) = self.reduce_gpu(axis, keepdim, k::MAX, 1.0) {
            return Ok(t);
        }
        Ok(self.fold_axis(axis, keepdim, f32::NEG_INFINITY, f32::max))
    }

    pub fn min_axis(&self, axis: usize, keepdim: bool) -> Result<Tensor> {
        if axis >= self.ndim() {
            bail!("axis {axis} is out of range");
        }
        if let Some(t) = self.reduce_gpu(axis, keepdim, k::MIN, 1.0) {
            return Ok(t);
        }
        Ok(self.fold_axis(axis, keepdim, f32::INFINITY, f32::min))
    }

    /// Variance along an axis; `ddof` 1 gives the sample variance.
    pub fn var_axis(&self, axis: usize, keepdim: bool, ddof: usize) -> Result<Tensor> {
        let m = self.mean_axis(axis, true)?;
        let d = self.sub(&m)?;
        let n = self.shape[axis];
        let s = d.mul(&d)?.sum_axis(axis, keepdim)?;
        Ok(s.mul_scalar(1.0 / (n.saturating_sub(ddof)).max(1) as f32))
    }

    pub fn var(&self, ddof: usize) -> f32 {
        let m = self.mean();
        let s: f64 = self.data().iter().map(|&x| ((x - m) as f64).powi(2)).sum();
        (s / (self.numel().saturating_sub(ddof)).max(1) as f64) as f32
    }

    /// Index of the largest (`largest`) or smallest value along an axis.
    pub fn arg_axis(&self, axis: usize, keepdim: bool, largest: bool) -> Result<Tensor> {
        if axis >= self.ndim() {
            bail!("axis {axis} is out of range");
        }
        let (outer, n, inner) = split_axis(&self.shape, axis);
        if Tensor::gpu_ok(&[self]) && Tensor::fits(outer * inner) {
            return Ok(Tensor::from_buf(&self.reduced_shape(axis, keepdim), k::arg_axis(self.buf(), outer, n, inner, largest)));
        }
        let src = self.data();
        let mut data = vec![0.0; outer * inner];
        for o in 0..outer {
            for j in 0..inner {
                let mut best = 0;
                let mut bv = src[o * n * inner + j];
                for i in 1..n {
                    let v = src[(o * n + i) * inner + j];
                    if (largest && v > bv) || (!largest && v < bv) {
                        bv = v;
                        best = i;
                    }
                }
                data[o * inner + j] = best as f32;
            }
        }
        Ok(Tensor::cpu(self.reduced_shape(axis, keepdim), data))
    }

    /// Flat index of the largest value.
    pub fn argmax(&self) -> usize {
        let d = self.data();
        let mut best = 0;
        for (i, &v) in d.iter().enumerate() {
            if v > d[best] {
                best = i;
            }
        }
        best
    }

    pub fn argmin(&self) -> usize {
        let d = self.data();
        let mut best = 0;
        for (i, &v) in d.iter().enumerate() {
            if v < d[best] {
                best = i;
            }
        }
        best
    }

    /// Running sum along an axis.
    pub fn cumsum(&self, axis: usize) -> Result<Tensor> {
        if axis >= self.ndim() {
            bail!("axis {axis} is out of range");
        }
        let (outer, n, inner) = split_axis(&self.shape, axis);
        let mut t = Tensor::cpu(self.shape.clone(), self.data().to_vec());
        let d = t.data_mut();
        for o in 0..outer {
            for i in 1..n {
                for j in 0..inner {
                    let prev = d[(o * n + i - 1) * inner + j];
                    d[(o * n + i) * inner + j] += prev;
                }
            }
        }
        Ok(t)
    }

    /// Softmax along an axis (stable: the maximum is subtracted first).
    pub fn softmax(&self, axis: usize) -> Result<Tensor> {
        if axis < self.ndim()
            && let Some(t) = self.softmax_gpu(axis, 0)
        {
            return Ok(t);
        }
        if axis + 1 == self.ndim() {
            return Ok(Tensor::cpu(self.shape.clone(), crate::cpu::softmax_rows(self.data(), self.shape[axis], false)));
        }
        let m = self.max_axis(axis, true)?;
        let e = self.sub(&m)?.par_map(f32::exp);
        let s = e.sum_axis(axis, true)?;
        e.div(&s)
    }

    pub fn log_softmax(&self, axis: usize) -> Result<Tensor> {
        if axis < self.ndim()
            && let Some(t) = self.softmax_gpu(axis, 1)
        {
            return Ok(t);
        }
        if axis + 1 == self.ndim() {
            return Ok(Tensor::cpu(self.shape.clone(), crate::cpu::softmax_rows(self.data(), self.shape[axis], true)));
        }
        let m = self.max_axis(axis, true)?;
        let z = self.sub(&m)?;
        let lse = z.map(f32::exp).sum_axis(axis, true)?.map(f32::ln);
        z.sub(&lse)
    }

    fn softmax_gpu(&self, axis: usize, mode: u32) -> Option<Tensor> {
        if !Tensor::gpu_ok(&[self]) {
            return None;
        }
        let (outer, n, inner) = split_axis(&self.shape, axis);
        Some(Tensor::from_buf(&self.shape, k::softmax(self.buf(), outer * inner, n, inner, mode, 0, 0)))
    }

    /// Softmax over the last axis with attention's causal mask: row `i` of the
    /// last two axes (Tq, Tk) sees the positions `0 ..= i + Tk - Tq` only, the
    /// others get 0.
    pub fn causal_softmax(&self) -> Result<Tensor> {
        let nd = self.ndim();
        if nd < 2 {
            bail!("causal softmax needs (.., queries, keys), got {}", fmt_shape(&self.shape));
        }
        let (tq, tk) = (self.shape[nd - 2], self.shape[nd - 1]);
        if tk < tq {
            bail!("causal softmax: {tq} queries but only {tk} keys");
        }
        if Tensor::gpu_ok(&[self]) {
            return Ok(Tensor::from_buf(&self.shape, k::softmax(self.buf(), self.numel() / tk, tk, 1, 2, tq, tk)));
        }
        let mut data = crate::pool::take(self.numel());
        data.extend_from_slice(self.data());
        crate::cpu::causal_softmax(&mut data, tq, tk);
        Tensor::new(&self.shape, data)
    }

    // ------------------------------------------------------- matrix products

    /// Matrix product with NumPy's `matmul` rules: vectors, matrices, and stacks
    /// of matrices (the leading axes broadcast).
    pub fn matmul(&self, other: &Tensor) -> Result<Tensor> {
        let (a, b) = (self, other);
        match (a.ndim(), b.ndim()) {
            (0, _) | (_, 0) => bail!("matmul needs at least one axis on each side; use * for scalars"),
            (1, 1) => {
                if a.numel() != b.numel() {
                    bail!("dot of lengths {} and {}", a.numel(), b.numel());
                }
                if Tensor::gpu_ok(&[a, b]) {
                    let r = a.reshape(&[1, -1])?.matmul(&b.reshape(&[-1, 1])?)?;
                    return r.reshape(&[]);
                }
                let s: f64 = a.data().iter().zip(b.data()).map(|(&x, &y)| x as f64 * y as f64).sum();
                Ok(Tensor::scalar(s as f32))
            }
            (1, _) => {
                let r = a.unsqueeze(0)?.matmul(b)?;
                let ax = r.ndim() as isize - 2;
                r.squeeze(Some(ax))
            }
            (_, 1) => {
                let r = a.matmul(&b.unsqueeze(1)?)?;
                r.squeeze(Some(-1))
            }
            _ => self.matmul_t(other, false, false),
        }
    }

    /// `op(self) op(other)` for tensors of at least two axes, where `op`
    /// transposes the last two axes when its flag is set (the GPU reads the
    /// matrices transposed instead of copying them).
    pub fn matmul_t(&self, other: &Tensor, ta: bool, tb: bool) -> Result<Tensor> {
        let (a, b) = (self, other);
        if a.ndim() < 2 || b.ndim() < 2 {
            bail!("matmul_t needs matrices, got {} and {}", fmt_shape(&a.shape), fmt_shape(&b.shape));
        }
        let (ar, ac) = (a.shape[a.ndim() - 2], a.shape[a.ndim() - 1]);
        let (br, bc) = (b.shape[b.ndim() - 2], b.shape[b.ndim() - 1]);
        let (m, k) = if ta { (ac, ar) } else { (ar, ac) };
        let (k2, n) = if tb { (bc, br) } else { (br, bc) };
        if k != k2 {
            bail!("matmul of {} and {}: inner sizes {k} and {k2} differ", fmt_shape(&a.shape), fmt_shape(&b.shape));
        }
        if Tensor::gpu_ok(&[a, b]) && m.div_ceil(64) <= 65535 && n.div_ceil(64) <= 65535 {
            if b.ndim() == 2 && !ta {
                // [..., m, k] x [k, n]: the leading axes are more rows of one product
                let rows = a.numel() / k.max(1);
                let mut shape = a.shape.clone();
                *shape.last_mut().expect("two axes") = n;
                if Tensor::fits(rows * n) && rows.div_ceil(64) <= 65535 {
                    return Ok(Tensor::from_buf(&shape, k::matmul(a.buf(), b.buf(), 1, rows, k, n, false, tb, 0, 0)));
                }
            } else {
                let ba = &a.shape[..a.ndim() - 2];
                let bb = &b.shape[..b.ndim() - 2];
                let batch = broadcast_shape(ba, bb)?;
                let nb = numel(&batch);
                let side = |t: &Tensor, own: &[usize], r: usize, c: usize| -> Result<(Tensor, usize)> {
                    if numel(own) == 1 {
                        Ok((t.clone(), 0))
                    } else if own == batch.as_slice() {
                        Ok((t.clone(), r * c))
                    } else {
                        let mut s = batch.clone();
                        s.extend([r, c]);
                        Ok((t.broadcast_to(&s)?, r * c))
                    }
                };
                let (a2, sa) = side(a, ba, ar, ac)?;
                let (b2, sb) = side(b, bb, br, bc)?;
                let mut shape = batch.clone();
                shape.extend([m, n]);
                if Tensor::fits(nb * m * n) {
                    return Ok(Tensor::from_buf(&shape, k::matmul(a2.buf(), b2.buf(), nb, m, k, n, ta, tb, sa, sb)));
                }
            }
        }
        // the CPU reads transposed operands in place (no copies)
        if b.ndim() == 2 && !ta {
            // [..., m, k] x [k, n]: one big product
            let rows = a.numel() / k.max(1);
            let data = crate::backend::matmul_t(a.data(), b.data(), rows, k, n, false, tb);
            let mut shape = a.shape.clone();
            *shape.last_mut().expect("two axes") = n;
            return Tensor::new(&shape, data);
        }
        let ba = &a.shape[..a.ndim() - 2];
        let bb = &b.shape[..b.ndim() - 2];
        let batch = broadcast_shape(ba, bb)?;
        let nb = numel(&batch);
        // each side is one matrix for every product (stride 0), a stack of the
        // batch's shape (used in place), or broadcast to it
        fn side<'t>(t: &'t Tensor, own: &[usize], batch: &[usize], r: usize, c: usize) -> Result<(std::borrow::Cow<'t, Tensor>, usize)> {
            if numel(own) == 1 {
                Ok((std::borrow::Cow::Borrowed(t), 0))
            } else if own == batch {
                Ok((std::borrow::Cow::Borrowed(t), r * c))
            } else {
                let mut s = batch.to_vec();
                s.extend([r, c]);
                Ok((std::borrow::Cow::Owned(t.broadcast_to(&s)?), r * c))
            }
        }
        let (a2, sa) = side(a, ba, &batch, ar, ac)?;
        let (b2, sb) = side(b, bb, &batch, br, bc)?;
        let data = crate::backend::matmul_batched(a2.data(), b2.data(), nb, m, k, n, ta, tb, sa, sb);
        let mut shape = batch;
        shape.extend([m, n]);
        Tensor::new(&shape, data)
    }

    // ------------------------------------------------------- slicing, joining

    /// Elements `start .. end` (step `step` > 0) of one axis; negative bounds count from the end.
    pub fn slice(&self, axis: usize, start: isize, end: isize, step: usize) -> Result<Tensor> {
        if axis >= self.ndim() {
            bail!("axis {axis} is out of range for shape {}", fmt_shape(&self.shape));
        }
        let d = self.shape[axis] as isize;
        let fix = |v: isize| -> usize { (if v < 0 { v + d } else { v }).clamp(0, d) as usize };
        let (s, e) = (fix(start), fix(end));
        let step = step.max(1);
        let idx: Vec<usize> = (s..e.max(s)).step_by(step).collect();
        self.index_select(axis, &idx)
    }

    /// The rows `idx` of one axis, in that order (repeats allowed).
    pub fn index_select(&self, axis: usize, idx: &[usize]) -> Result<Tensor> {
        if axis >= self.ndim() {
            bail!("axis {axis} is out of range for shape {}", fmt_shape(&self.shape));
        }
        let (outer, n, inner) = split_axis(&self.shape, axis);
        if let Some(&bad) = idx.iter().find(|&&i| i >= n) {
            bail!("index {bad} is out of range for axis {axis} of size {n}");
        }
        let mut shape = self.shape.clone();
        shape[axis] = idx.len();
        if Tensor::gpu_ok(&[self]) && Tensor::fits(numel(&shape)) {
            if outer == 1 && idx.len() == n && idx.iter().enumerate().all(|(i, &j)| i == j) {
                return Ok(self.clone());
            }
            let ib = gpu::upload_u32(&idx.iter().map(|&i| i as u32).collect::<Vec<_>>());
            return Ok(Tensor::from_buf(&shape, k::index_select(self.buf(), &ib, outer, n, inner, idx.len())));
        }
        let src = self.data();
        let data = crate::cpu::rows(outer * idx.len(), inner, |r, out| {
            let (o, i) = (r / idx.len(), idx[r % idx.len()]);
            out.copy_from_slice(&src[(o * n + i) * inner..(o * n + i + 1) * inner]);
        });
        Ok(Tensor::cpu(shape, data))
    }

    /// Joins tensors along an existing axis.
    pub fn concat(parts: &[&Tensor], axis: usize) -> Result<Tensor> {
        let Some(first) = parts.first() else { bail!("concat needs at least one tensor") };
        if axis >= first.ndim() {
            bail!("axis {axis} is out of range for concat");
        }
        for p in parts {
            if p.ndim() != first.ndim() || p.shape.iter().zip(&first.shape).enumerate().any(|(i, (a, b))| i != axis && a != b) {
                bail!("concat of shapes {} and {}", fmt_shape(&first.shape), fmt_shape(&p.shape));
            }
        }
        let outer = numel(&first.shape[..axis]);
        let inner = numel(&first.shape[axis + 1..]);
        let total: usize = parts.iter().map(|p| p.shape[axis]).sum();
        let mut shape = first.shape.clone();
        shape[axis] = total;
        let nonempty: Vec<&Tensor> = parts.iter().copied().filter(|p| p.numel() > 0).collect();
        if !nonempty.is_empty() && Tensor::gpu_ok(&nonempty) && Tensor::fits(numel(&shape)) {
            let list: Vec<(&Buf, usize)> = nonempty.iter().map(|p| (&**p.buf(), p.shape[axis] * inner)).collect();
            return Ok(Tensor::from_buf(&shape, k::concat(&list, outer)));
        }
        let mut data = crate::pool::dirty(outer * total * inner);
        // each (outer row, part) is one run of the output; large runs are copied on all cores
        let mut runs: Vec<(&mut [f32], &[f32])> = Vec::with_capacity(outer * parts.len());
        let mut rest: &mut [f32] = &mut data;
        for o in 0..outer {
            for p in parts {
                let w = p.shape[axis] * inner;
                let (head, tail) = std::mem::take(&mut rest).split_at_mut(w);
                runs.push((head, &p.data()[o * w..(o + 1) * w]));
                rest = tail;
            }
        }
        crate::cpu::copy_runs(runs);
        Ok(Tensor::cpu(shape, data))
    }

    /// Joins tensors of one shape along a new axis.
    pub fn stack(parts: &[&Tensor], axis: usize) -> Result<Tensor> {
        let ups: Vec<Tensor> = parts.iter().map(|p| p.unsqueeze(axis as isize)).collect::<Result<_>>()?;
        let refs: Vec<&Tensor> = ups.iter().collect();
        Tensor::concat(&refs, axis)
    }

    /// One-hot rows: `[n]` class numbers -> `[n, classes]`.
    pub fn one_hot(&self, classes: usize) -> Result<Tensor> {
        if self.gpu && Tensor::fits(self.numel() * classes) {
            // a host copy is checked as on the CPU; values only on the GPU are
            // not read back for it: a class out of range gives a row of NaN there
            if let Some(h) = self.host.get()
                && let Some(&bad) = h.iter().find(|&&c| c as isize as usize >= classes)
            {
                bail!("class {} is out of range for {classes} classes", bad as isize);
            }
            return Ok(Tensor::from_buf(&[self.numel(), classes], k::one_hot(self.buf(), self.numel(), classes)));
        }
        let mut out = Tensor::zeros(&[self.numel(), classes]);
        let od = out.data_mut();
        for (i, &c) in self.data().iter().enumerate() {
            let c = c as isize;
            if c < 0 || c as usize >= classes {
                bail!("class {c} is out of range for {classes} classes");
            }
            od[i * classes + c as usize] = 1.0;
        }
        Ok(out)
    }

    // ----------------------------------------------------------------- text

    /// NumPy-like text: `[[1, 2.5], [3, 4]]`; long axes show their ends around `...`.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        if self.ndim() == 0 {
            out.push_str(&fmt_num(self.data()[0]));
            return out;
        }
        let st = strides(&self.shape);
        let summarize = self.numel() > 1000;
        self.write_level(&mut out, 0, 0, &st, summarize);
        out
    }

    fn write_level(&self, out: &mut String, axis: usize, off: usize, st: &[usize], summarize: bool) {
        let n = self.shape[axis];
        let sep = if axis + 1 == self.ndim() { ", ".to_string() } else { format!(",\n{}", " ".repeat(axis + 1)) };
        out.push('[');
        let show: Vec<Option<usize>> = if summarize && n > 6 {
            (0..3).map(Some).chain(std::iter::once(None)).chain((n - 3..n).map(Some)).collect()
        } else {
            (0..n).map(Some).collect()
        };
        for (k, item) in show.iter().enumerate() {
            if k > 0 {
                out.push_str(&sep);
            }
            match item {
                None => out.push_str("..."),
                Some(i) => {
                    let o = off + i * st[axis];
                    if axis + 1 == self.ndim() {
                        out.push_str(&fmt_num(self.data()[o]));
                    } else {
                        self.write_level(out, axis + 1, o, st, summarize);
                    }
                }
            }
        }
        out.push(']');
    }
}

/// How a broadcast binary operation walks its inputs: neighbouring axes that
/// both sides walk the same way become one, so (N, C, H, W) + (1, C, 1, 1)
/// runs as (N, C, H*W). Returns (sizes, strides of a, strides of b).
fn broadcast_plan(a: &[usize], b: &[usize], shape: &[usize]) -> (Vec<usize>, Vec<usize>, Vec<usize>) {
    let n = shape.len();
    let (sa, sb) = (broadcast_strides(a, n), broadcast_strides(b, n));
    let (mut dims, mut ca, mut cb) = (vec![shape[n - 1]], vec![sa[n - 1]], vec![sb[n - 1]]);
    for k in (0..n - 1).rev() {
        let (d, x, y) = (shape[k], sa[k], sb[k]);
        let (id, ia, ib) = (dims[0], ca[0], cb[0]);
        let joins = |outer: usize, inner: usize| (outer == 0 && inner == 0) || (inner != 0 && outer == inner * id);
        if d == 1 {
            continue;
        }
        if id == 1 {
            (dims[0], ca[0], cb[0]) = (d, x, y);
        } else if joins(x, ia) && joins(y, ib) {
            dims[0] = d * id;
        } else {
            dims.insert(0, d);
            ca.insert(0, x);
            cb.insert(0, y);
        }
    }
    (dims, ca, cb)
}

fn parse_num(s: &str) -> Result<f32> {
    match s.to_ascii_lowercase().as_str() {
        "nan" => return Ok(f32::NAN),
        "inf" | "+inf" => return Ok(f32::INFINITY),
        "-inf" => return Ok(f32::NEG_INFINITY),
        _ => {}
    }
    s.parse::<f32>().map_err(|_| MlError(format!("\"{s}\" is not a number")))
}

/// Short text of a value: whole numbers without decimals, others with up to 4.
pub fn fmt_num(v: f32) -> String {
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if v == v.trunc() && v.abs() < 1e9 {
        return format!("{}", v as i64);
    }
    let a = v.abs();
    if !(1e-4..1e9).contains(&a) {
        return format!("{v:.4e}");
    }
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(text: &str) -> Tensor {
        Tensor::parse(text).unwrap()
    }

    #[test]
    fn parses_nested_and_row_literals() {
        let a = t("[[1, 2, 3], [4, 5, 6]]");
        assert_eq!(a.shape(), &[2, 3]);
        assert_eq!(a.data(), &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(t("1, 2, 3; 4, 5, 6"), a);
        assert_eq!(t("1 2 3").shape(), &[3]);
        assert!(Tensor::parse("[[1, 2], [3]]").is_err());
    }

    #[test]
    fn shapes_parse_in_several_spellings() {
        assert_eq!(parse_shape("(2, 3)").unwrap(), vec![2, 3]);
        assert_eq!(parse_shape("2x3x-1").unwrap(), vec![2, 3, -1]);
        assert_eq!(parse_shape("").unwrap(), Vec::<isize>::new());
        assert!(parse_shape("2,a").is_err());
    }

    #[test]
    fn broadcasting_matches_numpy() {
        let a = t("[[1], [2], [3]]"); // (3,1)
        let b = t("[10, 20]"); // (2,)
        let c = a.add(&b).unwrap();
        assert_eq!(c.shape(), &[3, 2]);
        assert_eq!(c.data(), &[11.0, 21.0, 12.0, 22.0, 13.0, 23.0]);
        assert!(t("[1, 2, 3]").add(&t("[1, 2]")).is_err());
    }

    #[test]
    fn sum_to_shape_undoes_broadcast() {
        let g = Tensor::ones(&[4, 3, 2]);
        assert_eq!(g.sum_to_shape(&[3, 1]).unwrap(), Tensor::new(&[3, 1], vec![8.0; 3]).unwrap());
        assert_eq!(g.sum_to_shape(&[2]).unwrap().data(), &[12.0, 12.0]);
    }

    #[test]
    fn reductions_along_axes() {
        let a = t("[[1, 5, 3], [4, 2, 6]]");
        assert_eq!(a.sum_axis(0, false).unwrap().data(), &[5.0, 7.0, 9.0]);
        assert_eq!(a.sum_axis(1, true).unwrap().shape(), &[2, 1]);
        assert_eq!(a.max_axis(1, false).unwrap().data(), &[5.0, 6.0]);
        assert_eq!(a.arg_axis(1, false, true).unwrap().data(), &[1.0, 2.0]);
        assert_eq!(a.argmax(), 5);
        assert!((a.var(0) - 2.9166667).abs() < 1e-5);
    }

    #[test]
    fn matmul_shapes() {
        let a = t("[[1, 2], [3, 4]]");
        let b = t("[[5, 6], [7, 8]]");
        assert_eq!(a.matmul(&b).unwrap().data(), &[19.0, 22.0, 43.0, 50.0]);
        let v = t("[1, 1]");
        assert_eq!(a.matmul(&v).unwrap().data(), &[3.0, 7.0]);
        assert_eq!(v.matmul(&a).unwrap().data(), &[4.0, 6.0]);
        assert_eq!(v.matmul(&v).unwrap().item().unwrap(), 2.0);
        let s = Tensor::stack(&[&a, &b], 0).unwrap(); // (2,2,2)
        let r = s.matmul(&Tensor::eye(2)).unwrap();
        assert_eq!(r, s);
        let r2 = s.matmul(&s).unwrap();
        assert_eq!(&r2.data()[4..], &[67.0, 78.0, 91.0, 106.0]);
        assert!(a.matmul(&t("[[1, 2, 3]]")).is_err());
    }

    #[test]
    fn permute_and_transpose() {
        let a = Tensor::arange(0.0, 24.0, 1.0).unwrap().reshape(&[2, 3, 4]).unwrap();
        let p = a.permute(&[2, 0, 1]).unwrap();
        assert_eq!(p.shape(), &[4, 2, 3]);
        assert_eq!(p.get(&[1, 1, 2]).unwrap(), a.get(&[1, 2, 1]).unwrap());
        let m = t("[[1, 2, 3], [4, 5, 6]]");
        assert_eq!(m.t().unwrap().data(), &[1.0, 4.0, 2.0, 5.0, 3.0, 6.0]);
    }

    #[test]
    fn reshape_infers_one_size() {
        let a = Tensor::zeros(&[2, 6]);
        assert_eq!(a.reshape(&[3, -1]).unwrap().shape(), &[3, 4]);
        assert!(a.reshape(&[5, -1]).is_err());
        assert!(a.reshape(&[-1, -1]).is_err());
        // 4 * (2^62 + 3) wraps to 12
        assert!(a.reshape(&[4, (1 << 62) + 3]).is_err());
        assert!(a.reshape(&[1 << 32, 1 << 32, -1]).is_err());
    }

    #[test]
    fn randint_takes_the_whole_i64_range() {
        let r = Tensor::randint(i64::MIN, i64::MAX, &[64]).unwrap();
        assert_eq!(r.numel(), 64);
        assert!(Tensor::randint(0, 9, &[4611686018427387907, 4]).is_err());
    }

    #[test]
    fn slicing_and_joining() {
        let a = Tensor::arange(0.0, 12.0, 1.0).unwrap().reshape(&[3, 4]).unwrap();
        assert_eq!(a.slice(1, 1, 3, 1).unwrap().data(), &[1.0, 2.0, 5.0, 6.0, 9.0, 10.0]);
        assert_eq!(a.slice(0, -1, 3, 1).unwrap().data(), &[8.0, 9.0, 10.0, 11.0]);
        let c = Tensor::concat(&[&a, &a], 0).unwrap();
        assert_eq!(c.shape(), &[6, 4]);
        let c1 = Tensor::concat(&[&a, &a], 1).unwrap();
        assert_eq!(&c1.data()[..8], &[0.0, 1.0, 2.0, 3.0, 0.0, 1.0, 2.0, 3.0]);
    }

    #[test]
    fn softmax_rows_sum_to_one() {
        let a = t("[[1, 2, 3], [1000, 1000, 1000]]");
        let s = a.softmax(1).unwrap();
        for r in 0..2 {
            let row: f32 = s.data()[r * 3..r * 3 + 3].iter().sum();
            assert!((row - 1.0).abs() < 1e-6);
        }
        let l = a.log_softmax(1).unwrap();
        assert!((l.data()[3] - (1.0f32 / 3.0).ln()).abs() < 1e-5);
    }

    #[test]
    fn text_looks_like_numpy() {
        assert_eq!(t("[[1, 2.5], [3, 4]]").to_text(), "[[1, 2.5],\n [3, 4]]");
        assert_eq!(Tensor::scalar(0.125).to_text(), "0.125");
        let big = Tensor::zeros(&[2000]);
        assert!(big.to_text().contains("..."));
    }

    #[test]
    fn one_hot_and_where() {
        let y = t("[0, 2, 1]");
        assert_eq!(y.one_hot(3).unwrap().data(), &[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0]);
        let w = Tensor::where_(&t("[1, 0, 1]"), &t("[1, 2, 3]"), &Tensor::scalar(9.0)).unwrap();
        assert_eq!(w.data(), &[1.0, 9.0, 3.0]);
    }

    #[test]
    fn permute_fast_paths_match_element_by_element() {
        let x = Tensor::arange(0.0, 120.0, 1.0).unwrap().reshape(&[2, 3, 4, 5]).unwrap();
        for perm in [[0, 1, 3, 2], [2, 0, 1, 3], [1, 0, 2, 3], [3, 2, 1, 0]] {
            let y = x.permute(&perm).unwrap();
            let mut idx = [0isize; 4];
            for a in 0..2 {
                for b in 0..3 {
                    for c in 0..4 {
                        for d in 0..5 {
                            let old = [a, b, c, d];
                            for (k, &p) in perm.iter().enumerate() {
                                idx[k] = old[p] as isize;
                            }
                            let want = x.get(&old.map(|v| v as isize)).unwrap();
                            assert_eq!(y.get(&idx).unwrap(), want, "perm {perm:?} at {old:?}");
                        }
                    }
                }
            }
        }
        let m = Tensor::arange(0.0, 6.0, 1.0).unwrap().reshape(&[2, 3]).unwrap();
        assert_eq!(m.t().unwrap().data(), &[0.0, 3.0, 1.0, 4.0, 2.0, 5.0]);
    }
}
