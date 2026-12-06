//! More operators: Einsum, scatter and gather by index tuples, OneHot,
//! Unique, Compress, ReverseSequence, Det, normalizations (LRN,
//! LpNormalization, MeanVarianceNormalization), random tensors, EyeLike,
//! CenterCropPad and the Fourier transforms (DFT, STFT). The image operators
//! of this group (RoiAlign, GridSample, AffineGrid, Col2Im,
//! NonMaxSuppression) are in `image.rs`.

use std::collections::HashMap;

use super::ops::{Ins, axis, flag, ints, need, opt, same, scalar_of, split3};
use super::{Kind, Node, Value, image, proto};
use crate::rng::Rng;
use crate::tensor::{Tensor, fmt_shape, strides};
use crate::{MlError, Result, bail};

pub(super) fn run(n: &Node, ins: &Ins, opset: i64) -> Result<Vec<Value>> {
    let x = || need(ins, 0);
    let one = |v: Value| Ok(vec![v]);
    match n.op.as_str() {
        "Einsum" => {
            let vals: Vec<&Value> = ins.iter().flatten().copied().collect();
            one(einsum(&n.text("equation", ""), &vals)?)
        }
        "ScatterND" => one(scatter_nd(n, x()?, need(ins, 1)?, need(ins, 2)?)?),
        "ScatterElements" | "Scatter" => one(scatter_elements(n, x()?, need(ins, 1)?, need(ins, 2)?)?),
        "GatherND" => one(gather_nd(n, x()?, need(ins, 1)?)?),
        "OneHot" => one(one_hot(n, x()?, need(ins, 1)?, need(ins, 2)?)?),
        "Unique" => unique(n, x()?),
        "Compress" => one(compress(n, x()?, need(ins, 1)?)?),
        "ReverseSequence" => one(reverse_sequence(n, x()?, need(ins, 1)?)?),
        "Det" => one(Value::float(det(&x()?.t)?)),
        "LRN" => one(Value::float(lrn(n, &x()?.t)?)),
        "LpNormalization" => one(Value::float(lp_norm(n, &x()?.t)?)),
        "MeanVarianceNormalization" => one(Value::float(mvn(n, &x()?.t)?)),
        "EyeLike" => one(eye_like(n, x()?)?),
        "RandomNormal" | "RandomUniform" | "RandomNormalLike" | "RandomUniformLike" => one(random(n, opt(ins, 0))?),
        "Bernoulli" => one(bernoulli(n, x()?)?),
        "Multinomial" => one(multinomial(n, &x()?.t)?),
        "CenterCropPad" => one(center_crop_pad(n, x()?, &ints(need(ins, 1)?))?),
        "DFT" => one(Value::float(dft_op(n, ins, opset)?)),
        "STFT" => one(Value::float(stft(n, ins)?)),
        "RoiAlign" => one(Value::float(image::roi_align(n, ins, opset)?)),
        "GridSample" => one(Value::float(image::grid_sample(n, &x()?.t, &need(ins, 1)?.t)?)),
        "AffineGrid" => one(Value::float(image::affine_grid(n, &x()?.t, &ints(need(ins, 1)?))?)),
        "Col2Im" => one(Value::float(image::col2im(n, &x()?.t, &ints(need(ins, 1)?), &ints(need(ins, 2)?))?)),
        "NonMaxSuppression" => one(Value::int(image::nms(n, ins)?)),
        other => bail!("operator {other} is not supported"),
    }
}

/// The coordinates of flat position `p` in a tensor of `shape` (`st` its strides).
fn coords(mut p: usize, st: &[usize], out: &mut [usize]) {
    for (c, &s) in out.iter_mut().zip(st) {
        *c = p / s;
        p %= s;
    }
}

/// A possibly negative index into an axis of `len`.
fn index(i: i64, len: usize) -> Result<usize> {
    let j = if i < 0 { i + len as i64 } else { i };
    if j < 0 || j >= len as i64 {
        bail!("index {i} is out of range for an axis of {len}");
    }
    Ok(j as usize)
}

/// How a scatter combines an update with the value already there.
fn reduction(n: &Node) -> Result<fn(f32, f32) -> f32> {
    Ok(match n.text("reduction", "none").as_str() {
        "none" => |_, u| u,
        "add" => |a, u| a + u,
        "mul" => |a, u| a * u,
        "max" => f32::max,
        "min" => f32::min,
        other => bail!("reduction {other} is not supported"),
    })
}

// ------------------------------------------------------------------ Einsum

/// A label of an Einsum axis: a letter, or one of the axes an ellipsis stands for.
type Label = u32;
const ELLIPSIS: Label = 1000;

/// The labels of one Einsum term; `...` stands for `dots` axes.
fn labels(term: &str, dots: usize, max_dots: usize) -> Result<Vec<Label>> {
    let mut out = Vec::new();
    let mut rest = term;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("...") {
            out.extend((max_dots - dots..max_dots).map(|k| ELLIPSIS + k as Label));
            rest = r;
        } else {
            let c = rest.chars().next().unwrap_or(' ');
            if !c.is_ascii_alphabetic() {
                bail!("Einsum equation term \"{term}\" has the character {c:?}");
            }
            out.push(c as Label);
            rest = &rest[1..];
        }
    }
    Ok(out)
}

/// Sums `t` over the axes whose labels `keep` rejects.
fn sum_out(t: Tensor, labs: Vec<Label>, keep: impl Fn(Label) -> bool) -> Result<(Tensor, Vec<Label>)> {
    let mut t = t;
    let mut kept = Vec::new();
    for (a, &l) in labs.iter().enumerate().rev() {
        if keep(l) {
            kept.push(l);
        } else {
            t = t.sum_axis(a, false)?;
        }
    }
    kept.reverse();
    Ok((t, kept))
}

/// Takes the diagonal of axes with the same label, so every label appears once.
fn diagonal(t: &Tensor, labs: &[Label]) -> Result<(Tensor, Vec<Label>)> {
    let mut uniq: Vec<Label> = Vec::new();
    for &l in labs {
        if !uniq.contains(&l) {
            uniq.push(l);
        }
    }
    if uniq.len() == labs.len() {
        return Ok((t.clone(), uniq));
    }
    let mut shape = Vec::with_capacity(uniq.len());
    for &u in &uniq {
        let sizes: Vec<usize> = labs.iter().zip(t.shape()).filter(|(l, _)| **l == u).map(|(_, &s)| s).collect();
        if sizes.iter().any(|&s| s != sizes[0]) {
            bail!("Einsum: the axes of one label have different sizes {sizes:?}");
        }
        shape.push(sizes[0]);
    }
    let ist = strides(t.shape());
    // the input stride each output axis moves by: the sum over the axes of its label
    let step: Vec<usize> = uniq.iter().map(|&u| labs.iter().zip(&ist).filter(|(l, _)| **l == u).map(|(_, &s)| s).sum()).collect();
    let ost = strides(&shape);
    let count: usize = shape.iter().product();
    let mut c = vec![0usize; shape.len()];
    let data: Vec<f32> = (0..count)
        .map(|p| {
            coords(p, &ost, &mut c);
            t.data()[c.iter().zip(&step).map(|(a, b)| a * b).sum::<usize>()]
        })
        .collect();
    Ok((Tensor::new(&shape, data)?, uniq))
}

fn permuted(t: &Tensor, labs: &[Label], order: &[Label]) -> Result<Tensor> {
    let perm: Vec<usize> = order.iter().map(|l| labs.iter().position(|x| x == l).unwrap_or(0)).collect();
    if perm.iter().enumerate().all(|(i, &p)| i == p) { Ok(t.clone()) } else { t.permute(&perm) }
}

fn einsum(eq: &str, vals: &[&Value]) -> Result<Value> {
    let eq: String = eq.chars().filter(|c| !c.is_whitespace()).collect();
    let (lhs, rhs) = match eq.split_once("->") {
        Some((l, r)) => (l, Some(r)),
        None => (eq.as_str(), None),
    };
    let terms: Vec<&str> = lhs.split(',').collect();
    if terms.len() != vals.len() {
        bail!("Einsum equation \"{eq}\" has {} terms for {} inputs", terms.len(), vals.len());
    }
    let letters = |t: &str| t.replace("...", "").len();
    let dots: Vec<usize> = terms
        .iter()
        .zip(vals)
        .map(|(t, v)| {
            let l = letters(t);
            if t.contains("...") {
                v.t.ndim().checked_sub(l).ok_or_else(|| MlError(format!("Einsum term \"{t}\" has more letters than its input {} has axes", fmt_shape(v.t.shape()))))
            } else if l != v.t.ndim() {
                Err(MlError(format!("Einsum term \"{t}\" does not fit an input of shape {}", fmt_shape(v.t.shape()))))
            } else {
                Ok(0)
            }
        })
        .collect::<Result<_>>()?;
    let max_dots = dots.iter().copied().max().unwrap_or(0);
    let mut ops: Vec<(Tensor, Vec<Label>)> = Vec::new();
    for ((t, v), &d) in terms.iter().zip(vals).zip(&dots) {
        let labs = labels(t, d, max_dots)?;
        ops.push(diagonal(&v.t, &labs)?);
    }
    let out: Vec<Label> = match rhs {
        Some(r) => labels(r, if r.contains("...") { max_dots } else { 0 }, max_dots)?,
        None => {
            let mut once: Vec<Label> = Vec::new();
            let all: Vec<Label> = terms.iter().flat_map(|t| t.chars().filter(|c| c.is_ascii_alphabetic()).map(|c| c as Label)).collect();
            for &l in &all {
                if all.iter().filter(|&&x| x == l).count() == 1 {
                    once.push(l);
                }
            }
            once.sort_unstable();
            (0..max_dots).map(|k| ELLIPSIS + k as Label).chain(once).collect()
        }
    };
    // the size of each label; an ellipsis axis of size 1 broadcasts
    let mut size: HashMap<Label, usize> = HashMap::new();
    for (t, labs) in &ops {
        for (&l, &s) in labs.iter().zip(t.shape()) {
            let e = size.entry(l).or_insert(s);
            if *e == 1 {
                *e = s;
            } else if s != 1 && s != *e {
                bail!("Einsum: sizes {} and {s} of one label do not match", *e);
            }
        }
    }
    let mut ops: Vec<(Tensor, Vec<Label>)> = ops
        .into_iter()
        .map(|(t, labs)| {
            let full: Vec<usize> = labs.iter().map(|l| size[l]).collect();
            if full.as_slice() == t.shape() { Ok((t, labs)) } else { Ok((t.broadcast_to(&full)?, labs)) }
        })
        .collect::<Result<_>>()?;
    let needed_after = |ops: &[(Tensor, Vec<Label>)], from: usize, l: Label| out.contains(&l) || ops[from..].iter().any(|(_, ls)| ls.contains(&l));
    let (t0, l0) = ops.remove(0);
    let (mut acc, mut acc_l) = sum_out(t0, l0, |l| needed_after(&ops, 0, l))?;
    while !ops.is_empty() {
        let (tb, lb) = ops.remove(0);
        let (tb, lb) = sum_out(tb, lb, |l| acc_l.contains(&l) || needed_after(&ops, 0, l))?;
        let (ta, la) = sum_out(acc, acc_l, |l| lb.contains(&l) || needed_after(&ops, 0, l))?;
        let keep = |l: Label| needed_after(&ops, 0, l);
        let batch: Vec<Label> = la.iter().copied().filter(|l| lb.contains(l) && keep(*l)).collect();
        let contract: Vec<Label> = la.iter().copied().filter(|l| lb.contains(l) && !keep(*l)).collect();
        let left: Vec<Label> = la.iter().copied().filter(|l| !lb.contains(l)).collect();
        let right: Vec<Label> = lb.iter().copied().filter(|l| !la.contains(l)).collect();
        let prod = |ls: &[Label]| ls.iter().map(|l| size[l]).product::<usize>();
        let (nb, nl, nc, nr) = (prod(&batch), prod(&left), prod(&contract), prod(&right));
        let a_order: Vec<Label> = batch.iter().chain(&left).chain(&contract).copied().collect();
        let b_order: Vec<Label> = batch.iter().chain(&contract).chain(&right).copied().collect();
        let a = permuted(&ta, &la, &a_order)?.reshape_dims(&[nb, nl, nc])?;
        let b = permuted(&tb, &lb, &b_order)?.reshape_dims(&[nb, nc, nr])?;
        let shape: Vec<usize> = batch.iter().chain(&left).chain(&right).map(|l| size[l]).collect();
        acc = a.matmul(&b)?.reshape_dims(&shape)?;
        acc_l = batch.iter().chain(&left).chain(&right).copied().collect();
    }
    let (acc, acc_l) = sum_out(acc, acc_l, |l| out.contains(&l))?;
    if let Some(l) = out.iter().find(|l| !acc_l.contains(l)) {
        bail!("Einsum output label {:?} is not in any input", char::from_u32(*l).unwrap_or('?'));
    }
    let t = permuted(&acc, &acc_l, &out)?;
    let t = if out.is_empty() { t.reshape_dims(&[])? } else { t };
    Ok(if vals.iter().all(|v| v.kind == Kind::Int) { Value::int(t) } else { Value::float(t) })
}

// ------------------------------------------------------------------ indexing

fn scatter_nd(n: &Node, data: &Value, indices: &Value, updates: &Value) -> Result<Value> {
    let ds = data.t.shape();
    let is = indices.t.shape();
    let Some(&k) = is.last() else { bail!("ScatterND indices need at least one axis") };
    if k > ds.len() {
        bail!("ScatterND index tuples of {k} do not fit data {}", fmt_shape(ds));
    }
    let slice: usize = ds[k..].iter().product();
    let count: usize = is[..is.len() - 1].iter().product();
    if updates.t.numel() != count * slice {
        bail!("ScatterND updates {} do not fit indices {} into data {}", fmt_shape(updates.t.shape()), fmt_shape(is), fmt_shape(ds));
    }
    let st = strides(ds);
    let f = reduction(n)?;
    let mut out = data.t.data().to_vec();
    let (idx, up) = (indices.t.data(), updates.t.data());
    for i in 0..count {
        let mut off = 0;
        for j in 0..k {
            off += index(idx[i * k + j] as i64, ds[j])? * st[j];
        }
        for (o, &u) in out[off..off + slice].iter_mut().zip(&up[i * slice..(i + 1) * slice]) {
            *o = f(*o, u);
        }
    }
    Ok(same(data, Tensor::new(ds, out)?))
}

fn scatter_elements(n: &Node, data: &Value, indices: &Value, updates: &Value) -> Result<Value> {
    let ds = data.t.shape();
    let rank = ds.len();
    let a = axis(n.int("axis", 0), rank)?;
    if indices.t.shape() != updates.t.shape() || indices.t.ndim() != rank {
        bail!("ScatterElements indices {} and updates {} do not fit data {}", fmt_shape(indices.t.shape()), fmt_shape(updates.t.shape()), fmt_shape(ds));
    }
    let (dst, ist) = (strides(ds), strides(indices.t.shape()));
    let f = reduction(n)?;
    let mut out = data.t.data().to_vec();
    let mut c = vec![0usize; rank];
    for (p, (&iv, &u)) in indices.t.data().iter().zip(updates.t.data()).enumerate() {
        coords(p, &ist, &mut c);
        c[a] = index(iv as i64, ds[a])?;
        if c.iter().zip(ds).any(|(x, d)| x >= d) {
            bail!("ScatterElements indices {} do not fit data {}", fmt_shape(indices.t.shape()), fmt_shape(ds));
        }
        let off: usize = c.iter().zip(&dst).map(|(x, s)| x * s).sum();
        out[off] = f(out[off], u);
    }
    Ok(same(data, Tensor::new(ds, out)?))
}

fn gather_nd(n: &Node, data: &Value, indices: &Value) -> Result<Value> {
    let ds = data.t.shape();
    let is = indices.t.shape();
    let b = n.int("batch_dims", 0).max(0) as usize;
    let Some(&k) = is.last() else { bail!("GatherND indices need at least one axis") };
    if b + k > ds.len() || b >= is.len() || ds[..b] != is[..b] {
        bail!("GatherND indices {} do not fit data {} with {b} batch axes", fmt_shape(is), fmt_shape(ds));
    }
    let batches: usize = ds[..b].iter().product();
    let per: usize = is[b..is.len() - 1].iter().product();
    let slab: usize = ds[b..].iter().product();
    let slice: usize = ds[b + k..].iter().product();
    let st = strides(&ds[b..]);
    let (idx, src) = (indices.t.data(), data.t.data());
    let mut out = Vec::with_capacity(batches * per * slice);
    for bi in 0..batches {
        for i in 0..per {
            let mut off = bi * slab;
            for j in 0..k {
                off += index(idx[(bi * per + i) * k + j] as i64, ds[b + j])? * st[j];
            }
            out.extend_from_slice(&src[off..off + slice]);
        }
    }
    let mut shape: Vec<usize> = is[..is.len() - 1].to_vec();
    shape.extend_from_slice(&ds[b + k..]);
    Ok(same(data, Tensor::new(&shape, out)?))
}

fn one_hot(n: &Node, indices: &Value, depth: &Value, values: &Value) -> Result<Value> {
    let d = scalar_of(depth) as i64;
    if d < 1 {
        bail!("OneHot depth {d} must be at least 1");
    }
    let d = d as usize;
    let vs = values.t.data();
    if vs.len() != 2 {
        bail!("OneHot values must be [off, on]");
    }
    let rank = indices.t.ndim() + 1;
    let a = axis(n.int("axis", -1), rank)?;
    let is = indices.t.shape();
    let outer: usize = is[..a].iter().product();
    let inner: usize = is[a..].iter().product();
    let mut out = vec![vs[0]; outer * d * inner];
    for (p, &v) in indices.t.data().iter().enumerate() {
        let i = v as i64;
        let i = if i < 0 { i + d as i64 } else { i };
        if (0..d as i64).contains(&i) {
            let (o, r) = (p / inner, p % inner);
            out[(o * d + i as usize) * inner + r] = vs[1];
        }
    }
    let mut shape = is.to_vec();
    shape.insert(a, d);
    Ok(same(values, Tensor::new(&shape, out)?))
}

fn unique(n: &Node, x: &Value) -> Result<Vec<Value>> {
    let sorted = n.int("sorted", 1) == 1;
    let (t, a) = match n.ints("axis") {
        Some(v) => (x.t.clone(), axis(v[0], x.t.ndim())?),
        None => (x.t.reshape_dims(&[x.t.numel()])?, 0),
    };
    let (outer, len, inner) = split3(t.shape(), a);
    // each index along the axis as the values of its slice
    let slices: Vec<Vec<f32>> = (0..len).map(|i| (0..outer).flat_map(|o| t.data()[(o * len + i) * inner..][..inner].to_vec()).collect()).collect();
    let cmp = |p: &Vec<f32>, q: &Vec<f32>| p.iter().zip(q).map(|(a, b)| a.total_cmp(b)).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal);
    let mut firsts: Vec<usize> = Vec::new();
    let mut inverse = vec![0usize; len];
    for i in 0..len {
        match firsts.iter().position(|&f| cmp(&slices[f], &slices[i]).is_eq()) {
            Some(u) => inverse[i] = u,
            None => {
                inverse[i] = firsts.len();
                firsts.push(i);
            }
        }
    }
    let mut order: Vec<usize> = (0..firsts.len()).collect();
    if sorted {
        order.sort_by(|&p, &q| cmp(&slices[firsts[p]], &slices[firsts[q]]));
    }
    let mut rank_of = vec![0usize; order.len()];
    for (r, &u) in order.iter().enumerate() {
        rank_of[u] = r;
    }
    let picked: Vec<usize> = order.iter().map(|&u| firsts[u]).collect();
    let mut counts = vec![0.0f32; order.len()];
    for &u in &inverse {
        counts[rank_of[u]] += 1.0;
    }
    let y = t.index_select(a, &picked)?;
    let vec_of = |v: Vec<f32>| Value::int(Tensor::from_vec(v));
    Ok(vec![
        same(x, y),
        vec_of(picked.iter().map(|&i| i as f32).collect()),
        vec_of(inverse.iter().map(|&u| rank_of[u] as f32).collect()),
        vec_of(counts),
    ])
}

fn compress(n: &Node, x: &Value, cond: &Value) -> Result<Value> {
    let c = cond.t.data();
    if n.has("axis") {
        let a = axis(n.int("axis", 0), x.t.ndim())?;
        let len = x.t.shape()[a];
        let idx: Vec<usize> = (0..len.min(c.len())).filter(|&i| c[i] != 0.0).collect();
        Ok(same(x, x.t.index_select(a, &idx)?))
    } else {
        let v: Vec<f32> = x.t.data().iter().zip(c).filter(|(_, k)| **k != 0.0).map(|(v, _)| *v).collect();
        Ok(same(x, Tensor::from_vec(v)))
    }
}

fn reverse_sequence(n: &Node, x: &Value, lens: &Value) -> Result<Value> {
    let s = x.t.shape();
    let rank = s.len();
    let (ba, ta) = (axis(n.int("batch_axis", 1), rank)?, axis(n.int("time_axis", 0), rank)?);
    if ba == ta || lens.t.numel() != s[ba] {
        bail!("ReverseSequence needs distinct batch and time axes and one length per batch");
    }
    let st = strides(s);
    let l = lens.t.data();
    let mut out = vec![0.0f32; x.t.numel()];
    let mut c = vec![0usize; rank];
    for (p, &v) in x.t.data().iter().enumerate() {
        coords(p, &st, &mut c);
        let len = (l[c[ba]] as usize).min(s[ta]);
        if c[ta] < len {
            c[ta] = len - 1 - c[ta];
        }
        out[c.iter().zip(&st).map(|(a, b)| a * b).sum::<usize>()] = v;
    }
    Ok(same(x, Tensor::new(s, out)?))
}

/// The determinant of each `(M, M)` matrix of `(..., M, M)`: LU with partial pivoting.
fn det(x: &Tensor) -> Result<Tensor> {
    let s = x.shape();
    if s.len() < 2 || s[s.len() - 1] != s[s.len() - 2] {
        bail!("Det needs square matrices, got {}", fmt_shape(s));
    }
    let m = s[s.len() - 1];
    let out: Vec<f32> = x
        .data()
        .chunks(m * m)
        .map(|c| {
            let mut a: Vec<f64> = c.iter().map(|&v| f64::from(v)).collect();
            let mut d = 1.0f64;
            for col in 0..m {
                let p = (col..m).max_by(|&i, &j| a[i * m + col].abs().total_cmp(&a[j * m + col].abs())).unwrap_or(col);
                if a[p * m + col] == 0.0 {
                    return 0.0;
                }
                if p != col {
                    for k in 0..m {
                        a.swap(p * m + k, col * m + k);
                    }
                    d = -d;
                }
                let piv = a[col * m + col];
                d *= piv;
                for r in col + 1..m {
                    let f = a[r * m + col] / piv;
                    for k in col..m {
                        a[r * m + k] -= f * a[col * m + k];
                    }
                }
            }
            d as f32
        })
        .collect();
    Tensor::new(&s[..s.len() - 2], out)
}

// ------------------------------------------------------------------ normalization

fn lrn(n: &Node, x: &Tensor) -> Result<Tensor> {
    let s = x.shape();
    if s.len() < 3 {
        bail!("LRN needs (N, C, ...) input, got {}", fmt_shape(s));
    }
    let size = n.int("size", 0).max(1) as usize;
    let (alpha, beta, bias) = (n.float("alpha", 1e-4), n.float("beta", 0.75), n.float("bias", 1.0));
    let (c, inner) = (s[1], s[2..].iter().product::<usize>());
    let (lo, hi) = ((size - 1) / 2, (size - 1).div_ceil(2));
    let d = x.data();
    let mut out = vec![0.0f32; d.len()];
    for b in 0..s[0] {
        for ch in 0..c {
            for i in 0..inner {
                let mut sq = 0.0f32;
                for k in ch.saturating_sub(lo)..(ch + hi + 1).min(c) {
                    let v = d[(b * c + k) * inner + i];
                    sq += v * v;
                }
                let at = (b * c + ch) * inner + i;
                out[at] = d[at] / (bias + alpha / size as f32 * sq).powf(beta);
            }
        }
    }
    Tensor::new(s, out)
}

fn lp_norm(n: &Node, x: &Tensor) -> Result<Tensor> {
    let a = axis(n.int("axis", -1), x.ndim())?;
    let p = n.int("p", 2);
    if p != 1 && p != 2 {
        bail!("LpNormalization p must be 1 or 2, got {p}");
    }
    let (outer, len, inner) = split3(x.shape(), a);
    let mut out = x.data().to_vec();
    for o in 0..outer {
        for j in 0..inner {
            let at = |i: usize| (o * len + i) * inner + j;
            let norm: f64 = if p == 1 {
                (0..len).map(|i| f64::from(out[at(i)].abs())).sum()
            } else {
                (0..len).map(|i| f64::from(out[at(i)]).powi(2)).sum::<f64>().sqrt()
            };
            for i in 0..len {
                out[at(i)] = if norm == 0.0 { 0.0 } else { (f64::from(out[at(i)]) / norm) as f32 };
            }
        }
    }
    Tensor::new(x.shape(), out)
}

fn mvn(n: &Node, x: &Tensor) -> Result<Tensor> {
    let rank = x.ndim();
    let axes: Vec<usize> = n.ints("axes").unwrap_or_else(|| vec![0, 2, 3]).iter().map(|&a| axis(a, rank)).collect::<Result<_>>()?;
    let s = x.shape();
    let st = strides(s);
    // each element's group: its position along the axes that are not normalized over
    let kept: Vec<usize> = (0..rank).filter(|a| !axes.contains(a)).collect();
    let groups: usize = kept.iter().map(|&a| s[a]).product();
    let mut c = vec![0usize; rank];
    let group: Vec<usize> = (0..x.numel())
        .map(|p| {
            coords(p, &st, &mut c);
            kept.iter().fold(0, |g, &a| g * s[a] + c[a])
        })
        .collect();
    let mut sum = vec![0.0f64; groups];
    let mut sq = vec![0.0f64; groups];
    let mut cnt = vec![0usize; groups];
    for (&v, &g) in x.data().iter().zip(&group) {
        sum[g] += f64::from(v);
        sq[g] += f64::from(v) * f64::from(v);
        cnt[g] += 1;
    }
    let out: Vec<f32> = x
        .data()
        .iter()
        .zip(&group)
        .map(|(&v, &g)| {
            let k = cnt[g].max(1) as f64;
            let mean = sum[g] / k;
            let var = (sq[g] / k - mean * mean).max(0.0);
            ((f64::from(v) - mean) / (var.sqrt() + 1e-9)) as f32
        })
        .collect();
    Tensor::new(s, out)
}

// ------------------------------------------------------------------ made tensors

fn eye_like(n: &Node, x: &Value) -> Result<Value> {
    let s = x.t.shape();
    if s.len() != 2 {
        bail!("EyeLike needs a 2-D input, got {}", fmt_shape(s));
    }
    let k = n.int("k", 0);
    let mut out = vec![0.0f32; s[0] * s[1]];
    for i in 0..s[0] {
        let j = i as i64 + k;
        if (0..s[1] as i64).contains(&j) {
            out[i * s[1] + j as usize] = 1.0;
        }
    }
    let elem = if n.has("dtype") { n.int("dtype", 1) as i32 } else { x.elem };
    Value::typed(Tensor::new(s, out)?, elem)
}

/// Runs `f` with a generator seeded by the `seed` attribute, or with the
/// library's generator (`Tensor_Seed`) when there is none.
fn with_rng<R>(n: &Node, f: impl FnOnce(&mut Rng) -> R) -> R {
    if n.has("seed") {
        let mut r = Rng::new(u64::from(n.float("seed", 0.0).to_bits()));
        f(&mut r)
    } else {
        crate::rng::with(f)
    }
}

fn random(n: &Node, like: Option<&Value>) -> Result<Value> {
    let (shape, elem) = match like {
        Some(v) => (v.t.shape().to_vec(), if n.has("dtype") { n.int("dtype", 1) as i32 } else { v.elem }),
        None => {
            let s = n.ints("shape").ok_or_else(|| MlError(format!("{} needs shape", n.op)))?;
            (s.iter().map(|&d| d.max(0) as usize).collect(), n.int("dtype", 1) as i32)
        }
    };
    let count: usize = shape.iter().product();
    let data: Vec<f32> = if n.op.starts_with("RandomNormal") {
        let (mean, scale) = (n.float("mean", 0.0), n.float("scale", 1.0));
        with_rng(n, |r| (0..count).map(|_| mean + scale * r.normal()).collect())
    } else {
        let (lo, hi) = (n.float("low", 0.0), n.float("high", 1.0));
        with_rng(n, |r| (0..count).map(|_| lo + (hi - lo) * r.uniform()).collect())
    };
    let v = Value::typed(Tensor::new(&shape, data)?, elem)?;
    Ok(if v.kind == Kind::Float { v } else { same(&v, v.t.map(f32::trunc)) })
}

fn bernoulli(n: &Node, p: &Value) -> Result<Value> {
    let d = p.t.data();
    let data: Vec<f32> = with_rng(n, |r| d.iter().map(|&q| flag(r.uniform() < q)).collect());
    let elem = if n.has("dtype") { n.int("dtype", 1) as i32 } else { p.elem };
    Value::typed(Tensor::new(p.t.shape(), data)?, elem)
}

/// `Multinomial`: samples class numbers from rows of unnormalized log probabilities.
fn multinomial(n: &Node, x: &Tensor) -> Result<Value> {
    if x.ndim() != 2 {
        bail!("Multinomial needs (batch, classes) input, got {}", fmt_shape(x.shape()));
    }
    let (b, c) = (x.shape()[0], x.shape()[1]);
    let k = n.int("sample_size", 1).max(0) as usize;
    let probs = x.softmax(1)?;
    let p = probs.data();
    let data: Vec<f32> = with_rng(n, |r| {
        let mut out = Vec::with_capacity(b * k);
        for row in 0..b {
            for _ in 0..k {
                let u = r.uniform_f64();
                let mut acc = 0.0f64;
                let mut pick = c - 1;
                for j in 0..c {
                    acc += f64::from(p[row * c + j]);
                    if u < acc {
                        pick = j;
                        break;
                    }
                }
                out.push(pick as f32);
            }
        }
        out
    });
    Value::typed(Tensor::new(&[b, k], data)?, n.int("dtype", proto::dt::INT32 as i64) as i32)
}

fn center_crop_pad(n: &Node, x: &Value, shape: &[i64]) -> Result<Value> {
    let rank = x.t.ndim();
    let axes: Vec<usize> = match n.ints("axes") {
        Some(a) => a.iter().map(|&v| axis(v, rank)).collect::<Result<_>>()?,
        None => (0..rank).collect(),
    };
    if shape.len() != axes.len() {
        bail!("CenterCropPad has {} sizes for {} axes", shape.len(), axes.len());
    }
    let mut t = x.t.clone();
    for (&a, &want) in axes.iter().zip(shape) {
        let have = t.shape()[a];
        let want = want.max(0) as usize;
        if want < have {
            let start = (have - want) / 2;
            let idx: Vec<usize> = (start..start + want).collect();
            t = t.index_select(a, &idx)?;
        } else if want > have {
            let before = (want - have) / 2;
            let (outer, _, inner) = split3(t.shape(), a);
            let mut out = vec![0.0f32; outer * want * inner];
            for o in 0..outer {
                out[(o * want + before) * inner..][..have * inner].copy_from_slice(&t.data()[o * have * inner..][..have * inner]);
            }
            let mut s = t.shape().to_vec();
            s[a] = want;
            t = Tensor::new(&s, out)?;
        }
    }
    Ok(same(x, t))
}

// ------------------------------------------------------------------ Fourier transforms

/// The discrete Fourier transform of one complex signal (naive, in f64).
fn dft(re: &[f64], im: &[f64], inverse: bool, bins: usize) -> (Vec<f64>, Vec<f64>) {
    let n = re.len();
    let sign = if inverse { 1.0 } else { -1.0 };
    let mut out_re = vec![0.0; bins];
    let mut out_im = vec![0.0; bins];
    for k in 0..bins {
        let (mut sr, mut si) = (0.0, 0.0);
        for j in 0..n {
            let ang = sign * std::f64::consts::TAU * ((j * k) % n.max(1)) as f64 / n as f64;
            let (s, c) = ang.sin_cos();
            sr += re[j] * c - im[j] * s;
            si += re[j] * s + im[j] * c;
        }
        if inverse {
            sr /= n as f64;
            si /= n as f64;
        }
        out_re[k] = sr;
        out_im[k] = si;
    }
    (out_re, out_im)
}

/// `DFT`: input `(..., [1 or 2])` (real or complex), along one axis.
fn dft_op(n: &Node, ins: &Ins, opset: i64) -> Result<Tensor> {
    let x = &need(ins, 0)?.t;
    let s = x.shape();
    let rank = s.len();
    let cplx = *s.last().unwrap_or(&0);
    if rank < 2 || (cplx != 1 && cplx != 2) {
        bail!("DFT needs input (..., 1) or (..., 2), got {}", fmt_shape(s));
    }
    let a = if opset >= 20 { opt(ins, 2).map_or(-2, |v| scalar_of(v) as i64) } else { n.int("axis", 1) };
    let a = axis(a, rank)?;
    if a == rank - 1 {
        bail!("DFT cannot run along the real/imaginary axis");
    }
    let len = s[a];
    let size = opt(ins, 1).filter(|v| v.t.numel() > 0).map_or(len, |v| scalar_of(v) as usize);
    let inverse = n.int("inverse", 0) == 1;
    let onesided = n.int("onesided", 0) == 1;
    let bins = if onesided { size / 2 + 1 } else { size };
    let outer: usize = s[..a].iter().product();
    let inner: usize = s[a + 1..rank - 1].iter().product();
    let mut out = vec![0.0f32; outer * bins * inner * 2];
    let d = x.data();
    for o in 0..outer {
        for j in 0..inner {
            let mut re = vec![0.0f64; size];
            let mut im = vec![0.0f64; size];
            for t in 0..len.min(size) {
                let at = ((o * len + t) * inner + j) * cplx;
                re[t] = f64::from(d[at]);
                if cplx == 2 {
                    im[t] = f64::from(d[at + 1]);
                }
            }
            let (fr, fi) = dft(&re, &im, inverse, bins);
            for k in 0..bins {
                let at = ((o * bins + k) * inner + j) * 2;
                out[at] = fr[k] as f32;
                out[at + 1] = fi[k] as f32;
            }
        }
    }
    let mut shape = s.to_vec();
    shape[a] = bins;
    shape[rank - 1] = 2;
    Tensor::new(&shape, out)
}

/// `STFT`: signal `(batch, length, 1 or 2)` cut into windowed frames, each transformed.
fn stft(n: &Node, ins: &Ins) -> Result<Tensor> {
    let x = &need(ins, 0)?.t;
    let s = x.shape();
    if s.len() != 3 || (s[2] != 1 && s[2] != 2) {
        bail!("STFT needs a signal (batch, length, 1 or 2), got {}", fmt_shape(s));
    }
    let step = scalar_of(need(ins, 1)?) as usize;
    let window = opt(ins, 2).filter(|v| v.t.numel() > 0).map(|v| v.t.data().to_vec());
    let flen = match opt(ins, 3) {
        Some(v) => scalar_of(v) as usize,
        None => window.as_ref().map_or(0, Vec::len),
    };
    if step == 0 || flen == 0 || flen > s[1] || window.as_ref().is_some_and(|w| w.len() != flen) {
        bail!("STFT needs a step, and a frame length (or window) that fits the signal");
    }
    let cplx = s[2];
    let onesided = n.int("onesided", 1) == 1 && cplx == 1;
    let bins = if onesided { flen / 2 + 1 } else { flen };
    let frames = (s[1] - flen) / step + 1;
    let d = x.data();
    let mut out = Vec::with_capacity(s[0] * frames * bins * 2);
    for b in 0..s[0] {
        for f in 0..frames {
            let mut re = vec![0.0f64; flen];
            let mut im = vec![0.0f64; flen];
            for t in 0..flen {
                let w = window.as_ref().map_or(1.0, |w| f64::from(w[t]));
                let at = (b * s[1] + f * step + t) * cplx;
                re[t] = f64::from(d[at]) * w;
                if cplx == 2 {
                    im[t] = f64::from(d[at + 1]) * w;
                }
            }
            let (fr, fi) = dft(&re, &im, false, bins);
            for k in 0..bins {
                out.push(fr[k] as f32);
                out.push(fi[k] as f32);
            }
        }
    }
    Tensor::new(&[s[0], frames, bins, 2], out)
}
