//! Quantized operators: QuantizeLinear, DequantizeLinear,
//! DynamicQuantizeLinear, MatMulInteger, ConvInteger, QLinearConv and
//! QLinearMatMul.
//!
//! The integers are held as `f32` like every other value (8-bit values and
//! their products sum exactly while the sums stay below 2^24). Rounding is the
//! one onnxruntime uses: x / scale rounded half to even, then the zero point
//! added and the result saturated to the range of the integer type.

use super::ops::{Ins, axis, need, opt};
use super::proto::dt;
use super::{Node, Value, spatial};
use crate::tensor::{Tensor, fmt_shape};
use crate::{Result, bail};

/// The range of an integer element type.
fn range(elem: i32) -> Result<(f32, f32)> {
    Ok(match elem {
        dt::UINT8 => (0.0, 255.0),
        dt::INT8 => (-128.0, 127.0),
        dt::UINT16 => (0.0, 65535.0),
        dt::INT16 => (-32768.0, 32767.0),
        dt::INT32 => (i32::MIN as f32, i32::MAX as f32),
        other => bail!("quantizing to {} is not supported (uint8, int8, uint16, int16, int32)", super::proto::type_name(other)),
    })
}

/// For each element of a tensor of `shape`, the index of its scale or zero
/// point in `p`: one for all (per-tensor), one per index of `axis`
/// (per-axis), or one per block of `block` indices along `axis` (blocked).
fn param_index(shape: &[usize], p: &Tensor, ax: i64, block: i64) -> Result<Vec<usize>> {
    let n: usize = shape.iter().product();
    if p.numel() == 1 && block <= 0 {
        return Ok(vec![0; n]);
    }
    let a = axis(ax, shape.len())?;
    let (_, len, inner) = super::ops::split3(shape, a);
    if block > 0 {
        let b = block as usize;
        let mut ps = shape.to_vec();
        ps[a] = len.div_ceil(b);
        if p.shape() != ps.as_slice() {
            bail!("blocked scale {} does not fit input {} with blocks of {b}", fmt_shape(p.shape()), fmt_shape(shape));
        }
        let plen = ps[a];
        return Ok((0..n)
            .map(|i| {
                let (o, rest) = (i / (len * inner), i % (len * inner));
                let (j, r) = (rest / inner, rest % inner);
                (o * plen + j / b) * inner + r
            })
            .collect());
    }
    if p.numel() != len {
        bail!("a per-axis scale of {} values does not fit axis {a} of input {}", p.numel(), fmt_shape(shape));
    }
    Ok((0..n).map(|i| (i / inner) % len).collect())
}

/// Quantizes `x`: round(x / scale) + zero point, saturated.
fn quantize(x: &[f32], scale: impl Fn(usize) -> f32, zp: impl Fn(usize) -> f32, lo: f32, hi: f32) -> Vec<f32> {
    x.iter().enumerate().map(|(i, &v)| ((v / scale(i)).round_ties_even() + zp(i)).clamp(lo, hi)).collect()
}

fn quantize_linear(n: &Node, ins: &Ins, opset: i64) -> Result<Value> {
    let (x, s) = (need(ins, 0)?, need(ins, 1)?);
    let zp = opt(ins, 2);
    let elem = match zp {
        Some(z) => z.elem,
        None => match n.int("output_dtype", 0) as i32 {
            0 => dt::UINT8,
            e => e,
        },
    };
    let (lo, hi) = range(elem)?;
    let (ax, block) = if opset < 13 { (1, 0) } else { (n.int("axis", 1), n.int("block_size", 0)) };
    let idx = param_index(x.t.shape(), &s.t, ax, block)?;
    let zd = zp.map(|z| z.t.data());
    if let Some(z) = zp
        && z.t.numel() != s.t.numel()
    {
        bail!("the zero point {} does not fit the scale {}", fmt_shape(z.t.shape()), fmt_shape(s.t.shape()));
    }
    let sd = s.t.data();
    let y = quantize(x.t.data(), |i| sd[idx[i]], |i| zd.map_or(0.0, |z| z[idx[i]]), lo, hi);
    Value::typed(Tensor::new(x.t.shape(), y)?, elem)
}

fn dequantize_linear(n: &Node, ins: &Ins, opset: i64) -> Result<Value> {
    let (x, s) = (need(ins, 0)?, need(ins, 1)?);
    let zp = opt(ins, 2);
    let (ax, block) = if opset < 13 { (1, 0) } else { (n.int("axis", 1), n.int("block_size", 0)) };
    let idx = param_index(x.t.shape(), &s.t, ax, block)?;
    let (sd, zd) = (s.t.data(), zp.map(|z| z.t.data()));
    let y: Vec<f32> = x.t.data().iter().enumerate().map(|(i, &v)| (v - zd.map_or(0.0, |z| z[idx[i]])) * sd[idx[i]]).collect();
    Ok(Value::float(Tensor::new(x.t.shape(), y)?))
}

/// `DynamicQuantizeLinear`: uint8 with a scale and zero point that cover the
/// range of `x` and zero.
fn dynamic_quantize(x: &Tensor) -> Result<Vec<Value>> {
    let lo = x.data().iter().copied().fold(0.0f32, f32::min);
    let hi = x.data().iter().copied().fold(0.0f32, f32::max);
    let scale = if hi == lo { 1.0 } else { (hi - lo) / 255.0 };
    let zp = (0.0 - lo / scale).clamp(0.0, 255.0).round_ties_even();
    let y = quantize(x.data(), |_| scale, |_| zp, 0.0, 255.0);
    Ok(vec![Value::typed(Tensor::new(x.shape(), y)?, dt::UINT8)?, Value::float(Tensor::scalar(scale)), Value::typed(Tensor::scalar(zp), dt::UINT8)?])
}

/// `x - zero point`, the zero point one for all or one per index of `axis`.
fn shift(x: &Tensor, zp: Option<&Value>, ax: i64) -> Result<Tensor> {
    let Some(z) = zp else { return Ok(x.clone()) };
    if z.t.numel() == 1 {
        let v = z.t.data()[0];
        return Ok(x.map(|e| e - v));
    }
    let idx = param_index(x.shape(), &z.t, ax, 0)?;
    let zd = z.t.data();
    Tensor::new(x.shape(), x.data().iter().enumerate().map(|(i, &v)| v - zd[idx[i]]).collect())
}

/// The scale of each element of an `[.., M, N]` product: a per-row scale of A
/// (or one) times a per-column scale of B (or one), over the output scale.
fn requantize(acc: &Tensor, a_scale: &Tensor, b_scale: &Tensor, y_scale: &Tensor, y_zp: Option<&Value>) -> Result<Value> {
    let elem = y_zp.map_or(dt::UINT8, |z| z.elem);
    let (lo, hi) = range(elem)?;
    let shape = acc.shape();
    let (m, nn) = (shape[shape.len() - 2], shape[shape.len() - 1]);
    let pick = |t: &Tensor, i: usize| if t.numel() == 1 { t.data()[0] } else { t.data()[i] };
    if (a_scale.numel() != 1 && a_scale.numel() != m) || (b_scale.numel() != 1 && b_scale.numel() != nn) {
        bail!("the scales do not fit a product of {}", fmt_shape(shape));
    }
    let ys = y_scale.data().first().copied().unwrap_or(1.0);
    let zp = y_zp.and_then(|z| z.t.data().first().copied()).unwrap_or(0.0);
    let y: Vec<f32> = acc
        .data()
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let (r, c) = ((i / nn) % m, i % nn);
            let mult = pick(a_scale, r) * pick(b_scale, c) / ys;
            ((v * mult).round_ties_even() + zp).clamp(lo, hi)
        })
        .collect();
    Value::typed(Tensor::new(shape, y)?, elem)
}

/// The convolution of `x - x_zp` with `w - w_zp` (one zero point per output
/// channel or one for all); exact integer sums.
fn int_conv(n: &Node, x: &Value, xzp: Option<&Value>, w: &Value, wzp: Option<&Value>) -> Result<Tensor> {
    let xs = shift(&x.t, xzp, 1)?;
    let ws = shift(&w.t, wzp, 0)?;
    spatial::conv(n, &xs, &ws, None)
}

/// The axis of the rows of a matrix (or of a vector).
fn row_axis(t: &Tensor) -> i64 {
    if t.ndim() >= 2 { -2 } else { -1 }
}

pub(super) fn run(n: &Node, ins: &Ins, opset: i64) -> Result<Vec<Value>> {
    let one = |v: Value| Ok(vec![v]);
    match n.op.as_str() {
        "QuantizeLinear" => one(quantize_linear(n, ins, opset)?),
        "DequantizeLinear" => one(dequantize_linear(n, ins, opset)?),
        "DynamicQuantizeLinear" => dynamic_quantize(&need(ins, 0)?.t),
        "MatMulInteger" => {
            let (a, b) = (need(ins, 0)?, need(ins, 1)?);
            let a = shift(&a.t, opt(ins, 2), row_axis(&a.t))?;
            let b = shift(&b.t, opt(ins, 3), -1)?;
            one(Value::typed(a.matmul(&b)?, dt::INT32)?)
        }
        "QLinearMatMul" => {
            let (a, a_s, a_zp) = (need(ins, 0)?, need(ins, 1)?, opt(ins, 2));
            let (b, b_s, b_zp) = (need(ins, 3)?, need(ins, 4)?, opt(ins, 5));
            let (y_s, y_zp) = (need(ins, 6)?, opt(ins, 7));
            let at = shift(&a.t, a_zp, row_axis(&a.t))?;
            let bt = shift(&b.t, b_zp, -1)?;
            one(requantize(&at.matmul(&bt)?, &a_s.t, &b_s.t, &y_s.t, y_zp)?)
        }
        "ConvInteger" => {
            let y = int_conv(n, need(ins, 0)?, opt(ins, 2), need(ins, 1)?, opt(ins, 3))?;
            one(Value::typed(y, dt::INT32)?)
        }
        "QLinearConv" => {
            let (x, x_s, x_zp) = (need(ins, 0)?, need(ins, 1)?, opt(ins, 2));
            let (w, w_s, w_zp) = (need(ins, 3)?, need(ins, 4)?, opt(ins, 5));
            let (y_s, y_zp) = (need(ins, 6)?, opt(ins, 7));
            let mut acc = int_conv(n, x, x_zp, w, w_zp)?;
            let m = acc.shape()[1];
            let inner: usize = acc.shape()[2..].iter().product();
            if let Some(b) = opt(ins, 8) {
                let bd = b.t.data();
                if bd.len() != m {
                    bail!("the bias has {} values for {m} output channels", bd.len());
                }
                for (i, v) in acc.data_mut().iter_mut().enumerate() {
                    *v += bd[(i / inner) % m];
                }
            }
            if w_s.t.numel() != 1 && w_s.t.numel() != m {
                bail!("the weight scale has {} values for {m} output channels", w_s.t.numel());
            }
            let elem = y_zp.map_or(dt::UINT8, |z| z.elem);
            let (lo, hi) = range(elem)?;
            let (xs, ys) = (x_s.t.data()[0], y_s.t.data()[0]);
            let zp = y_zp.and_then(|z| z.t.data().first().copied()).unwrap_or(0.0);
            let wsd = w_s.t.data();
            let mult: Vec<f32> = (0..m).map(|c| xs * wsd[if wsd.len() == 1 { 0 } else { c }] / ys).collect();
            let y: Vec<f32> = acc.data().iter().enumerate().map(|(i, &v)| ((v * mult[(i / inner) % m]).round_ties_even() + zp).clamp(lo, hi)).collect();
            one(Value::typed(Tensor::new(acc.shape(), y)?, elem)?)
        }
        other => bail!("{other} is not a quantized operator"),
    }
}
