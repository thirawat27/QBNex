//! Tensors on the GPU (wgpu compute shaders on Vulkan, DX12 or Metal).
//!
//! A [`crate::Tensor`] placed on the GPU keeps its values in a [`Buf`]; the
//! tensor operations, the autograd backward pass, the optimizers and the
//! losses run as kernels on those buffers without copying anything back. Work
//! is recorded and submitted in batches; only reading values on the CPU (a
//! loss's value, `Tensor_At`, saving) waits for the GPU. Buffers come from a
//! pool, so a training loop allocates nothing new after its first steps.
//!
//! [`matmul`] is the older entry point that `"auto"` uses for single large
//! products of CPU tensors: it uploads both sides, multiplies and reads the
//! result back.
//!
//! Without the `gpu` feature (and on wasm) there is no device: [`available`]
//! is false and nothing is ever placed here.

#[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
mod device;
#[cfg(not(all(feature = "gpu", not(target_arch = "wasm32"))))]
#[path = "stub.rs"]
mod device;
pub(crate) mod gemm;
pub mod kernels;
mod shaders;
#[cfg(test)]
mod tests;

pub use device::{Buf, adapter_name, available, empty_cache, flush, max_elems, memory_cached, memory_in_use, profile_take, synchronize};
pub(crate) use device::{VIEW_ALIGN, alloc as alloc_buf, copy as copy_buf, download, upload, upload_u32, view as view_buf};

/// Rows and columns of `C` one workgroup of the product kernel computes.
const TILE: usize = 64;

/// `C[m,n] = A[m,k] * B[k,n]`, row-major, on the GPU with a round trip; `None`
/// when it cannot run there (no GPU, too big, an empty matrix), and the caller
/// then uses the CPU.
pub fn matmul(a: &[f32], b: &[f32], m: usize, k: usize, n: usize) -> Option<Vec<f32>> {
    matmul_limited(a, b, m, k, n, usize::MAX)
}

/// [`matmul`] with buffers held to `cap` values, which lets the tests split a
/// small product into chunks the way a huge one would be.
fn matmul_limited(a: &[f32], b: &[f32], m: usize, k: usize, n: usize, cap: usize) -> Option<Vec<f32>> {
    if m == 0 || k == 0 || n == 0 || a.len() < m.checked_mul(k)? || b.len() < k.checked_mul(n)? || !available() {
        return None;
    }
    let rows = rows_per_chunk(m, k, n, max_elems().min(cap), 65535)?;
    let run = std::panic::AssertUnwindSafe(|| {
        let bb = upload(&b[..k * n]);
        let mut out = vec![0.0f32; m * n];
        for r0 in (0..m).step_by(rows) {
            let r = rows.min(m - r0);
            let ab = upload(&a[r0 * k..(r0 + r) * k]);
            let cb = kernels::matmul(&ab, &bb, 1, r, k, n, false, false, 0, 0);
            out[r0 * n..(r0 + r) * n].copy_from_slice(&download(&cb));
        }
        out
    });
    std::panic::catch_unwind(run).ok()
}

/// How many rows of `A` (and `C`) one dispatch takes so that its slice of
/// `A`, all of `B` and its slice of `C` each fit in a buffer of `max_elems`
/// values and its workgroups fit in a dispatch; `None` when `B` alone (or one
/// row) does not fit.
fn rows_per_chunk(m: usize, k: usize, n: usize, max_elems: usize, max_groups: usize) -> Option<usize> {
    if k.checked_mul(n)? > max_elems || n.div_ceil(TILE) > max_groups {
        return None;
    }
    let mut rows = (max_elems / k).min(max_elems / n).min(max_groups.saturating_mul(TILE));
    if rows < m && rows >= TILE {
        // whole tiles per chunk, so no workgroup of a middle chunk idles
        rows -= rows % TILE;
    }
    (rows > 0).then(|| rows.min(m))
}
