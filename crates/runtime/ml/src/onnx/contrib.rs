//! onnxruntime's `com.microsoft` operators that exported Transformer models
//! commonly hold: the fused GELUs, SkipLayerNormalization and its RMS form,
//! Attention (without a past key/value cache) and FusedMatMul. The RMS
//! normalization of the default domain (SimplifiedLayerNormalization, which
//! onnxruntime also defines) is here too.

use super::ops::{Ins, axis, erf, need, opt, sigmoid, stats};
use super::{Node, Value};
use crate::tensor::{Tensor, fmt_shape};
use crate::{Result, bail};

fn gelu(x: f32) -> f32 {
    0.5 * x * (1.0 + erf(x / std::f32::consts::SQRT_2))
}

/// `x + bias` when the bias is given.
fn with_bias(x: &Tensor, b: Option<&Value>) -> Result<Tensor> {
    match b {
        Some(b) => x.add(&b.t),
        None => Ok(x.clone()),
    }
}

/// Swaps the last two axes (a matrix transposed; a vector stays).
fn swap_last(t: &Tensor) -> Result<Tensor> {
    let r = t.ndim();
    if r < 2 {
        return Ok(t.clone());
    }
    let mut perm: Vec<usize> = (0..r).collect();
    perm.swap(r - 2, r - 1);
    t.permute(&perm)
}

fn skip_layer_norm(n: &Node, ins: &Ins) -> Result<Vec<Value>> {
    let (x, skip, gamma) = (&need(ins, 0)?.t, &need(ins, 1)?.t, &need(ins, 2)?.t);
    let sum = with_bias(&x.add(skip)?, opt(ins, 4))?;
    let eps = n.float("epsilon", 1e-12);
    let h = *sum.shape().last().unwrap_or(&1);
    if gamma.numel() != h {
        bail!("gamma has {} values for a hidden size of {h}", gamma.numel());
    }
    let mut out = sum.data().to_vec();
    let (mut means, mut invs) = (Vec::new(), Vec::new());
    for row in out.chunks_mut(h.max(1)) {
        let (m, s) = stats(row, eps);
        for v in row.iter_mut() {
            *v = (*v - m) * s;
        }
        means.push(m);
        invs.push(s);
    }
    let mut y = Tensor::new(sum.shape(), out)?.mul(gamma)?;
    if let Some(b) = opt(ins, 3) {
        y = y.add(&b.t)?;
    }
    let mut stat_shape = sum.shape().to_vec();
    if let Some(l) = stat_shape.last_mut() {
        *l = 1;
    }
    Ok(vec![
        Value::float(y),
        Value::float(Tensor::new(&stat_shape, means)?),
        Value::float(Tensor::new(&stat_shape, invs)?),
        Value::float(sum),
    ])
}

/// RMS normalization: `x / sqrt(mean(x^2) + epsilon) * scale` over the axes
/// from `axis` on. Outputs the result, an empty mean, 1 / rms, and `sum` (the
/// input + skip + bias of the skip form) when given.
pub(super) fn rms_norm(n: &Node, x: &Tensor, scale: &Tensor, sum: Option<Tensor>) -> Result<Vec<Value>> {
    let a = axis(n.int("axis", -1), x.ndim())?;
    let eps = n.float("epsilon", if n.domain == "com.microsoft" { 1e-12 } else { 1e-5 });
    let inner: usize = x.shape()[a..].iter().product();
    let mut out = x.data().to_vec();
    let mut inv = Vec::new();
    for row in out.chunks_mut(inner.max(1)) {
        let ms = row.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>() / row.len().max(1) as f64;
        let s = (1.0 / (ms + f64::from(eps)).sqrt()) as f32;
        for v in row.iter_mut() {
            *v *= s;
        }
        inv.push(s);
    }
    let y = Tensor::new(x.shape(), out)?.mul(scale)?;
    let stat_shape: Vec<usize> = (0..x.ndim()).map(|i| if i < a { x.shape()[i] } else { 1 }).collect();
    let inv = Value::float(Tensor::new(&stat_shape, inv)?);
    Ok(match sum {
        // the skip form: output, mean (not computed for RMS), inverse rms, sum
        Some(s) => vec![Value::float(y), Value::float(Tensor::zeros(&[0])), inv, Value::float(s)],
        None => vec![Value::float(y), inv],
    })
}

/// `Attention`: self-attention of `input (B, S, H)` with packed Q, K, V
/// weights `(H, q + k + v)`, an optional mask and attention bias.
fn attention(n: &Node, ins: &Ins) -> Result<Vec<Value>> {
    let (x, w) = (&need(ins, 0)?.t, &need(ins, 1)?.t);
    if opt(ins, 4).is_some() {
        bail!("Attention with a past key/value cache is not supported");
    }
    if n.int("do_rotary", 0) != 0 {
        bail!("Attention with rotary embeddings is not supported");
    }
    if x.ndim() != 3 || w.ndim() != 2 || w.shape()[0] != x.shape()[2] {
        bail!("Attention needs input (B, S, H) and weights (H, 3 * hidden), got {} and {}", fmt_shape(x.shape()), fmt_shape(w.shape()));
    }
    let (b, s) = (x.shape()[0], x.shape()[1]);
    let heads = n.int("num_heads", 0).max(0) as usize;
    let total = w.shape()[1];
    let sizes: Vec<usize> = match n.ints("qkv_hidden_sizes") {
        Some(v) if v.len() == 3 => v.iter().map(|&d| d.max(0) as usize).collect(),
        _ => vec![total / 3; 3],
    };
    if heads == 0 || sizes.iter().sum::<usize>() != total || sizes.iter().any(|d| !d.is_multiple_of(heads)) || sizes[0] != sizes[1] {
        bail!("Attention weights of {total} columns do not split into Q, K, V {sizes:?} of {heads} heads");
    }
    let qkv = with_bias(&x.matmul(w)?, opt(ins, 2))?;
    // (B, S, size) of one of Q, K, V as (B, heads, S, size / heads)
    let part = |from: usize, size: usize| -> Result<Tensor> {
        let idx: Vec<usize> = (from..from + size).collect();
        qkv.index_select(2, &idx)?.reshape_dims(&[b, s, heads, size / heads])?.permute(&[0, 2, 1, 3])
    };
    let q = part(0, sizes[0])?;
    let k = part(sizes[0], sizes[1])?;
    let v = part(sizes[0] + sizes[1], sizes[2])?;
    let hd = sizes[0] / heads;
    let given = n.float("scale", 0.0);
    let scale = if given == 0.0 { 1.0 / (hd as f32).sqrt() } else { given };
    let filter = n.float("mask_filter_value", -10000.0);
    // the mask added to the scores, (B, S, S)
    let mut mask = vec![0.0f32; b * s * s];
    if let Some(m) = opt(ins, 3) {
        let md = m.t.data();
        let shape = m.t.shape();
        for bi in 0..b {
            for i in 0..s {
                for j in 0..s {
                    let masked = match shape.len() {
                        1 if shape[0] == b => j as f32 >= md[bi],
                        1 if shape[0] == 2 * b => j as f32 >= md[bi] || (j as f32) < md[b + bi],
                        2 if shape == [b, s] => md[bi * s + j] == 0.0,
                        3 if shape == [b, s, s] => md[(bi * s + i) * s + j] == 0.0,
                        _ => bail!("an Attention mask of shape {} is not supported", fmt_shape(shape)),
                    };
                    if masked {
                        mask[(bi * s + i) * s + j] = filter;
                    }
                }
            }
        }
    }
    if n.int("unidirectional", 0) == 1 {
        for bi in 0..b {
            for i in 0..s {
                for j in i + 1..s {
                    mask[(bi * s + i) * s + j] += filter;
                }
            }
        }
    }
    let mut scores = q.matmul(&swap_last(&k)?)?.mul_scalar(scale).add(&Tensor::new(&[b, 1, s, s], mask)?)?;
    if let Some(bias) = opt(ins, 5) {
        scores = scores.add(&bias.t)?;
    }
    let ctx = scores.softmax(3)?.matmul(&v)?.permute(&[0, 2, 1, 3])?.reshape_dims(&[b, s, sizes[2]])?;
    let mut out = vec![Value::float(ctx)];
    if n.wants(1) {
        if sizes[1] != sizes[2] {
            bail!("the present output needs K and V of one size");
        }
        out.push(Value::float(Tensor::stack(&[&k, &v], 0)?));
    }
    Ok(out)
}

pub(super) fn run(n: &Node, ins: &Ins) -> Result<Vec<Value>> {
    let x = || need(ins, 0);
    let one = |t: Tensor| Ok(vec![Value::float(t)]);
    match n.op.as_str() {
        "Gelu" => one(x()?.t.map(gelu)),
        "BiasGelu" => one(x()?.t.add(&need(ins, 1)?.t)?.map(gelu)),
        "FastGelu" => {
            let c = (2.0 / std::f32::consts::PI).sqrt();
            one(with_bias(&x()?.t, opt(ins, 1))?.map(|v| 0.5 * v * (1.0 + (c * (v + 0.044715 * v * v * v)).tanh())))
        }
        "QuickGelu" => {
            let a = n.float("alpha", 1.702);
            one(x()?.t.map(|v| v * sigmoid(a * v)))
        }
        "SkipLayerNormalization" => skip_layer_norm(n, ins),
        "SkipSimplifiedLayerNormalization" => {
            let sum = with_bias(&x()?.t.add(&need(ins, 1)?.t)?, opt(ins, 3))?;
            rms_norm(n, &sum, &need(ins, 2)?.t, Some(sum.clone()))
        }
        "Attention" => attention(n, ins),
        "FusedMatMul" => {
            if n.int("transBatchA", 0) != 0 || n.int("transBatchB", 0) != 0 {
                bail!("FusedMatMul with transBatchA or transBatchB is not supported");
            }
            let mut a = x()?.t.clone();
            let mut b = need(ins, 1)?.t.clone();
            if n.int("transA", 0) == 1 {
                a = swap_last(&a)?;
            }
            if n.int("transB", 0) == 1 {
                b = swap_last(&b)?;
            }
            let y = a.matmul(&b)?;
            let alpha = n.float("alpha", 1.0);
            one(if alpha == 1.0 { y } else { y.mul_scalar(alpha) })
        }
        other => bail!("com.microsoft:{other} is not supported"),
    }
}
