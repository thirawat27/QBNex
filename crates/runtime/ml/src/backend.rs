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
    // Starting a thread costs about as much as a few million multiply-adds, so
    // each thread gets at least that much work: the small products of a
    // mini-batch run on one core, large ones on all of them.
    const WORK_PER_THREAD: usize = 1 << 22;
    let work = m * k * n;
    let threads = std::thread::available_parallelism()
        .map_or(1, |p| p.get())
        .min(work / WORK_PER_THREAD)
        .min(m)
        .max(1);
    let rows_per = m.div_ceil(threads);
    let simd = simd_available();
    let kernel = |rows: &mut [f32], r0: usize| {
        const KB: usize = 256;
        let nrows = rows.len() / n;
        for k0 in (0..k).step_by(KB) {
            let k1 = (k0 + KB).min(k);
            #[cfg(target_arch = "x86_64")]
            if simd {
                // SAFETY: simd_available() saw AVX2 and FMA on this CPU.
                unsafe { avx::panel(&a[r0 * k..(r0 + nrows) * k], b, rows, nrows, k, n, k0, k1) };
                continue;
            }
            let _ = simd;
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

/// Whether the AVX2 + FMA kernel can run here (checked once by the standard library).
fn simd_available() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

/// The x86-64 kernel: blocks of 4 rows x 16 columns of `C` stay in registers
/// while `k` runs, eight values per fused multiply-add. Other CPUs use the
/// plain loop above, which the compiler vectorizes for them.
#[cfg(target_arch = "x86_64")]
mod avx {
    use std::arch::x86_64::*;

    /// `c[rows, n] += a[rows, k0..k1] * b[k0..k1, n]`; `a` holds whole rows of length `k`.
    ///
    /// # Safety
    /// The CPU must have AVX2 and FMA.
    #[allow(clippy::too_many_arguments)]
    #[target_feature(enable = "avx2,fma")]
    pub unsafe fn panel(a: &[f32], b: &[f32], c: &mut [f32], rows: usize, k: usize, n: usize, k0: usize, k1: usize) {
        assert!(a.len() >= rows * k && b.len() >= k1 * n && c.len() >= rows * n && k1 <= k && k0 <= k1);
        let mut i = 0;
        while i + 4 <= rows {
            block::<4>(a, b, c, i, k, n, k0, k1);
            i += 4;
        }
        while i < rows {
            block::<1>(a, b, c, i, k, n, k0, k1);
            i += 1;
        }
    }

    /// Rows `i .. i + MR` of the panel (the bounds were checked by `panel`).
    #[allow(clippy::too_many_arguments, clippy::needless_range_loop)]
    #[target_feature(enable = "avx2,fma")]
    fn block<const MR: usize>(a: &[f32], b: &[f32], c: &mut [f32], i: usize, k: usize, n: usize, k0: usize, k1: usize) {
        let (ap, bp, cp) = (a.as_ptr(), b.as_ptr(), c.as_mut_ptr());
        let mut j = 0;
        while j + 16 <= n {
            // SAFETY: rows i..i+MR < rows, columns j..j+16 <= n, p < k1: inside the checked slices.
            unsafe {
                let mut acc = [[_mm256_setzero_ps(); 2]; MR];
                for r in 0..MR {
                    acc[r][0] = _mm256_loadu_ps(cp.add((i + r) * n + j));
                    acc[r][1] = _mm256_loadu_ps(cp.add((i + r) * n + j + 8));
                }
                for p in k0..k1 {
                    let b0 = _mm256_loadu_ps(bp.add(p * n + j));
                    let b1 = _mm256_loadu_ps(bp.add(p * n + j + 8));
                    for r in 0..MR {
                        let av = _mm256_set1_ps(*ap.add((i + r) * k + p));
                        acc[r][0] = _mm256_fmadd_ps(av, b0, acc[r][0]);
                        acc[r][1] = _mm256_fmadd_ps(av, b1, acc[r][1]);
                    }
                }
                for r in 0..MR {
                    _mm256_storeu_ps(cp.add((i + r) * n + j), acc[r][0]);
                    _mm256_storeu_ps(cp.add((i + r) * n + j + 8), acc[r][1]);
                }
            }
            j += 16;
        }
        while j + 8 <= n {
            // SAFETY: as above, with 8 columns.
            unsafe {
                let mut acc = [_mm256_setzero_ps(); MR];
                for r in 0..MR {
                    acc[r] = _mm256_loadu_ps(cp.add((i + r) * n + j));
                }
                for p in k0..k1 {
                    let b0 = _mm256_loadu_ps(bp.add(p * n + j));
                    for r in 0..MR {
                        acc[r] = _mm256_fmadd_ps(_mm256_set1_ps(*ap.add((i + r) * k + p)), b0, acc[r]);
                    }
                }
                for r in 0..MR {
                    _mm256_storeu_ps(cp.add((i + r) * n + j), acc[r]);
                }
            }
            j += 8;
        }
        for jj in j..n {
            for r in 0..MR {
                let mut s = c[(i + r) * n + jj];
                for p in k0..k1 {
                    s = a[(i + r) * k + p].mul_add(b[p * n + jj], s);
                }
                c[(i + r) * n + jj] = s;
            }
        }
    }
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
        // rows not a multiple of 4, k over one cache block, columns 16 + 16 + 8 + 5
        for &(m, k, n) in &[(37usize, 513usize, 45usize), (3, 7, 9), (1, 1, 1), (5, 2, 24)] {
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
    fn threaded_product_matches_naive() {
        let (m, k, n) = (197, 300, 161);
        let a: Vec<f32> = (0..m * k).map(|i| ((i * 7 % 13) as f32 - 6.0) * 0.1).collect();
        let b: Vec<f32> = (0..k * n).map(|i| ((i * 5 % 11) as f32 - 5.0) * 0.1).collect();
        let c = matmul_cpu(&a, &b, m, k, n);
        let r = naive(&a, &b, m, k, n);
        for (x, y) in c.iter().zip(&r) {
            assert!((x - y).abs() < 1e-3, "{x} vs {y}");
        }
    }
}
