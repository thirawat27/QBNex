//! Times the real YOLOv8n (exported by ultralytics to ONNX) on bus.jpg, on the
//! CPU and on the GPU, checks that both give the same output and prints the
//! detections next to the ones ultralytics finds.
//!
//!   cargo run --release -p qb-ml --features gpu --example yolo_bench [model.onnx] [image]
//!
//! The defaults are the files the integration checks download:
//! `target/ml/models/yolo/yolov8n.onnx` and `target/ml/integ/bus.jpg` under the
//! repository root. Without the image a fixed pseudo-random input is used.

use std::path::{Path, PathBuf};
use std::time::Instant;

use qb_ml::backend::{self, Device};
use qb_ml::detect::{self, YoloLayout};
use qb_ml::onnx::Model;
use qb_ml::{Tensor, gpu, vision};

/// Ultralytics' detections on bus.jpg (conf 0.25, iou 0.45): class, score, x1, y1, x2, y2.
const REFERENCE: &[(&str, f32, [f32; 4])] = &[
    ("person", 0.890, [670.4, 380.6, 809.9, 879.7]),
    ("person", 0.883, [221.7, 407.4, 343.8, 856.2]),
    ("person", 0.878, [50.7, 397.3, 244.4, 905.4]),
    ("bus", 0.843, [31.5, 230.7, 801.4, 775.8]),
    ("person", 0.436, [0.4, 549.8, 57.8, 868.3]),
];

fn repo_root() -> PathBuf {
    // crates/runtime/ml -> the repository (a worktree's own target has no models)
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut root = here.ancestors().nth(3).unwrap_or(here).to_path_buf();
    if let Some(i) = root.to_string_lossy().find(".claude") {
        root = PathBuf::from(&root.to_string_lossy()[..i]);
    }
    root
}

/// The input and, for a real image, its letterbox geometry.
fn input(image: &Path) -> (Tensor, Option<detect::LetterboxInfo>) {
    match vision::load(image) {
        Ok(img) => {
            let (lb, info) = detect::letterbox(&img, 640, 640, [114.0 / 255.0; 3]).expect("letterbox");
            let x = vision::to_chw(&lb).expect("chw").unsqueeze(0).expect("batch axis");
            (x, Some(info))
        }
        Err(e) => {
            println!("({e}; a pseudo-random input instead)");
            let data = (0..3 * 640 * 640u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 8) as f32 / 16_777_216.0).collect();
            (Tensor::new(&[1, 3, 640, 640], data).expect("input"), None)
        }
    }
}

/// The output of one run, read back to the CPU (a GPU run finishes when it is read).
fn run(model: &Model, name: &str, x: &Tensor) -> Tensor {
    let out = model.run(&[(name, x)]).expect("run").remove(0).1;
    let _ = out.data();
    out
}

/// Average milliseconds per run over `reps` runs after one warm-up run.
fn time(model: &Model, name: &str, x: &Tensor, reps: usize) -> (f64, Tensor) {
    let mut out = run(model, name, x);
    let t = Instant::now();
    for _ in 0..reps {
        out = run(model, name, x);
    }
    (t.elapsed().as_secs_f64() * 1000.0 / reps as f64, out)
}

fn show(out: &Tensor, info: Option<&detect::LetterboxInfo>) {
    let det = detect::decode_yolo(out, 0.25, 0.45, 300, YoloLayout::Auto).expect("decode");
    let det = match info {
        Some(i) => detect::scale_boxes(&det, i).expect("scale"),
        None => det,
    };
    let d = det.data();
    for r in d.chunks(6) {
        let name = detect::COCO_NAMES.get(r[5] as usize).unwrap_or(&"?");
        println!("    {name:8} {:.3}  {:7.1} {:7.1} {:7.1} {:7.1}", r[4], r[0], r[1], r[2], r[3]);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let root = repo_root();
    let model_path = args.get(1).map_or_else(|| root.join("target/ml/models/yolo/yolov8n.onnx"), PathBuf::from);
    let image = args.get(2).map_or_else(|| root.join("target/ml/integ/bus.jpg"), PathBuf::from);
    let reps: usize = std::env::var("YOLO_REPS").ok().and_then(|s| s.parse().ok()).unwrap_or(10);
    let model = Model::load(&model_path).unwrap_or_else(|e| panic!("{}: {e}", model_path.display()));
    let name = model.inputs[0].name.clone();
    let (x, info) = input(&image);
    println!("{} threads; GPU: {}", rayon::current_num_threads(), gpu::adapter_name().unwrap_or_else(|| "none".into()));

    backend::set_device(Device::Cpu);
    let (cpu_ms, cpu_out) = time(&model, &name, &x, reps);
    println!("cpu  {cpu_ms:7.1} ms per run ({reps} runs)");
    show(&cpu_out, info.as_ref());

    if gpu::available() {
        backend::set_device(Device::Gpu);
        let (gpu_ms, gpu_out) = time(&model, &name, &x, reps);
        backend::set_device(Device::Auto);
        println!("gpu  {gpu_ms:7.1} ms per run ({reps} runs)");
        show(&gpu_out, info.as_ref());
        let diff = cpu_out.data().iter().zip(gpu_out.data()).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        let scale = cpu_out.data().iter().fold(0.0f32, |m, v| m.max(v.abs()));
        println!("cpu vs gpu: max abs diff {diff:.5} (largest value {scale:.1})");
        assert!(diff <= 1e-4 * scale.max(1.0), "the CPU and the GPU disagree");
        for p in gpu::profile_take() {
            println!("    {:28} {:6} dispatches {:9.2} ms", p.0, p.1, p.2);
        }
    } else {
        println!("gpu  (no adapter)");
    }
    println!("ultralytics:");
    for (c, s, b) in REFERENCE {
        println!("    {c:8} {s:.3}  {:7.1} {:7.1} {:7.1} {:7.1}", b[0], b[1], b[2], b[3]);
    }
}
