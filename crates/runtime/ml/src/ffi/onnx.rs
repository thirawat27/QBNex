//! `qb_ml_onnx_*` exports for `compiler/stdlib/onnx.bas`.
//!
//! A loaded model is a handle (from 1) into a store of this thread. Tensors go
//! in and come out as ordinary tensor handles of the shared graph, so the
//! results work with every `Tensor_*` call. Errors follow the other exports:
//! a failed call returns 0 (or -1 for counts and text) and leaves a message.

use std::cell::RefCell;
use std::collections::HashMap;

use super::{put, run, text, user_path};
use crate::onnx::{Model, Port};
use crate::tensor::Tensor;
use crate::{MlError, Result, bail};

struct Loaded {
    model: Model,
    /// Inputs set with `qb_ml_onnx_set_input`, by name.
    feeds: HashMap<String, Tensor>,
    /// The outputs of the last run, in the model's order.
    results: Vec<(String, Tensor)>,
}

thread_local! {
    static MODELS: RefCell<Vec<Option<Loaded>>> = const { RefCell::new(Vec::new()) };
}

fn with<T>(m: i32, f: impl FnOnce(&mut Loaded) -> Result<T>) -> Result<T> {
    MODELS.with(|ms| {
        let mut ms = ms.borrow_mut();
        let found = if m > 0 { ms.get_mut(m as usize - 1).and_then(Option::as_mut) } else { None };
        let Some(l) = found else { bail!("handle {m} is not an ONNX model (the Onnx_Load that should have made it failed?)") };
        f(l)
    })
}

/// The name of an input: `""` is the first one.
fn input_name(model: &Model, name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return model.inputs.first().map(|p| p.name.clone()).ok_or_else(|| MlError("the model has no inputs".into()));
    }
    if model.inputs.iter().any(|p| p.name == name) {
        return Ok(name.to_string());
    }
    let names: Vec<&str> = model.inputs.iter().map(|p| p.name.as_str()).collect();
    bail!("the model has no input \"{name}\" (inputs: {})", names.join(", "))
}

fn execute(l: &mut Loaded) -> Result<()> {
    let feeds: Vec<(&str, &Tensor)> = l.feeds.iter().map(|(k, v)| (k.as_str(), v)).collect();
    l.results = l.model.run(&feeds)?;
    Ok(())
}

fn ports(model: &Model, kind: i32) -> &[Port] {
    if kind == 0 { &model.inputs } else { &model.outputs }
}

fn port(model: &Model, kind: i32, i: i32) -> Result<&Port> {
    let list = ports(model, kind);
    let what = if kind == 0 { "inputs" } else { "outputs" };
    if i < 0 || i as usize >= list.len() {
        bail!("the model has {} {what}; {i} is out of range (they count from 0)", list.len());
    }
    Ok(&list[i as usize])
}

/// Loads an `.onnx` file; returns a model handle (0 if it fails, for instance
/// when the model uses an operator that is not supported: the message names it).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_onnx_load(p: *const u8, l: i64) -> i32 {
    let path = unsafe { text(p, l) };
    run(0, |_| {
        let model = Model::load(&user_path(path.trim()))?;
        Ok(MODELS.with(|ms| put(&mut ms.borrow_mut(), Loaded { model, feeds: HashMap::new(), results: Vec::new() })))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_onnx_free(m: i32) {
    MODELS.with(|ms| {
        if m > 0
            && let Some(s) = ms.borrow_mut().get_mut(m as usize - 1)
        {
            *s = None;
        }
    });
}

/// A description of the model (inputs and outputs with shapes, opset,
/// operator counts) in the result buffer; returns its length.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_onnx_info(m: i32) -> i64 {
    run(-1, |st| {
        let s = with(m, |l| Ok(l.model.info()))?;
        Ok(st.text_result(s))
    })
}

/// Sets input `name` (`""`: the first input) to tensor `t` for the next
/// `qb_ml_onnx_run_all`. 1 = done.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_onnx_set_input(m: i32, p: *const u8, l: i64, t: i32) -> i32 {
    let name = unsafe { text(p, l) };
    run(0, |st| {
        let v = st.t(t)?.clone();
        with(m, |lm| {
            let key = input_name(&lm.model, &name)?;
            lm.feeds.insert(key, v);
            Ok(1)
        })
    })
}

/// Runs the model on tensor `t` as its first input (other inputs as set
/// before); returns the first output as a new tensor.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_onnx_run(m: i32, t: i32) -> i32 {
    run(0, |st| {
        let x = st.t(t)?.clone();
        let out = with(m, |lm| {
            let key = input_name(&lm.model, "")?;
            lm.feeds.insert(key, x);
            execute(lm)?;
            lm.results.first().map(|(_, t)| t.clone()).ok_or_else(|| MlError("the model has no outputs".into()))
        })?;
        Ok(st.new_t(out))
    })
}

/// Runs the model on the inputs set with `qb_ml_onnx_set_input`; returns the
/// number of outputs (read them with `qb_ml_onnx_output`), -1 if it fails.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_onnx_run_all(m: i32) -> i32 {
    run(-1, |_| {
        with(m, |l| {
            execute(l)?;
            Ok(l.results.len() as i32)
        })
    })
}

/// Output `name` of the last run as a new tensor; with an empty name, output
/// number `index` (from 0).
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_onnx_output(m: i32, p: *const u8, l: i64, index: i32) -> i32 {
    let name = unsafe { text(p, l) };
    let name = name.trim();
    run(0, |st| {
        let t = with(m, |lm| {
            if lm.results.is_empty() {
                bail!("the model has not run yet (Onnx_RunAll or Onnx_Run first)");
            }
            if name.is_empty() {
                if index < 0 || index as usize >= lm.results.len() {
                    bail!("the model has {} outputs; {index} is out of range (they count from 0)", lm.results.len());
                }
                return Ok(lm.results[index as usize].1.clone());
            }
            match lm.results.iter().find(|(n, _)| n == name) {
                Some((_, t)) => Ok(t.clone()),
                None => {
                    let names: Vec<&str> = lm.results.iter().map(|(n, _)| n.as_str()).collect();
                    bail!("the model has no output \"{name}\" (outputs: {})", names.join(", "))
                }
            }
        })?;
        Ok(st.new_t(t))
    })
}

/// The number of inputs (`kind` 0) or outputs (`kind` 1); -1 if it fails.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_onnx_count(m: i32, kind: i32) -> i32 {
    run(-1, |_| with(m, |l| Ok(ports(&l.model, kind).len() as i32)))
}

/// The name of input (`kind` 0) or output (`kind` 1) number `i` (from 0) in the
/// result buffer; returns its length.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_onnx_name(m: i32, kind: i32, i: i32) -> i64 {
    run(-1, |st| {
        let s = with(m, |l| Ok(port(&l.model, kind, i)?.name.clone()))?;
        Ok(st.text_result(s))
    })
}

/// The declared shape of input or output `i` as text, such as
/// `"(batch, 3, 224, 224)"` (a name is a size chosen at run time).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_onnx_shape(m: i32, kind: i32, i: i32) -> i64 {
    run(-1, |st| {
        let s = with(m, |l| Ok(port(&l.model, kind, i)?.shape_text()))?;
        Ok(st.text_result(s))
    })
}
