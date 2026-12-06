//! Matrix products on the GPU: one register-blocked kernel, generated for a
//! few tile shapes and for each way the operands are read, so the loads
//! compile to straight-line code.
//!
//! A workgroup computes a `bm` x `bn` block of `C`; each thread holds `tm` x
//! `tn` sums in registers. Slices of `A` and `B` `bk` deep pass through
//! workgroup memory in two buffers: while the threads multiply out one slice
//! they already hold the next one's values from global memory, so one barrier
//! per slice is enough. The workgroup copies are swizzled (the vec4 column is
//! XORed with the row) so neither the stores nor the reads collide on banks,
//! whichever operand is transposed.
//!
//! Convolutions use the same kernel with operands that are never stored: the
//! image patches (im2col) are read straight from the image through a small
//! table of offsets, for the forward product and the weight gradient, and the
//! forward product writes its output in the (N, C, H, W) layout.
//!
//! Products with few output blocks but a long inner axis (a convolution's
//! weight gradient, a layer's weight gradient over many rows) split that axis
//! among several workgroups; the partial products are added up afterwards in
//! a fixed order, so the result does not depend on scheduling.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, OnceLock};

use super::device::{Buf, Kernel, alloc, launch, upload_u32};
use super::kernels::{SUM, binary, reduce};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
#[cfg(test)]
pub(crate) const TILES: [Tile; 3] = [LARGE, MEDIUM, SMALL];

/// How the kernel reads its operands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Mode {
    /// Stored matrices; `A`, `B` stored transposed when set.
    Plain(bool, bool),
    /// A convolution per image: `A` the weights [O, C*kh*kw], `B` the image's
    /// patches [C*kh*kw, OH*OW].
    ConvFwd,
    /// A convolution's weight gradient: `A` the output gradient as [O, N*OH*OW]
    /// (read across the images), `B` the patches as [N*OH*OW, C*kh*kw].
    ConvWgrad,
}

/// What is added to each output.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Bias {
    None,
    /// One value per column (a linear layer).
    Cols,
    /// One value per row (a convolution's output channels).
    Rows,
}

/// The WGSL of tile `t` reading its operands as `mode`, adding `bias`.
///
/// params: M, K, N, A batch stride, B batch stride, first z, k per split,
/// splits; for convolutions also C, H, W, OW, stride, pad (rows), pad
/// (columns), OH*OW, O*OH*OW, C*H*W. Bindings: a, b, c, the patch table
/// (convolutions: per patch row, its offset in the image and (i << 16 | j)),
/// the bias.
fn source(t: Tile, mode: Mode, bias: Bias, scalar: bool) -> String {
    let Tile { bm, bn, bk, tm, tn } = t;
    // component `c` of vec4 `i` of workgroup array `arr` gets `v`
    let put = |arr: &str, i: &str, c: &str, v: &str| if scalar { format!("{arr}[({i}) * 4u + {c}] = {v};") } else { format!("{arr}[{i}][{c}] = {v};") };
    // vec4 `i` of workgroup array `arr`
    let get = |arr: &str, i: String| if scalar { format!("{arr}4({i})") } else { format!("{arr}[{i}]") };
    let threads = t.threads();
    let (tx_n, ty_n) = (bn / tn, bm / tm);
    let (bm4, bn4) = (bm / 4, bn / 4);
    let (sm, sn) = (tm / 4, tn / 4);
    let (la, lb) = (bm * bk / threads, bn * bk / threads);
    assert!(tm % 4 == 0 && tn % 4 == 0 && bm4 % 8 == 0 && bn4 % 8 == 0 && ty_n % 8 == 0 && tx_n % 8 == 0);
    assert!(bm * bk % threads == 0 && bn * bk % threads == 0 && threads.is_multiple_of(bk) && threads.is_multiple_of(bm.min(threads)) && threads.is_multiple_of(bn));
    let conv = matches!(mode, Mode::ConvFwd | Mode::ConvWgrad);
    let (ta, tb) = match mode {
        Mode::Plain(ta, tb) => (ta, tb),
        Mode::ConvFwd => (false, false),
        Mode::ConvWgrad => (false, true),
    };
    let mut s = String::new();
    let w = &mut s;
    let _ = writeln!(w, "@group(0) @binding(1) var<storage, read> a: array<f32>;");
    let _ = writeln!(w, "@group(0) @binding(2) var<storage, read> b: array<f32>;");
    let _ = writeln!(w, "@group(0) @binding(3) var<storage, read_write> c: array<f32>;");
    let mut next = 4;
    if conv {
        let _ = writeln!(w, "@group(0) @binding({next}) var<storage, read> tab: array<u32>;");
        next += 1;
    }
    if bias != Bias::None {
        let _ = writeln!(w, "@group(0) @binding({next}) var<storage, read> bias: array<f32>;");
    }
    // On Metal a store into one component of a vec4 in workgroup memory is a
    // read-modify-write of the whole vector, so four threads filling one vec4
    // at once undo each other's stores: there the slices are scalar arrays
    // read four values at a time (elsewhere that costs up to a quarter of the
    // speed of a convolution).
    if scalar {
        let _ = writeln!(w, "var<workgroup> sa: array<f32, {}>;", 8 * bk * bm4);
        let _ = writeln!(w, "var<workgroup> sb: array<f32, {}>;", 8 * bk * bn4);
        let _ = writeln!(w, "fn sa4(i: u32) -> vec4<f32> {{ let j = i * 4u; return vec4<f32>(sa[j], sa[j + 1u], sa[j + 2u], sa[j + 3u]); }}");
        let _ = writeln!(w, "fn sb4(i: u32) -> vec4<f32> {{ let j = i * 4u; return vec4<f32>(sb[j], sb[j + 1u], sb[j + 2u], sb[j + 3u]); }}");
    } else {
        let _ = writeln!(w, "var<workgroup> sa: array<vec4<f32>, {}>;", 2 * bk * bm4);
        let _ = writeln!(w, "var<workgroup> sb: array<vec4<f32>, {}>;", 2 * bk * bn4);
    }
    let _ = writeln!(w, "@compute @workgroup_size({threads})");
    let _ = writeln!(w, "fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_index) tid: u32) {{");
    let _ = writeln!(w, "  let m = pu(0u); let k = pu(1u); let n = pu(2u);");
    let _ = writeln!(w, "  let z = pu(5u) + wg.z; let splits = pu(7u);");
    let _ = writeln!(w, "  let zb = z / splits; let sp = z % splits; let kbeg = sp * pu(6u); let kend = min(k, kbeg + pu(6u));");
    // batch zb is (z1, z2) with z2 < bdiv: each operand starts at base + z1 * s1 + z2 * s2
    let _ = writeln!(w, "  let z1 = zb / pu(21u); let z2 = zb % pu(21u);");
    let _ = writeln!(w, "  let aoff = pu(26u) + z1 * pu(3u) + z2 * pu(22u); let boff = pu(27u) + z1 * pu(4u) + z2 * pu(23u);");
    let _ = writeln!(w, "  let lda = pu(18u); let ldb = pu(19u);");
    let _ = writeln!(w, "  let row0 = wg.y * {bm}u; let col0 = wg.x * {bn}u;");
    let _ = writeln!(w, "  let tx = tid % {tx_n}u; let ty = tid / {tx_n}u;");
    if conv {
        let _ = writeln!(w, "  let ch = i32(pu(9u)); let cw = i32(pu(10u)); let ow = pu(11u); let st = pu(12u);");
        let _ = writeln!(w, "  let ph = i32(pu(13u)); let pw = i32(pu(14u)); let pp = pu(15u);");
    }
    // what each thread loads: element e = tid + q * threads of the slice
    for q in 0..la {
        let e = format!("(tid + {}u)", q * threads);
        let (am, ak) = if ta { (format!("{e} % {bm}u"), format!("{e} / {bm}u")) } else { (format!("{e} / {bk}u"), format!("{e} % {bk}u")) };
        let _ = writeln!(w, "  let am{q} = {am}; let ak{q} = {ak};");
        let _ = writeln!(w, "  let arow{q} = row0 + am{q} < m;");
        match mode {
            Mode::Plain(true, _) => {
                let _ = writeln!(w, "  let ag{q} = aoff + ak{q} * lda + row0 + am{q};");
            }
            // the output gradient of image i at row o starts at i * O*OH*OW + o * OH*OW
            Mode::ConvWgrad => {
                let _ = writeln!(w, "  let ag{q} = (row0 + am{q}) * pp;");
            }
            _ => {
                let _ = writeln!(w, "  let ag{q} = aoff + (row0 + am{q}) * lda + ak{q};");
            }
        }
        let _ = writeln!(w, "  let as{q} = ak{q} * {bm4}u + ((am{q} >> 2u) ^ (ak{q} & 7u)); let ac{q} = am{q} & 3u;");
    }
    for q in 0..lb {
        let e = format!("(tid + {}u)", q * threads);
        let (bn_, bk_) = if tb { (format!("{e} / {bk}u"), format!("{e} % {bk}u")) } else { (format!("{e} % {bn}u"), format!("{e} / {bn}u")) };
        let _ = writeln!(w, "  let bn{q} = {bn_}; let bk{q} = {bk_};");
        let _ = writeln!(w, "  let bcol{q} = col0 + bn{q} < n;");
        match mode {
            Mode::Plain(_, true) => {
                let _ = writeln!(w, "  let bg{q} = boff + (col0 + bn{q}) * ldb + bk{q};");
            }
            Mode::Plain(_, false) => {
                let _ = writeln!(w, "  let bg{q} = boff + bk{q} * ldb + col0 + bn{q};");
            }
            Mode::ConvFwd => {}
            // the patch row this load keeps for the whole product
            Mode::ConvWgrad => {
                let _ = writeln!(w, "  var to{q} = 0u; var ti{q} = 0; var tj{q} = 0;");
                let _ = writeln!(w, "  if (bcol{q}) {{ let r = col0 + bn{q}; to{q} = tab[2u * r]; let ij = tab[2u * r + 1u]; ti{q} = i32(ij >> 16u); tj{q} = i32(ij & 0xffffu); }}");
            }
        }
        let _ = writeln!(w, "  let bs{q} = bk{q} * {bn4}u + ((bn{q} >> 2u) ^ (bk{q} & 7u)); let bc{q} = bn{q} & 3u;");
    }
    if mode == Mode::ConvFwd {
        // the output position this thread loads patches for (fixed: threads % bn == 0)
        let _ = writeln!(w, "  let pcol = col0 + tid % {bn}u; let pv = pcol < n;");
        let _ = writeln!(w, "  let oy = pcol / ow; let ox = pcol - oy * ow;");
        let _ = writeln!(w, "  let y0 = i32(oy * st) - ph; let x0 = i32(ox * st) - pw;");
        let _ = writeln!(w, "  let xbase = i32(boff) + y0 * cw + x0;");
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
    let mut fetch = String::new();
    {
        let w = &mut fetch;
        if mode == Mode::ConvWgrad {
            // every load of this thread is at the same step kk = (image, position)
            let _ = writeln!(w, "    let kk = k0 + ak0; let kv = kk < kend;");
            let _ = writeln!(w, "    let img = kk / pp; let pos = kk - img * pp;");
            let _ = writeln!(w, "    let ga = img * pu(16u) + pos;");
            let _ = writeln!(w, "    let oy = pos / ow; let ox = pos - oy * ow;");
            let _ = writeln!(w, "    let y0 = i32(oy * st) - ph; let x0 = i32(ox * st) - pw;");
            let _ = writeln!(w, "    let ximg = i32(img * pu(17u)) + y0 * cw + x0;");
        }
        for q in 0..la {
            let cond_idx = match mode {
                Mode::Plain(true, _) => (format!("k0 + ak{q} < kend"), format!("ag{q} + k0 * lda")),
                Mode::ConvWgrad => ("kv".to_string(), format!("ga + ag{q}")),
                _ => (format!("k0 + ak{q} < kend"), format!("ag{q} + k0")),
            };
            let _ = writeln!(w, "    ra{q} = 0.0; if (arow{q} && {}) {{ ra{q} = a[{}]; }}", cond_idx.0, cond_idx.1);
        }
        for q in 0..lb {
            match mode {
                Mode::Plain(_, tb) => {
                    let off = if tb { "k0" } else { "k0 * ldb" };
                    let _ = writeln!(w, "    rb{q} = 0.0; if (bcol{q} && k0 + bk{q} < kend) {{ rb{q} = b[bg{q} + {off}]; }}");
                }
                Mode::ConvFwd => {
                    let _ = writeln!(w, "    rb{q} = 0.0;");
                    let _ = writeln!(w, "    {{ let r = k0 + bk{q};");
                    let _ = writeln!(w, "      if (pv && r < kend) {{");
                    let _ = writeln!(w, "        let ij = tab[2u * r + 1u]; let iy = y0 + i32(ij >> 16u); let ix = x0 + i32(ij & 0xffffu);");
                    let _ = writeln!(w, "        if (iy >= 0 && iy < ch && ix >= 0 && ix < cw) {{ rb{q} = b[u32(xbase + i32(tab[2u * r]))]; }}");
                    let _ = writeln!(w, "      }}");
                    let _ = writeln!(w, "    }}");
                }
                Mode::ConvWgrad => {
                    let _ = writeln!(w, "    rb{q} = 0.0;");
                    let _ = writeln!(w, "    if (kv && bcol{q}) {{");
                    let _ = writeln!(w, "      let iy = y0 + ti{q}; let ix = x0 + tj{q};");
                    let _ = writeln!(w, "      if (iy >= 0 && iy < ch && ix >= 0 && ix < cw) {{ rb{q} = b[u32(ximg + i32(to{q}))]; }}");
                    let _ = writeln!(w, "    }}");
                }
            }
        }
    }
    // registers -> workgroup buffer `buf`
    let stash = |w: &mut String, buf: &str| {
        for q in 0..la {
            let _ = writeln!(w, "    {}", put("sa", &format!("{buf} * {}u + as{q}", bk * bm4), &format!("ac{q}"), &format!("ra{q}")));
        }
        for q in 0..lb {
            let _ = writeln!(w, "    {}", put("sb", &format!("{buf} * {}u + bs{q}", bk * bn4), &format!("bc{q}"), &format!("rb{q}")));
        }
    };
    let _ = writeln!(w, "  {{");
    let _ = writeln!(w, "    let k0 = kbeg;");
    w.push_str(&fetch);
    stash(w, "0u");
    let _ = writeln!(w, "  }}");
    let _ = writeln!(w, "  workgroupBarrier();");
    let _ = writeln!(w, "  var cur = 0u;");
    let _ = writeln!(w, "  for (var kt = kbeg; kt < kend; kt += {bk}u) {{");
    let _ = writeln!(w, "    let k0 = kt + {bk}u;");
    w.push_str(&fetch);
    let _ = writeln!(w, "    let pa = cur * {}u; let pb = cur * {}u;", bk * bm4, bk * bn4);
    for kk in 0..bk {
        let f = kk & 7;
        let _ = writeln!(w, "    {{");
        let _ = writeln!(w, "      let ya = ty ^ {f}u; let xb = tx ^ {f}u;");
        for i in 0..sm {
            let _ = writeln!(w, "      let a{i} = {};", get("sa", format!("pa + {}u + ya", kk * bm4 + i * ty_n)));
        }
        for j in 0..sn {
            let _ = writeln!(w, "      let b{j} = {};", get("sb", format!("pb + {}u + xb", kk * bn4 + j * tx_n)));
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
    // write the block (the output of split s is its own slab)
    let _ = writeln!(w, "  let cbase = pu(28u) + z1 * pu(24u) + z2 * pu(25u) + sp * pu(29u); let ldc = pu(20u);");
    for r in 0..tm {
        let row = format!("row0 + {}u + ty * 4u", (r / 4) * ty_n * 4 + r % 4);
        let _ = writeln!(w, "  {{ let row = {row};");
        let _ = writeln!(w, "    if (row < m) {{");
        if bias == Bias::Rows {
            let _ = writeln!(w, "      let bv = bias[row];");
        }
        for j in 0..sn {
            let _ = writeln!(w, "      {{ let col = col0 + {}u + tx * 4u; let p = cbase + row * ldc + col;", j * tx_n * 4);
            for (q, comp) in ["x", "y", "z", "w"].iter().enumerate() {
                let add = match bias {
                    Bias::None => String::new(),
                    Bias::Cols => format!(" + bias[col + {q}u]"),
                    Bias::Rows => " + bv".to_string(),
                };
                let _ = writeln!(w, "        if (col + {q}u < n) {{ c[p + {q}u] = c{r}_{j}.{comp}{add}; }}");
            }
            let _ = writeln!(w, "      }}");
        }
        let _ = writeln!(w, "    }}");
        let _ = writeln!(w, "  }}");
    }
    let _ = writeln!(w, "}}");
    s
}

/// The kernel for (`t`, `mode`, `bias`), generated on first use.
fn kernel(t: Tile, mode: Mode, bias: Bias) -> &'static Kernel {
    type Cache = HashMap<(Tile, Mode, Bias), &'static Kernel>;
    static KERNELS: OnceLock<Mutex<Cache>> = OnceLock::new();
    let mut all = KERNELS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    all.entry((t, mode, bias)).or_insert_with(|| {
        let m = match mode {
            Mode::Plain(ta, tb) => format!("{}{}", if ta { "t" } else { "n" }, if tb { "t" } else { "n" }),
            Mode::ConvFwd => "conv".into(),
            Mode::ConvWgrad => "convw".into(),
        };
        let b = match bias {
            Bias::None => "",
            Bias::Cols => "+bc",
            Bias::Rows => "+br",
        };
        let name: &'static str = Box::leak(format!("gemm{}x{}{m}{b}", t.bm, t.bn).into_boxed_str());
        let src: &'static str = Box::leak(source(t, mode, bias, super::device::on_metal()).into_boxed_str());
        Box::leak(Box::new(Kernel { name, src, trusted: true }))
    })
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

/// `QBNEX_ML_GEMM=<bm>,<bn>,<bk>,<tm>,<tn>,<splits>` fixes the tile and the
/// splits of every product (for tuning).
fn forced() -> Option<(Tile, usize)> {
    static F: OnceLock<Option<(Tile, usize)>> = OnceLock::new();
    *F.get_or_init(|| {
        let v: Vec<usize> = std::env::var("QBNEX_ML_GEMM").ok()?.split(',').map(|s| s.trim().parse().ok()).collect::<Option<_>>()?;
        let &[bm, bn, bk, tm, tn, splits] = v.as_slice() else { return None };
        Some((Tile { bm, bn, bk, tm, tn }, splits.max(1)))
    })
}

/// Where an operand (or the output) of each product of a batch lives: batch
/// `z` = (z1, z2) with z2 < `bdiv` starts at `base + z1 * s1 + z2 * s2`,
/// and its rows are `ld` apart (for a transposed operand, the rows of the
/// stored matrix).
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub base: usize,
    pub ld: usize,
    pub s1: usize,
    pub s2: usize,
}

impl Layout {
    /// Packed matrices of `rows` x `cols`, one after the other (`stride` 0: the same one for all).
    pub fn packed(cols: usize, stride: usize) -> Layout {
        Layout { base: 0, ld: cols, s1: stride, s2: 0 }
    }
}

/// One product: sizes, operand layouts and the extra words convolutions read.
struct Job<'a> {
    batch: usize,
    bdiv: usize,
    m: usize,
    k: usize,
    n: usize,
    la: Layout,
    lb: Layout,
    /// The output's layout, `None` for packed (and then the inner axis may be split).
    lc: Option<Layout>,
    mode: Mode,
    bias: Option<(&'a Buf, Bias)>,
    tab: Option<&'a Buf>,
    conv: [u32; 10],
}

impl Job<'_> {
    /// A product of packed matrices (or convolution operands).
    #[allow(clippy::too_many_arguments)]
    fn packed(batch: usize, m: usize, k: usize, n: usize, ta: bool, tb: bool, sa: usize, sb: usize, mode: Mode) -> Self {
        let la = Layout::packed(if ta { m } else { k }, sa);
        let lb = Layout::packed(if tb { k } else { n }, sb);
        Job { batch, bdiv: 1, m, k, n, la, lb, lc: None, mode, bias: None, tab: None, conv: [0; 10] }
    }
}

/// Runs `j` with the tile and splits given, into `out` when given. With
/// splits the bias is added after the partial sums are, so it counts once.
fn run(a: &Buf, b: &Buf, out: Option<&Buf>, j: &Job, tile: Tile, splits: usize) -> Option<Arc<Buf>> {
    let Job { batch, m, k, n, .. } = *j;
    let splits = if j.lc.is_some() { 1 } else { splits.clamp(1, k.max(1)) };
    // whole slices per split
    let chunk = k.div_ceil(splits).div_ceil(tile.bk) * tile.bk;
    let splits = k.div_ceil(chunk.max(1)).max(1);
    let fused = j.bias.filter(|_| splits == 1);
    let own = out.is_none().then(|| alloc(batch * splits * m * n));
    let dst: &Buf = out.or(own.as_deref()).expect("an output buffer");
    let lc = j.lc.unwrap_or(Layout { base: 0, ld: n, s1: splits * m * n, s2: 0 });
    let kern = kernel(tile, j.mode, fused.map_or(Bias::None, |f| f.1));
    let (gx, gy) = (n.div_ceil(tile.bn) as u32, m.div_ceil(tile.bm) as u32);
    let total = batch * splits;
    let step = (65535 / splits) * splits;
    let mut z0 = 0;
    while z0 < total {
        let z = (total - z0).min(step);
        let mut p = [0u32; 30];
        p[..8].copy_from_slice(&[m, k, n, j.la.s1, j.lb.s1, z0, chunk, splits].map(|v| v as u32));
        p[8..18].copy_from_slice(&j.conv);
        let words = [j.la.ld, j.lb.ld, lc.ld, j.bdiv.max(1), j.la.s2, j.lb.s2, lc.s1, lc.s2, j.la.base, j.lb.base, lc.base, m * n];
        p[18..].copy_from_slice(&words.map(|v| v as u32));
        let mut bufs: Vec<&Buf> = vec![a, b, dst];
        bufs.extend(j.tab);
        bufs.extend(fused.map(|f| f.0));
        launch(kern, &p, &bufs, [gx, gy, z as u32]);
        z0 += z;
    }
    if splits == 1 {
        return own;
    }
    let sum = reduce(own.as_deref().expect("a packed output"), batch, splits, m * n, SUM, 1.0);
    Some(match j.bias {
        Some((bv, kind)) => {
            let strides: [usize; 3] = if kind == Bias::Cols { [0, 0, 1] } else { [0, 1, 0] };
            binary(&sum, bv, batch * m * n, 0, 1.0, 3, Some((&[batch, m, n], &[m * n, n, 1], &strides)))
        }
        None => sum,
    })
}

/// `batch` products `op(A) op(B)` of `m` x `k` by `k` x `n`, with the tile
/// and splits given; `sa`, `sb` are the batch strides (0: one matrix for all).
#[allow(clippy::too_many_arguments)]
pub(crate) fn matmul_with(a: &Buf, b: &Buf, batch: usize, m: usize, k: usize, n: usize, ta: bool, tb: bool, sa: usize, sb: usize, tile: Tile, splits: usize) -> Arc<Buf> {
    let j = Job::packed(batch, m, k, n, ta, tb, sa, sb, Mode::Plain(ta, tb));
    run(a, b, None, &j, tile, splits).expect("a new output")
}

/// [`matmul_with`] with the tile and splits [`plan`] picks.
#[allow(clippy::too_many_arguments)]
pub fn matmul(a: &Buf, b: &Buf, batch: usize, m: usize, k: usize, n: usize, ta: bool, tb: bool, sa: usize, sb: usize) -> Arc<Buf> {
    let (tile, splits) = plan(batch, m, k, n);
    matmul_with(a, b, batch, m, k, n, ta, tb, sa, sb, tile, splits)
}

/// `A op(B) + bias` for `m` rows: a linear layer (`B` [n, k] when `tb`, else [k, n]).
pub fn matmul_bias(a: &Buf, b: &Buf, bias: &Buf, m: usize, k: usize, n: usize, tb: bool) -> Arc<Buf> {
    let (tile, splits) = plan(1, m, k, n);
    let mut j = Job::packed(1, m, k, n, false, tb, 0, 0, Mode::Plain(false, tb));
    j.bias = Some((bias, Bias::Cols));
    run(a, b, None, &j, tile, splits).expect("a new output")
}

/// `batch` products `op(A) op(B)` with operands and output laid out as
/// given (views into larger tensors, like attention's heads inside the
/// packed query, key and value rows), written into `out`. Batch `z` is
/// (z / `bdiv`, z % `bdiv`) for the layouts' two strides.
#[allow(clippy::too_many_arguments)]
pub fn matmul_into(a: (&Buf, Layout), b: (&Buf, Layout), out: (&Buf, Layout), batch: usize, bdiv: usize, m: usize, k: usize, n: usize, ta: bool, tb: bool) {
    let (tile, _) = plan(batch, m, k, n);
    let j = Job { batch, bdiv, m, k, n, la: a.1, lb: b.1, lc: Some(out.1), mode: Mode::Plain(ta, tb), bias: None, tab: None, conv: [0; 10] };
    run(a.0, b.0, Some(out.0), &j, tile, 1);
}
/// A convolution's sizes.
#[derive(Clone, Copy, Debug)]
pub struct Conv {
    pub n: usize,
    pub c: usize,
    pub h: usize,
    pub w: usize,
    pub o: usize,
    pub kh: usize,
    pub kw: usize,
    pub stride: usize,
    pub pad_h: usize,
    pub pad_w: usize,
    pub oh: usize,
    pub ow: usize,
}

impl Conv {
    fn words(&self) -> [u32; 10] {
        let d = self;
        [d.c, d.h, d.w, d.ow, d.stride, d.pad_h, d.pad_w, d.oh * d.ow, d.o * d.oh * d.ow, d.c * d.h * d.w].map(|v| v as u32)
    }

    /// Per patch row (ci, i, j): its offset in an image and (i << 16 | j).
    fn table(&self) -> Arc<Buf> {
        let mut t = Vec::with_capacity(2 * self.c * self.kh * self.kw);
        for ci in 0..self.c {
            for i in 0..self.kh {
                for j in 0..self.kw {
                    t.push((ci * self.h * self.w + i * self.w + j) as u32);
                    t.push(((i << 16) | j) as u32);
                }
            }
        }
        upload_u32(&t)
    }
}

/// The convolution of images `x` [N, C, H, W] with weights [O, C, kh, kw],
/// plus `bias` [O]: [N, O, OH, OW].
pub fn conv(x: &Buf, wt: &Buf, bias: Option<&Buf>, d: &Conv) -> Arc<Buf> {
    let (m, k, n) = (d.o, d.c * d.kh * d.kw, d.oh * d.ow);
    let tab = d.table();
    let (tile, splits) = plan(d.n, m, k, n);
    let mut j = Job::packed(d.n, m, k, n, false, false, 0, d.c * d.h * d.w, Mode::ConvFwd);
    j.bias = bias.map(|b| (b, Bias::Rows));
    j.tab = Some(&tab);
    j.conv = d.words();
    run(wt, x, None, &j, tile, splits).expect("a new output")
}

/// The weight gradient [O, C, kh, kw] of [`conv`] from the output gradient `g`.
pub fn conv_wgrad(g: &Buf, x: &Buf, d: &Conv) -> Arc<Buf> {
    let (m, k, n) = (d.o, d.n * d.oh * d.ow, d.c * d.kh * d.kw);
    let tab = d.table();
    let (tile, splits) = plan(1, m, k, n);
    let mut j = Job::packed(1, m, k, n, false, true, 0, 0, Mode::ConvWgrad);
    j.tab = Some(&tab);
    j.conv = d.words();
    run(g, x, None, &j, tile, splits).expect("a new output")
}
