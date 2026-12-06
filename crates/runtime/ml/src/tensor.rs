//! N-dimensional `f32` arrays (row-major, contiguous), like NumPy's `ndarray`.
//!
//! A tensor of shape `[]` is a scalar. Binary operations broadcast the way
//! NumPy does: shapes are aligned on the right and a size of 1 stretches.
//! Axes may be negative (`-1` is the last one).

use crate::{MlError, Result, bail, rng};

#[derive(Clone, Debug, PartialEq)]
pub struct Tensor {
    shape: Vec<usize>,
    data: Vec<f32>,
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

/// `dst` = the transpose of the `r` x `c` matrix `src`, in cache-sized blocks.
fn transpose_into(src: &[f32], dst: &mut [f32], r: usize, c: usize) {
    const B: usize = 32;
    for i0 in (0..r).step_by(B) {
        for j0 in (0..c).step_by(B) {
            for i in i0..(i0 + B).min(r) {
                for j in j0..(j0 + B).min(c) {
                    dst[j * r + i] = src[i * c + j];
                }
            }
        }
    }
}

/// Splits `n` into the parts before, at and after `axis` of `shape`.
fn split_axis(shape: &[usize], axis: usize) -> (usize, usize, usize) {
    (numel(&shape[..axis]), shape[axis], numel(&shape[axis + 1..]))
}

impl Tensor {
    // ------------------------------------------------------------------ making

    pub fn new(shape: &[usize], data: Vec<f32>) -> Result<Tensor> {
        if numel(shape) != data.len() {
            bail!("shape {} needs {} values, got {}", fmt_shape(shape), numel(shape), data.len());
        }
        Ok(Tensor { shape: shape.to_vec(), data })
    }

    pub fn scalar(v: f32) -> Tensor {
        Tensor { shape: vec![], data: vec![v] }
    }

    pub fn from_vec(data: Vec<f32>) -> Tensor {
        Tensor { shape: vec![data.len()], data }
    }

    pub fn full(shape: &[usize], v: f32) -> Tensor {
        Tensor { shape: shape.to_vec(), data: vec![v; numel(shape)] }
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
        for i in 0..n {
            t.data[i * n + i] = 1.0;
        }
        t
    }

    /// Uniform values in [0, 1).
    pub fn rand(shape: &[usize]) -> Tensor {
        let data = rng::with(|r| (0..numel(shape)).map(|_| r.uniform()).collect());
        Tensor { shape: shape.to_vec(), data }
    }

    /// Standard normal values.
    pub fn randn(shape: &[usize]) -> Tensor {
        let data = rng::with(|r| (0..numel(shape)).map(|_| r.normal()).collect());
        Tensor { shape: shape.to_vec(), data }
    }

    /// Whole numbers in [low, high).
    pub fn randint(low: i64, high: i64, shape: &[usize]) -> Result<Tensor> {
        if high <= low {
            bail!("randint needs high > low");
        }
        let span = (high - low) as usize;
        let data = rng::with(|r| (0..numel(shape)).map(|_| (low + r.below(span) as i64) as f32).collect());
        Ok(Tensor { shape: shape.to_vec(), data })
    }

    /// A random order of `0 .. n`.
    pub fn randperm(n: usize) -> Tensor {
        let mut idx: Vec<usize> = (0..n).collect();
        rng::with(|r| r.shuffle(&mut idx));
        Tensor::from_vec(idx.into_iter().map(|i| i as f32).collect())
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

    // ---------------------------------------------------------------- reading

    pub fn shape(&self) -> &[usize] {
        &self.shape
    }

    pub fn data(&self) -> &[f32] {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut [f32] {
        &mut self.data
    }

    pub fn into_data(self) -> Vec<f32> {
        self.data
    }

    pub fn numel(&self) -> usize {
        self.data.len()
    }

    pub fn ndim(&self) -> usize {
        self.shape.len()
    }

    /// The value of a one-element tensor.
    pub fn item(&self) -> Result<f32> {
        if self.data.len() != 1 {
            bail!("item needs one value, the tensor has {} (shape {})", self.data.len(), fmt_shape(&self.shape));
        }
        Ok(self.data[0])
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
        Ok(self.data[self.offset(index)?])
    }

    pub fn set(&mut self, index: &[isize], v: f32) -> Result<()> {
        let o = self.offset(index)?;
        self.data[o] = v;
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
                known *= d as usize;
                out.push(d as usize);
            }
        }
        if let Some(i) = infer {
            if known == 0 || !self.numel().is_multiple_of(known) {
                bail!("cannot reshape {} values to {:?}", self.numel(), shape);
            }
            out[i] = self.numel() / known;
        }
        if numel(&out) != self.numel() {
            bail!("cannot reshape shape {} ({} values) to {}", fmt_shape(&self.shape), self.numel(), fmt_shape(&out));
        }
        Ok(Tensor { shape: out, data: self.data.clone() })
    }

    pub fn reshape_dims(&self, shape: &[usize]) -> Result<Tensor> {
        let s: Vec<isize> = shape.iter().map(|&d| d as isize).collect();
        self.reshape(&s)
    }

    /// One axis: `[2, 3, 4]` -> `[24]`.
    pub fn flatten(&self) -> Tensor {
        Tensor { shape: vec![self.numel()], data: self.data.clone() }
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
        let mut data = Vec::with_capacity(self.numel());
        if n >= 2 && perm[n - 1] == n - 2 && perm[n - 2] == n - 1 && perm[..n - 2].iter().enumerate().all(|(i, &p)| i == p) {
            // a matrix transpose, or a stack of them (attention's keys): blocked, one matrix at a time
            let (r, c) = (self.shape[n - 2], self.shape[n - 1]);
            data.resize(self.numel(), 0.0);
            if r * c > 0 {
                for (src, dst) in self.data.chunks(r * c).zip(data.chunks_mut(r * c)) {
                    transpose_into(src, dst, r, c);
                }
            }
            return Ok(Tensor { shape: new_shape, data });
        }
        if n > 1 && perm[n - 1] == n - 1 {
            // the last axis stays (heads split from or joined to the features): whole rows move
            let row = self.shape[n - 1];
            let mut idx = vec![0usize; n - 1];
            let rows = self.numel() / row.max(1);
            for _ in 0..rows {
                let off: usize = idx.iter().zip(&src_st).map(|(i, s)| i * s).sum();
                data.extend_from_slice(&self.data[off..off + row]);
                for k in (0..n - 1).rev() {
                    idx[k] += 1;
                    if idx[k] < new_shape[k] {
                        break;
                    }
                    idx[k] = 0;
                }
            }
            return Ok(Tensor { shape: new_shape, data });
        }
        // trailing axes that stay in place move as contiguous runs
        let keep = (0..n).take_while(|&i| perm[n - 1 - i] == n - 1 - i).count();
        if keep > 0 && keep < n && self.numel() > 0 {
            let run = numel(&self.shape[n - keep..]);
            let lead = n - keep;
            let mut idx = vec![0usize; lead];
            for _ in 0..self.numel() / run {
                let off: usize = idx.iter().zip(&src_st[..lead]).map(|(i, s)| i * s).sum();
                data.extend_from_slice(&self.data[off..off + run]);
                for k in (0..lead).rev() {
                    idx[k] += 1;
                    if idx[k] < new_shape[k] {
                        break;
                    }
                    idx[k] = 0;
                }
            }
            return Ok(Tensor { shape: new_shape, data });
        }
        let mut idx = vec![0usize; n];
        for _ in 0..self.numel() {
            let off: usize = idx.iter().zip(&src_st).map(|(i, s)| i * s).sum();
            data.push(self.data[off]);
            for k in (0..n).rev() {
                idx[k] += 1;
                if idx[k] < new_shape[k] {
                    break;
                }
                idx[k] = 0;
            }
        }
        Ok(Tensor { shape: new_shape, data })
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
        Ok(Tensor { shape: s, data: self.data.clone() })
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
        Ok(Tensor { shape: s, data: self.data.clone() })
    }

    /// The values repeated to `shape` (broadcasting).
    pub fn broadcast_to(&self, shape: &[usize]) -> Result<Tensor> {
        if broadcast_shape(&self.shape, shape)? != shape {
            bail!("shape {} does not broadcast to {}", fmt_shape(&self.shape), fmt_shape(shape));
        }
        let z = Tensor::zeros(shape);
        z.zip_with(self, |_, b| b)
    }

    /// Sums a broadcast result back down to `shape` (the gradient of broadcasting).
    pub fn sum_to_shape(&self, shape: &[usize]) -> Result<Tensor> {
        if self.shape == shape {
            return Ok(self.clone());
        }
        let mut t = self.clone();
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
        Tensor { shape: self.shape.clone(), data: self.data.iter().map(|&x| f(x)).collect() }
    }

    /// `f(a, b)` over the broadcast shape of the two tensors.
    pub fn zip_with(&self, other: &Tensor, f: impl Fn(f32, f32) -> f32) -> Result<Tensor> {
        if self.shape == other.shape {
            let data = self.data.iter().zip(&other.data).map(|(&a, &b)| f(a, b)).collect();
            return Ok(Tensor { shape: self.shape.clone(), data });
        }
        if other.numel() == 1 {
            let b = other.data[0];
            let shape = broadcast_shape(&self.shape, &other.shape)?;
            return Ok(Tensor { shape, data: self.data.iter().map(|&a| f(a, b)).collect() });
        }
        if self.numel() == 1 {
            let a = self.data[0];
            let shape = broadcast_shape(&self.shape, &other.shape)?;
            return Ok(Tensor { shape, data: other.data.iter().map(|&b| f(a, b)).collect() });
        }
        let shape = broadcast_shape(&self.shape, &other.shape)?;
        let n = shape.len();
        let bst = |s: &[usize]| -> Vec<usize> {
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
        };
        let (sa, sb) = (bst(&self.shape), bst(&other.shape));
        let total = numel(&shape);
        let mut data = Vec::with_capacity(total);
        if total == 0 {
            return Ok(Tensor { shape, data });
        }
        // Neighbouring axes that both sides walk the same way become one axis, so
        // (N, C, H, W) + (1, C, 1, 1) runs as (N, C, H*W) with a long inner loop.
        let (mut dims, mut ca, mut cb) = (vec![shape[n - 1]], vec![sa[n - 1]], vec![sb[n - 1]]);
        for k in (0..n - 1).rev() {
            let (d, a, b) = (shape[k], sa[k], sb[k]);
            let (id, ia, ib) = (dims[0], ca[0], cb[0]);
            let joins = |outer: usize, inner: usize| (outer == 0 && inner == 0) || (inner != 0 && outer == inner * id);
            if d == 1 {
                continue;
            }
            if id == 1 {
                (dims[0], ca[0], cb[0]) = (d, a, b);
            } else if joins(a, ia) && joins(b, ib) {
                dims[0] = d * id;
            } else {
                dims.insert(0, d);
                ca.insert(0, a);
                cb.insert(0, b);
            }
        }
        let m = dims.len();
        // the last axis runs as a tight loop
        let last = dims[m - 1];
        let (la, lb) = (ca[m - 1], cb[m - 1]);
        let mut idx = vec![0usize; m];
        let mut done = 0;
        while done < total {
            let mut oa = 0;
            let mut ob = 0;
            for k in 0..m - 1 {
                oa += idx[k] * ca[k];
                ob += idx[k] * cb[k];
            }
            match (la, lb) {
                (1, 1) => data.extend(self.data[oa..oa + last].iter().zip(&other.data[ob..ob + last]).map(|(&x, &y)| f(x, y))),
                (1, 0) => {
                    let y = other.data[ob];
                    data.extend(self.data[oa..oa + last].iter().map(|&x| f(x, y)));
                }
                (0, 1) => {
                    let x = self.data[oa];
                    data.extend(other.data[ob..ob + last].iter().map(|&y| f(x, y)));
                }
                _ => {
                    for j in 0..last {
                        data.push(f(self.data[oa + j * la], other.data[ob + j * lb]));
                    }
                }
            }
            done += last;
            for k in (0..m - 1).rev() {
                idx[k] += 1;
                if idx[k] < dims[k] {
                    break;
                }
                idx[k] = 0;
            }
        }
        Ok(Tensor { shape, data })
    }

    pub fn add(&self, o: &Tensor) -> Result<Tensor> {
        self.zip_with(o, |a, b| a + b)
    }
    pub fn sub(&self, o: &Tensor) -> Result<Tensor> {
        self.zip_with(o, |a, b| a - b)
    }
    pub fn mul(&self, o: &Tensor) -> Result<Tensor> {
        self.zip_with(o, |a, b| a * b)
    }
    pub fn div(&self, o: &Tensor) -> Result<Tensor> {
        self.zip_with(o, |a, b| a / b)
    }
    pub fn pow(&self, o: &Tensor) -> Result<Tensor> {
        self.zip_with(o, f32::powf)
    }
    pub fn maximum(&self, o: &Tensor) -> Result<Tensor> {
        self.zip_with(o, f32::max)
    }
    pub fn minimum(&self, o: &Tensor) -> Result<Tensor> {
        self.zip_with(o, f32::min)
    }
    pub fn add_scalar(&self, s: f32) -> Tensor {
        self.map(|a| a + s)
    }
    pub fn mul_scalar(&self, s: f32) -> Tensor {
        self.map(|a| a * s)
    }

    /// In place `self += o * s` (same shape), for optimizers and gradients.
    pub fn add_scaled_(&mut self, o: &Tensor, s: f32) -> Result<()> {
        if self.shape != o.shape {
            bail!("shapes {} and {} differ", fmt_shape(&self.shape), fmt_shape(&o.shape));
        }
        for (a, &b) in self.data.iter_mut().zip(&o.data) {
            *a += b * s;
        }
        Ok(())
    }

    /// 1 where `cond` is not 0, else 0.
    pub fn where_(cond: &Tensor, a: &Tensor, b: &Tensor) -> Result<Tensor> {
        let sel = cond.zip_with(a, |c, x| if c != 0.0 { x } else { f32::NAN })?;
        let shape = broadcast_shape(sel.shape(), b.shape())?;
        let sel = sel.broadcast_to(&shape)?;
        let cb = cond.broadcast_to(&shape)?;
        let bb = b.broadcast_to(&shape)?;
        let data = sel.data.iter().zip(&cb.data).zip(&bb.data).map(|((&x, &c), &y)| if c != 0.0 { x } else { y }).collect();
        Ok(Tensor { shape, data })
    }

    pub fn clip(&self, lo: f32, hi: f32) -> Tensor {
        self.map(|x| x.clamp(lo, hi))
    }

    // ------------------------------------------------------------- reductions

    /// Folds `axis` with `f`, starting from `init`.
    fn fold_axis(&self, axis: usize, keepdim: bool, init: f32, f: impl Fn(f32, f32) -> f32) -> Tensor {
        let (outer, n, inner) = split_axis(&self.shape, axis);
        let mut data = vec![init; outer * inner];
        for o in 0..outer {
            let dst = &mut data[o * inner..(o + 1) * inner];
            for i in 0..n {
                let src = &self.data[(o * n + i) * inner..(o * n + i + 1) * inner];
                for (d, &s) in dst.iter_mut().zip(src) {
                    *d = f(*d, s);
                }
            }
        }
        let mut shape = self.shape.clone();
        if keepdim {
            shape[axis] = 1;
        } else {
            shape.remove(axis);
        }
        Tensor { shape, data }
    }

    pub fn sum(&self) -> f32 {
        // pairwise-ish: sum in f64 to keep large sums accurate
        self.data.iter().map(|&x| x as f64).sum::<f64>() as f32
    }

    pub fn mean(&self) -> f32 {
        if self.data.is_empty() { f32::NAN } else { self.sum() / self.numel() as f32 }
    }

    pub fn max(&self) -> f32 {
        self.data.iter().copied().fold(f32::NEG_INFINITY, f32::max)
    }

    pub fn min(&self) -> f32 {
        self.data.iter().copied().fold(f32::INFINITY, f32::min)
    }

    pub fn sum_axis(&self, axis: usize, keepdim: bool) -> Result<Tensor> {
        if axis >= self.ndim() {
            bail!("axis {axis} is out of range for shape {}", fmt_shape(&self.shape));
        }
        Ok(self.fold_axis(axis, keepdim, 0.0, |a, b| a + b))
    }

    pub fn mean_axis(&self, axis: usize, keepdim: bool) -> Result<Tensor> {
        let n = self.shape.get(axis).copied().unwrap_or(1).max(1) as f32;
        Ok(self.sum_axis(axis, keepdim)?.mul_scalar(1.0 / n))
    }

    pub fn max_axis(&self, axis: usize, keepdim: bool) -> Result<Tensor> {
        if axis >= self.ndim() {
            bail!("axis {axis} is out of range");
        }
        Ok(self.fold_axis(axis, keepdim, f32::NEG_INFINITY, f32::max))
    }

    pub fn min_axis(&self, axis: usize, keepdim: bool) -> Result<Tensor> {
        if axis >= self.ndim() {
            bail!("axis {axis} is out of range");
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
        let s: f64 = self.data.iter().map(|&x| ((x - m) as f64).powi(2)).sum();
        (s / (self.numel().saturating_sub(ddof)).max(1) as f64) as f32
    }

    /// Index of the largest (`largest`) or smallest value along an axis.
    pub fn arg_axis(&self, axis: usize, keepdim: bool, largest: bool) -> Result<Tensor> {
        if axis >= self.ndim() {
            bail!("axis {axis} is out of range");
        }
        let (outer, n, inner) = split_axis(&self.shape, axis);
        let mut data = vec![0.0; outer * inner];
        for o in 0..outer {
            for j in 0..inner {
                let mut best = 0;
                let mut bv = self.data[o * n * inner + j];
                for i in 1..n {
                    let v = self.data[(o * n + i) * inner + j];
                    if (largest && v > bv) || (!largest && v < bv) {
                        bv = v;
                        best = i;
                    }
                }
                data[o * inner + j] = best as f32;
            }
        }
        let mut shape = self.shape.clone();
        if keepdim {
            shape[axis] = 1;
        } else {
            shape.remove(axis);
        }
        Ok(Tensor { shape, data })
    }

    /// Flat index of the largest value.
    pub fn argmax(&self) -> usize {
        let mut best = 0;
        for (i, &v) in self.data.iter().enumerate() {
            if v > self.data[best] {
                best = i;
            }
        }
        best
    }

    pub fn argmin(&self) -> usize {
        let mut best = 0;
        for (i, &v) in self.data.iter().enumerate() {
            if v < self.data[best] {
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
        let mut t = self.clone();
        for o in 0..outer {
            for i in 1..n {
                for j in 0..inner {
                    let prev = t.data[(o * n + i - 1) * inner + j];
                    t.data[(o * n + i) * inner + j] += prev;
                }
            }
        }
        Ok(t)
    }

    /// Softmax along an axis (stable: the maximum is subtracted first).
    pub fn softmax(&self, axis: usize) -> Result<Tensor> {
        let m = self.max_axis(axis, true)?;
        let e = self.sub(&m)?.map(f32::exp);
        let s = e.sum_axis(axis, true)?;
        e.div(&s)
    }

    pub fn log_softmax(&self, axis: usize) -> Result<Tensor> {
        let m = self.max_axis(axis, true)?;
        let z = self.sub(&m)?;
        let lse = z.map(f32::exp).sum_axis(axis, true)?.map(f32::ln);
        z.sub(&lse)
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
                let s: f64 = a.data.iter().zip(&b.data).map(|(&x, &y)| x as f64 * y as f64).sum();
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
            _ => {
                let (m, k) = (a.shape[a.ndim() - 2], a.shape[a.ndim() - 1]);
                let (k2, n) = (b.shape[b.ndim() - 2], b.shape[b.ndim() - 1]);
                if k != k2 {
                    bail!("matmul of {} and {}: inner sizes {k} and {k2} differ", fmt_shape(&a.shape), fmt_shape(&b.shape));
                }
                if b.ndim() == 2 {
                    // [..., m, k] x [k, n]: one big product
                    let rows = a.numel() / k.max(1);
                    let data = crate::backend::matmul(&a.data, &b.data, rows, k, n);
                    let mut shape = a.shape.clone();
                    *shape.last_mut().unwrap() = n;
                    return Tensor::new(&shape, data);
                }
                let ba = &a.shape[..a.ndim() - 2];
                let bb = &b.shape[..b.ndim() - 2];
                let batch = broadcast_shape(ba, bb)?;
                let mut sa = batch.clone();
                sa.extend([m, k]);
                let mut sb = batch.clone();
                sb.extend([k, n]);
                // stacks of one shape (attention's (N, H, T, D) products) are used in place
                let a2 = if a.shape == sa { std::borrow::Cow::Borrowed(a) } else { std::borrow::Cow::Owned(a.broadcast_to(&sa)?) };
                let b2 = if b.shape == sb { std::borrow::Cow::Borrowed(b) } else { std::borrow::Cow::Owned(b.broadcast_to(&sb)?) };
                let nb = numel(&batch);
                let mut data = Vec::with_capacity(nb * m * n);
                for i in 0..nb {
                    data.extend(crate::backend::matmul(
                        &a2.data[i * m * k..(i + 1) * m * k],
                        &b2.data[i * k * n..(i + 1) * k * n],
                        m,
                        k,
                        n,
                    ));
                }
                let mut shape = batch;
                shape.extend([m, n]);
                Tensor::new(&shape, data)
            }
        }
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
        let mut data = Vec::with_capacity(outer * idx.len() * inner);
        for o in 0..outer {
            for &i in idx {
                data.extend_from_slice(&self.data[(o * n + i) * inner..(o * n + i + 1) * inner]);
            }
        }
        let mut shape = self.shape.clone();
        shape[axis] = idx.len();
        Ok(Tensor { shape, data })
    }

    /// Joins tensors along an existing axis.
    pub fn concat(parts: &[&Tensor], axis: usize) -> Result<Tensor> {
        let Some(first) = parts.first() else { bail!("concat needs at least one tensor") };
        if axis >= first.ndim() {
            bail!("axis {axis} is out of range for concat");
        }
        for p in parts {
            if p.ndim() != first.ndim()
                || p.shape.iter().zip(&first.shape).enumerate().any(|(i, (a, b))| i != axis && a != b)
            {
                bail!("concat of shapes {} and {}", fmt_shape(&first.shape), fmt_shape(&p.shape));
            }
        }
        let outer = numel(&first.shape[..axis]);
        let inner = numel(&first.shape[axis + 1..]);
        let total: usize = parts.iter().map(|p| p.shape[axis]).sum();
        let mut data = Vec::with_capacity(outer * total * inner);
        for o in 0..outer {
            for p in parts {
                let w = p.shape[axis] * inner;
                data.extend_from_slice(&p.data[o * w..(o + 1) * w]);
            }
        }
        let mut shape = first.shape.clone();
        shape[axis] = total;
        Ok(Tensor { shape, data })
    }

    /// Joins tensors of one shape along a new axis.
    pub fn stack(parts: &[&Tensor], axis: usize) -> Result<Tensor> {
        let ups: Vec<Tensor> = parts.iter().map(|p| p.unsqueeze(axis as isize)).collect::<Result<_>>()?;
        let refs: Vec<&Tensor> = ups.iter().collect();
        Tensor::concat(&refs, axis)
    }

    /// One-hot rows: `[n]` class numbers -> `[n, classes]`.
    pub fn one_hot(&self, classes: usize) -> Result<Tensor> {
        let mut out = Tensor::zeros(&[self.numel(), classes]);
        for (i, &c) in self.data.iter().enumerate() {
            let c = c as isize;
            if c < 0 || c as usize >= classes {
                bail!("class {c} is out of range for {classes} classes");
            }
            out.data[i * classes + c as usize] = 1.0;
        }
        Ok(out)
    }

    // ----------------------------------------------------------------- text

    /// NumPy-like text: `[[1, 2.5], [3, 4]]`; long axes show their ends around `...`.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        if self.ndim() == 0 {
            out.push_str(&fmt_num(self.data[0]));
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
                        out.push_str(&fmt_num(self.data[o]));
                    } else {
                        self.write_level(out, axis + 1, o, st, summarize);
                    }
                }
            }
        }
        out.push(']');
    }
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
