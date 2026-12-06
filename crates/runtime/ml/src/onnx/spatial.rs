//! The operators that slide a window over images: Conv, ConvTranspose,
//! MaxPool, AveragePool, and Resize.
//!
//! Convolutions and pooling run on 1-D `(N, C, L)`, 2-D `(N, C, H, W)` and
//! 3-D `(N, C, D, H, W)` inputs. Every input is treated as a volume (a 1-D one
//! has depth and height 1), so one set of loops covers all three. 1-D and 2-D
//! convolutions take the fast paths: the GPU's convolution kernel for a GPU
//! input, else the CPU's threaded one ([`crate::cpu::conv2d_infer`]). 3-D ones
//! go through [`backend::matmul`] (im2col: every window becomes a column).

use super::{Node, Value};
use crate::autograd::Unary;
use crate::backend::{self, Device};
use crate::cpu;
use crate::gpu::kernels as k;
use crate::tensor::{Tensor, fmt_shape};
use crate::{Result, bail};

/// The window of a convolution or pooling along the three volume axes.
pub(super) struct Win {
    pub k: [usize; 3],
    pub s: [usize; 3],
    pub d: [usize; 3],
    pub pb: [usize; 3],
    pub pe: [usize; 3],
    pub out: [usize; 3],
}

/// Batch, channels and the depth, height, width of an input.
struct Img {
    n: usize,
    c: usize,
    sz: [usize; 3],
}

impl Img {
    fn vol(&self) -> usize {
        self.sz.iter().product()
    }
}

/// The input as a volume, and how many spatial axes it really has.
fn image(x: &Tensor, what: &str) -> Result<(Img, usize)> {
    let s = x.shape();
    match s.len() {
        3 => Ok((Img { n: s[0], c: s[1], sz: [1, 1, s[2]] }, 1)),
        4 => Ok((Img { n: s[0], c: s[1], sz: [1, s[2], s[3]] }, 2)),
        5 => Ok((Img { n: s[0], c: s[1], sz: [s[2], s[3], s[4]] }, 3)),
        _ => bail!("{what} runs on (N, C, L), (N, C, H, W) and (N, C, D, H, W) inputs, not on shape {}", fmt_shape(s)),
    }
}

/// The output shape `(n, c, spatial...)` for `sp` spatial axes.
fn shape_of(n: usize, c: usize, out: [usize; 3], sp: usize) -> Vec<usize> {
    let mut s = vec![n, c];
    s.extend_from_slice(&out[3 - sp..]);
    s
}

/// An attribute with one value per spatial axis, as three for the volume
/// axes (the axes an input does not have get `lead`).
fn triple(node: &Node, key: &str, sp: usize, default: usize, lead: usize) -> Result<[usize; 3]> {
    let mut r = [lead; 3];
    let Some(v) = node.ints(key) else {
        for x in &mut r[3 - sp..] {
            *x = default;
        }
        return Ok(r);
    };
    // output_shape may list more axes than the spatial ones: the last ones count
    let v: Vec<i64> = if key == "output_shape" && v.len() > sp { v[v.len() - sp..].to_vec() } else { v };
    if v.len() != sp || v.iter().any(|&x| x < 0) {
        bail!("{key} {v:?} does not fit {sp} spatial axes");
    }
    for (i, &x) in v.iter().enumerate() {
        r[3 - sp + i] = x as usize;
    }
    Ok(r)
}

/// `pads` as (begin, end) for the three volume axes.
fn pads(node: &Node, sp: usize) -> Result<([usize; 3], [usize; 3])> {
    let (mut b, mut e) = ([0; 3], [0; 3]);
    let Some(v) = node.ints("pads") else { return Ok((b, e)) };
    if v.len() != 2 * sp || v.iter().any(|&x| x < 0) {
        bail!("pads {v:?} does not fit {sp} spatial axes");
    }
    for i in 0..sp {
        b[3 - sp + i] = v[i] as usize;
        e[3 - sp + i] = v[sp + i] as usize;
    }
    Ok((b, e))
}

/// Strides, dilations, padding (incl. `auto_pad`) and output size of a window.
fn window(node: &Node, sp: usize, input: [usize; 3], k: [usize; 3], ceil: bool) -> Result<Win> {
    let s = triple(node, "strides", sp, 1, 1)?;
    let d = triple(node, "dilations", sp, 1, 1)?;
    if s.contains(&0) || d.contains(&0) || k.contains(&0) {
        bail!("strides, dilations and kernel sizes must be at least 1");
    }
    let (mut pb, mut pe) = pads(node, sp)?;
    let auto = node.text("auto_pad", "NOTSET");
    let mut out = [0; 3];
    for a in 0..3 {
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

/// Where window position `o`, kernel tap `i` of axis `a` reads the input
/// (`None` in the padding).
fn tap(win: &Win, a: usize, o: usize, i: usize, len: usize) -> Option<usize> {
    let p = (o * win.s[a] + i * win.d[a]) as isize - win.pb[a] as isize;
    (p >= 0 && (p as usize) < len).then_some(p as usize)
}

/// Columns of the windows of channels `c0 .. c0 + cg`, for all images:
/// `[cg * kd * kh * kw, n * od * oh * ow]`.
fn im2col(x: &[f32], img: &Img, c0: usize, cg: usize, win: &Win) -> Vec<f32> {
    let [kd, kh, kw] = win.k;
    let [od, oh, ow] = win.out;
    let [_, h, w] = img.sz;
    let (vol, ovol) = (img.vol(), od * oh * ow);
    let width = img.n * ovol;
    let mut cols = vec![0.0f32; cg * kd * kh * kw * width];
    for c in 0..cg {
        for kz in 0..kd {
            for ky in 0..kh {
                for kx in 0..kw {
                    let row = ((c * kd + kz) * kh + ky) * kw + kx;
                    let dst = &mut cols[row * width..(row + 1) * width];
                    for b in 0..img.n {
                        let src = &x[(b * img.c + c0 + c) * vol..][..vol];
                        for oz in 0..od {
                            let Some(iz) = tap(win, 0, oz, kz, img.sz[0]) else { continue };
                            for oy in 0..oh {
                                let Some(iy) = tap(win, 1, oy, ky, h) else { continue };
                                let srow = &src[(iz * h + iy) * w..][..w];
                                let drow = &mut dst[b * ovol + (oz * oh + oy) * ow..][..ow];
                                for (ox, v) in drow.iter_mut().enumerate() {
                                    if let Some(ix) = tap(win, 2, ox, kx, w) {
                                        *v = srow[ix];
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    cols
}

fn kernel(w: &Tensor, sp: usize) -> [usize; 3] {
    let s = w.shape();
    let mut k = [1; 3];
    k[3 - sp..].copy_from_slice(&s[2..]);
    k
}

fn check_bias(b: Option<&Tensor>, m: usize) -> Result<()> {
    if let Some(b) = b
        && b.numel() != m
    {
        bail!("the bias has {} values for {m} output channels", b.numel());
    }
    Ok(())
}

/// `Conv`: `x (N, C, ...)`, weights `(M, C / group, k...)`, bias `(M,)`; with
/// [`super::FUSED_SILU`] set (the loader folds a following `x * Sigmoid(x)`
/// into the node) SiLU is applied to the result.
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
    let win = window(node, sp, img.sz, k, false)?;
    let silu = node.int(super::FUSED_SILU, 0) == 1;
    if sp < 3 {
        let shape = shape_of(img.n, m, win.out, sp);
        if let Some(y) = conv_gpu(x, w, b, &img, &win, group, &shape) {
            return Ok(if silu { y.unary(Unary::Silu) } else { y });
        }
        let y = conv_cpu(x, w, b, &img, &win, group, &shape, silu)?;
        // what came from the GPU goes back there, so the layers after it stay there
        return Ok(if x.is_gpu() { y.into_device(Device::Gpu) } else { y });
    }
    let y = conv_general(x, w, b, &img, sp, &win, group)?;
    Ok(if silu { y.unary(Unary::Silu) } else { y })
}

/// A 1-D or 2-D convolution of a GPU input by the GPU's convolution kernel
/// (no patch matrix, the bias added as the results are written), which reads
/// the input and writes the output where they are. `None` when the kernel does
/// not cover it: grouped or dilated convolutions, different strides along the
/// two axes, sizes over its limits.
fn conv_gpu(x: &Tensor, w: &Tensor, b: Option<&Tensor>, img: &Img, win: &Win, group: usize, shape: &[usize]) -> Option<Tensor> {
    let ([_, kh, kw], [_, oh, ow]) = (win.k, win.out);
    let [_, h, wd] = img.sz;
    // with one row (a 1-D input) and no padding above or below it there is one
    // output row, so only the column stride matters
    let one_row = h == 1 && kh == 1 && win.pb[1] == 0 && win.pe[1] == 0;
    let same_stride = one_row || win.s[1] == win.s[2];
    let ins: Vec<&Tensor> = [x, w].into_iter().chain(b).collect();
    let fits = Tensor::gpu_ok(&ins)
        && x.is_gpu()
        && group == 1
        && win.d[1..] == [1, 1]
        && same_stride
        && kh < 65536
        && kw < 65536
        && shape.iter().product::<usize>() <= crate::gpu::max_elems()
        && (oh * ow).div_ceil(32) <= 65535
        && w.shape()[0].div_ceil(32) <= 65535;
    if !fits {
        return None;
    }
    let d = k::Conv { n: img.n, c: img.c, h, w: wd, o: w.shape()[0], kh, kw, stride: win.s[2], pad_h: win.pb[1], pad_w: win.pb[2], oh, ow };
    Some(Tensor::from_buf(shape, k::conv2d(x.buf(), w.buf(), b.map(|t| &**t.buf()), &d)))
}

/// A 1-D or 2-D convolution on the CPU's threaded path ([`crate::cpu::conv2d_infer`]),
/// any strides, padding, dilations and groups, with the bias and SiLU applied
/// in the same pass.
#[allow(clippy::too_many_arguments)]
fn conv_cpu(x: &Tensor, w: &Tensor, b: Option<&Tensor>, img: &Img, win: &Win, group: usize, shape: &[usize], silu: bool) -> Result<Tensor> {
    let ([_, h, wd], [_, kh, kw]) = (img.sz, win.k);
    let geo = cpu::ConvGeometry { stride: [win.s[1], win.s[2]], pad: [win.pb[1], win.pb[2]], dilation: [win.d[1], win.d[2]], out: [win.out[1], win.out[2]], groups: group };
    let xs = [img.n, img.c, h, wd];
    let ws = [w.shape()[0], w.shape()[1], kh, kw];
    let y = cpu::conv2d_infer(x.data(), xs, w.data(), ws, b.map(Tensor::data), &geo, silu);
    Tensor::new(shape, y)
}

/// `Conv` by the general path only (what the fast paths are checked against).
#[cfg(test)]
pub(super) fn conv_reference(node: &Node, x: &Tensor, w: &Tensor, b: Option<&Tensor>) -> Result<Tensor> {
    let (img, sp) = image(x, "Conv")?;
    let group = node.int("group", 1).max(1) as usize;
    let win = window(node, sp, img.sz, kernel(w, sp), false)?;
    conv_general(&x.to_device(Device::Cpu), &w.to_device(Device::Cpu), b, &img, sp, &win, group)
}

/// Any convolution (1-D, 2-D or 3-D) as one matrix product per group over
/// the im2col columns.
fn conv_general(x: &Tensor, w: &Tensor, b: Option<&Tensor>, img: &Img, sp: usize, win: &Win, group: usize) -> Result<Tensor> {
    let m = w.shape()[0];
    let cg = w.shape()[1];
    let k = win.k;
    let ovol: usize = win.out.iter().product();
    let (mg, kk) = (m / group, cg * k.iter().product::<usize>());
    let mut y = vec![0.0f32; img.n * m * ovol];
    for g in 0..group {
        let cols = im2col(x.data(), img, g * cg, cg, win);
        let wg = &w.data()[g * mg * kk..(g + 1) * mg * kk];
        let r = backend::matmul(wg, &cols, mg, kk, img.n * ovol);
        for bi in 0..img.n {
            for mm in 0..mg {
                let oc = g * mg + mm;
                let bias = b.map_or(0.0, |t| t.data()[oc]);
                let dst = &mut y[(bi * m + oc) * ovol..][..ovol];
                let src = &r[mm * img.n * ovol + bi * ovol..][..ovol];
                for (d, &s) in dst.iter_mut().zip(src) {
                    *d = s + bias;
                }
            }
        }
    }
    Tensor::new(&shape_of(img.n, m, win.out, sp), y)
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
    let s = triple(node, "strides", sp, 1, 1)?;
    let d = triple(node, "dilations", sp, 1, 1)?;
    let extra = triple(node, "output_padding", sp, 0, 0)?;
    if s.contains(&0) || d.contains(&0) {
        bail!("strides and dilations must be at least 1");
    }
    let (mut pb, mut pe) = pads(node, sp)?;
    let auto = node.text("auto_pad", "NOTSET");
    let wanted = if node.has("output_shape") { Some(triple(node, "output_shape", sp, 1, 1)?) } else { None };
    let input = img.sz;
    let mut out = [0; 3];
    for a in 0..3 {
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
    let (vol, ovol) = (img.vol(), out.iter().product::<usize>());
    let kk: usize = k.iter().product();
    let nv = img.n * vol;
    let [_, h, wd] = img.sz;
    let place = |a: usize, i: usize, j: usize| -> Option<usize> {
        let o = (i * s[a] + j * d[a]) as isize - pb[a] as isize;
        (o >= 0 && (o as usize) < out[a]).then_some(o as usize)
    };
    let mut y = vec![0.0f32; img.n * m * ovol];
    for g in 0..group {
        // this group's inputs as [cg, n * volume]
        let mut xg = vec![0.0f32; cg * nv];
        for ci in 0..cg {
            for bi in 0..img.n {
                let src = &x.data()[(bi * img.c + g * cg + ci) * vol..][..vol];
                xg[ci * nv + bi * vol..][..vol].copy_from_slice(src);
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
        let cols = backend::matmul(&wt, &xg, rows, cg, nv);
        // each column adds its kernel-sized patch to the output
        for mm in 0..mg {
            for kz in 0..k[0] {
                for ky in 0..k[1] {
                    for kx in 0..k[2] {
                        let row = &cols[(((mm * k[0] + kz) * k[1] + ky) * k[2] + kx) * nv..][..nv];
                        for bi in 0..img.n {
                            let plane = &mut y[(bi * m + g * mg + mm) * ovol..][..ovol];
                            for iz in 0..img.sz[0] {
                                let Some(oz) = place(0, iz, kz) else { continue };
                                for iy in 0..h {
                                    let Some(oy) = place(1, iy, ky) else { continue };
                                    let src = &row[bi * vol + (iz * h + iy) * wd..][..wd];
                                    let dst = (oz * out[1] + oy) * out[2];
                                    for (ix, &v) in src.iter().enumerate() {
                                        if let Some(ox) = place(2, ix, kx) {
                                            plane[dst + ox] += v;
                                        }
                                    }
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
                for v in &mut y[(bi * m + oc) * ovol..][..ovol] {
                    *v += bv;
                }
            }
        }
    }
    Tensor::new(&shape_of(img.n, m, out, sp), y)
}

/// 2-D max pooling of a GPU input by the GPU's pooling kernel, which has no
/// padding: the input is padded with -inf first (a padded position then never
/// wins, as ONNX says). `None` when the kernel does not cover the window:
/// dilations, a kernel or strides that differ between the axes, or `ceil_mode`
/// adding a window.
fn max_pool_gpu(x: &Tensor, img: &Img, win: &Win) -> Result<Option<Tensor>> {
    let ([_, h, w], [_, kh, kw], [_, oh, ow]) = (img.sz, win.k, win.out);
    let (ph, pw) = (h + win.pb[1] + win.pe[1], w + win.pb[2] + win.pe[2]);
    let s = win.s[2];
    let fits = x.is_gpu()
        && Tensor::gpu_ok(&[x])
        && win.d[1..] == [1, 1]
        && kh == kw
        && win.s[1] == s
        && (ph - kh) / s + 1 == oh
        && (pw - kw) / s + 1 == ow
        && img.n * img.c * ph * pw <= crate::gpu::max_elems();
    if !fits {
        return Ok(None);
    }
    let pad = |t: Tensor, axis: usize, before: usize, after: usize| -> Result<Tensor> {
        if before == 0 && after == 0 {
            return Ok(t);
        }
        let side = |len: usize| {
            let mut s = t.shape().to_vec();
            s[axis] = len;
            Tensor::full_on(&s, f32::NEG_INFINITY, true)
        };
        let (b, a) = (side(before), side(after));
        let parts: Vec<&Tensor> = [(&b, before), (&t, 1), (&a, after)].into_iter().filter(|p| p.1 > 0).map(|p| p.0).collect();
        Tensor::concat(&parts, axis)
    };
    let padded = pad(pad(x.clone(), 3, win.pb[2], win.pe[2])?, 2, win.pb[1], win.pe[1])?;
    let (out, _) = k::maxpool(padded.buf(), [img.n * img.c, ph, pw, kh, s, oh, ow]);
    Ok(Some(Tensor::from_buf(&[img.n, img.c, oh, ow], out)))
}

/// 1-D or 2-D max pooling on the CPU, one plane per task: each window's rows
/// and columns are clipped to the input once instead of testing every tap.
fn max_pool_cpu(x: &Tensor, img: &Img, win: &Win) -> Vec<f32> {
    let ([_, h, w], [_, kh, kw], [_, oh, ow]) = (img.sz, win.k, win.out);
    let (vol, ovol) = (h * w, oh * ow);
    // the taps of output position `o` along axis `a` that fall inside the input
    let taps = |a: usize, o: usize, len: usize, k: usize| {
        (0..k).filter_map(move |i| {
            let p = (o * win.s[a] + i * win.d[a]) as isize - win.pb[a] as isize;
            (p >= 0 && (p as usize) < len).then_some(p as usize)
        })
    };
    let xd = x.data();
    cpu::rows(img.n * img.c, ovol, |plane, out| {
        let src = &xd[plane * vol..][..vol];
        for oy in 0..oh {
            for ox in 0..ow {
                let mut best = f32::NEG_INFINITY;
                let mut first = true;
                for iy in taps(1, oy, h, kh) {
                    let row = &src[iy * w..][..w];
                    for ix in taps(2, ox, w, kw) {
                        let v = row[ix];
                        if first || v > best {
                            best = v;
                            first = false;
                        }
                    }
                }
                out[oy * ow + ox] = best;
            }
        }
    })
}

/// `MaxPool` (with the optional indices output) and `AveragePool`.
pub(super) fn pool(node: &Node, x: &Tensor, max: bool) -> Result<Vec<Value>> {
    let what = if max { "MaxPool" } else { "AveragePool" };
    let (img, sp) = image(x, what)?;
    if !node.has("kernel_shape") {
        bail!("{what} needs kernel_shape");
    }
    let k = triple(node, "kernel_shape", sp, 1, 1)?;
    let win = window(node, sp, img.sz, k, node.int("ceil_mode", 0) == 1)?;
    let want_idx = max && node.wants(1);
    if max && sp <= 2 && !want_idx {
        if sp == 2
            && let Some(y) = max_pool_gpu(x, &img, &win)?
        {
            return Ok(vec![Value::float(y)]);
        }
        let y = max_pool_cpu(x, &img, &win);
        let y = Tensor::new(&shape_of(img.n, img.c, win.out, sp), y)?;
        return Ok(vec![Value::float(if x.is_gpu() { y.into_device(Device::Gpu) } else { y })]);
    }
    let include_pad = node.int("count_include_pad", 0) == 1;
    let column_major = node.int("storage_order", 0) == 1;
    let [od, oh, ow] = win.out;
    let (vol, ovol) = (img.vol(), od * oh * ow);
    let mut y = vec![0.0f32; img.n * img.c * ovol];
    let mut idx = if want_idx { vec![0.0f32; y.len()] } else { Vec::new() };
    let sz = img.sz.map(|v| v as isize);
    // the padded area a window may count with count_include_pad
    let lo: [isize; 3] = std::array::from_fn(|a| -(win.pb[a] as isize));
    let hi: [isize; 3] = std::array::from_fn(|a| sz[a] + win.pe[a] as isize);
    for plane in 0..img.n * img.c {
        let src = &x.data()[plane * vol..][..vol];
        for oz in 0..od {
            for oy in 0..oh {
                for ox in 0..ow {
                    let o = [oz, oy, ox];
                    let start: [isize; 3] = std::array::from_fn(|a| (o[a] * win.s[a]) as isize - win.pb[a] as isize);
                    let mut best = f32::NEG_INFINITY;
                    let mut best_at = 0usize;
                    let (mut sum, mut count, mut padded) = (0.0f32, 0usize, 0usize);
                    for i in 0..win.k[0] {
                        let iz = start[0] + (i * win.d[0]) as isize;
                        for j in 0..win.k[1] {
                            let iy = start[1] + (j * win.d[1]) as isize;
                            for l in 0..win.k[2] {
                                let ix = start[2] + (l * win.d[2]) as isize;
                                let p = [iz, iy, ix];
                                if (0..3).all(|a| p[a] >= lo[a] && p[a] < hi[a]) {
                                    padded += 1;
                                }
                                if (0..3).any(|a| p[a] < 0 || p[a] >= sz[a]) {
                                    continue;
                                }
                                let at = ((iz * sz[1] + iy) * sz[2] + ix) as usize;
                                let v = src[at];
                                if max {
                                    if v > best || count == 0 {
                                        best = v;
                                        best_at = if column_major && sp == 2 { ix as usize * img.sz[1] + iy as usize } else { at };
                                    }
                                } else {
                                    sum += v;
                                }
                                count += 1;
                            }
                        }
                    }
                    let at = plane * ovol + (oz * oh + oy) * ow + ox;
                    y[at] = if max {
                        best
                    } else {
                        let div = if include_pad { padded } else { count };
                        if div == 0 { 0.0 } else { sum / div as f32 }
                    };
                    if want_idx {
                        idx[at] = (plane * vol + best_at) as f32;
                    }
                }
            }
        }
    }
    let shape = shape_of(img.n, img.c, win.out, sp);
    let mut out = vec![Value::float(Tensor::new(&shape, y)?)];
    if want_idx {
        out.push(Value::int(Tensor::new(&shape, idx)?));
    }
    Ok(out)
}

// ------------------------------------------------------------------ Resize

/// How Resize maps output positions of one axis to input positions.
struct Axis {
    scale: f32,
    len_in: usize,
    len_out: usize,
    /// The region of interest of tf_crop_and_resize (start, end) as fractions.
    roi: (f32, f32),
}

/// Where output position `x` of an axis samples the input.
fn source(mode: &str, x: usize, ax: &Axis) -> f32 {
    let (xf, scale, len_in, len_out) = (x as f32, ax.scale, ax.len_in, ax.len_out);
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
        "tf_crop_and_resize" => {
            let (s, e) = ax.roi;
            let last = len_in as f32 - 1.0;
            if len_out > 1 { s * last + xf * (e - s) * last / (len_out as f32 - 1.0) } else { 0.5 * (s + e) * last }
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
    antialias: bool,
}

fn cubic_weight(a: f32, x: f32) -> f32 {
    let x = x.abs();
    if x <= 1.0 {
        ((a + 2.0) * x - (a + 3.0)) * x * x + 1.0
    } else if x < 2.0 {
        ((a * x - 5.0 * a) * x + 8.0 * a) * x - 4.0 * a
    } else {
        0.0
    }
}

/// The taps of linear and cubic sampling with an antialias filter: when an axis
/// shrinks, the filter widens by the inverse of the scale, so every input
/// position contributes (the rule of the ONNX reference implementation).
fn antialias_taps(how: &Sampling, v: f32, scale: f32, len_in: usize) -> Vec<(usize, f32)> {
    let s = scale.min(1.0);
    let fl = v.floor();
    // the input position on the left of v is preferred: an integer v counts as the end of its interval
    let ratio = if v == fl { 1.0 } else { v - fl };
    let base = (v - ratio).round() as i64;
    let (start, end) = if how.mode == "cubic" {
        let st = (-2.0 / s).floor() as i64 + 1;
        (st, 2 - st)
    } else {
        let st = (-1.0 / s).floor() as i64 + 1;
        (st, 2 - st)
    };
    let last = len_in as i64 - 1;
    let mut t: Vec<(usize, f32)> = Vec::new();
    let mut total = 0.0f32;
    for i in start..end {
        let arg = s * (i as f32 - ratio);
        let w = if how.mode == "cubic" { cubic_weight(how.cubic_a, arg) } else { (1.0 - arg.abs()).clamp(0.0, 1.0) };
        let p = base + i;
        if how.exclude_outside && (p < 0 || p > last) {
            continue;
        }
        total += w;
        t.push((p.clamp(0, last) as usize, w));
    }
    if total != 0.0 {
        for p in &mut t {
            p.1 /= total;
        }
    }
    t
}

/// The input positions and weights each output position of one axis reads,
/// and whether it lies outside the input (tf_crop_and_resize extrapolates there).
fn taps(how: &Sampling, ax: &Axis) -> (Vec<Vec<(usize, f32)>>, Vec<bool>) {
    let (len_in, scale) = (ax.len_in, ax.scale);
    let last = len_in as f32 - 1.0;
    let clamp = |i: f32| -> usize { i.clamp(0.0, last) as usize };
    let crop = how.coords == "tf_crop_and_resize";
    let mut outside = vec![false; ax.len_out];
    let t = (0..ax.len_out)
        .map(|x| {
            let v = source(&how.coords, x, ax);
            if crop && (v < 0.0 || v > last) {
                outside[x] = true;
                return Vec::new();
            }
            match how.mode.as_str() {
                "linear" | "cubic" if how.antialias => antialias_taps(how, v, scale, len_in),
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
                    let c = [cubic_weight(a, s + 1.0), cubic_weight(a, s), cubic_weight(a, 1.0 - s), cubic_weight(a, 2.0 - s)];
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
        .collect();
    (t, outside)
}

/// Resamples one axis; positions outside the input (tf_crop_and_resize) get `fill`.
fn resample_axis(x: &Tensor, axis: usize, ax: &Axis, how: &Sampling, fill: f32) -> Result<Tensor> {
    let s = x.shape();
    let len_in = s[axis];
    if len_in == 0 {
        bail!("cannot resize an empty axis");
    }
    let len_out = ax.len_out;
    let outer: usize = s[..axis].iter().product();
    let inner: usize = s[axis + 1..].iter().product();
    let (t, outside) = taps(how, ax);
    if t.iter().all(|tj| tj.len() == 1 && tj[0].1 == 1.0) && !outside.contains(&true) {
        // every output position copies one input position (nearest, or a whole
        // number of input positions per output): a gather, which runs on the
        // GPU for a GPU tensor
        let idx: Vec<usize> = t.iter().map(|tj| tj[0].0).collect();
        return x.index_select(axis, &idx);
    }
    let mut out = vec![0.0f32; outer * len_out * inner];
    let src = x.data();
    for o in 0..outer {
        for (j, tj) in t.iter().enumerate() {
            let dst = &mut out[(o * len_out + j) * inner..][..inner];
            if outside[j] {
                dst.fill(fill);
                continue;
            }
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
        antialias: node.int("antialias", 0) == 1,
    };
    if how.mode == "bilinear" || how.mode == "trilinear" {
        how.mode = "linear".into();
    }
    if !matches!(how.mode.as_str(), "nearest" | "linear" | "cubic") {
        bail!("mode {} is not supported (nearest, linear, cubic)", how.mode);
    }
    let crop = how.coords == "tf_crop_and_resize";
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
    let mut roi = vec![(0.0f32, 1.0f32); rank];
    if crop {
        let Some(r) = given(1) else { bail!("tf_crop_and_resize needs the roi input") };
        let r = r.t.data();
        if r.len() != 2 * axes.len() {
            bail!("roi has {} values for {} axes", r.len(), axes.len());
        }
        for (i, &a) in axes.iter().enumerate() {
            roi[a] = (r[i], r[axes.len() + i]);
        }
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
    if how.mode == "nearest" {
        how.antialias = false;
    }
    let fill = node.float("extrapolation_value", 0.0);
    let mut t = x.clone();
    for a in 0..rank {
        let whole = roi[a] == (0.0, 1.0);
        if out[a] != shape[a] || (scale[a] != 1.0 && how.coords != "align_corners") || (crop && !whole) {
            let ax = Axis { scale: scale[a], len_in: shape[a], len_out: out[a], roi: roi[a] };
            t = resample_axis(&t, a, &ax, &how, fill)?;
        }
    }
    Ok(t)
}
