//! The WGSL compute kernels. Every kernel gets the [`PRELUDE`] in front: the
//! parameter block (binding 0, 64 words read with `pu` / `pf`) and the math
//! the CPU path also uses, written so both sides agree (stable `tanh`,
//! `sigmoid` and `softplus`, `pow` of negative bases with whole exponents).
//!
//! Elementwise kernels loop with a stride of the whole grid, so a dispatch of
//! at most 65535 workgroups covers any size.

use super::device::Kernel;

#[cfg_attr(not(all(feature = "gpu", not(target_arch = "wasm32"))), allow(dead_code))]
pub const PRELUDE: &str = r"
struct Params { v: array<vec4<u32>, 16> }
@group(0) @binding(0) var<uniform> prm: Params;
fn pu(i: u32) -> u32 { return prm.v[i >> 2u][i & 3u]; }
fn pf(i: u32) -> f32 { return bitcast<f32>(pu(i)); }
// word 63 is always 0; adding it keeps these out of constant folding, which refuses infinities
fn inf() -> f32 { return bitcast<f32>(0x7f800000u + pu(63u)); }
fn nan() -> f32 { return bitcast<f32>(0x7fc00000u + pu(63u)); }
fn tanh_s(x: f32) -> f32 {
    let e = exp(-2.0 * abs(x));
    let t = (1.0 - e) / (1.0 + e);
    return select(-t, t, x >= 0.0);
}
fn sigm(x: f32) -> f32 {
    if (x >= 0.0) { return 1.0 / (1.0 + exp(-x)); }
    let e = exp(x);
    return e / (1.0 + e);
}
fn softplus_s(x: f32) -> f32 { return max(x, 0.0) + log(1.0 + exp(-abs(x))); }
fn pow_s(x: f32, p: f32) -> f32 {
    if (p == 0.0) { return 1.0; }
    if (x > 0.0) { return exp2(p * log2(x)); }
    if (x == 0.0) { return select(inf(), 0.0, p > 0.0); }
    if (fract(p) != 0.0) { return nan(); }
    let r = exp2(p * log2(-x));
    return select(r, -r, (i32(abs(p)) & 1) == 1);
}
const GELU_C: f32 = 0.7978846;
";

const GRID: &str = r"
@compute @workgroup_size(256)
fn main(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>) {
    let n = pu(0u);
    let stride = nw.x * 256u;
    for (var i = gid.x; i < n; i += stride) {
        body(i);
    }
}
";


macro_rules! grid_kernel {
    ($id:ident, $name:literal, $src:literal) => {
        pub static $id: Kernel = Kernel { name: $name, src: const_format_concat!($src, GRID), trusted: false };
    };
}

/// `concat!` only takes literals; this joins a literal and a `&str` constant at compile time.
macro_rules! const_format_concat {
    ($a:literal, $b:ident) => {{
        const A: &str = $a;
        const LEN: usize = A.len() + $b.len();
        const BYTES: [u8; LEN] = {
            let mut out = [0u8; LEN];
            let (a, b) = (A.as_bytes(), $b.as_bytes());
            let mut i = 0;
            while i < a.len() {
                out[i] = a[i];
                i += 1;
            }
            let mut j = 0;
            while j < b.len() {
                out[a.len() + j] = b[j];
                j += 1;
            }
            out
        };
        match std::str::from_utf8(&BYTES) {
            Ok(s) => s,
            Err(_) => panic!("kernel source is not UTF-8"),
        }
    }};
}

// params: n, op, a, b
grid_kernel!(UNARY, "unary", r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read_write> y: array<f32>;
fn f(op: u32, v: f32, a: f32, b: f32) -> f32 {
    switch op {
        case 0u: { return -v; }
        case 1u: { return exp(v); }
        case 2u: { return log(v); }
        case 3u: { return sqrt(v); }
        case 4u: { return abs(v); }
        case 5u: { return tanh_s(v); }
        case 6u: { return sigm(v); }
        case 7u: { return max(v, 0.0); }
        case 8u: { return select(a * v, v, v > 0.0); }
        case 9u: { return select(a * (exp(v) - 1.0), v, v > 0.0); }
        case 10u: { return 0.5 * v * (1.0 + tanh_s(GELU_C * (v + 0.044715 * v * v * v))); }
        case 11u: { return v * sigm(v); }
        case 12u: { return softplus_s(v); }
        case 13u: { return sin(v); }
        case 14u: { return cos(v); }
        case 15u: { return v + a; }
        case 16u: { return v * a; }
        case 17u: { return pow_s(v, a); }
        case 18u: { return min(max(v, a), b); }
        // the factor gradient clipping scales by, from a sum of squares
        case 19u: { let r = sqrt(v); return select(1.0, a / r, r > a && r > 0.0); }
        case 20u: { return v * v; }
        default: { return v; }
    }
}
fn body(i: u32) { y[i] = f(pu(1u), x[i], pf(2u), pf(3u)); }
");

// params: n, op, a, b; g * d(op)/dx at x with output y
grid_kernel!(UNARY_BWD, "unary_bwd", r"
@group(0) @binding(1) var<storage, read> g: array<f32>;
@group(0) @binding(2) var<storage, read> x: array<f32>;
@group(0) @binding(3) var<storage, read> y: array<f32>;
@group(0) @binding(4) var<storage, read_write> o: array<f32>;
fn d(op: u32, v: f32, w: f32, a: f32, b: f32) -> f32 {
    switch op {
        case 0u: { return -1.0; }
        case 1u: { return w; }
        case 2u: { return 1.0 / v; }
        case 3u: { return 0.5 / w; }
        case 4u: { return select(select(0.0, -1.0, v < 0.0), 1.0, v > 0.0); }
        case 5u: { return 1.0 - w * w; }
        case 6u: { return w * (1.0 - w); }
        // from the output: ReLU's gradient reads only y
        case 7u: { return select(0.0, 1.0, w > 0.0); }
        case 8u: { return select(a, 1.0, v > 0.0); }
        case 9u: { return select(w + a, 1.0, v > 0.0); }
        case 10u: {
            let t = tanh_s(GELU_C * (v + 0.044715 * v * v * v));
            return 0.5 * (1.0 + t) + 0.5 * v * (1.0 - t * t) * GELU_C * (1.0 + 3.0 * 0.044715 * v * v);
        }
        case 11u: { let s = sigm(v); return s * (1.0 + v * (1.0 - s)); }
        case 12u: { return sigm(v); }
        case 13u: { return cos(v); }
        case 14u: { return -sin(v); }
        case 15u: { return 1.0; }
        case 16u: { return a; }
        case 17u: { return a * pow_s(v, a - 1.0); }
        case 18u: { return select(0.0, 1.0, v >= a && v <= b); }
        default: { return 1.0; }
    }
}
fn body(i: u32) {
    // each input is read only when the derivative uses it
    let op = pu(1u);
    var v = 0.0;
    var w = 0.0;
    if (op == 2u || op == 4u || (op >= 8u && op <= 14u) || op == 17u || op == 18u) { v = x[i]; }
    if (op == 1u || op == 3u || op == 5u || op == 6u || op == 7u || op == 9u) { w = y[i]; }
    o[i] = g[i] * d(op, v, w, pf(2u), pf(3u));
}
");

// params: n, op, mode, rank, s, shape[6] @5, a strides[6] @11, b strides[6] @17
// mode 0: same shape, 1: b is one value, 2: a is one value, 3: broadcast by strides
grid_kernel!(BINARY, "binary", r"
@group(0) @binding(1) var<storage, read> a: array<f32>;
@group(0) @binding(2) var<storage, read> b: array<f32>;
@group(0) @binding(3) var<storage, read_write> o: array<f32>;
fn op(k: u32, x: f32, y: f32, s: f32) -> f32 {
    switch k {
        case 0u: { return x + y; }
        case 1u: { return x - y; }
        case 2u: { return x * y; }
        case 3u: { return x / y; }
        case 4u: { return pow_s(x, y); }
        case 5u: { return max(x, y); }
        case 6u: { return min(x, y); }
        case 7u: { return select(0.0, 1.0, x == y); }
        case 8u: { return x + y * s; }
        default: { return y; }
    }
}
fn body(i: u32) {
    let mode = pu(2u);
    var ia = i;
    var ib = i;
    if (mode == 1u) {
        ib = 0u;
    } else if (mode == 2u) {
        ia = 0u;
    } else if (mode == 3u) {
        let r = pu(3u);
        var rem = i;
        ia = 0u;
        ib = 0u;
        for (var k = 0u; k < r; k++) {
            let dd = r - 1u - k;
            let size = pu(5u + dd);
            let c = rem % size;
            rem = rem / size;
            ia += c * pu(11u + dd);
            ib += c * pu(17u + dd);
        }
    }
    o[i] = op(pu(1u), a[ia], b[ib], pf(4u));
}
");

// params: n, rank, shape[6] @2, source strides[6] @8 (permute, broadcast)
grid_kernel!(GATHER, "gather", r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read_write> o: array<f32>;
fn body(i: u32) {
    let r = pu(1u);
    var rem = i;
    var off = 0u;
    for (var k = 0u; k < r; k++) {
        let dd = r - 1u - k;
        let size = pu(2u + dd);
        off += (rem % size) * pu(8u + dd);
        rem = rem / size;
    }
    o[i] = x[off];
}
");

// params: count, n, inner, op, scale, parts, chunk
// output (o, part, j) folds x[o, i, j] over the part's share of i;
// op 0 sum, 1 max, 2 min, 3 sum of squares
grid_kernel!(REDUCE, "reduce", r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read_write> o: array<f32>;
fn body(e: u32) {
    let n = pu(1u);
    let inner = pu(2u);
    let k = pu(3u);
    let parts = pu(5u);
    let j = e % inner;
    let t = e / inner;
    let s = t % parts;
    let row = t / parts;
    var acc = 0.0;
    if (k == 1u) { acc = -inf(); }
    if (k == 2u) { acc = inf(); }
    var i0 = s;
    var i1 = n;
    var step = parts;
    if (inner > 1u) {
        i0 = s * pu(6u);
        i1 = min(n, i0 + pu(6u));
        step = 1u;
    }
    for (var i = i0; i < i1; i += step) {
        let v = x[(row * n + i) * inner + j];
        switch k {
            case 1u: { acc = max(acc, v); }
            case 2u: { acc = min(acc, v); }
            case 3u: { acc += v * v; }
            default: { acc += v; }
        }
    }
    if (k == 0u || k == 3u) { acc = acc * pf(4u); }
    o[e] = acc;
}
");

// params: rows, n, inner, mode, tq, tk; mode 0 softmax, 1 log softmax, 2 causal softmax
grid_kernel!(SOFTMAX, "softmax", r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read_write> o: array<f32>;
fn body(r: u32) {
    let n = pu(1u);
    let inner = pu(2u);
    let mode = pu(3u);
    let j = r % inner;
    let base = (r / inner) * n * inner + j;
    var seen = n;
    if (mode == 2u) {
        let tq = pu(4u);
        seen = min(n, (r / inner) % tq + (pu(5u) - tq) + 1u);
    }
    var m = -inf();
    for (var i = 0u; i < seen; i++) { m = max(m, x[base + i * inner]); }
    var s = 0.0;
    for (var i = 0u; i < seen; i++) { s += exp(x[base + i * inner] - m); }
    if (mode == 1u) {
        let l = m + log(s);
        for (var i = 0u; i < n; i++) { o[base + i * inner] = x[base + i * inner] - l; }
    } else {
        for (var i = 0u; i < n; i++) {
            var v = 0.0;
            if (i < seen) { v = exp(x[base + i * inner] - m) / s; }
            o[base + i * inner] = v;
        }
    }
}
");

// params: rows, n, inner, mode; mode 0: y (g - sum g y), 1: g - exp(y) sum g
grid_kernel!(SOFTMAX_BWD, "softmax_bwd", r"
@group(0) @binding(1) var<storage, read> g: array<f32>;
@group(0) @binding(2) var<storage, read> y: array<f32>;
@group(0) @binding(3) var<storage, read_write> o: array<f32>;
fn body(r: u32) {
    let n = pu(1u);
    let inner = pu(2u);
    let j = r % inner;
    let base = (r / inner) * n * inner + j;
    var s = 0.0;
    if (pu(3u) == 0u) {
        for (var i = 0u; i < n; i++) { s += g[base + i * inner] * y[base + i * inner]; }
        for (var i = 0u; i < n; i++) { let p = base + i * inner; o[p] = y[p] * (g[p] - s); }
    } else {
        for (var i = 0u; i < n; i++) { s += g[base + i * inner]; }
        for (var i = 0u; i < n; i++) { let p = base + i * inner; o[p] = g[p] - exp(y[p]) * s; }
    }
}
");

// params: count, n, inner, len; out[o, k, j] = x[o, idx[k], j]
grid_kernel!(INDEX_SELECT, "index_select", r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read> idx: array<u32>;
@group(0) @binding(3) var<storage, read_write> o: array<f32>;
fn body(e: u32) {
    let n = pu(1u);
    let inner = pu(2u);
    let len = pu(3u);
    let j = e % inner;
    let t = e / inner;
    let k = t % len;
    let row = t / len;
    o[e] = x[(row * n + idx[k]) * inner + j];
}
");

// params: count, n, inner, len; out[o, i, j] = sum of g[o, k, j] over the k with idx[k] = i
// (offs and list: for each i, the k that point at it)
grid_kernel!(SCATTER, "scatter", r"
@group(0) @binding(1) var<storage, read> g: array<f32>;
@group(0) @binding(2) var<storage, read> offs: array<u32>;
@group(0) @binding(3) var<storage, read> list: array<u32>;
@group(0) @binding(4) var<storage, read_write> o: array<f32>;
fn body(e: u32) {
    let n = pu(1u);
    let inner = pu(2u);
    let len = pu(3u);
    let j = e % inner;
    let t = e / inner;
    let i = t % n;
    let row = t / n;
    var acc = 0.0;
    for (var p = offs[i]; p < offs[i + 1u]; p++) {
        acc += g[(row * len + list[p]) * inner + j];
    }
    o[e] = acc;
}
");

// params: count, width, total width, at; one part of a concatenation
grid_kernel!(CONCAT, "concat", r"
@group(0) @binding(1) var<storage, read> src: array<f32>;
@group(0) @binding(2) var<storage, read_write> dst: array<f32>;
fn body(e: u32) {
    let w = pu(1u);
    dst[(e / w) * pu(2u) + pu(3u) + e % w] = src[e];
}
");

// params: count, C, H, W, kh, kw, stride, pad, N, OH, OW
grid_kernel!(IM2COL, "im2col", r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read_write> cols: array<f32>;
fn body(e: u32) {
    let c = pu(1u); let h = pu(2u); let w = pu(3u); let kh = pu(4u); let kw = pu(5u);
    let stride = pu(6u); let pad = pu(7u); let oh = pu(9u); let ow = pu(10u);
    let ncols = pu(8u) * oh * ow;
    let col = e % ncols;
    let row = e / ncols;
    let j = row % kw;
    let i = (row / kw) % kh;
    let ci = row / (kw * kh);
    let ox = col % ow;
    let oy = (col / ow) % oh;
    let b = col / (ow * oh);
    let iy = i32(oy * stride + i) - i32(pad);
    let ix = i32(ox * stride + j) - i32(pad);
    var v = 0.0;
    if (iy >= 0 && iy < i32(h) && ix >= 0 && ix < i32(w)) {
        v = x[((b * c + ci) * h + u32(iy)) * w + u32(ix)];
    }
    cols[e] = v;
}
");

// params as im2col with count = N*C*H*W: adds the columns back into the image
grid_kernel!(COL2IM, "col2im", r"
@group(0) @binding(1) var<storage, read> cols: array<f32>;
@group(0) @binding(2) var<storage, read_write> x: array<f32>;
fn body(e: u32) {
    let c = pu(1u); let h = pu(2u); let w = pu(3u); let kh = pu(4u); let kw = pu(5u);
    let stride = i32(pu(6u)); let pad = i32(pu(7u)); let oh = i32(pu(9u)); let ow = i32(pu(10u));
    let ncols = pu(8u) * pu(9u) * pu(10u);
    let xx = i32(e % w);
    let yy = i32((e / w) % h);
    let ci = (e / (w * h)) % c;
    let b = e / (w * h * c);
    var acc = 0.0;
    for (var i = 0u; i < kh; i++) {
        let ty = yy + pad - i32(i);
        if (ty < 0 || ty % stride != 0) { continue; }
        let oy = ty / stride;
        if (oy >= oh) { continue; }
        for (var j = 0u; j < kw; j++) {
            let tx = xx + pad - i32(j);
            if (tx < 0 || tx % stride != 0) { continue; }
            let ox = tx / stride;
            if (ox >= ow) { continue; }
            let row = (ci * kh + i) * kw + j;
            acc += cols[row * ncols + (b * u32(oh) + u32(oy)) * u32(ow) + u32(ox)];
        }
    }
    x[e] = acc;
}
");

// params: count, O, C, kh*kw; out[ci, o, t] = w[o, ci, kh*kw - 1 - t] (the
// weights of the transposed convolution that gives the input gradient)
grid_kernel!(CONV_FLIP, "conv_flip", r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read_write> o: array<f32>;
fn body(e: u32) {
    let oc = pu(1u); let c = pu(2u); let kk = pu(3u);
    let t = e % kk;
    let r = e / kk;
    o[e] = x[((r % oc) * c + r / oc) * kk + (kk - 1u - t)];
}
");

// params: count, H, W, k, stride, OH, OW
grid_kernel!(MAXPOOL, "maxpool", r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read_write> o: array<f32>;
@group(0) @binding(3) var<storage, read_write> arg: array<u32>;
fn body(e: u32) {
    let h = pu(1u); let w = pu(2u); let k = pu(3u); let stride = pu(4u); let oh = pu(5u); let ow = pu(6u);
    let ox = e % ow;
    let oy = (e / ow) % oh;
    let base = (e / (ow * oh)) * h * w;
    var best = base + oy * stride * w + ox * stride;
    var bv = x[best];
    for (var i = 0u; i < k; i++) {
        for (var j = 0u; j < k; j++) {
            let at = base + (oy * stride + i) * w + ox * stride + j;
            if (x[at] > bv) { best = at; bv = x[at]; }
        }
    }
    o[e] = bv;
    arg[e] = best;
}
");

// params: count (= planes * H * W), H, W, k, stride, OH, OW, scale;
// mode word 8: 0 max (gradient to the window's winner), 1 average
grid_kernel!(POOL_BWD, "pool_bwd", r"
@group(0) @binding(1) var<storage, read> g: array<f32>;
@group(0) @binding(2) var<storage, read> arg: array<u32>;
@group(0) @binding(3) var<storage, read_write> o: array<f32>;
fn body(e: u32) {
    let h = pu(1u); let w = pu(2u); let k = pu(3u); let stride = pu(4u); let oh = pu(5u); let ow = pu(6u);
    let avg = pu(8u) == 1u;
    let xx = e % w;
    let yy = (e / w) % h;
    let p = e / (w * h);
    var y0 = 0u;
    if (yy + 1u > k) { y0 = (yy + 1u - k + stride - 1u) / stride; }
    var x0 = 0u;
    if (xx + 1u > k) { x0 = (xx + 1u - k + stride - 1u) / stride; }
    let y1 = min(yy / stride + 1u, oh);
    let x1 = min(xx / stride + 1u, ow);
    var acc = 0.0;
    for (var oy = y0; oy < y1; oy++) {
        for (var ox = x0; ox < x1; ox++) {
            let at = (p * oh + oy) * ow + ox;
            if (avg) {
                acc += g[at];
            } else if (arg[at] == e) {
                acc += g[at];
            }
        }
    }
    o[e] = select(acc, acc * pf(7u), avg);
}
");

// params: count, H, W, k, stride, OH, OW, scale (1 / k^2)
grid_kernel!(AVGPOOL, "avgpool", r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read_write> o: array<f32>;
fn body(e: u32) {
    let h = pu(1u); let w = pu(2u); let k = pu(3u); let stride = pu(4u); let oh = pu(5u); let ow = pu(6u);
    let ox = e % ow;
    let oy = (e / ow) % oh;
    let base = (e / (ow * oh)) * h * w;
    var s = 0.0;
    for (var i = 0u; i < k; i++) {
        for (var j = 0u; j < k; j++) {
            s += x[base + (oy * stride + i) * w + ox * stride + j];
        }
    }
    o[e] = s * pf(7u);
}
");

// params: rows, C; softmax probabilities and each row's loss against its class
grid_kernel!(CE_FWD, "ce_fwd", r"
@group(0) @binding(1) var<storage, read> z: array<f32>;
@group(0) @binding(2) var<storage, read> cls: array<u32>;
@group(0) @binding(3) var<storage, read_write> probs: array<f32>;
@group(0) @binding(4) var<storage, read_write> loss: array<f32>;
fn body(r: u32) {
    let c = pu(1u);
    let base = r * c;
    var m = -inf();
    for (var i = 0u; i < c; i++) { m = max(m, z[base + i]); }
    var s = 0.0;
    for (var i = 0u; i < c; i++) { s += exp(z[base + i] - m); }
    let l = m + log(s);
    for (var i = 0u; i < c; i++) { probs[base + i] = exp(z[base + i] - l); }
    loss[r] = l - z[base + cls[r]];
}
");

// params: count, C, scale; (probs - one-hot) * g * scale
grid_kernel!(CE_BWD, "ce_bwd", r"
@group(0) @binding(1) var<storage, read> probs: array<f32>;
@group(0) @binding(2) var<storage, read> cls: array<u32>;
@group(0) @binding(3) var<storage, read> g: array<f32>;
@group(0) @binding(4) var<storage, read_write> o: array<f32>;
fn body(e: u32) {
    let c = pu(1u);
    var v = probs[e];
    if (e % c == cls[e / c]) { v -= 1.0; }
    o[e] = v * (g[0] * pf(2u));
}
");

// params: n, seed low, seed high, p, keep; the same numbers as `dropout_mask` on the CPU
grid_kernel!(DROPOUT, "dropout", r"
@group(0) @binding(1) var<storage, read_write> o: array<f32>;
fn hash(x: u32) -> u32 {
    var v = x;
    v ^= v >> 16u;
    v *= 0x7feb352du;
    v ^= v >> 15u;
    v *= 0x846ca68bu;
    v ^= v >> 16u;
    return v;
}
fn body(i: u32) {
    let u = f32(hash(hash(i ^ pu(1u)) + pu(2u)) >> 8u) * (1.0 / 16777216.0);
    o[i] = select(0.0, pf(4u), u >= pf(3u));
}
");

// params: n, value
grid_kernel!(FILL, "fill", r"
@group(0) @binding(1) var<storage, read_write> o: array<f32>;
fn body(i: u32) { o[i] = pf(1u); }
");

// params: n, lr, weight decay
grid_kernel!(SGD, "sgd", r"
@group(0) @binding(1) var<storage, read> w: array<f32>;
@group(0) @binding(2) var<storage, read> g: array<f32>;
@group(0) @binding(3) var<storage, read_write> wo: array<f32>;
fn body(i: u32) {
    let wd = pf(2u);
    var gr = g[i];
    if (wd != 0.0) { gr = gr + w[i] * wd; }
    wo[i] = w[i] + gr * -pf(1u);
}
");

// params: n, lr, weight decay, momentum, nesterov
grid_kernel!(SGD_MOMENTUM, "sgd_momentum", r"
@group(0) @binding(1) var<storage, read> w: array<f32>;
@group(0) @binding(2) var<storage, read> g: array<f32>;
@group(0) @binding(3) var<storage, read> m: array<f32>;
@group(0) @binding(4) var<storage, read_write> wo: array<f32>;
@group(0) @binding(5) var<storage, read_write> mo: array<f32>;
fn body(i: u32) {
    let wd = pf(2u);
    let mom = pf(3u);
    var gr = g[i];
    if (wd != 0.0) { gr = gr + w[i] * wd; }
    let buf = m[i] * mom + gr;
    var s = buf;
    if (pu(4u) == 1u) { s = gr + buf * mom; }
    wo[i] = w[i] + s * -pf(1u);
    mo[i] = buf;
}
");

// params: n, lr, weight decay, beta1, beta2, eps, bias correction 1, 2, decoupled
grid_kernel!(ADAM, "adam", r"
@group(0) @binding(1) var<storage, read> w: array<f32>;
@group(0) @binding(2) var<storage, read> g: array<f32>;
@group(0) @binding(3) var<storage, read> m: array<f32>;
@group(0) @binding(4) var<storage, read> v: array<f32>;
@group(0) @binding(5) var<storage, read_write> wo: array<f32>;
@group(0) @binding(6) var<storage, read_write> mo: array<f32>;
@group(0) @binding(7) var<storage, read_write> vo: array<f32>;
fn body(i: u32) {
    let lr = pf(1u); let wd = pf(2u); let b1 = pf(3u); let b2 = pf(4u);
    var wv = w[i];
    var gr = g[i];
    if (wd != 0.0) {
        if (pu(8u) == 1u) { wv = wv * (1.0 - lr * wd); } else { gr = gr + wv * wd; }
    }
    let mm = m[i] * b1 + gr * (1.0 - b1);
    let vv = v[i] * b2 + (gr * gr) * (1.0 - b2);
    wo[i] = wv - lr * (mm / pf(6u)) / (sqrt(vv / pf(7u)) + pf(5u));
    mo[i] = mm;
    vo[i] = vv;
}
");

// params: n, lr, weight decay, alpha, eps
grid_kernel!(RMSPROP, "rmsprop", r"
@group(0) @binding(1) var<storage, read> w: array<f32>;
@group(0) @binding(2) var<storage, read> g: array<f32>;
@group(0) @binding(3) var<storage, read> v: array<f32>;
@group(0) @binding(4) var<storage, read_write> wo: array<f32>;
@group(0) @binding(5) var<storage, read_write> vo: array<f32>;
fn body(i: u32) {
    let wd = pf(2u);
    let al = pf(3u);
    var gr = g[i];
    if (wd != 0.0) { gr = gr + w[i] * wd; }
    let vv = v[i] * al + (gr * gr) * (1.0 - al);
    wo[i] = w[i] - pf(1u) * gr / (sqrt(vv) + pf(4u));
    vo[i] = vv;
}
");

//

// Row statistics with one workgroup of 64 threads per row (rows loop with
// the grid): a tree sum in workgroup memory, the same tree in every kernel.
const ROW_SUM: &str = r"
var<workgroup> red: array<vec2<f32>, 64>;
fn row_sum(v: vec2<f32>, lid: u32) -> vec2<f32> {
    red[lid] = v;
    workgroupBarrier();
    for (var s = 32u; s > 0u; s >>= 1u) {
        if (lid < s) { red[lid] += red[lid + s]; }
        workgroupBarrier();
    }
    let r = red[0];
    workgroupBarrier();
    return r;
}
fn row_max(v: f32, lid: u32) -> f32 {
    red[lid] = vec2<f32>(v, 0.0);
    workgroupBarrier();
    for (var s = 32u; s > 0u; s >>= 1u) {
        if (lid < s) { red[lid].x = max(red[lid].x, red[lid + s].x); }
        workgroupBarrier();
    }
    let r = red[0].x;
    workgroupBarrier();
    return r;
}
";

/// Softmax of rows of `n` contiguous values of `x * scale`, a workgroup per
/// row. params: rows, n, mode, tq, tk, scale; mode 0 softmax, 1 log softmax,
/// 2 causal softmax (row r sees r % tq + tk - tq + 1 values, the rest are 0)
pub static SOFTMAX_ROWS: Kernel = Kernel {
    name: "softmax_rows",
    src: const_format_concat!(r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read_write> o: array<f32>;
@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let rows = pu(0u);
    let n = pu(1u);
    let mode = pu(2u);
    let sc = pf(5u);
    for (var r = wg.x; r < rows; r += nw.x) {
        let base = r * n;
        var seen = n;
        if (mode == 2u) {
            let tq = pu(3u);
            seen = min(n, r % tq + (pu(4u) - tq) + 1u);
        }
        var m = -inf();
        for (var i = lid; i < seen; i += 64u) { m = max(m, x[base + i] * sc); }
        m = row_max(m, lid);
        var s = 0.0;
        for (var i = lid; i < seen; i += 64u) { s += exp(x[base + i] * sc - m); }
        s = row_sum(vec2<f32>(s, 0.0), lid).x;
        if (mode == 1u) {
            let l = m + log(s);
            for (var i = lid; i < n; i += 64u) { o[base + i] = x[base + i] * sc - l; }
        } else {
            let inv = 1.0 / s;
            for (var i = lid; i < n; i += 64u) {
                var v = 0.0;
                if (i < seen) { v = exp(x[base + i] * sc - m) * inv; }
                o[base + i] = v;
            }
        }
    }
}
", ROW_SUM),
    trusted: false,
};

/// The input gradient of [`SOFTMAX_ROWS`] from its output `y`. params: rows,
/// n, mode, scale; mode 0: scale y (g - sum g y), 1: scale (g - exp(y) sum g)
pub static SOFTMAX_ROWS_BWD: Kernel = Kernel {
    name: "softmax_rows_bwd",
    src: const_format_concat!(r"
@group(0) @binding(1) var<storage, read> g: array<f32>;
@group(0) @binding(2) var<storage, read> y: array<f32>;
@group(0) @binding(3) var<storage, read_write> o: array<f32>;
@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let rows = pu(0u);
    let n = pu(1u);
    let logm = pu(2u) == 1u;
    let sc = pf(3u);
    for (var r = wg.x; r < rows; r += nw.x) {
        let base = r * n;
        var s = 0.0;
        for (var i = lid; i < n; i += 64u) {
            if (logm) { s += g[base + i]; } else { s += g[base + i] * y[base + i]; }
        }
        s = row_sum(vec2<f32>(s, 0.0), lid).x;
        for (var i = lid; i < n; i += 64u) {
            let p = base + i;
            if (logm) { o[p] = sc * (g[p] - exp(y[p]) * s); } else { o[p] = sc * (y[p] * (g[p] - s)); }
        }
    }
}
", ROW_SUM),
    trusted: false,
};

/// Layer norm over the last axis. params: rows, D, eps; per row the output
/// and (mean, 1 / sqrt(var + eps)).
pub static LN_FWD: Kernel = Kernel {
    name: "ln_fwd",
    src: const_format_concat!(r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read> gm: array<f32>;
@group(0) @binding(3) var<storage, read> bt: array<f32>;
@group(0) @binding(4) var<storage, read_write> y: array<f32>;
@group(0) @binding(5) var<storage, read_write> stats: array<f32>;
@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let rows = pu(0u);
    let d = pu(1u);
    let inv_d = 1.0 / f32(d);
    for (var r = wg.x; r < rows; r += nw.x) {
        let base = r * d;
        var s = 0.0;
        for (var i = lid; i < d; i += 64u) { s += x[base + i]; }
        let mean = row_sum(vec2<f32>(s, 0.0), lid).x * inv_d;
        var q = 0.0;
        for (var i = lid; i < d; i += 64u) { let t = x[base + i] - mean; q += t * t; }
        let rs = 1.0 / sqrt(row_sum(vec2<f32>(q, 0.0), lid).x * inv_d + pf(2u));
        for (var i = lid; i < d; i += 64u) { y[base + i] = (x[base + i] - mean) * rs * gm[i] + bt[i]; }
        if (lid == 0u) { stats[2u * r] = mean; stats[2u * r + 1u] = rs; }
    }
}
", ROW_SUM),
    trusted: false,
};

/// The input gradient of layer norm, and `g * xhat` (summed over rows later
/// for the scale's gradient). params: rows, D
pub static LN_BWD: Kernel = Kernel {
    name: "ln_bwd",
    src: const_format_concat!(r"
@group(0) @binding(1) var<storage, read> g: array<f32>;
@group(0) @binding(2) var<storage, read> x: array<f32>;
@group(0) @binding(3) var<storage, read> gm: array<f32>;
@group(0) @binding(4) var<storage, read> stats: array<f32>;
@group(0) @binding(5) var<storage, read_write> dx: array<f32>;
@group(0) @binding(6) var<storage, read_write> gx: array<f32>;
@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let rows = pu(0u);
    let d = pu(1u);
    let inv_d = 1.0 / f32(d);
    for (var r = wg.x; r < rows; r += nw.x) {
        let base = r * d;
        let mean = stats[2u * r];
        let rs = stats[2u * r + 1u];
        var acc = vec2<f32>(0.0);
        for (var i = lid; i < d; i += 64u) {
            let gg = g[base + i] * gm[i];
            acc += vec2<f32>(gg, gg * (x[base + i] - mean) * rs);
        }
        let s = row_sum(acc, lid) * inv_d;
        for (var i = lid; i < d; i += 64u) {
            let xh = (x[base + i] - mean) * rs;
            let gv = g[base + i];
            dx[base + i] = rs * (gv * gm[i] - s.x - xh * s.y);
            gx[base + i] = gv * xh;
        }
    }
}
", ROW_SUM),
    trusted: false,
};

// ------------------------------------------------------------ text generation
//
// One new token through a GPT is a row times each weight matrix: the speed is
// how fast the weights stream from memory, so these kernels spread every
// matrix over many workgroups and keep the cache of keys and values on the GPU.

/// One row `x` [K] times `w` [K, N], the inner axis split in chunks: partial
/// sums [splits, N] for [`GEMV_SUM`]. A workgroup takes 64 columns (read as
/// whole rows of 64 neighbours) and four lanes of the chunk.
/// params: K, N, chunk; workgroups (N / 64, splits)
pub static GEMV: Kernel = Kernel {
    name: "gemv",
    src: r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read> w: array<f32>;
@group(0) @binding(3) var<storage, read_write> o: array<f32>;
var<workgroup> part: array<f32, 256>;
@compute @workgroup_size(256)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let k = pu(0u);
    let n = pu(1u);
    let col = wg.x * 64u + (lid & 63u);
    let lane = lid >> 6u;
    let k0 = wg.y * pu(2u);
    let k1 = min(k, k0 + pu(2u));
    var acc = 0.0;
    if (col < n) {
        for (var i = k0 + lane; i < k1; i += 4u) { acc = fma(x[i], w[i * n + col], acc); }
    }
    part[lid] = acc;
    workgroupBarrier();
    if (lane == 0u && col < n) {
        o[wg.y * n + col] = (part[lid] + part[lid + 64u]) + (part[lid + 128u] + part[lid + 192u]);
    }
}
",
    trusted: false,
};

// params: n, splits, flags (1: GELU, 2: add res); the partial sums of GEMV
// added up, plus the bias, then GELU and the residual
grid_kernel!(GEMV_SUM, "gemv_sum", r"
@group(0) @binding(1) var<storage, read> part: array<f32>;
@group(0) @binding(2) var<storage, read> bias: array<f32>;
@group(0) @binding(3) var<storage, read> res: array<f32>;
@group(0) @binding(4) var<storage, read_write> o: array<f32>;
fn body(j: u32) {
    let n = pu(0u);
    let flags = pu(2u);
    var acc = 0.0;
    for (var p = 0u; p < pu(1u); p++) { acc += part[p * n + j]; }
    var v = acc + bias[j];
    if ((flags & 1u) != 0u) { v = 0.5 * v * (1.0 + tanh_s(GELU_C * (v + 0.044715 * v * v * v))); }
    if ((flags & 2u) != 0u) { v = res[j] + v; }
    o[j] = v;
}
");

/// Scores of one row of `x` (at offset xoff, K values) against every row of
/// `w` [N, K], plus the bias when has_bias is 1: a workgroup per row.
/// params: N, K, xoff, has_bias
pub static GEMV_T: Kernel = Kernel {
    name: "gemv_t",
    src: const_format_concat!(r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read> w: array<f32>;
@group(0) @binding(3) var<storage, read> bias: array<f32>;
@group(0) @binding(4) var<storage, read_write> o: array<f32>;
@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let n = pu(0u);
    let k = pu(1u);
    let xoff = pu(2u);
    // two rows per pass share the tree sum
    for (var r = wg.x * 2u; r < n; r += nw.x * 2u) {
        let r1 = min(r + 1u, n - 1u);
        var s = vec2<f32>(0.0);
        for (var i = lid; i < k; i += 64u) {
            let xv = x[xoff + i];
            s = fma(vec2<f32>(xv), vec2<f32>(w[r * k + i], w[r1 * k + i]), s);
        }
        s = row_sum(s, lid);
        if (lid == 0u) {
            var b = vec2<f32>(0.0);
            if (pu(3u) == 1u) { b = vec2<f32>(bias[r], bias[r1]); }
            o[r] = s.x + b.x;
            o[r1] = s.y + b.y;
        }
    }
}
", ROW_SUM),
    trusted: false,
};

// params: count (T * C), C, past, has_pos; token embedding rows plus the
// position rows from `past` on
grid_kernel!(EMBED, "embed", r"
@group(0) @binding(1) var<storage, read> ids: array<u32>;
@group(0) @binding(2) var<storage, read> wte: array<f32>;
@group(0) @binding(3) var<storage, read> wpe: array<f32>;
@group(0) @binding(4) var<storage, read_write> o: array<f32>;
fn body(e: u32) {
    let c = pu(1u);
    let i = e / c;
    let r = e % c;
    var v = wte[ids[i] * c + r];
    if (pu(3u) == 1u) { v += wpe[(pu(2u) + i) * c + r]; }
    o[e] = v;
}
");

// params: count (T * C), C, head size, capacity, past; the keys and values of
// T rows of packed (query, key, value) into the cache [heads][capacity][head size]
grid_kernel!(KV_APPEND, "kv_append", r"
@group(0) @binding(1) var<storage, read> qkv: array<f32>;
@group(0) @binding(2) var<storage, read_write> kc: array<f32>;
@group(0) @binding(3) var<storage, read_write> vc: array<f32>;
fn body(e: u32) {
    let c = pu(1u);
    let d = pu(2u);
    let i = e / c;
    let r = e % c;
    let dst = ((r / d) * pu(3u) + pu(4u) + i) * d + r % d;
    let src = i * 3u * c + c + r;
    kc[dst] = qkv[src];
    vc[dst] = qkv[src + c];
}
");

/// Attention of T new queries over the cached keys and values (query i sees
/// the first past + i + 1), a workgroup per (query, head). Keys go in blocks
/// of 256 with a running maximum and sum (the softmax is rescaled as the
/// maximum grows), so any length fits in workgroup memory; head size <= 256.
/// params: T * heads, heads, head size, C, capacity, past, scale
pub static ATTEND_CACHED: Kernel = Kernel {
    name: "attend_cached",
    src: const_format_concat!(r"
@group(0) @binding(1) var<storage, read> qkv: array<f32>;
@group(0) @binding(2) var<storage, read> kc: array<f32>;
@group(0) @binding(3) var<storage, read> vc: array<f32>;
@group(0) @binding(4) var<storage, read_write> o: array<f32>;
var<workgroup> qs: array<f32, 256>;
var<workgroup> sc: array<f32, 256>;
@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let rows = pu(0u);
    let heads = pu(1u);
    let d = pu(2u);
    let c = pu(3u);
    let cap = pu(4u);
    let scale = pf(6u);
    for (var r = wg.x; r < rows; r += nw.x) {
        let i = r / heads;
        let hh = r % heads;
        let seen = pu(5u) + i + 1u;
        for (var t = lid; t < d; t += 64u) { qs[t] = qkv[i * 3u * c + hh * d + t]; }
        workgroupBarrier();
        var m = -inf();
        var l = 0.0;
        var acc = vec4<f32>(0.0);
        for (var j0 = 0u; j0 < seen; j0 += 256u) {
            let cnt = min(256u, seen - j0);
            var lm = -inf();
            for (var jj = lid; jj < cnt; jj += 64u) {
                let kb = (hh * cap + j0 + jj) * d;
                var s = 0.0;
                for (var t = 0u; t < d; t++) { s = fma(qs[t], kc[kb + t], s); }
                s = s * scale;
                sc[jj] = s;
                lm = max(lm, s);
            }
            let nm = max(m, row_max(lm, lid));
            let f = exp(m - nm);
            l = l * f;
            acc = acc * f;
            for (var jj = 0u; jj < cnt; jj++) {
                let p = exp(sc[jj] - nm);
                l += p;
                let vb = (hh * cap + j0 + jj) * d;
                for (var q = 0u; q < 4u; q++) {
                    let t = lid + q * 64u;
                    if (t < d) { acc[q] = fma(p, vc[vb + t], acc[q]); }
                }
            }
            m = nm;
            workgroupBarrier();
        }
        for (var q = 0u; q < 4u; q++) {
            let t = lid + q * 64u;
            if (t < d) { o[i * c + hh * d + t] = acc[q] / l; }
        }
        workgroupBarrier();
    }
}
", ROW_SUM),
    trusted: false,
};