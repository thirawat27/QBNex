//! Object detection helpers: the steps around a YOLO-style detector exported to
//! ONNX, the same as in ultralytics and torchvision.
//!
//! - [`letterbox`] resizes an image to the detector's input size without changing
//!   its aspect ratio (the rest is padded); [`scale_boxes`] maps boxes found in
//!   that picture back to the original image.
//! - Boxes are rows `[x1, y1, x2, y2, ...]` (corners) of an `[N, K]` tensor;
//!   [`convert_boxes`] changes between `xyxy`, `xywh` (top-left corner and size)
//!   and `cxcywh` (center and size); [`iou_matrix`] is `torchvision.ops.box_iou`;
//!   [`nms`] is `torchvision.ops.nms` and [`batched_nms`] is
//!   `torchvision.ops.batched_nms`.
//! - [`decode_yolo`] turns the raw output of YOLOv5, v8 or v11 into `[M, 6]`
//!   detections `[x1, y1, x2, y2, score, class]`, best first.
//! - [`draw_boxes`] and [`draw_text`] draw the result (with a small built-in 5x7
//!   bitmap font).

use crate::tensor::{Tensor, fmt_shape};
use crate::vision::{self, Interp};
use crate::{MlError, Result, bail};

// ================================================================== letterbox

/// How a letterboxed picture relates to the original one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LetterboxInfo {
    /// Original pixels to resized pixels.
    pub scale: f64,
    /// Padding columns on the left of the resized picture.
    pub left: i64,
    /// Padding rows above the resized picture.
    pub top: i64,
    pub src_h: usize,
    pub src_w: usize,
    pub dst_h: usize,
    pub dst_w: usize,
}

impl LetterboxInfo {
    /// `"scale,left,top,srcH,srcW,dstH,dstW"`, read back by [`LetterboxInfo::parse`].
    pub fn to_text(&self) -> String {
        format!("{},{},{},{},{},{},{}", self.scale, self.left, self.top, self.src_h, self.src_w, self.dst_h, self.dst_w)
    }

    pub fn parse(s: &str) -> Result<LetterboxInfo> {
        let v: Vec<f64> = s.split([',', ' ', ';']).map(str::trim).filter(|p| !p.is_empty()).map(|p| p.parse::<f64>().map_err(|_| MlError(format!("\"{p}\" is not a number")))).collect::<Result<_>>()?;
        if v.len() != 7 || v[0].is_nan() || v[0] <= 0.0 {
            bail!("letterbox info is \"scale,left,top,srcH,srcW,dstH,dstW\" (from Vision_LetterboxInfo$), got \"{s}\"");
        }
        Ok(LetterboxInfo { scale: v[0], left: v[1] as i64, top: v[2] as i64, src_h: v[3] as usize, src_w: v[4] as usize, dst_h: v[5] as usize, dst_w: v[6] as usize })
    }
}

/// The geometry of ultralytics' `LetterBox` (centered, scaled up or down) for an
/// `h` x `w` image in a `new_h` x `new_w` frame.
pub fn letterbox_info(h: usize, w: usize, new_h: usize, new_w: usize) -> Result<LetterboxInfo> {
    if h == 0 || w == 0 || new_h == 0 || new_w == 0 {
        bail!("letterbox needs a non-empty image and size (image {h}x{w}, size {new_h}x{new_w})");
    }
    let r = (new_h as f64 / h as f64).min(new_w as f64 / w as f64);
    let unpad_w = ((w as f64 * r).round_ties_even() as usize).clamp(1, new_w);
    let unpad_h = ((h as f64 * r).round_ties_even() as usize).clamp(1, new_h);
    let dw = (new_w - unpad_w) as f64 / 2.0;
    let dh = (new_h - unpad_h) as f64 / 2.0;
    let left = ((dw - 0.1).round_ties_even() as i64).max(0);
    let top = ((dh - 0.1).round_ties_even() as i64).max(0);
    Ok(LetterboxInfo { scale: r, left, top, src_h: h, src_w: w, dst_h: new_h, dst_w: new_w })
}

/// Size of the resized picture inside the frame.
fn unpadded(info: &LetterboxInfo) -> (usize, usize) {
    let h = ((info.src_h as f64 * info.scale).round_ties_even() as usize).clamp(1, info.dst_h);
    let w = ((info.src_w as f64 * info.scale).round_ties_even() as usize).clamp(1, info.dst_w);
    (h, w)
}

/// Resizes `img` to fit `new_h` x `new_w` keeping its aspect ratio and fills the
/// rest with `color`; the info maps boxes back with [`scale_boxes`].
pub fn letterbox(img: &Tensor, new_h: usize, new_w: usize, color: [f32; 3]) -> Result<(Tensor, LetterboxInfo)> {
    let (h, w, c) = vision::dims(img)?;
    let info = letterbox_info(h, w, new_h, new_w)?;
    let (uh, uw) = unpadded(&info);
    let small = if (uh, uw) == (h, w) { img.clone() } else { vision::resize(img, uh, uw, Interp::Bilinear)? };
    let mut fill = vec![0.0f32; c];
    match c {
        1 => fill[0] = vision::luma(color[0], color[1], color[2]),
        _ => {
            fill[..3].copy_from_slice(&color);
            if c == 4 {
                fill[3] = 1.0;
            }
        }
    }
    let mut data: Vec<f32> = fill.iter().copied().cycle().take(new_h * new_w * c).collect();
    let (left, top) = (info.left as usize, info.top as usize);
    let src = small.data();
    for y in 0..uh {
        if top + y >= new_h {
            break;
        }
        let n = uw.min(new_w.saturating_sub(left));
        let to = ((top + y) * new_w + left) * c;
        data[to..to + n * c].copy_from_slice(&src[y * uw * c..y * uw * c + n * c]);
    }
    Ok((vision::rebuild(img, new_h, new_w, c, data)?, info))
}

/// Maps boxes found in the letterboxed picture back to the original image
/// (ultralytics `scale_boxes`): removes the padding, divides by the scale and
/// clips to the image. Columns after the fourth (score, class) are kept.
pub fn scale_boxes(boxes: &Tensor, info: &LetterboxInfo) -> Result<Tensor> {
    let (n, k) = box_rows(boxes, "boxes")?;
    let gain = info.scale as f32;
    let (left, top) = (info.left as f32, info.top as f32);
    let (mw, mh) = (info.src_w as f32, info.src_h as f32);
    let mut d = boxes.data().to_vec();
    for r in 0..n {
        let row = &mut d[r * k..r * k + 4];
        row[0] = ((row[0] - left) / gain).clamp(0.0, mw);
        row[1] = ((row[1] - top) / gain).clamp(0.0, mh);
        row[2] = ((row[2] - left) / gain).clamp(0.0, mw);
        row[3] = ((row[3] - top) / gain).clamp(0.0, mh);
    }
    Tensor::new(&[n, k], d)
}

// ================================================================== boxes

/// Rows and columns of an `[N, K]` box tensor with `K >= 4`.
fn box_rows(t: &Tensor, what: &str) -> Result<(usize, usize)> {
    match *t.shape() {
        [n, k] if k >= 4 => Ok((n, k)),
        _ => bail!("{what} must be a tensor of shape [N, 4] (x1, y1, x2, y2 per row), got {}", fmt_shape(t.shape())),
    }
}

/// The box formats of `torchvision.ops.box_convert`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxFormat {
    /// `x1, y1, x2, y2`: two opposite corners.
    Xyxy,
    /// `x, y, w, h`: the top-left corner and the size.
    Xywh,
    /// `cx, cy, w, h`: the center and the size.
    Cxcywh,
}

impl BoxFormat {
    pub fn parse(s: &str) -> Result<BoxFormat> {
        match s.trim().to_ascii_lowercase().as_str() {
            "xyxy" => Ok(BoxFormat::Xyxy),
            "xywh" => Ok(BoxFormat::Xywh),
            "cxcywh" => Ok(BoxFormat::Cxcywh),
            other => bail!("unknown box format \"{other}\" (use \"xyxy\", \"xywh\" or \"cxcywh\")"),
        }
    }
}

fn to_xyxy(f: BoxFormat, r: [f32; 4]) -> [f32; 4] {
    match f {
        BoxFormat::Xyxy => r,
        BoxFormat::Xywh => [r[0], r[1], r[0] + r[2], r[1] + r[3]],
        BoxFormat::Cxcywh => [r[0] - 0.5 * r[2], r[1] - 0.5 * r[3], r[0] + 0.5 * r[2], r[1] + 0.5 * r[3]],
    }
}

fn from_xyxy(f: BoxFormat, r: [f32; 4]) -> [f32; 4] {
    match f {
        BoxFormat::Xyxy => r,
        BoxFormat::Xywh => [r[0], r[1], r[2] - r[0], r[3] - r[1]],
        BoxFormat::Cxcywh => [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0, r[2] - r[0], r[3] - r[1]],
    }
}

/// Boxes from one format to another; columns after the fourth are kept.
pub fn convert_boxes(boxes: &Tensor, from: BoxFormat, to: BoxFormat) -> Result<Tensor> {
    let (n, k) = box_rows(boxes, "boxes")?;
    let mut d = boxes.data().to_vec();
    for r in 0..n {
        let row = &mut d[r * k..r * k + 4];
        let out = from_xyxy(to, to_xyxy(from, [row[0], row[1], row[2], row[3]]));
        row[..4].copy_from_slice(&out);
    }
    Tensor::new(&[n, k], d)
}

fn corners(d: &[f32], k: usize, i: usize) -> [f32; 4] {
    [d[i * k], d[i * k + 1], d[i * k + 2], d[i * k + 3]]
}

/// Intersection over union of two boxes, written as `torchvision.ops.box_iou`
/// does (the same float operations in the same order).
fn iou(a: [f32; 4], b: [f32; 4]) -> f32 {
    let area_a = (a[2] - a[0]) * (a[3] - a[1]);
    let area_b = (b[2] - b[0]) * (b[3] - b[1]);
    let w = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let h = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let inter = w * h;
    inter / (area_a + area_b - inter)
}

/// The `[N, M]` matrix of IoU between every box of `a` and every box of `b`.
pub fn iou_matrix(a: &Tensor, b: &Tensor) -> Result<Tensor> {
    let (n, ka) = box_rows(a, "the first boxes")?;
    let (m, kb) = box_rows(b, "the second boxes")?;
    let mut out = Vec::with_capacity(n * m);
    for i in 0..n {
        let ba = corners(a.data(), ka, i);
        for j in 0..m {
            out.push(iou(ba, corners(b.data(), kb, j)));
        }
    }
    Tensor::new(&[n, m], out)
}

/// Candidates (score above the threshold) best score first; equal scores keep
/// the lower index first.
fn ranked(scores: &[f32], members: impl Iterator<Item = usize>, score_threshold: f32) -> Vec<usize> {
    let mut v: Vec<usize> = members.filter(|&i| scores[i] > score_threshold).collect();
    v.sort_by(|&x, &y| scores[y].total_cmp(&scores[x]));
    v
}

/// Greedy suppression over ranked candidates: a box is dropped when its IoU with
/// a kept box is above `iou_threshold` (`torchvision.ops.nms`).
fn suppress(d: &[f32], k: usize, order: &[usize], iou_threshold: f32) -> Vec<usize> {
    let mut gone = vec![false; order.len()];
    let mut kept = Vec::new();
    for p in 0..order.len() {
        if gone[p] {
            continue;
        }
        let i = order[p];
        kept.push(i);
        let bi = corners(d, k, i);
        for q in p + 1..order.len() {
            if !gone[q] && iou(bi, corners(d, k, order[q])) > iou_threshold {
                gone[q] = true;
            }
        }
    }
    kept
}

fn scores_of(boxes: &Tensor, scores: &Tensor) -> Result<(usize, usize)> {
    let (n, k) = box_rows(boxes, "boxes")?;
    if scores.numel() != n {
        bail!("there are {n} boxes but {} scores", scores.numel());
    }
    Ok((n, k))
}

/// Indices of the boxes that survive non-maximum suppression, best score first
/// (the result of `torchvision.ops.nms`; boxes with equal scores keep the lower
/// index first). Boxes with a score not above `score_threshold` are ignored;
/// `max_detections` of 0 keeps all.
pub fn nms(boxes: &Tensor, scores: &Tensor, iou_threshold: f32, score_threshold: f32, max_detections: usize) -> Result<Vec<usize>> {
    let (n, k) = scores_of(boxes, scores)?;
    let order = ranked(scores.data(), 0..n, score_threshold);
    let mut kept = suppress(boxes.data(), k, &order, iou_threshold);
    if max_detections > 0 {
        kept.truncate(max_detections);
    }
    Ok(kept)
}

/// Non-maximum suppression within each class only (`torchvision.ops.batched_nms`),
/// the survivors of all classes together, best score first (equal scores: lower
/// index first). `classes` holds one class id per box.
pub fn batched_nms(boxes: &Tensor, scores: &Tensor, classes: &Tensor, iou_threshold: f32, score_threshold: f32, max_detections: usize) -> Result<Vec<usize>> {
    let (n, k) = scores_of(boxes, scores)?;
    if classes.numel() != n {
        bail!("there are {n} boxes but {} class ids", classes.numel());
    }
    let ids: Vec<i64> = classes.data().iter().map(|&c| c.round() as i64).collect();
    let mut kept = batched_core(boxes.data(), k, scores.data(), &ids, iou_threshold, score_threshold);
    if max_detections > 0 {
        kept.truncate(max_detections);
    }
    Ok(kept)
}

fn batched_core(d: &[f32], k: usize, scores: &[f32], ids: &[i64], iou_threshold: f32, score_threshold: f32) -> Vec<usize> {
    let mut classes: Vec<i64> = ids.to_vec();
    classes.sort_unstable();
    classes.dedup();
    let mut kept = Vec::new();
    for cl in classes {
        let order = ranked(scores, (0..ids.len()).filter(|&i| ids[i] == cl), score_threshold);
        kept.extend(suppress(d, k, &order, iou_threshold));
    }
    kept.sort_by(|&x, &y| scores[y].total_cmp(&scores[x]).then(x.cmp(&y)));
    kept
}

// ================================================================== YOLO output

/// Where the numbers are in a detector's output tensor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum YoloLayout {
    /// `[1, 4 + classes, N]` when the middle size is the smaller one (YOLOv8,
    /// v11), `[1, N, 5 + classes]` with an objectness score otherwise (YOLOv5).
    Auto,
    /// `[1, 4 + classes, N]`: YOLOv8 and v11 as exported.
    V8,
    /// `[1, N, 4 + classes]`: the same numbers transposed.
    V8Rows,
    /// `[1, N, 5 + classes]`: YOLOv5 with an objectness score.
    V5,
}

impl YoloLayout {
    pub fn parse(s: &str) -> Result<YoloLayout> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Ok(YoloLayout::Auto),
            "v8" | "v11" => Ok(YoloLayout::V8),
            "v8rows" | "v8t" | "rows" => Ok(YoloLayout::V8Rows),
            "v5" => Ok(YoloLayout::V5),
            other => bail!("unknown YOLO layout \"{other}\" (use \"auto\", \"v8\", \"v8rows\" or \"v5\")"),
        }
    }
}

/// Detections from the raw output of a YOLOv5, v8 or v11 model for one image:
/// every candidate whose best class score is above `conf_threshold` (v5: the
/// objectness times the class score), then per-class non-maximum suppression at
/// `iou_threshold`, at most `max_detections` of them. Returns `[M, 6]` rows
/// `[x1, y1, x2, y2, score, class]`, best first, in the pixels of the picture the
/// model saw (use [`scale_boxes`] to get back to the original image).
pub fn decode_yolo(output: &Tensor, conf_threshold: f32, iou_threshold: f32, max_detections: usize, layout: YoloLayout) -> Result<Tensor> {
    let (a, b) = match *output.shape() {
        [a, b] => (a, b),
        [1, a, b] => (a, b),
        _ => bail!("a YOLO output has shape [1, 4+classes, N] or [1, N, 5+classes], got {}", fmt_shape(output.shape())),
    };
    let layout = match layout {
        YoloLayout::Auto if a < b => YoloLayout::V8,
        YoloLayout::Auto => YoloLayout::V5,
        l => l,
    };
    // anchors, values per anchor, whether value `v` of anchor `i` is at v * anchors + i
    let (anchors, chans, by_channel) = match layout {
        YoloLayout::V8 => (b, a, true),
        _ => (a, b, false),
    };
    let first_class = if layout == YoloLayout::V5 { 5 } else { 4 };
    if chans <= first_class {
        bail!("a YOLO output with {chans} values per box has no class scores (it needs more than {first_class}); is the layout \"{}\" right?", match layout {
            YoloLayout::V8 => "v8",
            YoloLayout::V8Rows => "v8rows",
            _ => "v5",
        });
    }
    let d = output.data();
    let at = |i: usize, v: usize| if by_channel { d[v * anchors + i] } else { d[i * chans + v] };
    let mut boxes = Vec::new();
    let mut scores = Vec::new();
    let mut ids = Vec::new();
    for i in 0..anchors {
        let obj = if layout == YoloLayout::V5 { at(i, 4) } else { 1.0 };
        let (mut best, mut cls) = (f32::NEG_INFINITY, 0usize);
        for c in first_class..chans {
            let s = at(i, c);
            if s > best {
                best = s;
                cls = c - first_class;
            }
        }
        let score = if layout == YoloLayout::V5 { obj * best } else { best };
        if score.is_nan() || score <= conf_threshold {
            continue;
        }
        let bx = to_xyxy(BoxFormat::Cxcywh, [at(i, 0), at(i, 1), at(i, 2), at(i, 3)]);
        if bx.iter().any(|v| !v.is_finite()) {
            continue;
        }
        boxes.extend_from_slice(&bx);
        scores.push(score);
        ids.push(cls as i64);
    }
    let mut kept = batched_core(&boxes, 4, &scores, &ids, iou_threshold, f32::NEG_INFINITY);
    kept.truncate(if max_detections == 0 { 300 } else { max_detections });
    let mut out = Vec::with_capacity(kept.len() * 6);
    for &i in &kept {
        out.extend_from_slice(&boxes[i * 4..i * 4 + 4]);
        out.push(scores[i]);
        out.push(ids[i] as f32);
    }
    Tensor::new(&[kept.len(), 6], out)
}

// ================================================================== text

/// The ASCII characters 32 to 126 as 5x7 glyphs: five columns, bit 0 the top row.
#[rustfmt::skip]
const FONT: [[u8; 5]; 95] = [
    [0x00, 0x00, 0x00, 0x00, 0x00], [0x00, 0x00, 0x5F, 0x00, 0x00], [0x00, 0x07, 0x00, 0x07, 0x00], [0x14, 0x7F, 0x14, 0x7F, 0x14],
    [0x24, 0x2A, 0x7F, 0x2A, 0x12], [0x23, 0x13, 0x08, 0x64, 0x62], [0x36, 0x49, 0x56, 0x20, 0x50], [0x00, 0x05, 0x03, 0x00, 0x00],
    [0x00, 0x1C, 0x22, 0x41, 0x00], [0x00, 0x41, 0x22, 0x1C, 0x00], [0x14, 0x08, 0x3E, 0x08, 0x14], [0x08, 0x08, 0x3E, 0x08, 0x08],
    [0x00, 0x50, 0x30, 0x00, 0x00], [0x08, 0x08, 0x08, 0x08, 0x08], [0x00, 0x60, 0x60, 0x00, 0x00], [0x20, 0x10, 0x08, 0x04, 0x02],
    [0x3E, 0x51, 0x49, 0x45, 0x3E], [0x00, 0x42, 0x7F, 0x40, 0x00], [0x42, 0x61, 0x51, 0x49, 0x46], [0x21, 0x41, 0x45, 0x4B, 0x31],
    [0x18, 0x14, 0x12, 0x7F, 0x10], [0x27, 0x45, 0x45, 0x45, 0x39], [0x3C, 0x4A, 0x49, 0x49, 0x30], [0x01, 0x71, 0x09, 0x05, 0x03],
    [0x36, 0x49, 0x49, 0x49, 0x36], [0x06, 0x49, 0x49, 0x29, 0x1E], [0x00, 0x36, 0x36, 0x00, 0x00], [0x00, 0x56, 0x36, 0x00, 0x00],
    [0x08, 0x14, 0x22, 0x41, 0x00], [0x14, 0x14, 0x14, 0x14, 0x14], [0x00, 0x41, 0x22, 0x14, 0x08], [0x02, 0x01, 0x51, 0x09, 0x06],
    [0x32, 0x49, 0x79, 0x41, 0x3E], [0x7E, 0x11, 0x11, 0x11, 0x7E], [0x7F, 0x49, 0x49, 0x49, 0x36], [0x3E, 0x41, 0x41, 0x41, 0x22],
    [0x7F, 0x41, 0x41, 0x22, 0x1C], [0x7F, 0x49, 0x49, 0x49, 0x41], [0x7F, 0x09, 0x09, 0x09, 0x01], [0x3E, 0x41, 0x49, 0x49, 0x7A],
    [0x7F, 0x08, 0x08, 0x08, 0x7F], [0x00, 0x41, 0x7F, 0x41, 0x00], [0x20, 0x40, 0x41, 0x3F, 0x01], [0x7F, 0x08, 0x14, 0x22, 0x41],
    [0x7F, 0x40, 0x40, 0x40, 0x40], [0x7F, 0x02, 0x0C, 0x02, 0x7F], [0x7F, 0x04, 0x08, 0x10, 0x7F], [0x3E, 0x41, 0x41, 0x41, 0x3E],
    [0x7F, 0x09, 0x09, 0x09, 0x06], [0x3E, 0x41, 0x51, 0x21, 0x5E], [0x7F, 0x09, 0x19, 0x29, 0x46], [0x46, 0x49, 0x49, 0x49, 0x31],
    [0x01, 0x01, 0x7F, 0x01, 0x01], [0x3F, 0x40, 0x40, 0x40, 0x3F], [0x1F, 0x20, 0x40, 0x20, 0x1F], [0x3F, 0x40, 0x38, 0x40, 0x3F],
    [0x63, 0x14, 0x08, 0x14, 0x63], [0x07, 0x08, 0x70, 0x08, 0x07], [0x61, 0x51, 0x49, 0x45, 0x43], [0x00, 0x7F, 0x41, 0x41, 0x00],
    [0x02, 0x04, 0x08, 0x10, 0x20], [0x00, 0x41, 0x41, 0x7F, 0x00], [0x04, 0x02, 0x01, 0x02, 0x04], [0x40, 0x40, 0x40, 0x40, 0x40],
    [0x00, 0x01, 0x02, 0x04, 0x00], [0x20, 0x54, 0x54, 0x54, 0x78], [0x7F, 0x48, 0x44, 0x44, 0x38], [0x38, 0x44, 0x44, 0x44, 0x20],
    [0x38, 0x44, 0x44, 0x48, 0x7F], [0x38, 0x54, 0x54, 0x54, 0x18], [0x08, 0x7E, 0x09, 0x01, 0x02], [0x0C, 0x52, 0x52, 0x52, 0x3E],
    [0x7F, 0x08, 0x04, 0x04, 0x78], [0x00, 0x44, 0x7D, 0x40, 0x00], [0x20, 0x40, 0x44, 0x3D, 0x00], [0x7F, 0x10, 0x28, 0x44, 0x00],
    [0x00, 0x41, 0x7F, 0x40, 0x00], [0x7C, 0x04, 0x18, 0x04, 0x78], [0x7C, 0x08, 0x04, 0x04, 0x78], [0x38, 0x44, 0x44, 0x44, 0x38],
    [0x7C, 0x14, 0x14, 0x14, 0x08], [0x08, 0x14, 0x14, 0x18, 0x7C], [0x7C, 0x08, 0x04, 0x04, 0x08], [0x48, 0x54, 0x54, 0x54, 0x20],
    [0x04, 0x3F, 0x44, 0x40, 0x20], [0x3C, 0x40, 0x40, 0x20, 0x7C], [0x1C, 0x20, 0x40, 0x20, 0x1C], [0x3C, 0x40, 0x30, 0x40, 0x3C],
    [0x44, 0x28, 0x10, 0x28, 0x44], [0x0C, 0x50, 0x50, 0x50, 0x3C], [0x44, 0x64, 0x54, 0x4C, 0x44], [0x00, 0x08, 0x36, 0x41, 0x00],
    [0x00, 0x00, 0x7F, 0x00, 0x00], [0x00, 0x41, 0x36, 0x08, 0x00], [0x10, 0x08, 0x08, 0x10, 0x08],
];

fn glyph(ch: char) -> &'static [u8; 5] {
    let c = ch as u32;
    &FONT[if (32..=126).contains(&c) { c as usize - 32 } else { '?' as usize - 32 }]
}

/// Width in pixels of one line of text at `scale` (each character is 5 pixels
/// wide plus 1 of spacing).
pub fn text_width(text: &str, scale: usize) -> usize {
    let n = text.lines().map(|l| l.chars().count()).max().unwrap_or(0);
    (6 * n * scale).saturating_sub(scale)
}

/// Height in pixels of the text at `scale` (7 pixels per line plus 1 between lines).
pub fn text_height(text: &str, scale: usize) -> usize {
    let n = text.lines().count().max(1);
    (8 * n * scale).saturating_sub(scale)
}

struct Canvas<'a> {
    data: &'a mut [f32],
    w: usize,
    h: usize,
    c: usize,
}

impl Canvas<'_> {
    fn fill(&mut self, x0: isize, y0: isize, x1: isize, y1: isize, color: [f32; 3]) {
        for y in y0.max(0)..y1.min(self.h as isize) {
            for x in x0.max(0)..x1.min(self.w as isize) {
                vision::paint(self.data, self.w, self.h, self.c, y, x, color);
            }
        }
    }

    fn outline(&mut self, x0: isize, y0: isize, x1: isize, y1: isize, t: isize, color: [f32; 3]) {
        self.fill(x0, y0, x1, y0 + t, color);
        self.fill(x0, y1 - t, x1, y1, color);
        self.fill(x0, y0, x0 + t, y1, color);
        self.fill(x1 - t, y0, x1, y1, color);
    }

    fn text(&mut self, x: isize, y: isize, text: &str, color: [f32; 3], scale: usize) {
        let s = scale.max(1) as isize;
        for (line_no, line) in text.lines().enumerate() {
            let top = y + line_no as isize * 8 * s;
            for (i, ch) in line.chars().enumerate() {
                let left = x + i as isize * 6 * s;
                for (col, bits) in glyph(ch).iter().enumerate() {
                    for row in 0..7 {
                        if bits >> row & 1 == 1 {
                            let (px, py) = (left + col as isize * s, top + row as isize * s);
                            self.fill(px, py, px + s, py + s, color);
                        }
                    }
                }
            }
        }
    }
}

/// A copy of the image with `text` drawn with its top-left corner at (`x`, `y`);
/// `scale` makes each font pixel `scale` x `scale` (one character is 5x7 at 1).
/// Characters outside ASCII show as `?`; a newline starts a new line.
pub fn draw_text(img: &Tensor, x: isize, y: isize, text: &str, color: [f32; 3], scale: usize) -> Result<Tensor> {
    let (h, w, c) = vision::dims(img)?;
    let mut data = img.data().to_vec();
    Canvas { data: &mut data, w, h, c }.text(x, y, text, color, scale);
    vision::rebuild(img, h, w, c, data)
}

// ================================================================== drawing detections

/// The colors boxes get by class id (the ultralytics palette).
const PALETTE: [[u8; 3]; 20] = [
    [0x04, 0x2A, 0xFF], [0x0B, 0xDB, 0xEB], [0xF3, 0xF3, 0xF3], [0x00, 0xDF, 0xB7], [0x11, 0x1F, 0x68], [0xFF, 0x6F, 0xDD], [0xFF, 0x44, 0x4F],
    [0xCC, 0xED, 0x00], [0x00, 0xF3, 0x44], [0xBD, 0x00, 0xFF], [0x00, 0xB4, 0xFF], [0xDD, 0x00, 0xBA], [0x00, 0xFF, 0xFF], [0x26, 0xC0, 0x00],
    [0x01, 0xFF, 0xB3], [0x7D, 0x24, 0xFF], [0x7B, 0x00, 0x68], [0xFF, 0x1B, 0x6C], [0xFC, 0x6D, 0x2F], [0xA2, 0xFF, 0x0B],
];

/// The color of class `id` as RGB in 0..1.
pub fn class_color(id: i64) -> [f32; 3] {
    let p = PALETTE[id.rem_euclid(PALETTE.len() as i64) as usize];
    [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0]
}

/// A copy of the image with each detection (`[M, 6]` rows `[x1, y1, x2, y2, score,
/// class]`) drawn as a box in its class color with a filled strip above it holding
/// the class name (`labels[class]`, else the class number) and the score.
/// `thickness` 0 picks a width from the image size.
pub fn draw_boxes(img: &Tensor, det: &Tensor, labels: &[String], thickness: usize) -> Result<Tensor> {
    let (h, w, c) = vision::dims(img)?;
    let (m, k) = match *det.shape() {
        [m, k] if k >= 6 => (m, k),
        _ => bail!("detections must have shape [M, 6] (x1, y1, x2, y2, score, class), got {}", fmt_shape(det.shape())),
    };
    let side = h.min(w) as f32;
    let t = (if thickness == 0 { ((side / 320.0).round() as usize).max(1) } else { thickness }) as isize;
    let ts = ((side / 400.0).round() as usize).max(1);
    let mut data = img.data().to_vec();
    let mut cv = Canvas { data: &mut data, w, h, c };
    for r in 0..m {
        let row = &det.data()[r * k..r * k + 6];
        let class = row[5].round() as i64;
        let color = class_color(class);
        let (x0, y0, x1, y1) = (row[0].round() as isize, row[1].round() as isize, row[2].round() as isize, row[3].round() as isize);
        cv.outline(x0, y0, x1, y1, t, color);
        let name = if class >= 0 { labels.get(class as usize).cloned() } else { None }.unwrap_or_else(|| class.to_string());
        let label = format!("{name} {:.2}", row[4]);
        let pad = ts as isize;
        let strip_w = text_width(&label, ts) as isize + 2 * pad;
        let strip_h = 7 * ts as isize + 2 * pad;
        let sx = x0.min(w as isize - strip_w).max(0);
        let sy = if y0 - strip_h >= 0 { y0 - strip_h } else { y0 };
        cv.fill(sx, sy, sx + strip_w, sy + strip_h, color);
        let ink = if vision::luma(color[0], color[1], color[2]) < 0.6 { [1.0; 3] } else { [0.0; 3] };
        cv.text(sx + pad, sy + pad, &label, ink, ts);
    }
    vision::rebuild(img, h, w, c, data)
}

// ================================================================== COCO

/// The 80 classes of COCO in the order YOLO models use.
pub const COCO_NAMES: [&str; 80] = [
    "person", "bicycle", "car", "motorcycle", "airplane", "bus", "train", "truck", "boat", "traffic light", "fire hydrant", "stop sign", "parking meter", "bench", "bird", "cat", "dog",
    "horse", "sheep", "cow", "elephant", "bear", "zebra", "giraffe", "backpack", "umbrella", "handbag", "tie", "suitcase", "frisbee", "skis", "snowboard", "sports ball", "kite",
    "baseball bat", "baseball glove", "skateboard", "surfboard", "tennis racket", "bottle", "wine glass", "cup", "fork", "knife", "spoon", "bowl", "banana", "apple", "sandwich",
    "orange", "broccoli", "carrot", "hot dog", "pizza", "donut", "cake", "chair", "couch", "potted plant", "bed", "dining table", "toilet", "tv", "laptop", "mouse", "remote",
    "keyboard", "cell phone", "microwave", "oven", "toaster", "sink", "refrigerator", "book", "clock", "vase", "scissors", "teddy bear", "hair drier", "toothbrush",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn t(shape: &[usize], d: &[f32]) -> Tensor {
        Tensor::new(shape, d.to_vec()).unwrap()
    }

    #[test]
    fn letterbox_wide_image() {
        let img = Tensor::full(&[100, 200, 3], 0.5);
        let (out, info) = letterbox(&img, 64, 64, [0.0, 0.0, 1.0]).unwrap();
        assert_eq!(out.shape(), &[64, 64, 3]);
        assert_eq!((info.scale, info.left, info.top), (0.32, 0, 16));
        // the first row is padding, the middle is the image
        assert_eq!(&out.data()[..3], &[0.0, 0.0, 1.0]);
        let mid = (32 * 64 + 10) * 3;
        assert!((out.data()[mid] - 0.5).abs() < 1e-6);
        let back = scale_boxes(&t(&[1, 4], &[0.0, 16.0, 64.0, 48.0]), &info).unwrap();
        for (g, e) in back.data().iter().zip([0.0, 0.0, 200.0, 100.0]) {
            assert!((g - e).abs() < 1e-3, "{g} vs {e}");
        }
        assert_eq!(LetterboxInfo::parse(&info.to_text()).unwrap(), info);
    }

    #[test]
    fn convert_round_trip() {
        let b = t(&[2, 5], &[10.0, 20.0, 50.0, 80.0, 0.9, 1.0, 2.0, 5.0, 8.0, 0.5]);
        let c = convert_boxes(&b, BoxFormat::Xyxy, BoxFormat::Cxcywh).unwrap();
        assert_eq!(&c.data()[..5], &[30.0, 50.0, 40.0, 60.0, 0.9]);
        let back = convert_boxes(&c, BoxFormat::Cxcywh, BoxFormat::Xyxy).unwrap();
        assert_eq!(back.data(), b.data());
        let w = convert_boxes(&b, BoxFormat::Xyxy, BoxFormat::Xywh).unwrap();
        assert_eq!(&w.data()[..4], &[10.0, 20.0, 40.0, 60.0]);
    }

    #[test]
    fn nms_drops_overlaps_and_keeps_order() {
        let b = t(&[3, 4], &[0.0, 0.0, 10.0, 10.0, 1.0, 1.0, 11.0, 11.0, 50.0, 50.0, 60.0, 60.0]);
        let s = Tensor::from_vec(vec![0.8, 0.9, 0.7]);
        assert_eq!(nms(&b, &s, 0.5, -1.0, 0).unwrap(), vec![1, 2]);
        assert_eq!(nms(&b, &s, 0.5, 0.75, 0).unwrap(), vec![1]);
        assert_eq!(nms(&b, &s, 0.99, -1.0, 2).unwrap(), vec![1, 0]);
        let cls = Tensor::from_vec(vec![0.0, 1.0, 0.0]);
        assert_eq!(batched_nms(&b, &s, &cls, 0.5, -1.0, 0).unwrap(), vec![1, 0, 2]);
    }

    #[test]
    fn decode_both_layouts() {
        // two anchors, two classes; anchor 0 is class 1 at 0.9, anchor 1 is weak
        let v8 = t(&[1, 6, 2], &[50.0, 10.0, 50.0, 10.0, 20.0, 4.0, 20.0, 4.0, 0.1, 0.0, 0.9, 0.2]);
        let d = decode_yolo(&v8, 0.25, 0.5, 0, YoloLayout::V8).unwrap();
        assert_eq!(d.shape(), &[1, 6]);
        assert_eq!(d.data(), &[40.0, 40.0, 60.0, 60.0, 0.9, 1.0]);
        let v5 = t(&[1, 2, 7], &[50.0, 50.0, 20.0, 20.0, 0.5, 0.1, 0.9, 10.0, 10.0, 4.0, 4.0, 0.9, 0.1, 0.1]);
        let d = decode_yolo(&v5, 0.25, 0.5, 0, YoloLayout::V5).unwrap();
        assert_eq!(d.shape(), &[1, 6]);
        assert!((d.data()[4] - 0.45).abs() < 1e-6 && d.data()[5] == 1.0);
    }

    #[test]
    fn text_marks_pixels() {
        let img = Tensor::zeros(&[10, 20, 3]);
        let out = draw_text(&img, 1, 1, "I", [1.0, 1.0, 1.0], 1).unwrap();
        assert!(out.data().contains(&1.0));
        assert_eq!(text_width("abc", 2), 34);
        let boxes = t(&[1, 6], &[2.0, 4.0, 15.0, 9.0, 0.5, 3.0]);
        let drawn = draw_boxes(&Tensor::zeros(&[20, 30, 3]), &boxes, &[], 1).unwrap();
        assert!(drawn.data().iter().any(|&v| v > 0.0));
        assert_eq!(COCO_NAMES[79], "toothbrush");
    }
}
