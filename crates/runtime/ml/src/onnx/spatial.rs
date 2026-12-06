//! The operators that slide a window over images: Conv, ConvTranspose,
//! MaxPool, AveragePool, and Resize.
//!
//! Convolutions run on 1-D `(N, C, L)` and 2-D `(N, C, H, W)` inputs. A 1-D
//! input is treated as an image of height 1, so one set of loops covers both.
//! The products themselves go through [`backend::matmul`] (im2col: every window
//! becomes a column), which sends large ones to the GPU.

use super::{Node, Value};
use crate::backend;
use crate::tensor::{Tensor, fmt_shape};
use crate::{Result, bail};

/// The window of a convolution or pooling along the two image axes.
pub(super) struct Win {
    pub k: [usize; 2],
    pub s: [usize; 2],
    pub d: [usize; 2],
    pub pb: [usize; 2],
    pub pe: [usize; 2],
    pub out: [usize; 2],
}

/// Batch, channels, height, width of an input (height 1 for 1-D).
struct Img {
    n: usize,
    c: usize,
    h: usize,
    w: usize,
}

fn image(x: &Tensor, what: &str) -> Result<(Img, usize)> {
    let s = x.shape();
    match s.len() {
        3 => Ok((Img { n: s[0], c: s[1], h: 1, w: s[2] }, 1)),
        4 => Ok((Img { n: s[0], c: s[1], h: s[2], w: s[3] }, 2)),
        _ => bail!("{what} runs on (N, C, L) and (N, C, H, W) inputs, not on shape {}", fmt_shape(s)),
    }
}

/// An attribute with one value per spatial axis, as a pair for the two image
/// axes (a 1-D input gets `lead` for its height axis).
fn pair(node: &Node, key: &str, sp: usize, default: usize, lead: usize) -> Result<[usize; 2]> {
    let Some(v) = node.ints(key) else {
        return Ok(if sp == 1 { [lead, default] } else { [default, default] });
    };
    // output_shape may list more axes than the spatial ones: the last ones count
    let v: Vec<i64> = if key == "output_shape" && v.len() > sp { v[v.len() - sp..].to_vec() } else { v };
    if v.len() != sp || v.iter().any(|&x| x < 0) {
        bail!("{key} {v:?} does not fit {sp} spatial axes");
    }
    Ok(if sp == 1 { [lead, v[0] as usize] } else { [v[0] as usize, v[1] as usize] })
}

/// `pads` as (begin, end) pairs.
fn pads(node: &Node, sp: usize) -> Result<([usize; 2], [usize; 2])> {
    let Some(v) = node.ints("pads") else { return Ok(([0, 0], [0, 0])) };
    if v.len() != 2 * sp || v.iter().any(|&x| x < 0) {
        bail!("pads {v:?} does not fit {sp} spatial axes");
    }
    let u: Vec<usize> = v.iter().map(|&x| x as usize).collect();
    Ok(if sp == 1 { ([0, u[0]], [0, u[1]]) } else { ([u[0], u[1]], [u[2], u[3]]) })
}

/// Strides, dilations, padding (incl. `auto_pad`) and output size of a window.
fn window(node: &Node, sp: usize, input: [usize; 2], k: [usize; 2], ceil: bool) -> Result<Win> {
    let s = pair(node, "strides", sp, 1, 1)?;
    let d = pair(node, "dilations", sp, 1, 1)?;
    if s.contains(&0) || d.contains(&0) || k.contains(&0) {
        bail!("strides, dilations and kernel sizes must be at least 1");
    }
    let (mut pb, mut pe) = pads(node, sp)?;
    let auto = node.text("auto_pad", "NOTSET");
    let mut out = [0; 2];
    for a in 0..2 {
        let eff = (k[a] - 1) * d[a] + 1;
        match auto.as_str() {
            "SAME_UPPER" | "SAME_LOWER" => {
                let o = input[a].div_ceil(s[a]).max(1);
                let total = ((o - 1) * s[a] + eff).saturating_sub(input[a]);
                let (small, big) = (total / 2, total - total / 2);
                (pb[a], pe[a]) = if auto == "SAME_UPPER" { (small, big) } else { (big, small) };
            }
            "VALID" => (pb[a], pe[a]) = (0, 0),
            _ => {}
        }
        let span = input[a] + pb[a] + pe[a];
        if span < eff {
            bail!("the window (size {} with dilation {}) is larger than the padded input ({span})", k[a], d[a]);
        }
        let mut o = if ceil { (span - eff).div_ceil(s[a]) + 1 } else { (span - eff) / s[a] + 1 };
        // with ceil_mode the last window must still start inside the input or its left padding
        if ceil && o > 1 && (o - 1) * s[a] >= input[a] + pb[a] {
            o -= 1;
        }
        out[a] = o;
    }
    Ok(Win { k, s, d, pb, pe, out })
}

/// Columns of the windows of channels `c0 .. c0 + cg`, for all images:
/// `[cg * kh * kw, n * oh * ow]`.
fn im2col(x: &[f32], img: &Img, c0: usize, cg: usize, win: &Win) -> Vec<f32> {
    let [kh, kw] = win.k;
    let [oh, ow] = win.out;
    let (hw, ohw) = (img.h * img.w, oh * ow);
    let width = img.n * ohw;
    let mut cols = vec![0.0f32; cg * kh * kw * width];
    for c in 0..cg {
        for i in 0..kh {
            for j in 0..kw {
                let row = (c * kh + i) * kw + j;
                let dst = &mut cols[row * width..(row + 1) * width];
                for b in 0..img.n {
                    let src = &x[(b * img.c + c0 + c) * hw..][..hw];
                    for oy in 0..oh {
                        let iy = (oy * win.s[0] + i * win.d[0]) as isize - win.pb[0] as isize;
                        if iy < 0 || iy >= img.h as isize {
                            continue;
                        }
                        let srow = &src[iy as usize * img.w..][..img.w];
                        let drow = &mut dst[b * ohw + oy * ow..][..ow];
                        for (ox, v) in drow.iter_mut().enumerate() {
                            let ix = (ox * win.s[1] + j * win.d[1]) as isize - win.pb[1] as isize;
                            if ix >= 0 && (ix as usize) < img.w {
                                *v = srow[ix as usize];
                            }
                        }
                    }
                }
            }
        }
    }
    cols
}

fn kernel(w: &Tensor, sp: usize) -> [usize; 2] {
    let s = w.shape();
    if sp == 1 { [1, s[2]] } else { [s[2], s[3]] }
}

fn check_bias(b: Option<&Tensor>, m: usize) -> Result<()> {
    if let Some(b) = b
        && b.numel() != m
    {
        bail!("the bias has {} values for {m} output channels", b.numel());
    }
    Ok(())
}

/// `Conv`: `x (N, C, ...)`, weights `(M, C / group, k...)`, bias `(M,)`.
pub(super) fn conv(node: &Node, x: &Tensor, w: &Tensor, b: Option<&Tensor>) -> Result<Tensor> {
    let (img, sp) = image(x, "Conv")?;
    if w.ndim() != x.ndim() {
        bail!("weights of shape {} do not fit input {}", fmt_shape(w.shape()), fmt_shape(x.shape()));
    }
    let group = node.int("group", 1).max(1) as usize;
    let (m, cg) = (w.shape()[0], w.shape()[1]);
    if cg * group != img.c || !m.is_multiple_of(group) {
        bail!("weights {} do not fit {} input channels in {group} group(s)", fmt_shape(w.shape()), img.c);
    }
    check_bias(b, m)?;
    let k = kernel(w, sp);
    let win = window(node, sp, [img.h, img.w], k, false)?;
    let ohw = win.out[0] * win.out[1];
    let (mg, kk) = (m / group, cg * k[0] * k[1]);
    let mut y = vec![0.0f32; img.n * m * ohw];
    for g in 0..group {
        let cols = im2col(x.data(), &img, g * cg, cg, &win);
        let wg = &w.data()[g * mg * kk..(g + 1) * mg * kk];
        let r = backend::matmul(wg, &cols, mg, kk, img.n * ohw);
        for bi in 0..img.n {
            for mm in 0..mg {
                let oc = g * mg + mm;
                let bias = b.map_or(0.0, |t| t.data()[oc]);
                let dst = &mut y[(bi * m + oc) * ohw..][..ohw];
                let src = &r[mm * img.n * ohw + bi * ohw..][..ohw];
                for (d, &s) in dst.iter_mut().zip(src) {
                    *d = s + bias;
                }
            }
        }
    }
    let shape = if sp == 1 { vec![img.n, m, win.out[1]] } else { vec![img.n, m, win.out[0], win.out[1]] };
    Tensor::new(&shape, y)
}

/// `ConvTranspose`: `x (N, C, ...)`, weights `(C, M / group, k...)`, bias `(M,)`.
pub(super) fn conv_transpose(node: &Node, x: &Tensor, w: &Tensor, b: Option<&Tensor>) -> Result<Tensor> {
    let (img, sp) = image(x, "ConvTranspose")?;
    if w.ndim() != x.ndim() || w.shape()[0] != img.c {
        bail!("weights of shape {} do not fit input {}", fmt_shape(w.shape()), fmt_shape(x.shape()));
    }
    let group = node.int("group", 1).max(1) as usize;
    if !img.c.is_multiple_of(group) {
        bail!("{} input channels do not split into {group} groups", img.c);
    }
    let (cg, mg) = (img.c / group, w.shape()[1]);
    let m = mg * group;
    check_bias(b, m)?;
    let k = kernel(w, sp);
    let s = pair(node, "strides", sp, 1, 1)?;
    let d = pair(node, "dilations", sp, 1, 1)?;
    let extra = pair(node, "output_padding", sp, 0, 0)?;
    if s.contains(&0) || d.contains(&0) {
        bail!("strides and dilations must be at least 1");
    }
    let (mut pb, mut pe) = pads(node, sp)?;
    let auto = node.text("auto_pad", "NOTSET");
    let wanted = if node.has("output_shape") { Some(pair(node, "output_shape", sp, 1, 1)?) } else { None };
    let input = [img.h, img.w];
    let mut out = [0; 2];
    for a in 0..2 {
        let full = s[a] * (input[a].max(1) - 1) + extra[a] + (k[a] - 1) * d[a] + 1;
        let target = match (&wanted, auto.as_str()) {
            (Some(o), _) => Some(o[a]),
            (None, "SAME_UPPER" | "SAME_LOWER") => Some(input[a] * s[a]),
            _ => None,
        };
        if let Some(t) = target {
            if t > full {
                bail!("output size {t} is larger than this ConvTranspose makes ({full})");
            }
            let total = full - t;
            (pb[a], pe[a]) = if auto == "SAME_UPPER" { (total / 2, total - total / 2) } else { (total - total / 2, total / 2) };
        } else if auto == "VALID" {
            (pb[a], pe[a]) = (0, 0);
        }
        if pb[a] + pe[a] >= full {
            bail!("the padding leaves no output");
        }
        out[a] = full - pb[a] - pe[a];
    }
    let (hw, ohw) = (img.h * img.w, out[0] * out[1]);
    let kk = k[0] * k[1];
    let nhw = img.n * hw;
    let mut y = vec![0.0f32; img.n * m * ohw];
    for g in 0..group {
        // this group's inputs as [cg, n * h * w]
        let mut xg = vec![0.0f32; cg * nhw];
        for ci in 0..cg {
            for bi in 0..img.n {
                let src = &x.data()[(bi * img.c + g * cg + ci) * hw..][..hw];
                xg[ci * nhw + bi * hw..][..hw].copy_from_slice(src);
            }
        }
        // its weights [cg, mg * kk], transposed to [mg * kk, cg]
        let wg = &w.data()[g * cg * mg * kk..(g + 1) * cg * mg * kk];
        let rows = mg * kk;
        let mut wt = vec![0.0f32; rows * cg];
        for ci in 0..cg {
            for r in 0..rows {
                wt[r * cg + ci] = wg[ci * rows + r];
            }
        }
        let cols = backend::matmul(&wt, &xg, rows, cg, nhw);
        // each column adds its kernel-sized patch to the output
        for mm in 0..mg {
            for i in 0..k[0] {
                for j in 0..k[1] {
                    let row = &cols[((mm * k[0] + i) * k[1] + j) * nhw..][..nhw];
                    for bi in 0..img.n {
                        let plane = &mut y[(bi * m + g * mg + mm) * ohw..][..ohw];
                        for iy in 0..img.h {
                            let oy = (iy * s[0] + i * d[0]) as isize - pb[0] as isize;
                            if oy < 0 || oy >= out[0] as isize {
                                continue;
                            }
                            for ix in 0..img.w {
                                let ox = (ix * s[1] + j * d[1]) as isize - pb[1] as isize;
                                if ox >= 0 && (ox as usize) < out[1] {
                                    plane[oy as usize * out[1] + ox as usize] += row[bi * hw + iy * img.w + ix];
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(b) = b {
        for bi in 0..img.n {
            for (oc, &bv) in b.data().iter().enumerate() {
                for v in &mut y[(bi * m + oc) * ohw..][..ohw] {
                    *v += bv;
                }
            }
        }
    }
    let shape = if sp == 1 { vec![img.n, m, out[1]] } else { vec![img.n, m, out[0], out[1]] };
    Tensor::new(&shape, y)
}

/// `MaxPool` (with the optional indices output) and `AveragePool`.
pub(super) fn pool(node: &Node, x: &Tensor, max: bool) -> Result<Vec<Value>> {
    let what = if max { "MaxPool" } else { "AveragePool" };
    let (img, sp) = image(x, what)?;
    if !node.has("kernel_shape") {
        bail!("{what} needs kernel_shape");
    }
    let k = pair(node, "kernel_shape", sp, 1, 1)?;
    let win = window(node, sp, [img.h, img.w], k, node.int("ceil_mode", 0) == 1)?;
    let include_pad = node.int("count_include_pad", 0) == 1;
    let column_major = node.int("storage_order", 0) == 1;
    let [oh, ow] = win.out;
    let (hw, ohw) = (img.h * img.w, oh * ow);
    let mut y = vec![0.0f32; img.n * img.c * ohw];
    let want_idx = max && node.wants(1);
    let mut idx = if want_idx { vec![0.0f32; y.len()] } else { Vec::new() };
    let (h, w) = (img.h as isize, img.w as isize);
    // the padded area a window may count with count_include_pad
    let (lo_y, lo_x) = (-(win.pb[0] as isize), -(win.pb[1] as isize));
    let (hi_y, hi_x) = (h + win.pe[0] as isize, w + win.pe[1] as isize);
    for plane in 0..img.n * img.c {
        let src = &x.data()[plane * hw..][..hw];
        for oy in 0..oh {
            for ox in 0..ow {
                let y0 = (oy * win.s[0]) as isize - win.pb[0] as isize;
                let x0 = (ox * win.s[1]) as isize - win.pb[1] as isize;
                let mut best = f32::NEG_INFINITY;
                let mut best_at = 0usize;
                let (mut sum, mut count, mut padded) = (0.0f32, 0usize, 0usize);
                for i in 0..win.k[0] {
                    let iy = y0 + (i * win.d[0]) as isize;
                    for j in 0..win.k[1] {
                        let ix = x0 + (j * win.d[1]) as isize;
                        if iy >= lo_y && iy < hi_y && ix >= lo_x && ix < hi_x {
                            padded += 1;
                        }
                        if iy < 0 || iy >= h || ix < 0 || ix >= w {
                            continue;
                        }
                        let v = src[iy as usize * img.w + ix as usize];
                        if max {
                            if v > best || count == 0 {
                                best = v;
                                best_at = if column_major { ix as usize * img.h + iy as usize } else { iy as usize * img.w + ix as usize };
                            }
                        } else {
                            sum += v;
                        }
                        count += 1;
                    }
                }
                let at = plane * ohw + oy * ow + ox;
                y[at] = if max {
                    best
                } else {
                    let div = if include_pad { padded } else { count };
                    if div == 0 { 0.0 } else { sum / div as f32 }
                };
                if want_idx {
                    idx[at] = (plane * hw + best_at) as f32;
                }
            }
        }
    }
    let shape = if sp == 1 { vec![img.n, img.c, ow] } else { vec![img.n, img.c, oh, ow] };
    let mut out = vec![Value::float(Tensor::new(&shape, y)?)];
    if want_idx {
        out.push(Value::int(Tensor::new(&shape, idx)?));
    }
    Ok(out)
}

// ------------------------------------------------------------------ Resize

/// Where output position `x` of an axis samples the input.
fn source(mode: &str, x: usize, scale: f32, len_in: usize, len_out: usize) -> f32 {
    let xf = x as f32;
    match mode {
        "asymmetric" => xf / scale,
        "align_corners" => {
            if len_out <= 1 {
                0.0
            } else {
                xf * (len_in as f32 - 1.0) / (len_out as f32 - 1.0)
            }
        }
        "pytorch_half_pixel" => {
            if len_out > 1 {
                (xf + 0.5) / scale - 0.5
            } else {
                0.0
            }
        }
        "half_pixel_symmetric" => {
            let adjust = len_out as f32 / (scale * len_in as f32);
            let center = len_in as f32 / 2.0;
            center * (1.0 - adjust) + (xf + 0.5) / scale - 0.5
        }
        _ => (xf + 0.5) / scale - 0.5,
    }
}

fn nearest(v: f32, mode: &str, down: bool) -> f32 {
    match mode {
        "floor" => v.floor(),
        "ceil" => v.ceil(),
        "round_prefer_ceil" => v.round(),
        // the rule of opset 10 Resize and of Upsample
        "simple" => {
            if down {
                v.ceil()
            } else {
                v.trunc()
            }
        }
        _ => {
            if v == v.floor() + 0.5 {
                v.floor()
            } else {
                v.round()
            }
        }
    }
}

struct Sampling {
    mode: String,
    coords: String,
    nearest: String,
    cubic_a: f32,
    exclude_outside: bool,
}

/// The input positions and weights each output position of one axis reads.
fn taps(how: &Sampling, scale: f32, len_in: usize, len_out: usize) -> Vec<Vec<(usize, f32)>> {
    let last = len_in as f32 - 1.0;
    let clamp = |i: f32| -> usize { i.clamp(0.0, last) as usize };
    (0..len_out)
        .map(|x| {
            let v = source(&how.coords, x, scale, len_in, len_out);
            match how.mode.as_str() {
                "linear" => {
                    let v = v.clamp(0.0, last);
                    let x1 = (v as usize).min(len_in - 1);
                    let x2 = (x1 + 1).min(len_in - 1);
                    if x1 == x2 {
                        vec![(x1, 1.0)]
                    } else {
                        vec![(x1, x2 as f32 - v), (x2, v - x1 as f32)]
                    }
                }
                "cubic" => {
                    let base = v.floor();
                    let s = v - base;
                    let a = how.cubic_a;
                    let c = [
                        ((a * (s + 1.0) - 5.0 * a) * (s + 1.0) + 8.0 * a) * (s + 1.0) - 4.0 * a,
                        ((a + 2.0) * s - (a + 3.0)) * s * s + 1.0,
                        ((a + 2.0) * (1.0 - s) - (a + 3.0)) * (1.0 - s) * (1.0 - s) + 1.0,
                        ((a * (2.0 - s) - 5.0 * a) * (2.0 - s) + 8.0 * a) * (2.0 - s) - 4.0 * a,
                    ];
                    let mut t: Vec<(usize, f32)> = Vec::with_capacity(4);
                    let mut total = 0.0;
                    for (i, &w) in c.iter().enumerate() {
                        let p = base + i as f32 - 1.0;
                        if how.exclude_outside && (p < 0.0 || p > last) {
                            continue;
                        }
                        total += w;
                        t.push((clamp(p), w));
                    }
                    if how.exclude_outside && total != 0.0 {
                        for p in &mut t {
                            p.1 /= total;
                        }
                    }
                    t
                }
                _ => vec![(clamp(nearest(v, &how.nearest, scale < 1.0)), 1.0)],
            }
        })
        .collect()
}

/// Resamples one axis.
fn resample_axis(x: &Tensor, axis: usize, len_out: usize, scale: f32, how: &Sampling) -> Result<Tensor> {
    let s = x.shape();
    let len_in = s[axis];
    if len_in == 0 {
        bail!("cannot resize an empty axis");
    }
    let outer: usize = s[..axis].iter().product();
    let inner: usize = s[axis + 1..].iter().product();
    let t = taps(how, scale, len_in, len_out);
    let mut out = vec![0.0f32; outer * len_out * inner];
    let src = x.data();
    for o in 0..outer {
        for (j, tj) in t.iter().enumerate() {
            let dst = &mut out[(o * len_out + j) * inner..][..inner];
            for &(i, w) in tj {
                let row = &src[(o * len_in + i) * inner..][..inner];
                for (d, &v) in dst.iter_mut().zip(row) {
                    *d += w * v;
                }
            }
        }
    }
    let mut shape = s.to_vec();
    shape[axis] = len_out;
    Tensor::new(&shape, out)
}

/// `Resize` (opsets 10 to 19) and the older `Upsample`.
pub(super) fn resize(node: &Node, ins: &[Option<&Value>], opset: i64) -> Result<Tensor> {
    let Some(x) = ins.first().copied().flatten() else { bail!("input 0 is missing") };
    let x = &x.t;
    let rank = x.ndim();
    let upsample = node.op == "Upsample";
    let old = upsample || opset < 11;
    let mut how = Sampling {
        mode: node.text("mode", "nearest").to_ascii_lowercase(),
        coords: if old { "asymmetric".into() } else { node.text("coordinate_transformation_mode", "half_pixel") },
        nearest: if old { "simple".into() } else { node.text("nearest_mode", "round_prefer_floor") },
        cubic_a: node.float("cubic_coeff_a", -0.75),
        exclude_outside: node.int("exclude_outside", 0) == 1,
    };
    if how.mode == "bilinear" || how.mode == "trilinear" {
        how.mode = "linear".into();
    }
    if !matches!(how.mode.as_str(), "nearest" | "linear" | "cubic") {
        bail!("mode {} is not supported (nearest, linear, cubic)", how.mode);
    }
    if how.coords == "tf_crop_and_resize" {
        bail!("coordinate_transformation_mode tf_crop_and_resize is not supported");
    }
    // the inputs: X, scales (opset 10, Upsample 9) or X, roi, scales, sizes (11 and later)
    let given = |i: usize| ins.get(i).copied().flatten().filter(|v| v.t.numel() > 0);
    let (scales_in, sizes_in) = if upsample && opset < 9 {
        (node.floats("scales"), None)
    } else if old {
        (given(1).map(|v| v.t.data().to_vec()), None)
    } else {
        (given(2).map(|v| v.t.data().to_vec()), given(3).map(|v| v.t.data().iter().map(|&f| f as i64).collect::<Vec<i64>>()))
    };
    let axes: Vec<usize> = match node.ints("axes") {
        Some(a) => a.iter().map(|&v| if v < 0 { (v + rank as i64) as usize } else { v as usize }).collect(),
        None => (0..rank).collect(),
    };
    if axes.iter().any(|&a| a >= rank) {
        bail!("axes {:?} are out of range for rank {rank}", node.ints("axes"));
    }
    let shape = x.shape().to_vec();
    let mut scale = vec![1.0f32; rank];
    let mut out = shape.clone();
    if let Some(sz) = sizes_in {
        if sz.len() != axes.len() {
            bail!("sizes has {} values for {} axes", sz.len(), axes.len());
        }
        let policy = node.text("keep_aspect_ratio_policy", "stretch");
        let ratios: Vec<f32> = axes.iter().zip(&sz).map(|(&a, &s)| s as f32 / shape[a] as f32).collect();
        let common = match policy.as_str() {
            "not_larger" => Some(ratios.iter().copied().fold(f32::INFINITY, f32::min)),
            "not_smaller" => Some(ratios.iter().copied().fold(f32::NEG_INFINITY, f32::max)),
            _ => None,
        };
        for (i, &a) in axes.iter().enumerate() {
            match common {
                Some(r) => {
                    scale[a] = r;
                    out[a] = (r * shape[a] as f32).round() as usize;
                }
                None => {
                    scale[a] = ratios[i];
                    out[a] = sz[i].max(0) as usize;
                }
            }
        }
    } else if let Some(sc) = scales_in {
        if sc.len() != axes.len() {
            bail!("scales has {} values for {} axes", sc.len(), axes.len());
        }
        for (&a, &s) in axes.iter().zip(&sc) {
            if s <= 0.0 {
                bail!("scale {s} must be above 0");
            }
            scale[a] = s;
            out[a] = (shape[a] as f32 * s) as usize;
        }
    } else {
        bail!("Resize needs scales or sizes");
    }
    if node.int("antialias", 0) == 1 && how.mode != "nearest" && scale.iter().any(|&s| s < 1.0) {
        bail!("Resize with antialias is not supported");
    }
    let mut t = x.clone();
    for a in 0..rank {
        if out[a] != shape[a] || (scale[a] != 1.0 && how.coords != "align_corners") {
            t = resample_axis(&t, a, out[a], scale[a], &how)?;
        }
    }
    Ok(t)
}
