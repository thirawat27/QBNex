//! Where matrix products run: the GPU for large products when one is available
//! and allowed, the CPU (all cores, cache-blocked) otherwise.
//!
//! `Tensor_Device "gpu"` / `"cpu"` / `"auto"` (the default) chooses. "gpu" sends
//! every product to the GPU; "auto" only those of at least [`AUTO_GPU_FLOPS`]
//! multiply-adds, below which copying to the GPU and back costs more than it saves.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Auto = 0,
    Cpu = 1,
    Gpu = 2,
}

static DEVICE: AtomicU8 = AtomicU8::new(Device::Auto as u8);

/// Products smaller than this many multiply-adds stay on the CPU in "auto".
pub const AUTO_GPU_FLOPS: usize = 64 * 64 * 64 * 8;

pub fn set_device(d: Device) {
    DEVICE.store(d as u8, Ordering::Relaxed);
}

pub fn device() -> Device {
    match DEVICE.load(Ordering::Relaxed) {
        1 => Device::Cpu,
        2 => Device::Gpu,
        _ => Device::Auto,
    }
}

/// `C[m,n] = A[m,k] * B[k,n]`, row-major.
pub fn matmul(a: &[f32], b: &[f32], m: usize, k: usize, n: usize) -> Vec<f32> {
    let work = m.saturating_mul(k).saturating_mul(n);
    let want_gpu = match device() {
        Device::Cpu => false,
        Device::Gpu => work > 0,
        Device::Auto => work >= AUTO_GPU_FLOPS,
    };
    if want_gpu && let Some(c) = crate::gpu::matmul(a, b, m, k, n) {
        return c;
    }
    matmul_cpu(a, b, m, k, n)
}

/// The CPU product: rows are split across threads; each thread walks `k` in
/// blocks so a block of `B` stays in cache, with the inner loop over `n`
/// contiguous (the compiler vectorizes it).
pub fn matmul_cpu(a: &[f32], b: &[f32], m: usize, k: usize, n: usize) -> Vec<f32> {
    let mut c = vec![0.0f32; m * n];
    if m == 0 || n == 0 || k == 0 {
        return c;
    }
    let work = m * k * n;
    let threads = if work < 1 << 18 {
        1
    } else {
        std::thread::available_parallelism().map_or(1, |p| p.get()).min(m).max(1)
    };
    let rows_per = m.div_ceil(threads);
    let kernel = |rows: &mut [f32], r0: usize| {
        const KB: usize = 256;
        let nrows = rows.len() / n;
        for k0 in (0..k).step_by(KB) {
            let k1 = (k0 + KB).min(k);
            for i in 0..nrows {
                let arow = &a[(r0 + i) * k..(r0 + i + 1) * k];
                let crow = &mut rows[i * n..(i + 1) * n];
                for p in k0..k1 {
                    let av = arow[p];
                    if av == 0.0 {
                        continue;
                    }
                    let brow = &b[p * n..(p + 1) * n];
                    for (cv, &bv) in crow.iter_mut().zip(brow) {
                        *cv += av * bv;
                    }
                }
            }
        }
    };
    if threads == 1 {
        kernel(&mut c, 0);
    } else {
        std::thread::scope(|s| {
            for (t, chunk) in c.chunks_mut(rows_per * n).enumerate() {
                let kernel = &kernel;
                s.spawn(move || kernel(chunk, t * rows_per));
            }
        });
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naive(a: &[f32], b: &[f32], m: usize, k: usize, n: usize) -> Vec<f32> {
        let mut c = vec![0.0; m * n];
        for i in 0..m {
            for j in 0..n {
                c[i * n + j] = (0..k).map(|p| a[i * k + p] * b[p * n + j]).sum();
            }
        }
        c
    }

    #[test]
    fn threaded_product_matches_naive() {
        let (m, k, n) = (97, 300, 61);
        let a: Vec<f32> = (0..m * k).map(|i| ((i * 7 % 13) as f32 - 6.0) * 0.1).collect();
        let b: Vec<f32> = (0..k * n).map(|i| ((i * 5 % 11) as f32 - 5.0) * 0.1).collect();
        let c = matmul_cpu(&a, &b, m, k, n);
        let r = naive(&a, &b, m, k, n);
        for (x, y) in c.iter().zip(&r) {
            assert!((x - y).abs() < 1e-3, "{x} vs {y}");
        }
    }
}
