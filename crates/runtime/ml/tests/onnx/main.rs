//! Real ONNX models, run by qb-ml and compared with onnxruntime.
//!
//! The models and their reference outputs come from `gen.py` in this folder
//! (PyTorch exports and hand-written models; onnxruntime computed the outputs).
//! Each `.ref` file holds the inputs the reference used and the outputs it got.

use std::path::{Path, PathBuf};

use qb_ml::Tensor;
use qb_ml::onnx::Model;

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("onnx")
}

struct Ref {
    inputs: Vec<(String, Tensor)>,
    /// (name, values, whether they are integers and must match exactly)
    outputs: Vec<(String, Tensor, bool)>,
}

fn read_ref(name: &str) -> Ref {
    let b = std::fs::read(dir().join(format!("{name}.ref"))).unwrap_or_else(|e| panic!("{name}.ref: {e}"));
    assert_eq!(&b[..6], b"QBREF1", "{name}.ref is not a reference file");
    let mut pos = 10;
    let count = u32::from_le_bytes(b[6..10].try_into().unwrap()) as usize;
    let mut r = Ref { inputs: Vec::new(), outputs: Vec::new() };
    for _ in 0..count {
        let role = b[pos];
        pos += 1;
        let len = u32::from_le_bytes(b[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        let key = String::from_utf8(b[pos..pos + len].to_vec()).unwrap();
        pos += len;
        let int = b[pos] == 1;
        pos += 1;
        let rank = u32::from_le_bytes(b[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        let shape: Vec<usize> = (0..rank).map(|i| u32::from_le_bytes(b[pos + 4 * i..pos + 4 * i + 4].try_into().unwrap()) as usize).collect();
        pos += 4 * rank;
        let n: usize = shape.iter().product();
        let data: Vec<f32> = b[pos..pos + 4 * n].as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect();
        pos += 4 * n;
        let t = Tensor::new(&shape, data).unwrap();
        if role == 0 {
            r.inputs.push((key, t));
        } else {
            r.outputs.push((key, t, int));
        }
    }
    r
}

/// Runs `name.onnx` on the reference inputs; every output must match within
/// 1e-4 (absolute) + 1e-4 (relative), integer outputs exactly.
fn check(name: &str) {
    let m = Model::load(&dir().join(format!("{name}.onnx"))).unwrap_or_else(|e| panic!("{name}: {e}"));
    let r = read_ref(name);
    let feeds: Vec<(&str, &Tensor)> = r.inputs.iter().map(|(n, t)| (n.as_str(), t)).collect();
    let out = m.run(&feeds).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(out.len(), r.outputs.len(), "{name}: number of outputs");
    let mut bad = Vec::new();
    let mut largest = 0.0f32;
    for ((got_name, got), (want_name, want, int)) in out.iter().zip(&r.outputs) {
        assert_eq!(got_name, want_name);
        if got.shape() != want.shape() {
            bad.push(format!("{want_name}: shape {:?}, onnxruntime {:?}", got.shape(), want.shape()));
            continue;
        }
        let mut worst: Option<(usize, f32, f32)> = None;
        let mut worst_excess = 0.0f32;
        for (i, (&a, &b)) in got.data().iter().zip(want.data()).enumerate() {
            if (a.is_nan() && b.is_nan()) || a == b {
                continue;
            }
            largest = largest.max((a - b).abs());
            let tol = if *int { 0.0 } else { 1e-4 + 1e-4 * b.abs() };
            let excess = (a - b).abs() - tol;
            if excess > worst_excess || excess.is_nan() {
                worst_excess = if excess.is_nan() { f32::INFINITY } else { excess };
                worst = Some((i, a, b));
            }
        }
        if let Some((i, a, b)) = worst {
            bad.push(format!("{want_name}: value {i} is {a}, onnxruntime {b}"));
        }
    }
    assert!(bad.is_empty(), "{name} differs from onnxruntime:\n{}", bad.join("\n"));
    // seen with --nocapture
    eprintln!("{name}: {} outputs, largest difference from onnxruntime {largest:.1e}", out.len());
}

#[test]
fn mlp() {
    check("mlp");
}

#[test]
fn cnn() {
    check("cnn");
}

#[test]
fn decoder() {
    check("decoder");
}

#[test]
fn transformer() {
    check("transformer");
}

#[test]
fn transformer_opset14() {
    check("transformer14");
}

#[test]
fn opset9_forms() {
    check("old9");
}

#[test]
fn op_coverage() {
    check("ops");
}

#[test]
fn handmade_weights_and_attributes() {
    check("handmade");
}

#[test]
fn windows_3d() {
    check("spatial3d");
    check("conv3d");
}

#[test]
fn control_flow() {
    check("control");
    check("control_else");
}

#[test]
fn scripted_loop_export() {
    check("loop_script");
}

#[test]
fn quantized() {
    check("quant");
    check("quant10");
}

#[test]
fn quantized_qdq_model() {
    check("qdq");
}

#[test]
fn more_operators() {
    check("ops2");
}

#[test]
fn signal_and_grid_opset17() {
    check("signal17");
}

#[test]
fn contrib_operators() {
    check("contrib");
}

#[test]
fn on_the_gpu() {
    // the same models with every product sent to the GPU (when there is one)
    if !qb_ml::gpu::available() {
        return;
    }
    qb_ml::backend::set_device(qb_ml::backend::Device::Gpu);
    let r = std::panic::catch_unwind(|| {
        check("cnn");
        check("transformer");
        check("spatial3d");
        check("qdq");
    });
    qb_ml::backend::set_device(qb_ml::backend::Device::Auto);
    if let Err(e) = r {
        std::panic::resume_unwind(e);
    }
}

#[test]
fn unsupported_operators_fail_at_load() {
    let e = Model::load(&dir().join("unsupported.onnx")).err().expect("the model must not load");
    assert!(e.0.contains("StringNormalizer") && e.0.contains("TfIdfVectorizer"), "{e}");
    assert!(!e.0.contains("Relu"), "{e}");
}

#[test]
fn info_and_input_checks() {
    let m = Model::load(&dir().join("mlp.onnx")).unwrap();
    let info = m.info();
    assert!(info.contains("opset 17"), "{info}");
    assert!(info.contains("x: float (batch, 8)"), "{info}");
    assert!(info.contains("probs: float (batch, 4)"), "{info}");
    assert!(info.contains("Gemm 3"), "{info}");
    // a batch of another size works (the batch axis is named), a wrong width does not
    let out = m.run(&[("x", &Tensor::ones(&[3, 8]))]).unwrap();
    assert_eq!(out[0].1.shape(), &[3, 4]);
    let e = m.run(&[("x", &Tensor::ones(&[3, 7]))]).err().unwrap();
    assert!(e.0.contains("(batch, 8)"), "{e}");
    let e = m.run(&[]).err().unwrap();
    assert!(e.0.contains("needs input x"), "{e}");
    let e = m.run(&[("y", &Tensor::ones(&[3, 8]))]).err().unwrap();
    assert!(e.0.contains("no input \"y\""), "{e}");
}

// ------------------------------------------------------------------ the exports BASIC calls

fn error_text() -> String {
    let n = qb_ml::ffi::qb_ml_error_len();
    let mut buf = vec![0u8; n.max(0) as usize];
    let got = unsafe { qb_ml::ffi::qb_ml_error_copy(buf.as_mut_ptr(), n) };
    String::from_utf8_lossy(&buf[..got.max(0) as usize]).into_owned()
}

fn result_text(n: i64) -> String {
    assert!(n >= 0, "{}", error_text());
    let mut buf = vec![0u8; n as usize];
    let got = unsafe { qb_ml::ffi::qb_ml_result_copy(buf.as_mut_ptr(), n) };
    String::from_utf8_lossy(&buf[..got as usize]).into_owned()
}

fn tensor_handle(t: &Tensor) -> i32 {
    let shape: Vec<String> = t.shape().iter().map(|d| d.to_string()).collect();
    let shape = shape.join(",");
    let h = unsafe { qb_ml::ffi::qb_ml_from_memory(t.data().as_ptr().cast(), t.numel() as i64, 4, shape.as_ptr(), shape.len() as i64) };
    assert!(h > 0, "{}", error_text());
    h
}

fn values(h: i32) -> Vec<f32> {
    assert!(h > 0, "{}", error_text());
    let n = qb_ml::ffi::qb_ml_numel(h);
    let mut out = vec![0f32; n as usize];
    let got = unsafe { qb_ml::ffi::qb_ml_to_memory(h, out.as_mut_ptr().cast(), n, 4) };
    assert_eq!(got, n);
    out
}

#[test]
fn exports() {
    use qb_ml::ffi::onnx::*;
    let path = dir().join("transformer.onnx").to_string_lossy().into_owned();
    let m = unsafe { qb_ml_onnx_load(path.as_ptr(), path.len() as i64) };
    assert!(m > 0, "{}", error_text());
    assert_eq!(qb_ml_onnx_count(m, 0), 2);
    assert_eq!(qb_ml_onnx_count(m, 1), 2);
    assert_eq!(result_text(qb_ml_onnx_name(m, 0, 1)), "mask");
    assert_eq!(result_text(qb_ml_onnx_name(m, 1, 0)), "logits");
    assert_eq!(result_text(qb_ml_onnx_shape(m, 0, 0)), "(batch, seq)");
    assert!(result_text(qb_ml_onnx_info(m)).contains("tokens: int64 (batch, seq)"));
    assert_eq!(qb_ml_onnx_name(m, 1, 5), -1);
    assert!(error_text().contains("out of range"));

    let r = read_ref("transformer");
    let tokens = tensor_handle(&r.inputs[0].1);
    let mask = tensor_handle(&r.inputs[1].1);
    let name = "mask";
    assert_eq!(unsafe { qb_ml_onnx_set_input(m, name.as_ptr(), name.len() as i64, mask) }, 1, "{}", error_text());
    // Onnx_Run: the tensor becomes the first input, the first output comes back
    let logits = values(qb_ml_onnx_run(m, tokens));
    let want = r.outputs[0].1.data();
    assert!(logits.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-4), "{logits:?} vs {want:?}");
    // Onnx_RunAll and outputs by name or number
    assert_eq!(qb_ml_onnx_run_all(m), 2, "{}", error_text());
    let name = "hidden";
    let hidden = values(unsafe { qb_ml_onnx_output(m, name.as_ptr(), name.len() as i64, 0) });
    assert_eq!(hidden.len(), r.outputs[1].1.numel());
    assert!(hidden.iter().zip(r.outputs[1].1.data()).all(|(a, b)| (a - b).abs() < 1e-4));
    let first = values(unsafe { qb_ml_onnx_output(m, std::ptr::null(), 0, 0) });
    assert_eq!(first.len(), 6);
    let name = "nope";
    assert_eq!(unsafe { qb_ml_onnx_output(m, name.as_ptr(), name.len() as i64, 0) }, 0);
    assert!(error_text().contains("no output \"nope\""));
    let name = "nope";
    assert_eq!(unsafe { qb_ml_onnx_set_input(m, name.as_ptr(), name.len() as i64, mask) }, 0);
    assert!(error_text().contains("no input \"nope\""));

    qb_ml_onnx_free(m);
    assert_eq!(qb_ml_onnx_run_all(m), -1);
    assert!(error_text().contains("not an ONNX model"));

    let bad = dir().join("unsupported.onnx").to_string_lossy().into_owned();
    assert_eq!(unsafe { qb_ml_onnx_load(bad.as_ptr(), bad.len() as i64) }, 0);
    assert!(error_text().contains("StringNormalizer"));
    // a freed slot is used again
    let again = unsafe { qb_ml_onnx_load(path.as_ptr(), path.len() as i64) };
    assert_eq!(again, m);
    qb_ml_onnx_free(again);
}
