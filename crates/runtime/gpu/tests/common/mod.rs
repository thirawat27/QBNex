//! The device the headless tests draw on.

use std::sync::{Mutex, MutexGuard};

use qb_gpu::Gpu;

/// A device of the test's own. Tests hold one at a time: Direct3D 12 gives every device of a
/// process the same one underneath, and the software adapter (`d3d10warp.dll`) and the debug
/// layer crash when several threads draw on, make and drop devices together.
pub struct Held {
    gpu: Gpu,
    _one: MutexGuard<'static, ()>,
}

impl std::ops::Deref for Held {
    type Target = Gpu;
    fn deref(&self) -> &Gpu {
        &self.gpu
    }
}

pub fn gpu() -> Option<Held> {
    static ONE: Mutex<()> = Mutex::new(());
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    match Gpu::headless() {
        Some(gpu) => {
            eprintln!("qb-gpu adapter: {}", gpu.adapter_name());
            Some(Held { gpu, _one: one })
        }
        None => {
            eprintln!("skipped: no GPU adapter");
            None
        }
    }
}
