//! Image operators of detection and spatial-transformer models: RoiAlign,
//! NonMaxSuppression, GridSample, AffineGrid and Col2Im. Where onnxruntime's
//! kernels have their own rounding or boundary rules, these follow them.

use super::Node;
use super::ops::{Ins, need, opt, scalar_of};
use crate::tensor::{Tensor, fmt_shape};
use crate::{Result, bail};

/// `RoiAlign`: X `(N, C, H, W)`, rois `(R, 4)` as (x1, y1, x2, y2), batch indices `(R,)`.
pub(super) fn roi_align(n: &Node, ins: &Ins, opset: i64) -> Result<Tensor> {
    let (x, rois, bidx) = (&need(ins, 0)?.t, &need(ins, 1)?.t, &need(ins, 2)?.t);
    let s = x.shape();
    if s.len() != 4 || rois.ndim() != 2 || rois.shape()[1] != 4 || bidx.numel() != rois.shape()[0] {
        bail!("RoiAlign needs X (N, C, H, W), rois (R, 4) and batch indices (R,)");
    }
    let (c, h, w) = (s[1], s[2], s[3]);
    let (oh, ow) = (n.int("output_height", 1).max(1) as usize, n.int("output_width", 1).max(1) as usize);
    let ratio = n.int("sampling_ratio", 0).max(0) as usize;
    let scale = n.float("spatial_scale", 1.0);
    let max = n.text("mode", "avg") == "max";
    let half = opset >= 16 && n.text("coordinate_transformation_mode", "half_pixel") == "half_pixel";
    let offset = if half { 0.5 } else { 0.0 };
    let r = rois.shape()[0];
    let mut out = vec![0.0f32; r * c * oh * ow];
    for ri in 0..r {
        let roi = &rois.data()[ri * 4..ri * 4 + 4];
        let b = bidx.data()[ri] as usize;
        if b >= s[0] {
            bail!("RoiAlign batch index {b} is out of range");
        }
        let (x0, y0) = (roi[0] * scale - offset, roi[1] * scale - offset);
        let (x1, y1) = (roi[2] * scale - offset, roi[3] * scale - offset);
        let (mut rw, mut rh) = (x1 - x0, y1 - y0);
        if !half {
            rw = rw.max(1.0);
            rh = rh.max(1.0);
        }
        let (bh, bw) = (rh / oh as f32, rw / ow as f32);
        let gh = if ratio > 0 { ratio } else { (rh / oh as f32).ceil() as usize };
        let gw = if ratio > 0 { ratio } else { (rw / ow as f32).ceil() as usize };
        let count = (gh * gw).max(1) as f32;
        // the four input positions and weights of every sample point
        let mut taps: Vec<[(usize, f32); 4]> = Vec::with_capacity(oh * ow * gh * gw);
        for ph in 0..oh {
            for pw in 0..ow {
                for iy in 0..gh {
                    let yy = y0 + ph as f32 * bh + (iy as f32 + 0.5) * bh / gh as f32;
                    for ix in 0..gw {
                        let xx = x0 + pw as f32 * bw + (ix as f32 + 0.5) * bw / gw as f32;
                        taps.push(bilinear_taps(yy, xx, h, w));
                    }
                }
            }
        }
        for ch in 0..c {
            let plane = &x.data()[(b * c + ch) * h * w..][..h * w];
            let mut k = 0;
            for p in 0..oh * ow {
                let mut acc = if max { f32::MIN } else { 0.0 };
                for _ in 0..gh * gw {
                    let t = &taps[k];
                    k += 1;
                    if max {
                        // onnxruntime takes the largest weighted corner, not the interpolated value
                        let v = t.iter().map(|&(i, wt)| wt * plane[i]).fold(f32::MIN, f32::max);
                        acc = acc.max(v);
                    } else {
                        acc += t.iter().map(|&(i, wt)| wt * plane[i]).sum::<f32>();
                    }
                }
                out[(ri * c + ch) * oh * ow + p] = if max { acc } else { acc / count };
            }
        }
    }
    Tensor::new(&[r, c, oh, ow], out)
}

fn bilinear_taps(y: f32, x: f32, h: usize, w: usize) -> [(usize, f32); 4] {
    if y < -1.0 || y > h as f32 || x < -1.0 || x > w as f32 {
        return [(0, 0.0); 4];
    }
    let (mut y, mut x) = (y.max(0.0), x.max(0.0));
    let (mut yl, mut xl) = (y as usize, x as usize);
    let yh = if yl >= h - 1 {
        yl = h - 1;
        y = yl as f32;
        yl
    } else {
        yl + 1
    };
    let xh = if xl >= w - 1 {
        xl = w - 1;
        x = xl as f32;
        xl
    } else {
        xl + 1
    };
    let (ly, lx) = (y - yl as f32, x - xl as f32);
    let (hy, hx) = (1.0 - ly, 1.0 - lx);
    [(yl * w + xl, hy * hx), (yl * w + xh, hy * lx), (yh * w + xl, ly * hx), (yh * w + xh, ly * lx)]
}

/// `NonMaxSuppression`: the selected boxes as (batch, class, box) rows.
pub(super) fn nms(n: &Node, ins: &Ins) -> Result<Tensor> {
    let (boxes, scores) = (&need(ins, 0)?.t, &need(ins, 1)?.t);
    let (bs, ss) = (boxes.shape(), scores.shape());
    if bs.len() != 3 || bs[2] != 4 || ss.len() != 3 || ss[0] != bs[0] || ss[2] != bs[1] {
        bail!("NonMaxSuppression needs boxes (B, N, 4) and scores (B, C, N), got {} and {}", fmt_shape(bs), fmt_shape(ss));
    }
    let max_out = opt(ins, 2).map_or(0, |v| scalar_of(v) as i64).max(0) as usize;
    let iou_max = opt(ins, 3).map_or(0.0, |v| scalar_of(v) as f32);
    let floor = opt(ins, 4).map(|v| scalar_of(v) as f32);
    let center = n.int("center_point_box", 0) == 1;
    let (batches, classes, count) = (ss[0], ss[1], ss[2]);
    // each box as (y1, x1, y2, x2) with y1 <= y2 and x1 <= x2
    let corners = |b: usize, i: usize| -> [f32; 4] {
        let v = &boxes.data()[(b * count + i) * 4..][..4];
        if center {
            let (cx, cy, bw, bh) = (v[0], v[1], v[2], v[3]);
            [cy - bh / 2.0, cx - bw / 2.0, cy + bh / 2.0, cx + bw / 2.0]
        } else {
            [v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])]
        }
    };
    let overlaps = |a: [f32; 4], b: [f32; 4]| -> bool {
        let ih = a[2].min(b[2]) - a[0].max(b[0]);
        let iw = a[3].min(b[3]) - a[1].max(b[1]);
        if ih <= 0.0 || iw <= 0.0 {
            return false;
        }
        let inter = ih * iw;
        let (aa, ab) = ((a[2] - a[0]) * (a[3] - a[1]), (b[2] - b[0]) * (b[3] - b[1]));
        let union = aa + ab - inter;
        aa > 0.0 && ab > 0.0 && union > 0.0 && inter / union > iou_max
    };
    let mut out: Vec<f32> = Vec::new();
    for b in 0..batches {
        for c in 0..classes {
            let sc = &scores.data()[(b * classes + c) * count..][..count];
            let mut order: Vec<usize> = (0..count).filter(|&i| floor.is_none_or(|f| sc[i] > f)).collect();
            // higher scores first; equal scores keep the lower box number first
            order.sort_by(|&p, &q| sc[q].total_cmp(&sc[p]).then(p.cmp(&q)));
            let mut kept: Vec<usize> = Vec::new();
            for i in order {
                if kept.len() >= max_out {
                    break;
                }
                let bi = corners(b, i);
                if kept.iter().all(|&k| !overlaps(corners(b, k), bi)) {
                    kept.push(i);
                }
            }
            for k in kept {
                out.extend([b as f32, c as f32, k as f32]);
            }
        }
    }
    let rows = out.len() / 3;
    Tensor::new(&[rows, 3], out)
}

/// The input position of a grid coordinate in [-1, 1].
fn denormalize(v: f32, len: usize, align: bool) -> f32 {
    if align { (v + 1.0) / 2.0 * (len as f32 - 1.0) } else { ((v + 1.0) * len as f32 - 1.0) / 2.0 }
}

/// Reflects `x` into `[lo, hi]`.
fn reflect(x: f32, lo: f32, hi: f32) -> f32 {
    let range = hi - lo;
    if x < lo {
        let dx = lo - x;
        let k = (dx / range) as i64;
        let r = dx - k as f32 * range;
        if k % 2 == 0 { lo + r } else { hi - r }
    } else if x > hi {
        let dx = x - hi;
        let k = (dx / range) as i64;
        let r = dx - k as f32 * range;
        if k % 2 == 0 { hi - r } else { lo + r }
    } else {
        x
    }
}

fn cubic_coeffs(t: f32) -> [f32; 4] {
    let a = -0.75f32;
    let x = t.abs();
    [
        ((a * (x + 1.0) - 5.0 * a) * (x + 1.0) + 8.0 * a) * (x + 1.0) - 4.0 * a,
        ((a + 2.0) * x - (a + 3.0)) * x * x + 1.0,
        ((a + 2.0) * (1.0 - x) - (a + 3.0)) * (1.0 - x) * (1.0 - x) + 1.0,
        ((a * (2.0 - x) - 5.0 * a) * (2.0 - x) + 8.0 * a) * (2.0 - x) - 4.0 * a,
    ]
}

/// `GridSample` of 2-D images: X `(N, C, H, W)`, grid `(N, Ho, Wo, 2)` of (x, y) in [-1, 1].
pub(super) fn grid_sample(n: &Node, x: &Tensor, grid: &Tensor) -> Result<Tensor> {
    let (s, g) = (x.shape(), grid.shape());
    if s.len() != 4 || g.len() != 4 || g[3] != 2 || g[0] != s[0] {
        bail!("GridSample runs on X (N, C, H, W) with a grid (N, H, W, 2), got {} and {}", fmt_shape(s), fmt_shape(g));
    }
    let mode = match n.text("mode", "linear").as_str() {
        "bilinear" | "linear" => 1,
        "nearest" => 0,
        "bicubic" | "cubic" => 2,
        other => bail!("GridSample mode {other} is not supported"),
    };
    let pad = n.text("padding_mode", "zeros");
    let align = n.int("align_corners", 0) == 1;
    let (c, h, w) = (s[1], s[2], s[3]);
    let (go_h, go_w) = (g[1], g[2]);
    let (xmin, xmax) = if align { (0.0, w as f32 - 1.0) } else { (-0.5, w as f32 - 0.5) };
    let (ymin, ymax) = if align { (0.0, h as f32 - 1.0) } else { (-0.5, h as f32 - 0.5) };
    let mut out = vec![0.0f32; s[0] * c * go_h * go_w];
    for b in 0..s[0] {
        for p in 0..go_h * go_w {
            let gp = &grid.data()[(b * go_h * go_w + p) * 2..][..2];
            let mut xf = denormalize(gp[0], w, align);
            let mut yf = denormalize(gp[1], h, align);
            if mode == 0 {
                xf = xf.round_ties_even();
                yf = yf.round_ties_even();
            }
            if xf < xmin || xf > xmax || yf < ymin || yf > ymax {
                if pad == "border" {
                    xf = xf.clamp(0.0, w as f32 - 1.0);
                    yf = yf.clamp(0.0, h as f32 - 1.0);
                } else if pad == "reflection" {
                    xf = reflect(xf, xmin, xmax);
                    yf = reflect(yf, ymin, ymax);
                }
            }
            for ch in 0..c {
                let plane = &x.data()[(b * c + ch) * h * w..][..h * w];
                let at = |r: i64, col: i64| -> f32 {
                    match pad.as_str() {
                        "border" => plane[(r.clamp(0, h as i64 - 1) * w as i64 + col.clamp(0, w as i64 - 1)) as usize],
                        "reflection" => {
                            let cc = reflect(col as f32, xmin, xmax) as i64;
                            let rr = reflect(r as f32, ymin, ymax) as i64;
                            plane[(rr.clamp(0, h as i64 - 1) * w as i64 + cc.clamp(0, w as i64 - 1)) as usize]
                        }
                        _ => {
                            if (0..h as i64).contains(&r) && (0..w as i64).contains(&col) {
                                plane[(r * w as i64 + col) as usize]
                            } else {
                                0.0
                            }
                        }
                    }
                };
                let v = match mode {
                    0 => at(yf as i64, xf as i64),
                    1 => {
                        let (x1, y1) = (xf.floor() as i64, yf.floor() as i64);
                        let (x2, y2) = (x1 + 1, y1 + 1);
                        let (dx2, dx1) = (x2 as f32 - xf, xf - x1 as f32);
                        let (dy2, dy1) = (y2 as f32 - yf, yf - y1 as f32);
                        dy2 * (dx2 * at(y1, x1) + dx1 * at(y1, x2)) + dy1 * (dx2 * at(y2, x1) + dx1 * at(y2, x2))
                    }
                    _ => {
                        let (x0, y0) = (xf.floor() as i64 - 1, yf.floor() as i64 - 1);
                        let cx = cubic_coeffs(xf - x0 as f32 - 1.0);
                        let cy = cubic_coeffs(yf - y0 as f32 - 1.0);
                        let mut acc = 0.0;
                        for (i, wy) in cy.iter().enumerate() {
                            let row: f32 = (0..4).map(|j| cx[j] * at(y0 + i as i64, x0 + j as i64)).sum();
                            acc += wy * row;
                        }
                        acc
                    }
                };
                out[(b * c + ch) * go_h * go_w + p] = v;
            }
        }
    }
    Tensor::new(&[s[0], c, go_h, go_w], out)
}

/// `AffineGrid`: theta `(N, 2, 3)` or `(N, 3, 4)` and an output size
/// `(N, C, H, W)` or `(N, C, D, H, W)` to a sampling grid.
pub(super) fn affine_grid(n: &Node, theta: &Tensor, size: &[i64]) -> Result<Tensor> {
    let align = n.int("align_corners", 0) == 1;
    let sz: Vec<usize> = size.iter().map(|&v| v.max(0) as usize).collect();
    let dims = sz.len().saturating_sub(2);
    let ts = theta.shape();
    if !(dims == 2 || dims == 3) || ts != [sz[0], dims, dims + 1] {
        bail!("AffineGrid needs theta (N, 2, 3) with a 4-D size or (N, 3, 4) with a 5-D size, got {} and {size:?}", fmt_shape(ts));
    }
    let base = |len: usize| -> Vec<f32> {
        (0..len)
            .map(|i| {
                let lin = if len > 1 { -1.0 + 2.0 * i as f32 / (len as f32 - 1.0) } else { 0.0 };
                if align { lin } else { lin * (len as f32 - 1.0) / len as f32 }
            })
            .collect()
    };
    let spatial = &sz[2..];
    let axes: Vec<Vec<f32>> = spatial.iter().map(|&l| base(l)).collect();
    let count: usize = spatial.iter().product();
    let mut out = Vec::with_capacity(sz[0] * count * dims);
    for b in 0..sz[0] {
        let th = &theta.data()[b * dims * (dims + 1)..][..dims * (dims + 1)];
        for p in 0..count {
            // the point as (x, y[, z], 1): the last spatial axis is x
            let mut rest = p;
            let mut pt = vec![0.0f32; dims + 1];
            for (k, &l) in spatial.iter().enumerate().rev() {
                pt[dims - 1 - k] = axes[k][rest % l];
                rest /= l;
            }
            pt[dims] = 1.0;
            for r in 0..dims {
                out.push((0..=dims).map(|j| th[r * (dims + 1) + j] * pt[j]).sum());
            }
        }
    }
    let mut shape = vec![sz[0]];
    shape.extend_from_slice(spatial);
    shape.push(dims);
    Tensor::new(&shape, out)
}

/// `Col2Im`: columns `(N, C * prod(block), L)` summed back into images `(N, C, image...)`.
pub(super) fn col2im(n: &Node, x: &Tensor, image: &[i64], block: &[i64]) -> Result<Tensor> {
    let k = image.len();
    let img: Vec<usize> = image.iter().map(|&v| v.max(0) as usize).collect();
    let blk: Vec<usize> = block.iter().map(|&v| v.max(1) as usize).collect();
    let get = |key: &str, default: usize, len: usize| -> Vec<usize> { n.ints(key).map_or(vec![default; len], |v| v.iter().map(|&x| x.max(0) as usize).collect()) };
    let (dil, pads, st) = (get("dilations", 1, k), get("pads", 0, 2 * k), get("strides", 1, k));
    let s = x.shape();
    let kprod: usize = blk.iter().product();
    if blk.len() != k || dil.len() != k || pads.len() != 2 * k || st.len() != k || s.len() != 3 || !s[1].is_multiple_of(kprod) {
        bail!("Col2Im input {} does not fit image {image:?} and block {block:?}", fmt_shape(s));
    }
    let blocks: Vec<usize> = (0..k).map(|i| (img[i] + pads[i] + pads[k + i]).saturating_sub((blk[i] - 1) * dil[i] + 1) / st[i] + 1).collect();
    let l: usize = blocks.iter().product();
    if l != s[2] {
        bail!("Col2Im has {} columns where the image holds {l} blocks", s[2]);
    }
    let c = s[1] / kprod;
    let vol: usize = img.iter().product();
    let mut out = vec![0.0f32; s[0] * c * vol];
    let mut kc = vec![0usize; k];
    let mut bc = vec![0usize; k];
    for b in 0..s[0] {
        for ch in 0..c {
            for ki in 0..kprod {
                let mut r = ki;
                for i in (0..k).rev() {
                    kc[i] = r % blk[i];
                    r /= blk[i];
                }
                for li in 0..l {
                    let mut r = li;
                    for i in (0..k).rev() {
                        bc[i] = r % blocks[i];
                        r /= blocks[i];
                    }
                    let mut off = 0usize;
                    let mut inside = true;
                    for i in 0..k {
                        let p = (bc[i] * st[i] + kc[i] * dil[i]) as i64 - pads[i] as i64;
                        if p < 0 || p >= img[i] as i64 {
                            inside = false;
                            break;
                        }
                        off = off * img[i] + p as usize;
                    }
                    if inside {
                        out[(b * c + ch) * vol + off] += x.data()[((b * c + ch) * kprod + ki) * l + li];
                    }
                }
            }
        }
    }
    let mut shape = vec![s[0], c];
    shape.extend_from_slice(&img);
    Tensor::new(&shape, out)
}
