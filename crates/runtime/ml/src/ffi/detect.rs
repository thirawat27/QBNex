//! `qb_ml_detect_*` exports for the object detection calls of
//! `compiler/stdlib/vision.bas` (letterbox, boxes, NMS, YOLO decoding, drawing).
//!
//! They follow the other exports: tensors are handles, text comes in as
//! (pointer, length), and a call that fails returns 0 (or -1 for text) and leaves
//! a message.

use super::{State, run, text};
use crate::detect::{self, BoxFormat, LetterboxInfo, YoloLayout};
use crate::tensor::Tensor;
use crate::{MlError, Result, bail};

fn rgb(s: &str) -> Result<[f32; 3]> {
    let v: Vec<f32> = s.split([',', ' ', ';']).map(str::trim).filter(|p| !p.is_empty()).map(|p| p.parse::<f32>().map_err(|_| MlError(format!("\"{p}\" is not a number")))).collect::<Result<_>>()?;
    if v.len() < 3 {
        bail!("a color is \"r, g, b\" in 0..1, got \"{s}\"");
    }
    Ok([v[0], v[1], v[2]])
}

/// Letterboxes image `h` into `new_h` x `new_w` (`new_w` 0: square), padding with
/// color `p` ("r, g, b", empty: the ultralytics gray). Returns the new image; the
/// scale and padding are in `qb_ml_detect_info`.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_detect_letterbox(h: i32, new_h: i32, new_w: i32, p: *const u8, l: i64) -> i32 {
    let color = unsafe { text(p, l) };
    run(0, |st| {
        let col = if color.trim().is_empty() { [114.0 / 255.0; 3] } else { rgb(&color)? };
        let nh = new_h.max(0) as usize;
        let nw = if new_w <= 0 { nh } else { new_w as usize };
        let (out, info) = detect::letterbox(st.t(h)?, nh, nw, col)?;
        st.detect_info = info.to_text();
        Ok(st.new_t(out))
    })
}

/// The scale and padding of the last letterbox as text in the result buffer
/// ("scale,left,top,srcH,srcW,dstH,dstW"); returns its length, -1 if there was none.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_detect_info() -> i64 {
    run(-1, |st| {
        if st.detect_info.is_empty() {
            bail!("no image was letterboxed yet (call Vision_Letterbox first)");
        }
        let s = st.detect_info.clone();
        Ok(st.text_result(s))
    })
}

/// Boxes found in a letterboxed picture mapped to the original image; `p` is the
/// info text of the letterbox (empty: the last one).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_detect_scale_boxes(boxes: i32, p: *const u8, l: i64) -> i32 {
    let given = unsafe { text(p, l) };
    run(0, |st| {
        let info = if given.trim().is_empty() { st.detect_info.clone() } else { given };
        let out = detect::scale_boxes(st.t(boxes)?, &LetterboxInfo::parse(&info)?)?;
        Ok(st.new_t(out))
    })
}

/// Boxes between formats ("xyxy", "xywh", "cxcywh").
///
/// # Safety
/// `fp` readable for `fl` bytes, `tp` for `tl`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_detect_convert(boxes: i32, fp: *const u8, fl: i64, tp: *const u8, tl: i64) -> i32 {
    let (from, to) = unsafe { (text(fp, fl), text(tp, tl)) };
    run(0, |st| {
        let out = detect::convert_boxes(st.t(boxes)?, BoxFormat::parse(&from)?, BoxFormat::parse(&to)?)?;
        Ok(st.new_t(out))
    })
}

/// The [N, M] IoU matrix of two box tensors.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_detect_iou(a: i32, b: i32) -> i32 {
    run(0, |st| {
        let out = detect::iou_matrix(st.t(a)?, st.t(b)?)?;
        Ok(st.new_t(out))
    })
}

/// Non-maximum suppression; `classes` 0: all boxes compete, otherwise only boxes of
/// the same class. Returns a tensor of the kept indices (from 0), best first.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_detect_nms(boxes: i32, scores: i32, classes: i32, iou: f64, score_threshold: f64, max_detections: i32) -> i32 {
    run(0, |st| {
        let max = max_detections.max(0) as usize;
        let kept = {
            let (b, s) = (st.t(boxes)?, st.t(scores)?);
            if classes == 0 {
                detect::nms(b, s, iou as f32, score_threshold as f32, max)?
            } else {
                detect::batched_nms(b, s, st.t(classes)?, iou as f32, score_threshold as f32, max)?
            }
        };
        Ok(st.new_t(Tensor::from_vec(kept.into_iter().map(|i| i as f32).collect())))
    })
}

/// Detections [M, 6] from a YOLO output tensor; `p` is the layout ("auto", "v8",
/// "v8rows", "v5"), `max_detections` 0: 300.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_detect_decode(output: i32, conf: f64, iou: f64, max_detections: i32, p: *const u8, l: i64) -> i32 {
    let layout = unsafe { text(p, l) };
    run(0, |st| {
        let out = detect::decode_yolo(st.t(output)?, conf as f32, iou as f32, max_detections.max(0) as usize, YoloLayout::parse(&layout)?)?;
        Ok(st.new_t(out))
    })
}

/// Draws text with its top-left corner at (x, y).
///
/// # Safety
/// `p` readable for `l` bytes, `cp` for `cl`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_detect_draw_text(img: i32, x: i32, y: i32, p: *const u8, l: i64, cp: *const u8, cl: i64, scale: i32) -> i32 {
    let (s, color) = unsafe { (text(p, l), text(cp, cl)) };
    run(0, |st| {
        let col = if color.trim().is_empty() { [1.0; 3] } else { rgb(&color)? };
        let out = detect::draw_text(st.t(img)?, x as isize, y as isize, &s, col, scale.max(1) as usize)?;
        Ok(st.new_t(out))
    })
}

/// Draws detections [M, 6]; `p` holds the class names, one per line (or separated
/// by commas when there is no line break); `thickness` 0: from the image size.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_detect_draw_boxes(img: i32, det: i32, p: *const u8, l: i64, thickness: i32) -> i32 {
    let names = unsafe { text(p, l) };
    run(0, |st| {
        let labels: Vec<String> = if names.contains('\n') { names.lines().map(|s| s.trim_end_matches('\r').to_string()).collect() } else if names.is_empty() { Vec::new() } else { names.split(',').map(|s| s.trim().to_string()).collect() };
        let out = detect::draw_boxes(st.t(img)?, st.t(det)?, &labels, thickness.max(0) as usize)?;
        Ok(st.new_t(out))
    })
}

/// The COCO class names, one per line, in the result buffer; returns the length.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_detect_coco_names() -> i64 {
    run(-1, |st: &mut State| Ok(st.text_result(detect::COCO_NAMES.join("\n"))))
}
