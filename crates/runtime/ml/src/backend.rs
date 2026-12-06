//! Where matrix products run: the GPU for large products when one is available
//! and allowed, the CPU (all cores, packed and cache-blocked: [`crate::gemm`]) otherwise.
//!
//! `Tensor_Device "gpu"` / `"cpu"` / `"auto"` (the default) chooses. "gpu" sends
//! every product to the GPU; "auto" only those of at least [`AUTO_GPU_FLOPS`]
//! multiply-adds, below which copying to the GPU and back costs more than it saves.

use std::sync::atomic::{AtomicU8, Ordering};

use crate::gemm::{self, View};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Auto = 0,
    Cpu = 1,
    Gpu = 2,
}

static DEVICE: AtomicU8 = AtomicU8::new(Device::Auto as u8);

/// Products smaller than this many multiply-adds stay on the CPU in "auto".
/// Measured on a laptop GPU, copying both ways makes a 512 x 512 product cost
/// the same on either side; below that the CPU wins.
pub const AUTO_GPU_FLOPS: usize = 512 * 512 * 512;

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

/// /// `C[m,n] = A[m,k] * B[k,n]`, row-major.
pub fn matmul(a: &[f32], b: &[f32], m: usize, k: usize, n: usize) -> Vec<f32> {
    if wants_gpu(m, k, n)
        && let Some(c) = crate::gpu::matmul(a, b, m, k, n)
    {
        return c;
    }
    matmul_cpu(a, b, m, k, n)
}

/// `C = op(A) op(B)` where `op` transposes when its flag is set: `a` holds
/// `A` row-major as `[m, k]` (or `[k, m]` with `ta`), `b` holds `[k, n]` (or
/// `[n, k]` with `tb`). The CPU reads the transposes in place.
pub fn matmul_t(a: &[f32], b: &[f32], m: usize, k: usize, n: usize, ta: bool, tb: bool) -> Vec<f32> {
    if (ta || tb) && wants_gpu(m, k, n) {
        let at = if ta { transposed(a, k, m) } else { a.to_vec() };
        let bt = if tb { transposed(b, n, k) } else { b.to_vec() };
        if let Some(c) = crate::gpu::matmul(&at, &bt, m, k, n) {
            return c;
        }
    }
    if !ta && !tb {
        return matmul(a, b, m, k, n);
    }
    let mut c = crate::pool::dirty(m * n);
    gemm::gemm(m, k, n, View::new(a, m, k, ta), View::new(b, k, n, tb), &mut c, usize::MAX);
    c
}

/// `nb` products `op(A_i) op(B_i)` of one shape (see [`matmul_t`]); `A_i` starts
/// at `i * sa` in `a` and `B_i` at `i * sb` in `b` (a stride of 0 reuses one
/// matrix for every product). The results are stacked.
#[allow(clippy::too_many_arguments)]
pub fn matmul_batched(a: &[f32], b: &[f32], nb: usize, m: usize, k: usize, n: usize, ta: bool, tb: bool, sa: usize, sb: usize) -> Vec<f32> {
    if nb == 1 {
        return matmul_t(a, b, m, k, n, ta, tb);
    }
    if wants_gpu(m, k, n) && crate::gpu::available() {
        let mut c = Vec::with_capacity(nb * m * n);
        for i in 0..nb {
            c.extend(matmul_t(&a[i * sa..i * sa + m * k], &b[i * sb..i * sb + k * n], m, k, n, ta, tb));
        }
        return c;
    }
    let mut c = crate::pool::dirty(nb * m * n);
    gemm::gemm_batched(nb, m, k, n, View::new(a, m, k, ta), sa, View::new(b, k, n, tb), sb, &mut c);
    c
}

/// Whether a product of this size goes to the GPU under the current device setting.
pub(crate) fn wants_gpu(m: usize, k: usize, n: usize) -> bool {
    let work = m.saturating_mul(k).saturating_mul(n);
    match device() {
        Device::Cpu => false,
        Device::Gpu => work > 0,
        Device::Auto => work >= AUTO_GPU_FLOPS,
    }
}

/// The transpose of the row-major `r x c` matrix `src`.
fn transposed(src: &[f32], r: usize, c: usize) -> Vec<f32> {
    let mut out = vec![0.0; r * c];
    for i in 0..r {
        for j in 0..c {
            out[j * r + i] = src[i * c + j];
        }
    }
    out
}

/// The CPU product on all cores (see [`crate::gemm`]).
pub fn matmul_cpu(a: &[f32], b: &[f32], m: usize, k: usize, n: usize) -> Vec<f32> {
    let mut c = crate::pool::dirty(m * n);
    gemm::gemm(m, k, n, View::new(a, m, k, false), View::new(b, k, n, false), &mut c, usize::MAX);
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
    fn every_edge_of_the_kernel_matches_naive() {
        // rows not a multiple of 6, k over one cache block, columns 16 + 16 + 8 + 5
        for &(m, k, n) in &[(37usize, 513usize, 45usize), (3, 7, 9), (1, 1, 1), (5, 2, 24), (197, 300, 161)] {
            let a: Vec<f32> = (0..m * k).map(|i| ((i * 7 % 13) as f32 - 6.0) * 0.1).collect();
            let b: Vec<f32> = (0..k * n).map(|i| ((i * 5 % 11) as f32 - 5.0) * 0.1).collect();
            let c = matmul_cpu(&a, &b, m, k, n);
            let r = naive(&a, &b, m, k, n);
            for (x, y) in c.iter().zip(&r) {
                assert!((x - y).abs() < 1e-3, "{m}x{k}x{n}: {x} vs {y}");
            }
        }
    }

    #[test]
    fn transposed_operands_are_read_in_place() {
        let (m, k, n) = (19, 33, 21);
        let a: Vec<f32> = (0..m * k).map(|i| ((i * 7 % 13) as f32 - 6.0) * 0.1).collect();
        let b: Vec<f32> = (0..k * n).map(|i| ((i * 5 % 11) as f32 - 5.0) * 0.1).collect();
        let want = naive(&a, &b, m, k, n);
        let (at, bt) = (transposed(&a, m, k), transposed(&b, k, n));
        for (ta, tb) in [(true, false), (false, true), (true, true)] {
            let c = matmul_t(if ta { &at } else { &a }, if tb { &bt } else { &b }, m, k, n, ta, tb);
            for (x, y) in c.iter().zip(&want) {
                assert!((x - y).abs() < 1e-3, "ta {ta} tb {tb}: {x} vs {y}");
            }
        }
    }
}