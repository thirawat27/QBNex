//! The detection helpers against references from `gen.py` in this folder: a NumPy
//! float32 implementation of torchvision.ops (box_iou, nms, batched_nms,
//! box_convert) and of the ultralytics letterbox and YOLO decoding.

use std::path::Path;

use qb_ml::Tensor;
use qb_ml::detect::{self, BoxFormat, YoloLayout};
use serde_json::Value;

fn reference() -> Value {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("detect").join("detect.json");
    serde_json::from_slice(&std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))).unwrap()
}

fn flat(v: &Value, out: &mut Vec<f32>) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| flat(x, out)),
        other => out.push(other.as_f64().unwrap() as f32),
    }
}

fn floats(v: &Value) -> Vec<f32> {
    let mut o = Vec::new();
    flat(v, &mut o);
    o
}

/// A nested list as a tensor of the given row width.
fn rows(v: &Value, k: usize) -> Tensor {
    let d = floats(v);
    Tensor::new(&[d.len() / k, k], d).unwrap()
}

fn keep(v: &Value) -> Vec<usize> {
    v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect()
}

fn close(got: &[f32], want: &[f32], what: &str) {
    assert_eq!(got.len(), want.len(), "{what}: length");
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        assert!((g - w).abs() <= 1e-4 + 1e-4 * w.abs() || (g.is_nan() && w.is_nan()), "{what}[{i}]: {g} vs {w}");
    }
}

#[test]
fn iou_matrix_matches() {
    let r = &reference()["iou"];
    let (a, b) = (rows(&r["a"], 4), rows(&r["b"], 4));
    let got = detect::iou_matrix(&a, &b).unwrap();
    assert_eq!(got.shape(), &[7, 9]);
    // the same float operations in the same order: identical, not just close
    assert_eq!(got.data(), floats(&r["expected"]).as_slice());
}

#[test]
fn nms_matches() {
    let cases = reference()["nms"].clone();
    assert!(cases.as_array().unwrap().len() >= 7);
    for (n, c) in cases.as_array().unwrap().iter().enumerate() {
        let boxes = rows(&c["boxes"], 4);
        let scores = Tensor::from_vec(floats(&c["scores"]));
        let got = detect::nms(&boxes, &scores, c["iou"].as_f64().unwrap() as f32, c["score_threshold"].as_f64().unwrap() as f32, c["max_det"].as_u64().unwrap() as usize).unwrap();
        assert_eq!(got, keep(&c["keep"]), "nms case {n}");
    }
}

#[test]
fn batched_nms_matches() {
    let cases = reference()["batched"].clone();
    for (n, c) in cases.as_array().unwrap().iter().enumerate() {
        let boxes = rows(&c["boxes"], 4);
        let scores = Tensor::from_vec(floats(&c["scores"]));
        let classes = Tensor::from_vec(floats(&c["classes"]));
        let got = detect::batched_nms(&boxes, &scores, &classes, c["iou"].as_f64().unwrap() as f32, c["score_threshold"].as_f64().unwrap() as f32, c["max_det"].as_u64().unwrap() as usize).unwrap();
        assert_eq!(got, keep(&c["keep"]), "batched_nms case {n}");
    }
}

#[test]
fn box_convert_matches() {
    let r = &reference()["convert"];
    let xyxy = rows(&r["xyxy"], 4);
    let xywh = floats(&r["xywh"]);
    let cxcywh = floats(&r["cxcywh"]);
    assert_eq!(detect::convert_boxes(&xyxy, BoxFormat::Xyxy, BoxFormat::Xywh).unwrap().data(), xywh.as_slice());
    assert_eq!(detect::convert_boxes(&xyxy, BoxFormat::Xyxy, BoxFormat::Cxcywh).unwrap().data(), cxcywh.as_slice());
    let wh = Tensor::new(&[6, 4], xywh).unwrap();
    close(detect::convert_boxes(&wh, BoxFormat::Xywh, BoxFormat::Xyxy).unwrap().data(), xyxy.data(), "xywh to xyxy");
    let cc = Tensor::new(&[6, 4], cxcywh).unwrap();
    close(detect::convert_boxes(&cc, BoxFormat::Cxcywh, BoxFormat::Xyxy).unwrap().data(), xyxy.data(), "cxcywh to xyxy");
    // extra columns (score, class) stay
    let extra = rows(&r["extra"], 6);
    let c = detect::convert_boxes(&extra, BoxFormat::Xyxy, BoxFormat::Xywh).unwrap();
    for i in 0..6 {
        assert_eq!(&c.data()[i * 6 + 4..i * 6 + 6], &extra.data()[i * 6 + 4..i * 6 + 6]);
    }
}

#[test]
fn letterbox_geometry_and_boxes_match() {
    let cases = reference()["letterbox"].clone();
    for c in cases.as_array().unwrap() {
        let (h, w) = (c["h"].as_u64().unwrap() as usize, c["w"].as_u64().unwrap() as usize);
        let (nh, nw) = (c["new_h"].as_u64().unwrap() as usize, c["new_w"].as_u64().unwrap() as usize);
        let what = format!("{h}x{w} into {nh}x{nw}");
        // the image is a flat 0.25 so the padding (0.75) is easy to tell apart
        let img = Tensor::full(&[h, w, 3], 0.25);
        let (out, info) = detect::letterbox(&img, nh, nw, [0.75; 3]).unwrap();
        assert_eq!(out.shape(), &[nh, nw, 3], "{what}");
        assert!((info.scale - c["scale"].as_f64().unwrap()).abs() < 1e-12, "{what}: scale");
        assert_eq!((info.left, info.top), (c["left"].as_i64().unwrap(), c["top"].as_i64().unwrap()), "{what}: padding");
        let (uh, uw) = (c["unpad_h"].as_u64().unwrap() as usize, c["unpad_w"].as_u64().unwrap() as usize);
        // the picture sits at (left, top) with the size of the reference; everything else is padding
        let (left, top) = (info.left as usize, info.top as usize);
        for y in 0..nh {
            for x in 0..nw {
                let inside = y >= top && y < top + uh && x >= left && x < left + uw;
                let v = out.data()[(y * nw + x) * 3];
                let want = if inside { 0.25 } else { 0.75 };
                assert!((v - want).abs() < 1e-5, "{what}: pixel ({x}, {y}) is {v}, want {want}");
            }
        }
        let back = detect::scale_boxes(&rows(&c["boxes_in"], 4), &info).unwrap();
        close(back.data(), &floats(&c["boxes_out"]), &format!("{what}: boxes"));
    }
}

#[test]
fn yolo_decode_matches() {
    let cases = reference()["decode"].clone();
    assert_eq!(cases.as_array().unwrap().len(), 5);
    for (n, c) in cases.as_array().unwrap().iter().enumerate() {
        let shape: Vec<usize> = c["shape"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect();
        let raw = Tensor::new(&shape, floats(&c["data"])).unwrap();
        let layout = YoloLayout::parse(c["layout"].as_str().unwrap()).unwrap();
        let want = floats(&c["expected"]);
        let max = c["max_det"].as_u64().unwrap() as usize;
        let got = detect::decode_yolo(&raw, c["conf"].as_f64().unwrap() as f32, c["iou"].as_f64().unwrap() as f32, max, layout).unwrap();
        assert_eq!(got.shape(), &[want.len() / 6, 6], "decode case {n}");
        close(got.data(), &want, &format!("decode case {n}"));
        // the automatic layout finds v8 and v5 by shape alone
        if c["layout"] != "v8rows" {
            let auto = detect::decode_yolo(&raw, c["conf"].as_f64().unwrap() as f32, c["iou"].as_f64().unwrap() as f32, max, YoloLayout::Auto).unwrap();
            assert_eq!(auto.data(), got.data(), "decode case {n} auto");
        }
    }
}

#[test]
fn drawing_stays_inside_the_picture() {
    let img = Tensor::zeros(&[40, 60, 3]);
    let det = Tensor::new(&[2, 6], vec![-10.0, -10.0, 30.0, 25.0, 0.91, 0.0, 40.0, 20.0, 80.0, 60.0, 0.5, 79.0]).unwrap();
    let names: Vec<String> = detect::COCO_NAMES.iter().map(|s| s.to_string()).collect();
    let out = detect::draw_boxes(&img, &det, &names, 0).unwrap();
    assert_eq!(out.shape(), img.shape());
    assert!(out.data().iter().any(|&v| v > 0.0));
    let t = detect::draw_text(&img, -3, 30, "Hello, world", [1.0, 0.0, 0.0], 3).unwrap();
    assert_eq!(t.shape(), img.shape());
    assert_eq!(detect::text_width("ab", 1), 11);
}
