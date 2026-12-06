//! The operators: element-wise math, activations, shapes and indexing,
//! reductions and normalizations, and the dispatch from an operator name to
//! its code. The window operators (convolutions, pooling, Resize) are in
//! `spatial.rs`.

use super::{Kind, Node, Value, contrib, extra, proto, quant, spatial};
use crate::autograd::Unary;
use crate::tensor::{Tensor, broadcast_shape, fmt_shape, strides};
use crate::{MlError, Result, bail};

pub(super) type Ins<'a> = [Option<&'a Value>];

/// What a reduction does to the values of one output position.
type RowFn = Box<dyn Fn(&[f32]) -> f32>;

pub(super) fn need<'a>(ins: &Ins<'a>, i: usize) -> Result<&'a Value> {
    ins.get(i).copied().flatten().ok_or_else(|| MlError(format!("input {i} is missing")))
}

pub(super) fn opt<'a>(ins: &Ins<'a>, i: usize) -> Option<&'a Value> {
    ins.get(i).copied().flatten()
}

/// The values of a shape, index or axes tensor as integers.
pub(super) fn ints(v: &Value) -> Vec<i64> {
    v.t.data().iter().map(|&x| x as i64).collect()
}

/// A possibly negative axis of a tensor of `rank` axes.
pub(super) fn axis(a: i64, rank: usize) -> Result<usize> {
    let r = rank as i64;
    let v = if a < 0 { a + r } else { a };
    if v < 0 || v >= r {
        bail!("axis {a} is out of range for {rank} axes");
    }
    Ok(v as usize)
}

/// (outer, size, inner) around `axis` of `shape`.
pub(super) fn split3(shape: &[usize], axis: usize) -> (usize, usize, usize) {
    (shape[..axis].iter().product(), shape[axis], shape[axis + 1..].iter().product())
}

pub(super) fn same(v: &Value, t: Tensor) -> Value {
    Value { t, kind: v.kind, elem: v.elem }
}

pub(super) fn flag(b: bool) -> f32 {
    if b { 1.0 } else { 0.0 }
}

/// The error function, accurate to f32 precision.
pub(crate) fn erf(x: f32) -> f32 {
    let x = f64::from(x);
    let a = x.abs();
    let r = if a < 3.0 {
        // Taylor series: 2/sqrt(pi) * sum (-1)^n a^(2n+1) / (n! (2n+1))
        let (x2, mut term, mut sum) = (a * a, a, 0.0f64);
        for n in 0..200 {
            let add = term / (2 * n + 1) as f64;
            sum += add;
            if add.abs() < 1e-17 * sum.abs() {
                break;
            }
            term *= -x2 / (n + 1) as f64;
        }
        sum * std::f64::consts::FRAC_2_SQRT_PI
    } else if a < 10.0 {
        // continued fraction of erfc: e^(-a^2) / sqrt(pi) / (a + (1/2) / (a + 1 / (a + (3/2) / ...)))
        let mut f = a;
        for k in (1..=60).rev() {
            f = a + (k as f64 / 2.0) / f;
        }
        1.0 - (-a * a).exp() * std::f64::consts::FRAC_2_SQRT_PI / 2.0 / f
    } else {
        1.0
    };
    (if x < 0.0 { -r } else { r }) as f32
}

pub(super) fn sigmoid(x: f32) -> f32 {
    if x >= 0.0 {
        1.0 / (1.0 + (-x).exp())
    } else {
        let e = x.exp();
        e / (1.0 + e)
    }
}

fn softplus(x: f32) -> f32 {
    if x > 0.0 { x + (-x).exp().ln_1p() } else { x.exp().ln_1p() }
}

/// The GPU kernel's form of a one-input operator, for a GPU tensor.
fn gpu_unary(n: &Node, op: &str) -> Option<Unary> {
    Some(match op {
        "Neg" => Unary::Neg,
        "Abs" => Unary::Abs,
        "Relu" => Unary::Relu,
        "Sqrt" => Unary::Sqrt,
        "Exp" => Unary::Exp,
        "Log" => Unary::Log,
        "Sigmoid" => Unary::Sigmoid,
        "Tanh" => Unary::Tanh,
        "Sin" => Unary::Sin,
        "Cos" => Unary::Cos,
        "Softplus" => Unary::Softplus,
        "LeakyRelu" => Unary::LeakyRelu(n.float("alpha", 0.01)),
        "Elu" => Unary::Elu(n.float("alpha", 1.0)),
        _ => return None,
    })
}

/// The element-wise operators of one input; `None` when `op` is not one.
fn unary(n: &Node, op: &str, v: &Value) -> Option<Value> {
    if v.t.is_gpu()
        && let Some(u) = gpu_unary(n, op)
    {
        let t = v.t.unary(u);
        return Some(if matches!(op, "Neg" | "Abs" | "Relu") { same(v, t) } else { Value::float(t) });
    }
    let float = |f: &(dyn Fn(f32) -> f32 + Sync)| Value::float(v.t.par_map(f));
    let keep = |f: &(dyn Fn(f32) -> f32 + Sync)| same(v, v.t.par_map(f));
    Some(match op {
        "Abs" => keep(&f32::abs),
        "Neg" => keep(&|x| -x),
        "Sign" => keep(&|x| if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 }),
        "Relu" => keep(&|x| x.max(0.0)),
        "Floor" => keep(&f32::floor),
        "Ceil" => keep(&f32::ceil),
        "Round" => keep(&f32::round_ties_even),
        "Sqrt" => float(&f32::sqrt),
        "Exp" => float(&f32::exp),
        "Log" => float(&f32::ln),
        "Reciprocal" => float(&|x| 1.0 / x),
        "Erf" => float(&erf),
        "Sigmoid" => float(&sigmoid),
        "Tanh" => float(&f32::tanh),
        "Sin" => float(&f32::sin),
        "Cos" => float(&f32::cos),
        "Tan" => float(&f32::tan),
        "Asin" => float(&f32::asin),
        "Acos" => float(&f32::acos),
        "Atan" => float(&f32::atan),
        "Sinh" => float(&f32::sinh),
        "Cosh" => float(&f32::cosh),
        "Asinh" => float(&f32::asinh),
        "Acosh" => float(&f32::acosh),
        "Atanh" => float(&f32::atanh),
        "Softplus" => float(&softplus),
        "Softsign" => float(&|x| x / (1.0 + x.abs())),
        "Mish" => float(&|x| x * softplus(x).tanh()),
        "LeakyRelu" => {
            let a = n.float("alpha", 0.01);
            float(&|x| if x < 0.0 { a * x } else { x })
        }
        "Elu" => {
            let a = n.float("alpha", 1.0);
            float(&|x| if x < 0.0 { a * (x.exp() - 1.0) } else { x })
        }
        "Celu" => {
            let a = n.float("alpha", 1.0);
            float(&|x| x.max(0.0) + (a * ((x / a).exp() - 1.0)).min(0.0))
        }
        "Selu" => {
            let a = n.float("alpha", 1.673_263_2);
            let g = n.float("gamma", 1.050_701);
            float(&|x| if x > 0.0 { g * x } else { g * (a * x.exp() - a) })
        }
        "ThresholdedRelu" => {
            let a = n.float("alpha", 1.0);
            float(&|x| if x > a { x } else { 0.0 })
        }
        "HardSigmoid" => {
            let (a, b) = (n.float("alpha", 0.2), n.float("beta", 0.5));
            float(&|x| (a * x + b).clamp(0.0, 1.0))
        }
        "HardSwish" => float(&|x| x * (x / 6.0 + 0.5).clamp(0.0, 1.0)),
        "Gelu" => {
            if n.text("approximate", "none") == "tanh" {
                let c = (2.0 / std::f32::consts::PI).sqrt();
                float(&|x| 0.5 * x * (1.0 + (c * (x + 0.044715 * x * x * x)).tanh()))
            } else {
                float(&|x| 0.5 * x * (1.0 + erf(x / std::f32::consts::SQRT_2)))
            }
        }
        "Not" => Value::bool(v.t.map(|x| flag(x == 0.0))),
        "IsNaN" => Value::bool(v.t.map(|x| flag(x.is_nan()))),
        "IsInf" => {
            let (neg, pos) = (n.int("detect_negative", 1) == 1, n.int("detect_positive", 1) == 1);
            Value::bool(v.t.map(|x| flag((pos && x == f32::INFINITY) || (neg && x == f32::NEG_INFINITY))))
        }
        _ => return None,
    })
}

/// The element-wise operators of two inputs (broadcasting); `None` when `op`
/// is not one.
fn binary(n: &Node, op: &str, a: &Value, b: &Value) -> Result<Option<Value>> {
    let int = a.kind != Kind::Float && b.kind != Kind::Float;
    let num = |t: Tensor| if int { Value::int(t) } else { Value::float(t) };
    let cmp = |f: fn(f32, f32) -> bool| -> Result<Value> { Ok(Value::bool(a.t.zip_with(&b.t, |x, y| flag(f(x, y)))?)) };
    Ok(Some(match op {
        "Add" => num(a.t.add(&b.t)?),
        "Sub" => num(a.t.sub(&b.t)?),
        "Mul" => num(a.t.mul(&b.t)?),
        "Div" if int => Value::int(a.t.zip_with(&b.t, |x, y| if y == 0.0 { 0.0 } else { (x as i64 / y as i64) as f32 })?),
        "Div" => Value::float(a.t.div(&b.t)?),
        "Pow" => {
            let t = a.t.pow(&b.t)?;
            if a.kind == Kind::Float { Value::float(t) } else { Value::int(t.map(f32::round)) }
        }
        "Mod" => {
            let t = if n.int("fmod", 0) == 1 {
                a.t.zip_with(&b.t, |x, y| x % y)?
            } else {
                // the sign of the divisor, like Python's %
                a.t.zip_with(&b.t, |x, y| {
                    let r = x % y;
                    if r != 0.0 && (r < 0.0) != (y < 0.0) { r + y } else { r }
                })?
            };
            num(t)
        }
        "PRelu" => same(a, a.t.zip_with(&b.t, |x, s| if x < 0.0 { x * s } else { x })?),
        "Equal" => cmp(|x, y| x == y)?,
        "Less" => cmp(|x, y| x < y)?,
        "Greater" => cmp(|x, y| x > y)?,
        "LessOrEqual" => cmp(|x, y| x <= y)?,
        "GreaterOrEqual" => cmp(|x, y| x >= y)?,
        "And" => cmp(|x, y| x != 0.0 && y != 0.0)?,
        "Or" => cmp(|x, y| x != 0.0 || y != 0.0)?,
        "Xor" => cmp(|x, y| (x != 0.0) != (y != 0.0))?,
        _ => return Ok(None),
    }))
}

/// Max, Min, Sum, Mean of any number of inputs.
fn variadic(op: &str, ins: &Ins) -> Result<Value> {
    let vals: Vec<&Value> = ins.iter().flatten().copied().collect();
    let Some(first) = vals.first() else { bail!("{op} needs at least one input") };
    let mut acc = first.t.clone();
    for v in &vals[1..] {
        acc = match op {
            "Max" => acc.maximum(&v.t)?,
            "Min" => acc.minimum(&v.t)?,
            _ => acc.add(&v.t)?,
        };
    }
    if op == "Mean" {
        acc = acc.mul_scalar(1.0 / vals.len() as f32);
        return Ok(Value::float(acc));
    }
    Ok(same(first, acc))
}

// ------------------------------------------------------------------ softmax

fn hardmax(t: &Tensor, a: usize) -> Result<Tensor> {
    let (outer, n, inner) = split3(t.shape(), a);
    let mut out = vec![0.0f32; t.numel()];
    for o in 0..outer {
        for j in 0..inner {
            let at = |i: usize| (o * n + i) * inner + j;
            let mut best = 0;
            for i in 1..n {
                if t.data()[at(i)] > t.data()[at(best)] {
                    best = i;
                }
            }
            if n > 0 {
                out[at(best)] = 1.0;
            }
        }
    }
    Tensor::new(t.shape(), out)
}

/// Softmax, LogSoftmax and Hardmax: along one axis from opset 13, over the
/// axes from `axis` on (as one flattened axis) before it.
fn softmax(n: &Node, x: &Tensor, opset: i64) -> Result<Tensor> {
    let x = if x.ndim() == 0 { x.reshape(&[1])? } else { x.clone() };
    let rank = x.ndim();
    let apply = |t: &Tensor, a: usize| -> Result<Tensor> {
        match n.op.as_str() {
            "LogSoftmax" => t.log_softmax(a),
            "Hardmax" => hardmax(t, a),
            _ => t.softmax(a),
        }
    };
    if opset < 13 {
        let a = axis(n.int("axis", 1), rank + 1).map_err(|_| MlError(format!("axis {} is out of range", n.int("axis", 1))))?;
        let outer: usize = x.shape()[..a].iter().product();
        let inner: usize = x.shape()[a..].iter().product();
        let r = apply(&x.reshape_dims(&[outer, inner])?, 1)?;
        r.reshape_dims(x.shape())
    } else {
        apply(&x, axis(n.int("axis", -1), rank)?)
    }
}

// ------------------------------------------------------------------ reductions

fn reduce(n: &Node, ins: &Ins) -> Result<Value> {
    let x = need(ins, 0)?;
    let shape = x.t.shape();
    let rank = shape.len();
    // axes are an input for ReduceSum from opset 13 and for all from 18
    let given = match opt(ins, 1) {
        Some(v) => Some(ints(v)),
        None => n.ints("axes"),
    };
    let mut axes: Vec<usize> = match given {
        Some(a) if !a.is_empty() => a.iter().map(|&v| axis(v, rank)).collect::<Result<_>>()?,
        _ => {
            if n.int("noop_with_empty_axes", 0) == 1 {
                return Ok(x.clone());
            }
            (0..rank).collect()
        }
    };
    axes.sort_unstable();
    axes.dedup();
    let keep = n.int("keepdims", 1) == 1;
    let kept: Vec<usize> = (0..rank).filter(|a| !axes.contains(a)).collect();
    let perm: Vec<usize> = kept.iter().chain(&axes).copied().collect();
    let moved;
    let t = if perm.iter().enumerate().all(|(i, &p)| i == p) {
        &x.t
    } else {
        moved = x.t.permute(&perm)?;
        &moved
    };
    let inner: usize = axes.iter().map(|&a| shape[a]).product();
    let outer: usize = kept.iter().map(|&a| shape[a]).product();
    let sum = |r: &[f32]| r.iter().map(|&v| f64::from(v)).sum::<f64>();
    let f: RowFn = match n.op.as_str() {
        "ReduceSum" => Box::new(move |r| sum(r) as f32),
        "ReduceMean" => Box::new(move |r| (sum(r) / r.len() as f64) as f32),
        "ReduceMax" => Box::new(|r| r.iter().copied().fold(f32::NEG_INFINITY, f32::max)),
        "ReduceMin" => Box::new(|r| r.iter().copied().fold(f32::INFINITY, f32::min)),
        "ReduceProd" => Box::new(|r| r.iter().map(|&v| f64::from(v)).product::<f64>() as f32),
        "ReduceL1" => Box::new(|r| r.iter().map(|&v| f64::from(v.abs())).sum::<f64>() as f32),
        "ReduceL2" => Box::new(|r| r.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>().sqrt() as f32),
        "ReduceSumSquare" => Box::new(|r| r.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>() as f32),
        "ReduceLogSum" => Box::new(move |r| sum(r).ln() as f32),
        "ReduceLogSumExp" => Box::new(|r| {
            let m = r.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            if !m.is_finite() {
                return m;
            }
            (f64::from(m) + r.iter().map(|&v| f64::from(v - m).exp()).sum::<f64>().ln()) as f32
        }),
        other => bail!("{other} is not a reduction"),
    };
    let data: Vec<f32> = (0..outer).map(|o| f(&t.data()[o * inner..(o + 1) * inner])).collect();
    let out_shape: Vec<usize> = if keep { (0..rank).map(|a| if axes.contains(&a) { 1 } else { shape[a] }).collect() } else { kept.iter().map(|&a| shape[a]).collect() };
    let t = Tensor::new(&out_shape, data)?;
    Ok(match n.op.as_str() {
        "ReduceSum" | "ReduceMax" | "ReduceMin" | "ReduceProd" | "ReduceL1" | "ReduceSumSquare" => same(x, t),
        _ => Value::float(t),
    })
}

fn arg(n: &Node, x: &Tensor) -> Result<Value> {
    let a = axis(n.int("axis", 0), x.ndim())?;
    let keep = n.int("keepdims", 1) == 1;
    let last = n.int("select_last_index", 0) == 1;
    let largest = n.op == "ArgMax";
    let (outer, len, inner) = split3(x.shape(), a);
    let mut data = vec![0.0f32; outer * inner];
    for o in 0..outer {
        for j in 0..inner {
            let v = |i: usize| x.data()[(o * len + i) * inner + j];
            let mut best = 0;
            for i in 1..len {
                let better = if largest { v(i) > v(best) || (last && v(i) == v(best)) } else { v(i) < v(best) || (last && v(i) == v(best)) };
                if better {
                    best = i;
                }
            }
            data[o * inner + j] = best as f32;
        }
    }
    let mut shape = x.shape().to_vec();
    if keep {
        shape[a] = 1;
    } else {
        shape.remove(a);
    }
    Ok(Value::int(Tensor::new(&shape, data)?))
}

fn topk(n: &Node, ins: &Ins, opset: i64) -> Result<Vec<Value>> {
    let x = need(ins, 0)?;
    let k = if opset >= 10 { ints(need(ins, 1)?).first().copied().unwrap_or(0) } else { n.int("k", 0) };
    let a = axis(n.int("axis", -1), x.t.ndim())?;
    let largest = n.int("largest", 1) == 1;
    let (outer, len, inner) = split3(x.t.shape(), a);
    if k < 0 || k as usize > len {
        bail!("k = {k} is out of range for an axis of {len}");
    }
    let k = k as usize;
    let mut vals = vec![0.0f32; outer * k * inner];
    let mut idx = vec![0.0f32; outer * k * inner];
    let mut order: Vec<usize> = Vec::with_capacity(len);
    for o in 0..outer {
        for j in 0..inner {
            let v = |i: usize| x.t.data()[(o * len + i) * inner + j];
            order.clear();
            order.extend(0..len);
            // stable: equal values keep the lower index first, as onnxruntime does
            order.sort_by(|&p, &q| {
                let c = v(p).partial_cmp(&v(q)).unwrap_or(std::cmp::Ordering::Equal);
                if largest { c.reverse() } else { c }
            });
            for (r, &i) in order.iter().take(k).enumerate() {
                vals[(o * k + r) * inner + j] = v(i);
                idx[(o * k + r) * inner + j] = i as f32;
            }
        }
    }
    let mut shape = x.t.shape().to_vec();
    shape[a] = k;
    Ok(vec![same(x, Tensor::new(&shape, vals)?), Value::int(Tensor::new(&shape, idx)?)])
}

fn cumsum(n: &Node, x: &Value, ax: &Value) -> Result<Value> {
    let a = axis(ints(ax).first().copied().unwrap_or(0), x.t.ndim())?;
    let exclusive = n.int("exclusive", 0) == 1;
    let reverse = n.int("reverse", 0) == 1;
    let (outer, len, inner) = split3(x.t.shape(), a);
    let mut out = vec![0.0f32; x.t.numel()];
    for o in 0..outer {
        for j in 0..inner {
            let mut acc = 0.0f64;
            for step in 0..len {
                let i = if reverse { len - 1 - step } else { step };
                let at = (o * len + i) * inner + j;
                let v = f64::from(x.t.data()[at]);
                if exclusive {
                    out[at] = acc as f32;
                    acc += v;
                } else {
                    acc += v;
                    out[at] = acc as f32;
                }
            }
        }
    }
    Ok(same(x, Tensor::new(x.t.shape(), out)?))
}

// ------------------------------------------------------------------ normalization

fn batch_norm(n: &Node, ins: &Ins) -> Result<Tensor> {
    let x = &need(ins, 0)?.t;
    let (scale, bias, mean, var) = (&need(ins, 1)?.t, &need(ins, 2)?.t, &need(ins, 3)?.t, &need(ins, 4)?.t);
    let eps = n.float("epsilon", 1e-5);
    if x.ndim() < 2 {
        bail!("BatchNormalization needs (N, C, ...) input, got {}", fmt_shape(x.shape()));
    }
    let c = x.shape()[1];
    if [scale, bias, mean, var].iter().any(|t| t.numel() != c) {
        bail!("BatchNormalization of {c} channels has parameters of other sizes");
    }
    let inner: usize = x.shape()[2..].iter().product();
    let a: Vec<f32> = (0..c).map(|i| scale.data()[i] / (var.data()[i] + eps).sqrt()).collect();
    let b: Vec<f32> = (0..c).map(|i| bias.data()[i] - mean.data()[i] * a[i]).collect();
    let mut out = x.data().to_vec();
    for (row, chunk) in out.chunks_mut(inner.max(1)).enumerate() {
        let ch = row % c;
        for v in chunk {
            *v = *v * a[ch] + b[ch];
        }
    }
    Tensor::new(x.shape(), out)
}

/// Mean and 1 / sqrt(variance + eps) of a row.
pub(super) fn stats(r: &[f32], eps: f32) -> (f32, f32) {
    let len = r.len().max(1) as f64;
    let mean = r.iter().map(|&v| f64::from(v)).sum::<f64>() / len;
    let var = r.iter().map(|&v| (f64::from(v) - mean).powi(2)).sum::<f64>() / len;
    (mean as f32, (1.0 / (var + f64::from(eps)).sqrt()) as f32)
}

pub(super) fn layer_norm(n: &Node, ins: &Ins) -> Result<Vec<Value>> {
    let x = &need(ins, 0)?.t;
    let scale = &need(ins, 1)?.t;
    let a = axis(n.int("axis", -1), x.ndim())?;
    let eps = n.float("epsilon", 1e-5);
    let inner: usize = x.shape()[a..].iter().product();
    let outer: usize = x.shape()[..a].iter().product();
    let mut out = x.data().to_vec();
    let mut means = Vec::with_capacity(outer);
    let mut inv = Vec::with_capacity(outer);
    for row in out.chunks_mut(inner.max(1)) {
        let (m, s) = stats(row, eps);
        for v in row.iter_mut() {
            *v = (*v - m) * s;
        }
        means.push(m);
        inv.push(s);
    }
    let mut y = Tensor::new(x.shape(), out)?.mul(scale)?;
    if let Some(b) = opt(ins, 2) {
        y = y.add(&b.t)?;
    }
    let mut res = vec![Value::float(y)];
    if n.wants(1) || n.wants(2) {
        let shape: Vec<usize> = (0..x.ndim()).map(|i| if i < a { x.shape()[i] } else { 1 }).collect();
        res.push(Value::float(Tensor::new(&shape, means)?));
        res.push(Value::float(Tensor::new(&shape, inv)?));
    }
    Ok(res)
}

fn instance_norm(n: &Node, ins: &Ins) -> Result<Tensor> {
    let x = &need(ins, 0)?.t;
    let (scale, bias) = (&need(ins, 1)?.t, &need(ins, 2)?.t);
    let eps = n.float("epsilon", 1e-5);
    if x.ndim() < 3 {
        bail!("InstanceNormalization needs (N, C, ...) input, got {}", fmt_shape(x.shape()));
    }
    let c = x.shape()[1];
    if scale.numel() != c || bias.numel() != c {
        bail!("InstanceNormalization of {c} channels has parameters of other sizes");
    }
    let inner: usize = x.shape()[2..].iter().product();
    let mut out = x.data().to_vec();
    for (row, chunk) in out.chunks_mut(inner.max(1)).enumerate() {
        let ch = row % c;
        let (m, s) = stats(chunk, eps);
        for v in chunk.iter_mut() {
            *v = (*v - m) * s * scale.data()[ch] + bias.data()[ch];
        }
    }
    Tensor::new(x.shape(), out)
}

fn group_norm(n: &Node, ins: &Ins) -> Result<Tensor> {
    let x = &need(ins, 0)?.t;
    let (scale, bias) = (&need(ins, 1)?.t, &need(ins, 2)?.t);
    let eps = n.float("epsilon", 1e-5);
    let groups = n.int("num_groups", 0).max(0) as usize;
    if x.ndim() < 2 || groups == 0 || !x.shape()[1].is_multiple_of(groups) {
        bail!("GroupNormalization of shape {} in {groups} groups", fmt_shape(x.shape()));
    }
    let c = x.shape()[1];
    let per = c / groups;
    let inner: usize = x.shape()[2..].iter().product();
    // opset 21 has one scale per channel, opset 18 one per group
    let param = |t: &Tensor, ch: usize| if t.numel() == c { t.data()[ch] } else { t.data()[ch / per] };
    if (scale.numel() != c && scale.numel() != groups) || (bias.numel() != c && bias.numel() != groups) {
        bail!("GroupNormalization parameters do not fit {c} channels in {groups} groups");
    }
    let mut out = x.data().to_vec();
    for (gi, chunk) in out.chunks_mut((per * inner).max(1)).enumerate() {
        let (m, s) = stats(chunk, eps);
        let g = gi % groups;
        for (i, v) in chunk.iter_mut().enumerate() {
            let ch = g * per + i / inner.max(1);
            *v = (*v - m) * s * param(scale, ch) + param(bias, ch);
        }
    }
    Tensor::new(x.shape(), out)
}

// ------------------------------------------------------------------ shapes and indexing

fn reshape(n: &Node, x: &Tensor, target: &[i64]) -> Result<Tensor> {
    let allow_zero = n.int("allowzero", 0) == 1;
    let dims: Vec<isize> = target.iter().enumerate().map(|(i, &d)| if d == 0 && !allow_zero { x.shape().get(i).copied().unwrap_or(0) as isize } else { d as isize }).collect();
    x.reshape(&dims)
}

fn unsqueeze(x: &Tensor, axes: &[i64]) -> Result<Tensor> {
    let rank = x.ndim() + axes.len();
    let mut ax: Vec<usize> = axes.iter().map(|&a| axis(a, rank)).collect::<Result<_>>()?;
    ax.sort_unstable();
    let mut shape = x.shape().to_vec();
    for a in ax {
        shape.insert(a, 1);
    }
    x.reshape_dims(&shape)
}

fn squeeze(x: &Tensor, axes: Option<Vec<i64>>) -> Result<Tensor> {
    let shape = x.shape();
    let drop: Vec<usize> = match axes {
        Some(a) if !a.is_empty() => {
            let ax: Vec<usize> = a.iter().map(|&v| axis(v, shape.len())).collect::<Result<_>>()?;
            if let Some(&bad) = ax.iter().find(|&&a| shape[a] != 1) {
                bail!("cannot squeeze axis {bad} of size {}", shape[bad]);
            }
            ax
        }
        _ => (0..shape.len()).filter(|&a| shape[a] == 1).collect(),
    };
    let dims: Vec<usize> = (0..shape.len()).filter(|a| !drop.contains(a)).map(|a| shape[a]).collect();
    x.reshape_dims(&dims)
}

fn concat(n: &Node, ins: &Ins) -> Result<Value> {
    let vals: Vec<&Value> = ins.iter().flatten().copied().collect();
    let Some(first) = vals.iter().find(|v| v.t.numel() > 0).or(vals.first()) else { bail!("Concat needs inputs") };
    let a = axis(n.int("axis", 0), first.t.ndim())?;
    // exporters sometimes join an empty 1-D tensor with others: it adds nothing
    let parts: Vec<&Tensor> = vals.iter().map(|v| &v.t).filter(|t| t.numel() > 0 || t.ndim() == first.t.ndim()).collect();
    let t = Tensor::concat(&parts, a)?;
    Ok(if vals.iter().all(|v| v.kind == first.kind) { same(first, t) } else { Value::float(t) })
}

fn split(n: &Node, ins: &Ins) -> Result<Vec<Value>> {
    let x = need(ins, 0)?;
    let a = axis(n.int("axis", 0), x.t.ndim())?;
    let len = x.t.shape()[a];
    let sizes: Vec<usize> = if let Some(s) = opt(ins, 1) {
        ints(s).iter().map(|&v| v.max(0) as usize).collect()
    } else if let Some(s) = n.ints("split") {
        s.iter().map(|&v| v.max(0) as usize).collect()
    } else {
        let k = n.int("num_outputs", n.outputs.len() as i64).max(1) as usize;
        let chunk = len.div_ceil(k);
        (0..k).map(|i| chunk.min(len.saturating_sub(i * chunk))).collect()
    };
    if sizes.iter().sum::<usize>() != len {
        bail!("split sizes {sizes:?} do not add up to {len}");
    }
    let mut out = Vec::with_capacity(sizes.len());
    let mut start = 0;
    for s in sizes {
        let idx: Vec<usize> = (start..start + s).collect();
        out.push(same(x, x.t.index_select(a, &idx)?));
        start += s;
    }
    Ok(out)
}

fn slice(x: &Value, starts: &[i64], ends: &[i64], axes: Option<Vec<i64>>, steps: Option<Vec<i64>>) -> Result<Value> {
    let rank = x.t.ndim();
    let axes = axes.unwrap_or_else(|| (0..starts.len() as i64).collect());
    let steps = steps.unwrap_or_else(|| vec![1; starts.len()]);
    if ends.len() != starts.len() || axes.len() != starts.len() || steps.len() != starts.len() {
        bail!("starts, ends, axes and steps have different lengths");
    }
    let mut t = x.t.clone();
    // the huge sentinel values exporters use for "to the end" stay huge but safe to add to
    let tame = |v: i64| v.clamp(-(1 << 40), 1 << 40);
    for i in 0..starts.len() {
        let a = axis(axes[i], rank)?;
        let dim = t.shape()[a] as i64;
        let step = steps[i];
        if step == 0 {
            bail!("a slice step of 0");
        }
        let (mut s, mut e) = (tame(starts[i]), tame(ends[i]));
        if s < 0 {
            s += dim;
        }
        if e < 0 {
            e += dim;
        }
        let mut idx = Vec::new();
        if step > 0 {
            let (s, e) = (s.clamp(0, dim), e.clamp(0, dim));
            let mut k = s;
            while k < e {
                idx.push(k as usize);
                k += step;
            }
        } else if dim > 0 {
            let (s, e) = (s.clamp(0, dim - 1), e.clamp(-1, dim - 1));
            let mut k = s;
            while k > e {
                idx.push(k as usize);
                k += step;
            }
        }
        if idx.len() as i64 != dim || step != 1 {
            t = t.index_select(a, &idx)?;
        }
    }
    Ok(same(x, t))
}

fn gather(n: &Node, data: &Value, indices: &Value) -> Result<Value> {
    let a = axis(n.int("axis", 0), data.t.ndim())?;
    let len = data.t.shape()[a] as i64;
    let idx: Vec<usize> = ints(indices)
        .iter()
        .map(|&i| {
            let j = if i < 0 { i + len } else { i };
            if j < 0 || j >= len { Err(MlError(format!("index {i} is out of range for an axis of {len}"))) } else { Ok(j as usize) }
        })
        .collect::<Result<_>>()?;
    let picked = data.t.index_select(a, &idx)?;
    let mut shape: Vec<usize> = data.t.shape()[..a].to_vec();
    shape.extend_from_slice(indices.t.shape());
    shape.extend_from_slice(&data.t.shape()[a + 1..]);
    Ok(same(data, picked.reshape_dims(&shape)?))
}

fn gather_elements(n: &Node, data: &Value, indices: &Value) -> Result<Value> {
    let rank = data.t.ndim();
    let a = axis(n.int("axis", 0), rank)?;
    if indices.t.ndim() != rank {
        bail!("indices {} and data {} have different ranks", fmt_shape(indices.t.shape()), fmt_shape(data.t.shape()));
    }
    let (ds, is) = (strides(data.t.shape()), strides(indices.t.shape()));
    let len = data.t.shape()[a] as i64;
    let mut out = Vec::with_capacity(indices.t.numel());
    for (p, &raw) in indices.t.data().iter().enumerate() {
        let i = raw as i64;
        let j = if i < 0 { i + len } else { i };
        if j < 0 || j >= len {
            bail!("index {i} is out of range for an axis of {len}");
        }
        let mut off = 0;
        let mut rest = p;
        for d in 0..rank {
            let c = rest / is[d];
            rest %= is[d];
            let c = if d == a { j as usize } else { c };
            if c >= data.t.shape()[d] {
                bail!("indices {} do not fit data {}", fmt_shape(indices.t.shape()), fmt_shape(data.t.shape()));
            }
            off += c * ds[d];
        }
        out.push(data.t.data()[off]);
    }
    Ok(same(data, Tensor::new(indices.t.shape(), out)?))
}

fn tile(x: &Value, reps: &[i64]) -> Result<Value> {
    if reps.len() != x.t.ndim() {
        bail!("Tile needs one repeat count per axis ({}), got {}", x.t.ndim(), reps.len());
    }
    let mut t = x.t.clone();
    for (a, &r) in reps.iter().enumerate() {
        if r != 1 {
            let d = t.shape()[a];
            let idx: Vec<usize> = (0..r.max(0) as usize).flat_map(|_| 0..d).collect();
            t = t.index_select(a, &idx)?;
        }
    }
    Ok(same(x, t))
}

/// Pads (or with a negative amount crops) one axis.
fn pad_axis(t: &Tensor, a: usize, before: i64, after: i64, mode: &str, value: f32) -> Result<Tensor> {
    let mut t = t.clone();
    let d0 = t.shape()[a] as i64;
    if before < 0 || after < 0 {
        let s = (-before).max(0);
        let e = (d0 - (-after).max(0)).max(s);
        t = t.slice(a, s as isize, e as isize, 1)?;
    }
    let (pb, pe) = (before.max(0) as usize, after.max(0) as usize);
    if pb == 0 && pe == 0 {
        return Ok(t);
    }
    let d = t.shape()[a];
    if d == 0 && mode != "constant" {
        bail!("cannot pad an empty axis in {mode} mode");
    }
    let src: Vec<Option<usize>> = (0..d + pb + pe)
        .map(|o| {
            let i = o as i64 - pb as i64;
            let n = d as i64;
            match mode {
                "edge" => Some(i.clamp(0, n - 1) as usize),
                "wrap" => Some(i.rem_euclid(n) as usize),
                "reflect" => {
                    if n == 1 {
                        Some(0)
                    } else {
                        let period = 2 * (n - 1);
                        let m = i.rem_euclid(period);
                        Some(if m >= n { (period - m) as usize } else { m as usize })
                    }
                }
                _ => (0..n).contains(&i).then_some(i as usize),
            }
        })
        .collect();
    let (outer, _, inner) = split3(t.shape(), a);
    let mut out = Vec::with_capacity(outer * src.len() * inner);
    for o in 0..outer {
        for s in &src {
            match s {
                Some(i) => out.extend_from_slice(&t.data()[(o * d + i) * inner..][..inner]),
                None => out.extend(std::iter::repeat_n(value, inner)),
            }
        }
    }
    let mut shape = t.shape().to_vec();
    shape[a] = src.len();
    Tensor::new(&shape, out)
}

fn pad(n: &Node, ins: &Ins, opset: i64) -> Result<Value> {
    let x = need(ins, 0)?;
    let rank = x.t.ndim();
    let mode = n.text("mode", "constant");
    let (pads, value, axes) = if opset < 11 {
        let p = n.ints("pads").or_else(|| n.ints("paddings")).ok_or_else(|| MlError("Pad needs pads".into()))?;
        (p, n.float("value", 0.0), None)
    } else {
        let v = opt(ins, 2).and_then(|v| v.t.data().first().copied()).unwrap_or(0.0);
        (ints(need(ins, 1)?), v, opt(ins, 3).map(ints))
    };
    let axes: Vec<usize> = match axes {
        Some(a) => a.iter().map(|&v| axis(v, rank)).collect::<Result<_>>()?,
        None => (0..rank).collect(),
    };
    if pads.len() != 2 * axes.len() {
        bail!("pads has {} values for {} axes", pads.len(), axes.len());
    }
    let k = axes.len();
    let mut t = x.t.clone();
    for (i, &a) in axes.iter().enumerate() {
        t = pad_axis(&t, a, pads[i], pads[i + k], &mode, value)?;
    }
    Ok(same(x, t))
}

fn depth_space(n: &Node, x: &Tensor) -> Result<Tensor> {
    let b = n.int("blocksize", 0).max(0) as usize;
    let s = x.shape();
    if s.len() != 4 || b == 0 {
        bail!("{} needs (N, C, H, W) input and a blocksize", n.op);
    }
    let (nn, c, h, w) = (s[0], s[1], s[2], s[3]);
    if n.op == "DepthToSpace" {
        if !c.is_multiple_of(b * b) {
            bail!("{c} channels do not split into blocks of {b}x{b}");
        }
        let cc = c / (b * b);
        let t = if n.text("mode", "DCR") == "CRD" {
            x.reshape_dims(&[nn, cc, b, b, h, w])?.permute(&[0, 1, 4, 2, 5, 3])?
        } else {
            x.reshape_dims(&[nn, b, b, cc, h, w])?.permute(&[0, 3, 4, 1, 5, 2])?
        };
        t.reshape_dims(&[nn, cc, h * b, w * b])
    } else {
        if !h.is_multiple_of(b) || !w.is_multiple_of(b) {
            bail!("{h}x{w} does not split into blocks of {b}x{b}");
        }
        x.reshape_dims(&[nn, c, h / b, b, w / b, b])?.permute(&[0, 3, 5, 1, 2, 4])?.reshape_dims(&[nn, c * b * b, h / b, w / b])
    }
}

fn trilu(n: &Node, x: &Value, k: i64) -> Result<Value> {
    let s = x.t.shape();
    if s.len() < 2 {
        bail!("Trilu needs at least 2 axes");
    }
    let (r, c) = (s[s.len() - 2], s[s.len() - 1]);
    let upper = n.int("upper", 1) == 1;
    let mut out = x.t.data().to_vec();
    for (p, v) in out.iter_mut().enumerate() {
        let (i, j) = (((p / c) % r) as i64, (p % c) as i64);
        let keep = if upper { j - i >= k } else { j - i <= k };
        if !keep {
            *v = 0.0;
        }
    }
    Ok(same(x, Tensor::new(s, out)?))
}

fn nonzero(x: &Tensor) -> Result<Value> {
    let rank = x.ndim().max(1);
    let shape: Vec<usize> = if x.ndim() == 0 { vec![1] } else { x.shape().to_vec() };
    let st = strides(&shape);
    let hits: Vec<usize> = x.data().iter().enumerate().filter(|(_, v)| **v != 0.0).map(|(i, _)| i).collect();
    let mut out = vec![0.0f32; rank * hits.len()];
    for (k, &p) in hits.iter().enumerate() {
        for d in 0..rank {
            out[d * hits.len() + k] = ((p / st[d]) % shape[d]) as f32;
        }
    }
    Ok(Value::int(Tensor::new(&[rank, hits.len()], out)?))
}

fn constant(n: &Node) -> Result<Value> {
    if let Some(v) = n.tensor("value") {
        return Ok(v.clone());
    }
    if n.has("value_float") {
        return Ok(Value::float(Tensor::scalar(n.float("value_float", 0.0))));
    }
    if let Some(v) = n.floats("value_floats") {
        return Ok(Value::float(Tensor::from_vec(v)));
    }
    if n.has("value_int") {
        return Ok(Value::int(Tensor::scalar(n.int("value_int", 0) as f32)));
    }
    if let Some(v) = n.ints("value_ints") {
        return Ok(Value::int(Tensor::from_vec(v.iter().map(|&i| i as f32).collect())));
    }
    bail!("Constant holds a kind of value (string or sparse) that is not supported")
}

/// Cast to ONNX element type `to`.
fn cast(v: &Value, to: i32) -> Result<Value> {
    let t = match proto::kind_of(to)? {
        Kind::Float => v.t.clone(),
        Kind::Int => v.t.map(|x| if x.is_nan() { 0.0 } else { x.trunc() }),
        Kind::Bool => v.t.map(|x| flag(x != 0.0)),
    };
    Value::typed(t, to)
}

pub(super) fn scalar_of(v: &Value) -> f64 {
    v.t.data().first().map_or(0.0, |&x| f64::from(x))
}

fn gemm(n: &Node, ins: &Ins) -> Result<Tensor> {
    let (a, b) = (&need(ins, 0)?.t, &need(ins, 1)?.t);
    if a.ndim() != 2 || b.ndim() != 2 {
        bail!("Gemm needs 2-D inputs, got {} and {}", fmt_shape(a.shape()), fmt_shape(b.shape()));
    }
    let ta;
    let a = if n.int("transA", 0) == 1 {
        ta = a.t()?;
        &ta
    } else {
        a
    };
    let tb;
    let b = if n.int("transB", 0) == 1 {
        tb = b.t()?;
        &tb
    } else {
        b
    };
    let mut y = a.matmul(b)?;
    let alpha = n.float("alpha", 1.0);
    if alpha != 1.0 {
        y = y.mul_scalar(alpha);
    }
    if let Some(c) = opt(ins, 2) {
        let beta = n.float("beta", 1.0);
        y = if beta == 1.0 { y.add(&c.t)? } else { y.add(&c.t.mul_scalar(beta))? };
    }
    Ok(y)
}

/// Runs one node.
pub(super) fn run(n: &Node, ins: &Ins, opset: i64) -> Result<Vec<Value>> {
    if n.domain == "com.microsoft" {
        return contrib::run(n, ins);
    }
    let op = n.op.as_str();
    let x = || need(ins, 0);
    let one = |v: Value| Ok(vec![v]);
    let float = |t: Tensor| Ok(vec![Value::float(t)]);
    match op {
        "Identity" => return one(x()?.clone()),
        "Dropout" => {
            let v = x()?;
            let mut out = vec![v.clone()];
            if n.wants(1) {
                out.push(Value::bool(Tensor::ones(v.t.shape())));
            }
            return Ok(out);
        }
        "Max" | "Min" | "Sum" | "Mean" => return one(variadic(op, ins)?),
        _ => {}
    }
    if let Some(first) = opt(ins, 0)
        && let Some(v) = unary(n, op, first)
    {
        return one(v);
    }
    if ins.len() >= 2
        && let (Some(a), Some(b)) = (opt(ins, 0), opt(ins, 1))
        && let Some(v) = binary(n, op, a, b)?
    {
        return one(v);
    }
    match op {
        "MatMul" => {
            let (a, b) = (x()?, need(ins, 1)?);
            let t = a.t.matmul(&b.t)?;
            one(if a.kind == Kind::Int && b.kind == Kind::Int { Value::int(t) } else { Value::float(t) })
        }
        "Gemm" => float(gemm(n, ins)?),
        "Conv" => float(spatial::conv(n, &x()?.t, &need(ins, 1)?.t, opt(ins, 2).map(|v| &v.t))?),
        "ConvTranspose" => float(spatial::conv_transpose(n, &x()?.t, &need(ins, 1)?.t, opt(ins, 2).map(|v| &v.t))?),
        "MaxPool" => spatial::pool(n, &x()?.t, true),
        "AveragePool" => spatial::pool(n, &x()?.t, false),
        "GlobalAveragePool" | "GlobalMaxPool" => {
            let t = &x()?.t;
            if t.ndim() < 3 {
                bail!("{op} needs (N, C, ...) input, got {}", fmt_shape(t.shape()));
            }
            let inner: usize = t.shape()[2..].iter().product();
            let max = op == "GlobalMaxPool";
            let data: Vec<f32> = t
                .data()
                .chunks(inner.max(1))
                .map(|r| if max { r.iter().copied().fold(f32::NEG_INFINITY, f32::max) } else { (r.iter().map(|&v| f64::from(v)).sum::<f64>() / inner.max(1) as f64) as f32 })
                .collect();
            let shape: Vec<usize> = t.shape().iter().enumerate().map(|(i, &d)| if i < 2 { d } else { 1 }).collect();
            float(Tensor::new(&shape, data)?)
        }
        "Resize" | "Upsample" => float(spatial::resize(n, ins, opset)?),
        "BatchNormalization" => float(batch_norm(n, ins)?),
        "LayerNormalization" => layer_norm(n, ins),
        "SimplifiedLayerNormalization" => contrib::rms_norm(n, &x()?.t, &need(ins, 1)?.t, None),
        "InstanceNormalization" => float(instance_norm(n, ins)?),
        "GroupNormalization" => float(group_norm(n, ins)?),
        "Softmax" | "LogSoftmax" | "Hardmax" => float(softmax(n, &x()?.t, opset)?),
        "ReduceSum" | "ReduceMean" | "ReduceMax" | "ReduceMin" | "ReduceProd" | "ReduceL1" | "ReduceL2" | "ReduceSumSquare" | "ReduceLogSum"
        | "ReduceLogSumExp" => one(reduce(n, ins)?),
        "ArgMax" | "ArgMin" => one(arg(n, &x()?.t)?),
        "TopK" => topk(n, ins, opset),
        "CumSum" => one(cumsum(n, x()?, need(ins, 1)?)?),
        "Clip" => {
            let v = x()?;
            let (lo, hi) = if opset < 11 {
                (n.float("min", f32::NEG_INFINITY), n.float("max", f32::INFINITY))
            } else {
                (opt(ins, 1).map_or(f32::NEG_INFINITY, |t| scalar_of(t) as f32), opt(ins, 2).map_or(f32::INFINITY, |t| scalar_of(t) as f32))
            };
            one(same(v, v.t.map(|e| e.max(lo).min(hi))))
        }
        "Where" => {
            let (c, a, b) = (x()?, need(ins, 1)?, need(ins, 2)?);
            one(same(a, Tensor::where_(&c.t, &a.t, &b.t)?))
        }
        "Cast" => one(cast(x()?, n.int("to", 1) as i32)?),
        "CastLike" => one(cast(x()?, need(ins, 1)?.elem)?),
        "Shape" => {
            let s = x()?.t.shape();
            let r = s.len() as i64;
            let fix = |v: i64| (if v < 0 { v + r } else { v }).clamp(0, r) as usize;
            let start = fix(n.int("start", 0));
            let end = if n.has("end") { fix(n.int("end", r)) } else { s.len() };
            one(Value::int(Tensor::from_vec(s[start..end.max(start)].iter().map(|&d| d as f32).collect())))
        }
        "Size" => one(Value::int(Tensor::scalar(x()?.t.numel() as f32))),
        "Constant" => one(constant(n)?),
        "ConstantOfShape" => {
            let dims: Vec<usize> = ints(x()?).iter().map(|&d| d.max(0) as usize).collect();
            let full = |v: f32| Tensor::full(&dims, v);
            one(match n.tensor("value") {
                Some(t) => same(t, full(t.t.data().first().copied().unwrap_or(0.0))),
                None => Value::float(full(0.0)),
            })
        }
        "Reshape" => {
            let v = x()?;
            let target = if opset < 5 { n.ints("shape").unwrap_or_default() } else { ints(need(ins, 1)?) };
            one(same(v, reshape(n, &v.t, &target)?))
        }
        "Flatten" => {
            let v = x()?;
            let rank = v.t.ndim();
            let a = n.int("axis", 1);
            let a = if a < 0 { a + rank as i64 } else { a };
            if a < 0 || a > rank as i64 {
                bail!("axis {a} is out of range for {rank} axes");
            }
            let outer: usize = v.t.shape()[..a as usize].iter().product();
            let inner: usize = v.t.shape()[a as usize..].iter().product();
            one(same(v, v.t.reshape_dims(&[outer, inner])?))
        }
        "Transpose" => {
            let v = x()?;
            let perm: Vec<usize> = match n.ints("perm") {
                Some(p) => p.iter().map(|&a| a.max(0) as usize).collect(),
                None => (0..v.t.ndim()).rev().collect(),
            };
            one(same(v, v.t.permute(&perm)?))
        }
        "Squeeze" => {
            let v = x()?;
            let axes = if opset >= 13 { opt(ins, 1).map(ints) } else { n.ints("axes") };
            one(same(v, squeeze(&v.t, axes)?))
        }
        "Unsqueeze" => {
            let v = x()?;
            let axes = if opset >= 13 { ints(need(ins, 1)?) } else { n.ints("axes").unwrap_or_default() };
            one(same(v, unsqueeze(&v.t, &axes)?))
        }
        "Concat" => one(concat(n, ins)?),
        "Split" => split(n, ins),
        "Slice" => {
            let v = x()?;
            if opset >= 10 {
                one(slice(v, &ints(need(ins, 1)?), &ints(need(ins, 2)?), opt(ins, 3).map(ints), opt(ins, 4).map(ints))?)
            } else {
                one(slice(v, &n.ints("starts").unwrap_or_default(), &n.ints("ends").unwrap_or_default(), n.ints("axes"), None)?)
            }
        }
        "Gather" => one(gather(n, x()?, need(ins, 1)?)?),
        "GatherElements" => one(gather_elements(n, x()?, need(ins, 1)?)?),
        "Expand" => {
            let v = x()?;
            let target: Vec<usize> = ints(need(ins, 1)?).iter().map(|&d| d.max(0) as usize).collect();
            let shape = broadcast_shape(v.t.shape(), &target)?;
            one(same(v, v.t.broadcast_to(&shape)?))
        }
        "Tile" => one(tile(x()?, &ints(need(ins, 1)?))?),
        "Range" => {
            let (s, l, d) = (scalar_of(x()?), scalar_of(need(ins, 1)?), scalar_of(need(ins, 2)?));
            if d == 0.0 {
                bail!("Range with a step of 0");
            }
            let count = ((l - s) / d).ceil().max(0.0) as usize;
            if count > 1 << 30 {
                bail!("Range would make {count} values");
            }
            let t = Tensor::from_vec((0..count).map(|i| (s + d * i as f64) as f32).collect());
            one(same(x()?, t))
        }
        "Pad" => one(pad(n, ins, opset)?),
        "DepthToSpace" | "SpaceToDepth" => float(depth_space(n, &x()?.t)?),
        "Trilu" => {
            let k = opt(ins, 1).map_or(0, |v| scalar_of(v) as i64);
            one(trilu(n, x()?, k)?)
        }
        "NonZero" => one(nonzero(&x()?.t)?),
        "QuantizeLinear" | "DequantizeLinear" | "DynamicQuantizeLinear" | "MatMulInteger" | "ConvInteger" | "QLinearConv" | "QLinearMatMul" => quant::run(n, ins, opset),
        _ => extra::run(n, ins, opset),
    }
}
