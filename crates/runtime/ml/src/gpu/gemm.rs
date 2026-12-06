//! Matrix products on the GPU: one register-blocked kernel, generated for a
//! few tile shapes and for each way the operands may be stored (transposed or
//! not), so the loads compile to straight-line code.
//!
//! A workgroup computes a `bm` x `bn` block of `C`; each thread holds `tm` x
//! `tn` sums in registers. Slices of `A` and `B` `bk` deep pass through
//! workgroup memory in two buffers: while the threads multiply out one slice
//! they already hold the next one's values from global memory, so one barrier
//! per slice is enough. The workgroup copies are swizzled (the vec4 column is
//! XORed with the row) so neither the stores nor the reads collide on banks,
//! whichever operand is transposed.
//!
//! Products with few output blocks but a long inner axis (a convolution's
//! weight gradient, a layer's weight gradient over many rows) split that axis
//! among several workgroups; the partial products are added up afterwards in
//! a fixed order, so the result does not depend on scheduling.

use std::fmt::Write as _;
use std::sync::{Arc, OnceLock};

use super::device::{Buf, Kernel, alloc, launch};
use super::kernels::{SUM, reduce};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tile {
    pub bm: usize,
    pub bn: usize,
    pub bk: usize,
    pub tm: usize,
    pub tn: usize,
}

impl Tile {
    fn threads(self) -> usize {
        (self.bm / self.tm) * (self.bn / self.tn)
    }
}

/// Large outputs: 256 threads, 8 x 8 sums each.
pub(crate) const LARGE: Tile = Tile { bm: 128, bn: 128, bk: 8, tm: 8, tn: 8 };
/// Medium outputs: 64 threads, 8 x 8 sums each.
pub(crate) const MEDIUM: Tile = Tile { bm: 64, bn: 64, bk: 8, tm: 8, tn: 8 };
/// Small or thin outputs: 64 threads, 4 x 4 sums each.
pub(crate) const SMALL: Tile = Tile { bm: 32, bn: 32, bk: 8, tm: 4, tn: 4 };
pub(crate) const TILES: [Tile; 3] = [LARGE, MEDIUM, SMALL];

/// The WGSL of `t` with `A` stored transposed when `ta`, `B` when `tb`.
///
/// params: M, K, N, A batch stride, B batch stride, first z, k per split, splits
fn source(t: Tile, ta: bool, tb: bool) -> String {
    let Tile { bm, bn, bk, tm, tn } = t;
    let threads = t.threads();
    let (tx_n, ty_n) = (bn / tn, bm / tm);
    let (bm4, bn4) = (bm / 4, bn / 4);
    let (sm, sn) = (tm / 4, tn / 4);
    let (la, lb) = (bm * bk / threads, bn * bk / threads);
    assert!(tm % 4 == 0 && tn % 4 == 0 && bm4 % 8 == 0 && bn4 % 8 == 0 && ty_n % 8 == 0 && tx_n % 8 == 0);
    assert!(bm * bk % threads == 0 && bn * bk % threads == 0 && threads % bk == 0 && threads % bm.min(threads) == 0);
    let mut s = String::new();
    let w = &mut s;
    let _ = writeln!(w, "@group(0) @binding(1) var<storage, read> a: array<f32>;");
    let _ = writeln!(w, "@group(0) @binding(2) var<storage, read> b: array<f32>;");
    let _ = writeln!(w, "@group(0) @binding(3) var<storage, read_write> c: array<f32>;");
    let _ = writeln!(w, "var<workgroup> sa: array<vec4<f32>, {}>;", 2 * bk * bm4);
    let _ = writeln!(w, "var<workgroup> sb: array<vec4<f32>, {}>;", 2 * bk * bn4);
    let _ = writeln!(w, "@compute @workgroup_size({threads})");
    let _ = writeln!(w, "fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_index) tid: u32) {{");
    let _ = writeln!(w, "  let m = pu(0u); let k = pu(1u); let n = pu(2u);");
    let _ = writeln!(w, "  let z = pu(5u) + wg.z; let splits = pu(7u);");
    let _ = writeln!(w, "  let zb = z / splits; let kbeg = (z % splits) * pu(6u); let kend = min(k, kbeg + pu(6u));");
    let _ = writeln!(w, "  let aoff = zb * pu(3u); let boff = zb * pu(4u);");
    let _ = writeln!(w, "  let row0 = wg.y * {bm}u; let col0 = wg.x * {bn}u;");
    let _ = writeln!(w, "  let tx = tid % {tx_n}u; let ty = tid / {tx_n}u;");
    // what each thread loads: element e = tid + q * threads of the slice
    for q in 0..la {
        let e = format!("(tid + {}u)", q * threads);
        let (am, ak) = if ta { (format!("{e} % {bm}u"), format!("{e} / {bm}u")) } else { (format!("{e} / {bk}u"), format!("{e} % {bk}u")) };
        let _ = writeln!(w, "  let am{q} = {am}; let ak{q} = {ak};");
        let _ = writeln!(w, "  let arow{q} = row0 + am{q} < m;");
        if ta {
            let _ = writeln!(w, "  let ag{q} = aoff + ak{q} * m + row0 + am{q};");
        } else {
            let _ = writeln!(w, "  let ag{q} = aoff + (row0 + am{q}) * k + ak{q};");
        }
        let _ = writeln!(w, "  let as{q} = ak{q} * {bm4}u + ((am{q} >> 2u) ^ (ak{q} & 7u)); let ac{q} = am{q} & 3u;");
    }
    for q in 0..lb {
        let e = format!("(tid + {}u)", q * threads);
        let (bn_, bk_) = if tb { (format!("{e} / {bk}u"), format!("{e} % {bk}u")) } else { (format!("{e} % {bn}u"), format!("{e} / {bn}u")) };
        let _ = writeln!(w, "  let bn{q} = {bn_}; let bk{q} = {bk_};");
        let _ = writeln!(w, "  let bcol{q} = col0 + bn{q} < n;");
        if tb {
            let _ = writeln!(w, "  let bg{q} = boff + (col0 + bn{q}) * k + bk{q};");
        } else {
            let _ = writeln!(w, "  let bg{q} = boff + bk{q} * n + col0 + bn{q};");
        }
        let _ = writeln!(w, "  let bs{q} = bk{q} * {bn4}u + ((bn{q} >> 2u) ^ (bk{q} & 7u)); let bc{q} = bn{q} & 3u;");
    }
    for r in 0..tm {
        for j in 0..sn {
            let _ = writeln!(w, "  var c{r}_{j} = vec4<f32>(0.0);");
        }
    }
    for q in 0..la {
        let _ = writeln!(w, "  var ra{q} = 0.0;");
    }
    for q in 0..lb {
        let _ = writeln!(w, "  var rb{q} = 0.0;");
    }
    // global -> registers for the slice starting at k0
    let fetch = |w: &mut String| {
        for q in 0..la {
            let off = if ta { "k0 * m" } else { "k0" };
            let _ = writeln!(w, "    ra{q} = 0.0; if (arow{q} && k0 + ak{q} < kend) {{ ra{q} = a[ag{q} + {off}]; }}");
        }
        for q in 0..lb {
            let off = if tb { "k0" } else { "k0 * n" };
            let _ = writeln!(w, "    rb{q} = 0.0; if (bcol{q} && k0 + bk{q} < kend) {{ rb{q} = b[bg{q} + {off}]; }}");
        }
    };
    // registers -> workgroup buffer `buf`
    let stash = |w: &mut String, buf: &str| {
        for q in 0..la {
            let _ = writeln!(w, "    sa[{buf} * {}u + as{q}][ac{q}] = ra{q};", bk * bm4);
        }
        for q in 0..lb {
            let _ = writeln!(w, "    sb[{buf} * {}u + bs{q}][bc{q}] = rb{q};", bk * bn4);
        }
    };
    let _ = writeln!(w, "  {{");
    let _ = writeln!(w, "    let k0 = kbeg;");
    fetch(w);
    stash(w, "0u");
    let _ = writeln!(w, "  }}");
    let _ = writeln!(w, "  workgroupBarrier();");
    let _ = writeln!(w, "  var cur = 0u;");
    let _ = writeln!(w, "  for (var kt = kbeg; kt < kend; kt += {bk}u) {{");
    let _ = writeln!(w, "    let k0 = kt + {bk}u;");
    fetch(w);
    let _ = writeln!(w, "    let pa = cur * {}u; let pb = cur * {}u;", bk * bm4, bk * bn4);
    for kk in 0..bk {
        let f = kk & 7;
        let _ = writeln!(w, "    {{");
        let _ = writeln!(w, "      let ya = ty ^ {f}u; let xb = tx ^ {f}u;");
        for i in 0..sm {
            let _ = writeln!(w, "      let a{i} = sa[pa + {}u + ya];", kk * bm4 + i * ty_n);
        }
        for j in 0..sn {
            let _ = writeln!(w, "      let b{j} = sb[pb + {}u + xb];", kk * bn4 + j * tx_n);
        }
        for r in 0..tm {
            let comp = ["x", "y", "z", "w"][r % 4];
            for j in 0..sn {
                let _ = writeln!(w, "      c{r}_{j} = fma(vec4<f32>(a{}.{comp}), b{j}, c{r}_{j});", r / 4);
            }
        }
        let _ = writeln!(w, "    }}");
    }
    stash(w, "(cur ^ 1u)");
    let _ = writeln!(w, "    workgroupBarrier();");
    let _ = writeln!(w, "    cur = cur ^ 1u;");
    let _ = writeln!(w, "  }}");
    // write the block (the output of split s is its own [M, N] slab)
    let _ = writeln!(w, "  let cbase = z * m * n;");
    for r in 0..tm {
        let row = format!("row0 + {}u + ty * 4u", (r / 4) * ty_n * 4 + r % 4);
        let _ = writeln!(w, "  {{ let row = {row};");
        let _ = writeln!(w, "    if (row < m) {{");
        for j in 0..sn {
            let _ = writeln!(w, "      {{ let col = col0 + {}u + tx * 4u; let p = cbase + row * n + col;", j * tx_n * 4);
            for (q, comp) in ["x", "y", "z", "w"].iter().enumerate() {
                let _ = writeln!(w, "        if (col + {q}u < n) {{ c[p + {q}u] = c{r}_{j}.{comp}; }}");
            }
            let _ = writeln!(w, "      }}");
        }
        let _ = writeln!(w, "    }}");
        let _ = writeln!(w, "  }}");
    }
    let _ = writeln!(w, "}}");
    s
}

/// The kernel of `t` for the operand layout (`ta`, `tb`), generated once.
fn kernel(t: Tile, ta: bool, tb: bool) -> &'static Kernel {
    static KERNELS: OnceLock<Vec<Kernel>> = OnceLock::new();
    let all = KERNELS.get_or_init(|| {
        let mut v = Vec::new();
        for t in TILES {
            for (ta, tb) in [(false, false), (false, true), (true, false), (true, true)] {
                let name: &'static str = Box::leak(format!("gemm{}x{}{}{}", t.bm, t.bn, if ta { "t" } else { "n" }, if tb { "t" } else { "n" }).into_boxed_str());
                let src: &'static str = Box::leak(source(t, ta, tb).into_boxed_str());
                v.push(Kernel { name, src });
            }
        }
        v
    });
    let i = TILES.iter().position(|&x| x == t).expect("a known tile");
    &all[i * 4 + usize::from(ta) * 2 + usize::from(tb)]
}

/// Threads that keep the GPU busy; fewer leave units idle (a laptop part has
/// around 20 multiprocessors of 1536 threads, a large desktop one 100+).
const BUSY_THREADS: usize = 32 * 1024;

/// The tile and the number of splits of the inner axis for a product.
/// Measured on a laptop RTX 4050: the large tile pays only with several
/// waves of blocks, the medium one is as fast elsewhere, and splitting the
/// inner axis pays only when it is long and the output gives few blocks
/// (the partial sums cost a write and a read of their own).
pub(crate) fn plan(batch: usize, m: usize, k: usize, n: usize) -> (Tile, usize) {
    if let Some(p) = forced() {
        return p;
    }
    let blocks = |t: Tile| batch * m.div_ceil(t.bm) * n.div_ceil(t.bn);
    let tile = if m >= 128 && n >= 128 && blocks(LARGE) >= 160 {
        LARGE
    } else if m >= 48 && n >= 48 {
        MEDIUM
    } else {
        SMALL
    };
    let have = blocks(tile) * tile.threads();
    let splits = if have < BUSY_THREADS / 4 && k >= 2048 { BUSY_THREADS.div_ceil(have).min(k / 256).clamp(1, 64) } else { 1 };
    (tile, splits)
}

/// `QBNEX_ML_GEMM=<bm>,<splits>` fixes the tile and the splits (for tuning).
fn forced() -> Option<(Tile, usize)> {
    static F: OnceLock<Option<(Tile, usize)>> = OnceLock::new();
    *F.get_or_init(|| {
        let v = std::env::var("QBNEX_ML_GEMM").ok()?;
        let mut it = v.split(',').map(|s| s.trim().parse::<usize>().ok());
        let bm = it.next()??;
        let splits = it.next().flatten().unwrap_or(1).max(1);
        TILES.iter().find(|t| t.bm == bm).map(|&t| (t, splits))
    })
}

/// `batch` products `op(A) op(B)` of `m` x `k` by `k` x `n`, with the tile
/// and splits given; `sa`, `sb` are the batch strides (0: one matrix for all).
#[allow(clippy::too_many_arguments)]
pub(crate) fn matmul_with(a: &Buf, b: &Buf, batch: usize, m: usize, k: usize, n: usize, ta: bool, tb: bool, sa: usize, sb: usize, tile: Tile, splits: usize) -> Arc<Buf> {
    let splits = splits.clamp(1, k.max(1));
    // whole slices per split
    let chunk = k.div_ceil(splits).div_ceil(tile.bk) * tile.bk;
    let splits = k.div_ceil(chunk.max(1)).max(1);
    let out = alloc(batch * splits * m * n);
    let kern = kernel(tile, ta, tb);
    let (gx, gy) = (n.div_ceil(tile.bn) as u32, m.div_ceil(tile.bm) as u32);
    let total = batch * splits;
    let step = (65535 / splits) * splits;
    let mut z0 = 0;
    while z0 < total {
        let z = (total - z0).min(step);
        let p = [m as u32, k as u32, n as u32, sa as u32, sb as u32, z0 as u32, chunk as u32, splits as u32];
        launch(kern, &p, &[a, b, &out], [gx, gy, z as u32]);
        z0 += z;
    }
    if splits == 1 { out } else { reduce(&out, batch, splits, m * n, SUM, 1.0) }
}

/// [`matmul_with`] with the tile and splits [`plan`] picks.
#[allow(clippy::too_many_arguments)]
pub fn matmul(a: &Buf, b: &Buf, batch: usize, m: usize, k: usize, n: usize, ta: bool, tb: bool, sa: usize, sb: usize) -> Arc<Buf> {
    let (tile, splits) = plan(batch, m, k, n);
    matmul_with(a, b, batch, m, k, n, ta, tb, sa, sb, tile, splits)
}
