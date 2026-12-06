//! `qb_ml_*` exports that move tensors and models between the CPU and the GPU
//! (`Tensor_To`, `Tensor_DeviceOf$`, `NN_To`, `NN_DeviceOf$`, `Tensor_GPUMemory`).

use super::{State, handle, run, slot, text};
use crate::backend::Device;
use crate::gpu;
use crate::{Result, bail};

fn parse_device(s: &str) -> Result<Device> {
    Ok(match s.trim().to_ascii_lowercase().as_str() {
        "gpu" | "cuda" => Device::Gpu,
        "cpu" => Device::Cpu,
        other => bail!("unknown device \"{other}\" (cpu, gpu)"),
    })
}

fn name(d: Device) -> &'static str {
    if d == Device::Gpu { "gpu" } else { "cpu" }
}

/// A new tensor with the values of `h` on "gpu" or "cpu" (the CPU when there
/// is no GPU). Like PyTorch's `.to()`, it is cut off from the gradients.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_to(h: i32, p: *const u8, l: i64) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |st| {
        let d = parse_device(&s)?;
        let t = st.t(h)?.to_device(d);
        Ok(handle(st.g.leaf_placed(t, false)))
    })
}

/// "gpu" or "cpu": where tensor `h` lives.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_device_of(h: i32) -> i64 {
    run(-1, |st| {
        let d = st.g.value(slot(h)?)?.device();
        Ok(st.text_result(name(d).to_string()))
    })
}

/// Moves every weight of model `m` (and the state of the optimizers that train
/// it) to "gpu" or "cpu"; 1 = done.
///
/// # Safety
/// `p` readable for `l` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qb_ml_model_to(m: i32, p: *const u8, l: i64) -> i32 {
    let s = unsafe { text(p, l) };
    run(0, |st| {
        let d = parse_device(&s)?;
        let State { g, models, opts, .. } = st;
        let model = models.get((m - 1).max(0) as usize).and_then(Option::as_ref).ok_or_else(|| crate::MlError(format!("model handle {m} is not a model")))?;
        model.to(g, d)?;
        let ids: Vec<usize> = model.state().iter().map(|s| s.1).collect();
        for o in opts.iter_mut().flatten() {
            if o.params.iter().any(|p| ids.contains(p)) {
                o.to(d);
            }
        }
        Ok(1)
    })
}

/// "gpu" or "cpu": where model `m`'s weights live.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_model_device(m: i32) -> i64 {
    run(-1, |st| {
        let d = st.model(m)?.device(&st.g);
        Ok(st.text_result(name(d).to_string()))
    })
}

/// Bytes of GPU memory that tensors hold now (0 without a GPU).
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_gpu_memory() -> i64 {
    gpu::memory_in_use() as i64
}

/// Hands the GPU memory that the buffer cache keeps for reuse back to the driver.
#[unsafe(no_mangle)]
pub extern "C" fn qb_ml_gpu_empty_cache() {
    gpu::empty_cache();
}
