//! Single-precision matrix products on the CPU, organised the way GotoBLAS and
//! BLIS do it: blocks of `A` and `B` are copied ("packed") into contiguous
//! panels sized for the caches, and a small kernel keeps an `MR x NR` block of
//! `C` in registers while it walks a panel of `k`.
//!
//! Transposed operands are read through strides while they are packed, so a
//! transpose is never materialized. Threads each own a rectangle of `C` and
//! run the whole blocked loop on it with their own packing buffers: one
//! parallel region per product, no barriers inside.

use std::cell::RefCell;

use rayon::prelude::*;

/// Rows and columns of the register block (6 x 16 floats: 12 AVX registers of
/// accumulators, 2 for a row of `B`, 1 for a broadcast of `A`).
pub const MR: usize = 6;
pub const NR: usize = 16;
/// Depth of a packed panel: a 16-wide panel of `B` (16 KB) stays in L1.
const KC: usize = 256;
/// Rows of `A` packed at a time (MC x KC floats, 144 KB, stay in L2).
const MC: usize = 144;
/// Columns of `B` packed at a time.
const NC: usize = 1024;
/// Multiply-adds below which a product is not worth another thread.
const WORK_PER_THREAD: usize = 1 << 20;

/// A matrix read through strides: element `(i, j)` is `data[i * rs + j * cs]`.
#[derive(Clone, Copy)]
pub struct View<'a> {
    data: &'a [f32],
    rs: usize,
    cs: usize,
}

impl<'a> View<'a> {
    /// The row-major `rows x cols` matrix in `data`, or with `t` the transpose
    /// of the row-major `cols x rows` matrix in `data`.
    pub fn new(data: &'a [f32], rows: usize, cols: usize, t: bool) -> View<'a> {
        if t { View { data, rs: 1, cs: rows } } else { View { data, rs: cols, cs: 1 } }
    }

    /// Element `(i, j)` at `data[i * rs + j * cs]`.
    pub fn strided(data: &'a [f32], rs: usize, cs: usize) -> View<'a> {
        View { data, rs, cs }
    }

    /// The same view starting `off` values further into the data.
    fn shift(self, off: usize) -> View<'a> {
        View { data: &self.data[off.min(self.data.len())..], ..self }
    }

    /// Whether every element of a `rows x cols` matrix is inside the data.
    fn covers(&self, rows: usize, cols: usize) -> bool {
        rows == 0 || cols == 0 || (rows - 1) * self.rs + (cols - 1) * self.cs < self.data.len()
    }
}

/// The C matrix shared by the threads, each writing its own rectangle.
#[derive(Clone, Copy)]
struct Out(*mut f32);
// SAFETY: threads write disjoint rectangles of C (see `gemm`).
unsafe impl Send for Out {}
unsafe impl Sync for Out {}

/// The register kernel: `C[0..MR, 0..NR] (+)= A panel * B panel` over `kc`
/// steps, storing when `first`, adding otherwise.
type Kernel = unsafe fn(kc: usize, a: *const f32, b: *const f32, c: *mut f32, ldc: usize, first: bool);

fn kernel() -> Kernel {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma") {
        return avx::kernel;
    }
    kernel_portable
}

/// How many threads a product of `m x k x n` is worth.
pub fn threads_for(m: usize, k: usize, n: usize) -> usize {
    let work = m.saturating_mul(k).saturating_mul(n);
    (work / WORK_PER_THREAD).clamp(1, rayon::current_num_threads())
}

/// `C[m, n] = A[m, k] * B[k, n]` with `C` row-major (`c.len() >= m * n`), on
/// up to `threads` threads.
pub fn gemm(m: usize, k: usize, n: usize, a: View, b: View, c: &mut [f32], threads: usize) {
    gemm_into(m, k, n, a, b, c, threads, false);
}

/// [`gemm`] that adds the product to `C` when `accumulate` is set.
#[allow(clippy::too_many_arguments)]
pub fn gemm_into(m: usize, k: usize, n: usize, a: View, b: View, c: &mut [f32], threads: usize, accumulate: bool) {
    gemm_ld(m, k, n, a, b, c, n, threads, accumulate);
}

/// [`gemm_into`] with `C`'s rows `ldc` values apart (`ldc >= n`): a block of
/// columns of a wider matrix.
#[allow(clippy::too_many_arguments)]
pub fn gemm_ld(m: usize, k: usize, n: usize, a: View, b: View, c: &mut [f32], ldc: usize, threads: usize, accumulate: bool) {
    if m == 0 || n == 0 {
        return;
    }
    assert!(ldc >= n && c.len() >= (m - 1) * ldc + n && a.covers(m, k) && b.covers(k, n), "gemm operands are smaller than {m}x{k}x{n}");
    if k == 0 {
        if !accumulate {
            c.chunks_mut(ldc).take(m).for_each(|row| row[..n].fill(0.0));
        }
        return;
    }
    let kern = kernel();
    let out = Out(c.as_mut_ptr());
    let t = threads.min(threads_for(m, k, n)).max(1);
    if t == 1 {
        // SAFETY: the operands cover m x k and k x n (checked above) and C holds m rows of ldc.
        unsafe { block(a, b, out, ldc, (0, m), (0, n), k, kern, accumulate) };
        return;
    }
    let (mp, np) = (m.div_ceil(MR), n.div_ceil(NR));
    let (tm, tn) = grid(mp, np, t);
    let part = |panels: usize, parts: usize, i: usize, unit: usize, max: usize| {
        ((i * panels / parts * unit).min(max), ((i + 1) * panels / parts * unit).min(max))
    };
    (0..tm * tn).into_par_iter().for_each(|id| {
        let rows = part(mp, tm, id / tn, MR, m);
        let cols = part(np, tn, id % tn, NR, n);
        if rows.0 < rows.1 && cols.0 < cols.1 {
            // SAFETY: as above; the rectangles of the tm x tn grid do not overlap.
            unsafe { block(a, b, out, ldc, rows, cols, k, kern, accumulate) };
        }
    });
}

/// `nb` products of the same shape, the `i`-th reading `A` from `i * sa` and `B`
/// from `i * sb` values into their data (a stride of 0 repeats one matrix), and
/// writing `C[i]` at `i * m * n`.
#[allow(clippy::too_many_arguments)]
pub fn gemm_batched(nb: usize, m: usize, k: usize, n: usize, a: View, sa: usize, b: View, sb: usize, c: &mut [f32]) {
    let mn = m * n;
    assert!(c.len() >= nb * mn, "gemm_batched output is too small");
    if nb == 0 || mn == 0 {
        return;
    }
    if nb == 1 {
        gemm(m, k, n, a, b, &mut c[..mn], usize::MAX);
        return;
    }
    let threads = rayon::current_num_threads();
    if nb >= threads || threads_for(m, k, n) == 1 {
        c[..nb * mn].par_chunks_mut(mn).enumerate().for_each(|(i, ci)| gemm(m, k, n, a.shift(i * sa), b.shift(i * sb), ci, 1));
    } else {
        for (i, ci) in c[..nb * mn].chunks_mut(mn).enumerate() {
            gemm(m, k, n, a.shift(i * sa), b.shift(i * sb), ci, usize::MAX);
        }
    }
}

/// The split of `t` threads into a `tm x tn` grid over `mp` row panels and `np`
/// column panels that makes the busiest thread's work (its multiply-adds plus
/// the packing of its rows and columns) smallest.
fn grid(mp: usize, np: usize, t: usize) -> (usize, usize) {
    let mut best = (1, 1, usize::MAX);
    for tm in 1..=t.min(mp) {
        let tn = (t / tm).min(np).max(1);
        let rows = mp.div_ceil(tm) * MR;
        let cols = np.div_ceil(tn) * NR;
        // packing a value costs about as much as 16 multiply-adds
        let cost = rows * cols + 16 * (rows + cols);
        if cost < best.2 {
            best = (tm, tn, cost);
        }
    }
    (best.0, best.1)
}

/// A float buffer whose start is aligned to a cache line.
#[derive(Default)]
struct Aligned {
    buf: Vec<f32>,
}

impl Aligned {
    fn get(&mut self, len: usize) -> &mut [f32] {
        if self.buf.len() < len + 16 {
            self.buf = vec![0.0; len + 16];
        }
        let off = self.buf.as_ptr().align_offset(64).min(16);
        &mut self.buf[off..off + len]
    }
}

thread_local! {
    /// Each thread's packing buffers, kept between products.
    static PACK: RefCell<(Aligned, Aligned)> = RefCell::new((Aligned::default(), Aligned::default()));
}

/// The blocked product for rows `r0..r1` and columns `c0..c1` of `C`.
///
/// # Safety
/// `a` covers m x k and `b` covers k x n for the m, n the ranges lie in, `c`
/// points at a row-major matrix with `ldc` columns holding those ranges, and no
/// other thread touches that rectangle meanwhile.
#[allow(clippy::too_many_arguments)]
unsafe fn block(a: View, b: View, c: Out, ldc: usize, (r0, r1): (usize, usize), (c0, c1): (usize, usize), k: usize, kern: Kernel, acc: bool) {
    let run = |ab: &mut [f32], bb: &mut [f32]| {
        for jc in (c0..c1).step_by(NC) {
            let nc = NC.min(c1 - jc);
            for pc in (0..k).step_by(KC) {
                let kc = KC.min(k - pc);
                let first = pc == 0 && !acc;
                pack_b(b, pc, kc, jc, nc, bb);
                for ic in (r0..r1).step_by(MC) {
                    let mc = MC.min(r1 - ic);
                    pack_a(a, ic, mc, pc, kc, ab);
                    for jr in (0..nc).step_by(NR) {
                        let nr = NR.min(nc - jr);
                        let bp = bb[jr * kc..].as_ptr();
                        for ir in (0..mc).step_by(MR) {
                            let mr = MR.min(mc - ir);
                            let ap = ab[ir * kc..].as_ptr();
                            // SAFETY: the tile (ic + ir, jc + jr) of mr x nr lies in this thread's
                            // rectangle; the panels hold kc steps of MR and NR values.
                            unsafe {
                                let cp = c.0.add((ic + ir) * ldc + jc + jr);
                                if mr == MR && nr == NR {
                                    kern(kc, ap, bp, cp, ldc, first);
                                } else {
                                    let mut tile = [0.0f32; MR * NR];
                                    kern(kc, ap, bp, tile.as_mut_ptr(), NR, true);
                                    for r in 0..mr {
                                        let row = cp.add(r * ldc);
                                        for j in 0..nr {
                                            let v = tile[r * NR + j];
                                            *row.add(j) = if first { v } else { *row.add(j) + v };
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    let (ka, kb) = (MC * KC, KC * NC.min((c1 - c0).div_ceil(NR) * NR));
    PACK.with(|p| match p.try_borrow_mut() {
        Ok(mut p) => {
            let (pa, pb) = &mut *p;
            run(pa.get(ka), pb.get(kb));
        }
        // only if a product runs inside another on this thread
        Err(_) => run(&mut vec![0.0; ka], &mut vec![0.0; kb]),
    });
}

/// Packs rows `i0 .. i0 + mc`, columns `p0 .. p0 + kc` of `a` into panels of MR
/// rows, each stored column by column (`MR` values per step), zero-padded.
fn pack_a(a: View, i0: usize, mc: usize, p0: usize, kc: usize, dst: &mut [f32]) {
    for (ir, panel) in (0..mc).step_by(MR).zip(dst.chunks_mut(MR * kc)) {
        let mr = MR.min(mc - ir);
        let base = (i0 + ir) * a.rs + p0 * a.cs;
        if a.rs == 1 {
            // transposed: the MR values of a step are next to each other
            for p in 0..kc {
                let s = &a.data[base + p * a.cs..][..mr];
                let d = &mut panel[p * MR..p * MR + MR];
                d[..mr].copy_from_slice(s);
                d[mr..].fill(0.0);
            }
        } else {
            for r in 0..MR {
                if r < mr {
                    let row = &a.data[base + r * a.rs..];
                    for p in 0..kc {
                        panel[p * MR + r] = row[p * a.cs];
                    }
                } else {
                    for p in 0..kc {
                        panel[p * MR + r] = 0.0;
                    }
                }
            }
        }
    }
}

/// Packs rows `p0 .. p0 + kc`, columns `j0 .. j0 + nc` of `b` into panels of NR
/// columns, each stored row by row (`NR` values per step), zero-padded.
fn pack_b(b: View, p0: usize, kc: usize, j0: usize, nc: usize, dst: &mut [f32]) {
    for (jr, panel) in (0..nc).step_by(NR).zip(dst.chunks_mut(NR * kc)) {
        let nr = NR.min(nc - jr);
        let base = p0 * b.rs + (j0 + jr) * b.cs;
        if b.cs == 1 {
            for p in 0..kc {
                let s = &b.data[base + p * b.rs..][..nr];
                let d = &mut panel[p * NR..p * NR + NR];
                d[..nr].copy_from_slice(s);
                d[nr..].fill(0.0);
            }
        } else {
            // transposed: each column is contiguous; write it down the panel
            for j in 0..NR {
                if j < nr {
                    let col = &b.data[base + j * b.cs..];
                    for p in 0..kc {
                        panel[p * NR + j] = col[p * b.rs];
                    }
                } else {
                    for p in 0..kc {
                        panel[p * NR + j] = 0.0;
                    }
                }
            }
        }
    }
}

/// The kernel for any CPU: plain loops the compiler vectorizes (NEON on ARM,
/// SSE on x86 without AVX2).
///
/// # Safety
/// `a` holds `kc * MR` values, `b` holds `kc * NR`, and `c` an MR x NR tile with row stride `ldc`.
unsafe fn kernel_portable(kc: usize, a: *const f32, b: *const f32, c: *mut f32, ldc: usize, first: bool) {
    // SAFETY: the caller's contract.
    let (a, b) = unsafe { (std::slice::from_raw_parts(a, kc * MR), std::slice::from_raw_parts(b, kc * NR)) };
    let mut acc = [[0.0f32; NR]; MR];
    for (ap, bp) in a.as_chunks::<MR>().0.iter().zip(b.as_chunks::<NR>().0) {
        for r in 0..MR {
            let av = ap[r];
            for j in 0..NR {
                acc[r][j] = madd(av, bp[j], acc[r][j]);
            }
        }
    }
    for (r, row) in acc.iter().enumerate() {
        // SAFETY: the caller's contract.
        let cr = unsafe { std::slice::from_raw_parts_mut(c.add(r * ldc), NR) };
        for (d, &v) in cr.iter_mut().zip(row) {
            *d = if first { v } else { *d + v };
        }
    }
}

/// `a * b + c`, fused where the CPU always has it (ARM), else a multiply and an
/// add (a fused call without hardware support would be a slow library call).
#[inline(always)]
fn madd(a: f32, b: f32, c: f32) -> f32 {
    #[cfg(target_arch = "aarch64")]
    {
        a.mul_add(b, c)
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        a * b + c
    }
}

#[cfg(target_arch = "x86_64")]
mod avx {
    use std::arch::x86_64::*;

    use super::{MR, NR};

    /// The AVX2 + FMA kernel: 6 rows x 16 columns of `C` in 12 registers.
    ///
    /// # Safety
    /// The CPU has AVX2 and FMA; `a` holds `kc * MR` values, `b` holds
    /// `kc * NR`, and `c` an MR x NR tile with row stride `ldc`.
    #[target_feature(enable = "avx2,fma")]
    pub unsafe fn kernel(kc: usize, a: *const f32, b: *const f32, c: *mut f32, ldc: usize, first: bool) {
        const _: () = assert!(MR == 6 && NR == 16);
        // SAFETY: the caller's contract bounds every pointer below.
        unsafe {
            let mut acc = [_mm256_setzero_ps(); 12];
            let (mut a, mut b) = (a, b);
            let mut p = 0;
            while p < kc {
                let b0 = _mm256_loadu_ps(b);
                let b1 = _mm256_loadu_ps(b.add(8));
                macro_rules! row {
                    ($r:expr) => {
                        let x = _mm256_broadcast_ss(&*a.add($r));
                        acc[2 * $r] = _mm256_fmadd_ps(x, b0, acc[2 * $r]);
                        acc[2 * $r + 1] = _mm256_fmadd_ps(x, b1, acc[2 * $r + 1]);
                    };
                }
                row!(0);
                row!(1);
                row!(2);
                row!(3);
                row!(4);
                row!(5);
                a = a.add(MR);
                b = b.add(NR);
                p += 1;
            }
            for r in 0..MR {
                let cr = c.add(r * ldc);
                let (lo, hi) = if first {
                    (acc[2 * r], acc[2 * r + 1])
                } else {
                    (_mm256_add_ps(_mm256_loadu_ps(cr), acc[2 * r]), _mm256_add_ps(_mm256_loadu_ps(cr.add(8)), acc[2 * r + 1]))
                };
                _mm256_storeu_ps(cr, lo);
                _mm256_storeu_ps(cr.add(8), hi);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naive(m: usize, k: usize, n: usize, a: View, b: View) -> Vec<f32> {
        let mut c = vec![0.0; m * n];
        for i in 0..m {
            for j in 0..n {
                c[i * n + j] = (0..k).map(|p| a.data[i * a.rs + p * a.cs] as f64 * b.data[p * b.rs + j * b.cs] as f64).sum::<f64>() as f32;
            }
        }
        c
    }

    fn vals(len: usize, seed: usize) -> Vec<f32> {
        (0..len).map(|i| (((i * 7 + seed) % 13) as f32 - 6.0) * 0.1).collect()
    }

    #[test]
    fn every_transpose_and_edge_matches_naive() {
        let shapes = [(1, 1, 1), (7, 3, 5), (6, 256, 16), (13, 300, 37), (37, 513, 45), (150, 70, 1030), (5, 2, 24)];
        for &(m, k, n) in &shapes {
            let (ad, bd) = (vals(m * k, 1), vals(k * n, 3));
            for ta in [false, true] {
                for tb in [false, true] {
                    let (a, b) = (View::new(&ad, m, k, ta), View::new(&bd, k, n, tb));
                    let want = naive(m, k, n, a, b);
                    for threads in [1, 4, 16] {
                        let mut c = vec![f32::NAN; m * n];
                        gemm(m, k, n, a, b, &mut c, threads);
                        for (x, y) in c.iter().zip(&want) {
                            assert!((x - y).abs() < 1e-3, "{m}x{k}x{n} ta {ta} tb {tb} threads {threads}: {x} vs {y}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn large_threaded_product_matches_naive() {
        let (m, k, n) = (200, 600, 300);
        let (ad, bd) = (vals(m * k, 2), vals(k * n, 5));
        let (a, b) = (View::new(&ad, m, k, false), View::new(&bd, k, n, true));
        let mut c = vec![0.0; m * n];
        gemm(m, k, n, a, b, &mut c, usize::MAX);
        for (x, y) in c.iter().zip(naive(m, k, n, a, b)) {
            assert!((x - y).abs() < 1e-2, "{x} vs {y}");
        }
    }

    #[test]
    fn batches_and_repeated_operands() {
        let (nb, m, k, n) = (5, 9, 20, 18);
        let (ad, bd) = (vals(nb * m * k, 1), vals(k * n, 4));
        let mut c = vec![0.0; nb * m * n];
        gemm_batched(nb, m, k, n, View::new(&ad, m, k, false), m * k, View::new(&bd, k, n, false), 0, &mut c);
        for i in 0..nb {
            let want = naive(m, k, n, View::new(&ad[i * m * k..], m, k, false), View::new(&bd, k, n, false));
            for (x, y) in c[i * m * n..(i + 1) * m * n].iter().zip(&want) {
                assert!((x - y).abs() < 1e-3);
            }
        }
    }
}
