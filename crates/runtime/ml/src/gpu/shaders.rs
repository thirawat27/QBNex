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
// the error function to within 1.5e-7 (Abramowitz and Stegun 7.1.26)
fn erf_s(x: f32) -> f32 {
    let z = abs(x);
    let t = 1.0 / (1.0 + 0.3275911 * z);
    let p = t * (0.254829592 + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429))));
    return sign(x) * (1.0 - p * exp(-z * z));
}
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
        // GELU with the error function (Falcon)
        case 21u: { return 0.5 * v * (1.0 + erf_s(v * 0.70710678)); }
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

// ------------------------------------------------------------ decoder models
//
// The pieces a Llama-style block needs beyond the GPT ones: RMSNorm, rotary
// positions, the gated feed-forward activation, and attention where several
// query heads share one cached key/value head, optionally over a window.

/// RMSNorm over rows of D values, a workgroup per row: x / rms(x) times the
/// weight (or 1 + the weight when plus_one is 1). params: rows, D, eps, plus_one
pub static RMS_NORM: Kernel = Kernel {
    name: "rms_norm",
    src: const_format_concat!(r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read> g: array<f32>;
@group(0) @binding(3) var<storage, read_write> y: array<f32>;
@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let rows = pu(0u);
    let d = pu(1u);
    let one = select(0.0, 1.0, pu(3u) == 1u);
    for (var r = wg.x; r < rows; r += nw.x) {
        let base = r * d;
        var s = 0.0;
        for (var i = lid; i < d; i += 64u) { let v = x[base + i]; s = fma(v, v, s); }
        let inv = 1.0 / sqrt(row_sum(vec2<f32>(s, 0.0), lid).x / f32(d) + pf(2u));
        for (var i = lid; i < d; i += 64u) { y[base + i] = x[base + i] * inv * (one + g[i]); }
    }
}
", ROW_SUM),
    trusted: false,
};

// params: count (T * heads * head size), head size, pairs rotated, first
// table row, interleaved, heads * head size, start; rows of T positions
// rotated by the cos / sin table rows from `first table row` on, from value
// `start` of each head (the other values are copied)
grid_kernel!(ROPE, "rope", r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read> cs: array<f32>;
@group(0) @binding(3) var<storage, read> sn: array<f32>;
@group(0) @binding(4) var<storage, read_write> o: array<f32>;
fn body(e: u32) {
    let hd = pu(1u);
    let half = pu(2u);
    let i = e / pu(5u);
    let at = e % hd;
    var v = x[e];
    if (at >= pu(6u) && at - pu(6u) < 2u * half) {
        let r = at - pu(6u);
        let tb = (pu(3u) + i) * half;
        if (pu(4u) == 1u) {
            let hb = e - r;
            let p = r / 2u;
            let a = x[hb + 2u * p];
            let b = x[hb + 2u * p + 1u];
            let c = cs[tb + p];
            let s = sn[tb + p];
            v = select(b * c + a * s, a * c - b * s, (r & 1u) == 0u);
        } else if (r < half) {
            let b = x[e + half];
            v = v * cs[tb + r] - b * sn[tb + r];
        } else {
            let a = x[e - half];
            v = v * cs[tb + r - half] + a * sn[tb + r - half];
        }
    }
    o[e] = v;
}
");

// params: n, gelu; the gated activation act(gate) * up, act SiLU or GELU (tanh)
grid_kernel!(SWIGLU, "swiglu", r"
@group(0) @binding(1) var<storage, read> gate: array<f32>;
@group(0) @binding(2) var<storage, read> up: array<f32>;
@group(0) @binding(3) var<storage, read_write> o: array<f32>;
fn body(i: u32) {
    let g = gate[i];
    var a = g * sigm(g);
    if (pu(1u) == 1u) { a = 0.5 * g * (1.0 + tanh_s(GELU_C * (g + 0.044715 * g * g * g))); }
    o[i] = a * up[i];
}
");

// params: count (T * key/value width), key/value width, head size, capacity,
// past; T rows of keys and values into the caches [heads][capacity][head size]
grid_kernel!(KV_STORE, "kv_store", r"
@group(0) @binding(1) var<storage, read> k: array<f32>;
@group(0) @binding(2) var<storage, read> v: array<f32>;
@group(0) @binding(3) var<storage, read_write> kc: array<f32>;
@group(0) @binding(4) var<storage, read_write> vc: array<f32>;
fn body(e: u32) {
    let kd = pu(1u);
    let d = pu(2u);
    let i = e / kd;
    let r = e % kd;
    let dst = ((r / d) * pu(3u) + pu(4u) + i) * d + r % d;
    kc[dst] = k[e];
    vc[dst] = v[e];
}
");

// Mamba's causal convolution per channel and SiLU: output (i, c) reads the
// k inputs ending at position i, the first k - 1 positions from the state
// [channels][k - 1] the earlier ones left, the rest from column x_at + c of
// the input projection's rows.
// params: count (T * channels), channels, k, row width, x_at, has bias
grid_kernel!(SSM_CONV, "ssm_conv", r"
@group(0) @binding(1) var<storage, read> proj: array<f32>;
@group(0) @binding(2) var<storage, read> st: array<f32>;
@group(0) @binding(3) var<storage, read> wc: array<f32>;
@group(0) @binding(4) var<storage, read> bc: array<f32>;
@group(0) @binding(5) var<storage, read_write> o: array<f32>;
fn body(e: u32) {
    let ch = pu(1u);
    let k = pu(2u);
    let keep = k - 1u;
    let i = e / ch;
    let c = e % ch;
    var acc = 0.0;
    if (pu(5u) == 1u) { acc = bc[c]; }
    for (var j = 0u; j < k; j++) {
        let p = i + j;
        var x = 0.0;
        if (p < keep) { x = st[c * keep + p]; } else { x = proj[(p - keep) * pu(3u) + pu(4u) + c]; }
        acc += wc[c * k + j] * x;
    }
    o[e] = acc * sigm(acc);
}
");

// The convolution's state after T positions: each channel's last k - 1 inputs.
// params: count (channels * (k - 1)), k - 1, T, row width, x_at
grid_kernel!(SSM_CONV_KEEP, "ssm_conv_keep", r"
@group(0) @binding(1) var<storage, read> proj: array<f32>;
@group(0) @binding(2) var<storage, read> st: array<f32>;
@group(0) @binding(3) var<storage, read_write> o: array<f32>;
fn body(e: u32) {
    let keep = pu(1u);
    let c = e / keep;
    let p = pu(2u) + e % keep;
    if (p < keep) { o[e] = st[c * keep + p]; } else { o[e] = proj[(p - keep) * pu(3u) + pu(4u) + c]; }
}
");

// FalconMamba's RMS norm (no weight) of the step sizes' input, B and C in
// each row [r | n | n] of x_proj's output, in place.
// params: count (T * 3), r, n, row width, eps
grid_kernel!(SSM_PART_RMS, "ssm_part_rms", r"
@group(0) @binding(1) var<storage, read_write> x: array<f32>;
fn body(e: u32) {
    let r = pu(1u);
    let n = pu(2u);
    let part = e % 3u;
    var at = (e / 3u) * pu(3u);
    var len = r;
    if (part == 1u) { at += r; len = n; }
    if (part == 2u) { at += r + n; len = n; }
    var ms = 0.0;
    for (var j = 0u; j < len; j++) { ms += x[at + j] * x[at + j]; }
    let s = 1.0 / sqrt(ms / f32(max(len, 1u)) + pf(4u));
    for (var j = 0u; j < len; j++) { x[at + j] *= s; }
}
");

// Mamba 1's selective scan, one channel each, over T positions: the state
// [inner][n] decays by exp(A dt) and takes dt B x; y is C·state plus D x,
// gated by SiLU of z. dt comes without its softplus.
// params: count (inner), T, n, projection row width, z_at, convolution row
// width, x_proj row width, r
grid_kernel!(SSM_SCAN1, "ssm_scan1", r"
@group(0) @binding(1) var<storage, read> proj: array<f32>;
@group(0) @binding(2) var<storage, read> xc: array<f32>;
@group(0) @binding(3) var<storage, read> dt: array<f32>;
@group(0) @binding(4) var<storage, read> dbl: array<f32>;
@group(0) @binding(5) var<storage, read> a: array<f32>;
@group(0) @binding(6) var<storage, read> dd: array<f32>;
@group(0) @binding(7) var<storage, read_write> h: array<f32>;
@group(0) @binding(8) var<storage, read_write> y: array<f32>;
fn body(c: u32) {
    let inner = pu(0u);
    let n = pu(2u);
    let width = pu(6u);
    let r = pu(7u);
    for (var i = 0u; i < pu(1u); i++) {
        let d = softplus_s(dt[i * inner + c]);
        let xv = xc[i * pu(5u) + c];
        let row = i * width;
        var acc = 0.0;
        for (var j = 0u; j < n; j++) {
            let hv = exp(a[c * n + j] * d) * h[c * n + j] + d * dbl[row + r + j] * xv;
            h[c * n + j] = hv;
            acc += hv * dbl[row + r + n + j];
        }
        let z = proj[i * pu(3u) + pu(4u) + c];
        y[i * inner + c] = (acc + dd[c] * xv) * (z * sigm(z));
    }
}
");

// Mamba 2's scan, one value of a head each, over T positions: the head's
// step size from the projection, B and C of its group from the convolution's
// output; y gated by SiLU of z (the norm comes after).
// params: count (inner), T, n, projection row width, z_at, convolution row
// width, dt_at, head size, heads per group, groups, dt min, dt max
grid_kernel!(SSM_SCAN2, "ssm_scan2", r"
@group(0) @binding(1) var<storage, read> proj: array<f32>;
@group(0) @binding(2) var<storage, read> xc: array<f32>;
@group(0) @binding(3) var<storage, read> dtb: array<f32>;
@group(0) @binding(4) var<storage, read> a: array<f32>;
@group(0) @binding(5) var<storage, read> dd: array<f32>;
@group(0) @binding(6) var<storage, read_write> h: array<f32>;
@group(0) @binding(7) var<storage, read_write> y: array<f32>;
fn body(p: u32) {
    let inner = pu(0u);
    let n = pu(2u);
    let rows = pu(3u);
    let ch = pu(5u);
    let hh = p / pu(7u);
    let g = hh / pu(8u);
    let b_at = inner + g * n;
    let c_at = inner + pu(9u) * n + g * n;
    for (var i = 0u; i < pu(1u); i++) {
        let d = clamp(softplus_s(proj[i * rows + pu(6u) + hh] + dtb[hh]), pf(10u), pf(11u));
        let da = exp(d * a[hh]);
        let row = i * ch;
        let xv = xc[row + p];
        var acc = 0.0;
        for (var j = 0u; j < n; j++) {
            let hv = da * h[p * n + j] + d * xv * xc[row + b_at + j];
            h[p * n + j] = hv;
            acc += hv * xc[row + c_at + j];
        }
        let z = proj[i * rows + pu(4u) + p];
        y[i * inner + p] = (acc + dd[hh] * xv) * (z * sigm(z));
    }
}
");

// RWKV's token shift: each row of xn mixed with the row before it (the first
// with the state from offset `at`) by `mix` per channel.
// params: count (T * d), d, at
grid_kernel!(RWKV_MIX, "rwkv_mix", r"
@group(0) @binding(1) var<storage, read> xn: array<f32>;
@group(0) @binding(2) var<storage, read> st: array<f32>;
@group(0) @binding(3) var<storage, read> mix: array<f32>;
@group(0) @binding(4) var<storage, read_write> o: array<f32>;
fn body(e: u32) {
    let d = pu(1u);
    let c = e % d;
    var before = 0.0;
    if (e < d) { before = st[pu(2u) + c]; } else { before = xn[e - d]; }
    o[e] = xn[e] * mix[c] + before * (1.0 - mix[c]);
}
");

// RWKV-4's WKV recurrence, one channel each over T positions, times the
// sigmoid of the receptance. The state [numerators | denominators |
// exponents] carries on in place.
// params: count (channels), T
grid_kernel!(RWKV_WKV, "rwkv_wkv", r"
@group(0) @binding(1) var<storage, read> k: array<f32>;
@group(0) @binding(2) var<storage, read> v: array<f32>;
@group(0) @binding(3) var<storage, read> r: array<f32>;
@group(0) @binding(4) var<storage, read> first: array<f32>;
@group(0) @binding(5) var<storage, read> decay: array<f32>;
@group(0) @binding(6) var<storage, read_write> st: array<f32>;
@group(0) @binding(7) var<storage, read_write> o: array<f32>;
fn body(c: u32) {
    let a = pu(0u);
    var num = st[c];
    var den = st[a + c];
    var mx = st[2u * a + c];
    for (var i = 0u; i < pu(1u); i++) {
        let kc = k[i * a + c];
        let vc = v[i * a + c];
        let u = kc + first[c];
        let out_max = max(mx, u);
        var e1 = exp(mx - out_max);
        var e2 = exp(u - out_max);
        o[i * a + c] = sigm(r[i * a + c]) * (e1 * num + e2 * vc) / (e1 * den + e2);
        let w = mx + decay[c];
        let new_max = max(w, kc);
        e1 = exp(w - new_max);
        e2 = exp(kc - new_max);
        num = e1 * num + e2 * vc;
        den = e1 * den + e2;
        mx = new_max;
    }
    st[c] = num;
    st[a + c] = den;
    st[2u * a + c] = mx;
}
");

// x + sigmoid(r) * v, RWKV's channel mixing added back.
// params: count
grid_kernel!(RWKV_GATE_ADD, "rwkv_gate_add", r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read> r: array<f32>;
@group(0) @binding(3) var<storage, read> v: array<f32>;
@group(0) @binding(4) var<storage, read_write> o: array<f32>;
fn body(e: u32) {
    o[e] = x[e] + sigm(r[e]) * v[e];
}
");

/// The latent attention's cache of T new positions: each row of `kv` [T,
/// latent + rope] (its rope part already rotated) goes to cache row past + i,
/// its latent part normalized (RMS, times `g`).
/// params: T, latent, row (latent + rope), eps, past
pub static MLA_STORE: Kernel = Kernel {
    name: "mla_store",
    src: const_format_concat!(r"
@group(0) @binding(1) var<storage, read> kv: array<f32>;
@group(0) @binding(2) var<storage, read> g: array<f32>;
@group(0) @binding(3) var<storage, read_write> cache: array<f32>;
@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let rows = pu(0u);
    let lat = pu(1u);
    let row = pu(2u);
    for (var r = wg.x; r < rows; r += nw.x) {
        let base = r * row;
        var s = 0.0;
        for (var i = lid; i < lat; i += 64u) { let v = kv[base + i]; s = fma(v, v, s); }
        let inv = 1.0 / sqrt(row_sum(vec2<f32>(s, 0.0), lid).x / f32(lat) + pf(3u));
        let dst = (pu(4u) + r) * row;
        for (var i = lid; i < row; i += 64u) {
            var v = kv[base + i];
            if (i < lat) { v = v * inv * g[i]; }
            cache[dst + i] = v;
        }
    }
}
", ROW_SUM),
    trusted: false,
};

/// Latent attention: query (i, h) of `q` [T, heads, nope + rope] moves its
/// first `nope` values into the latent space through the head's key rows of
/// `kvb` [heads * (nope + v), latent], scores every cached position it may see
/// (cache [capacity, latent + rope]: the latent, then the rotated key part),
/// and turns the weighted sum of latents into `v` values through the head's
/// value rows. latent <= 1024, nope <= 256, rope <= 128.
/// params: T * heads, heads, nope, rope, v, latent, past, scale
pub static ATTEND_MLA: Kernel = Kernel {
    name: "attend_mla",
    src: const_format_concat!(r"
@group(0) @binding(1) var<storage, read> qv: array<f32>;
@group(0) @binding(2) var<storage, read> kvb: array<f32>;
@group(0) @binding(3) var<storage, read> cache: array<f32>;
@group(0) @binding(4) var<storage, read_write> o: array<f32>;
var<workgroup> qn: array<f32, 256>;
var<workgroup> qr: array<f32, 128>;
var<workgroup> ql: array<f32, 1024>;
var<workgroup> sc: array<f32, 256>;
@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let rows = pu(0u);
    let heads = pu(1u);
    let nope = pu(2u);
    let rope = pu(3u);
    let vd = pu(4u);
    let lat = pu(5u);
    let scale = pf(7u);
    let qk = nope + rope;
    let row = lat + rope;
    for (var r = wg.x; r < rows; r += nw.x) {
        let i = r / heads;
        let hh = r % heads;
        let seen = pu(6u) + i + 1u;
        let hb = hh * (nope + vd) * lat;
        for (var t = lid; t < nope; t += 64u) { qn[t] = qv[r * qk + t]; }
        for (var t = lid; t < rope; t += 64u) { qr[t] = qv[r * qk + nope + t]; }
        workgroupBarrier();
        for (var c = lid; c < lat; c += 64u) {
            var s = 0.0;
            for (var n = 0u; n < nope; n++) { s = fma(qn[n], kvb[hb + n * lat + c], s); }
            ql[c] = s;
        }
        workgroupBarrier();
        var m = -inf();
        var l = 0.0;
        var acc: array<f32, 16>;
        for (var q = 0u; q < 16u; q++) { acc[q] = 0.0; }
        for (var j0 = 0u; j0 < seen; j0 += 256u) {
            let cnt = min(256u, seen - j0);
            var lm = -inf();
            for (var jj = lid; jj < cnt; jj += 64u) {
                let kb = (j0 + jj) * row;
                var s = 0.0;
                for (var t = 0u; t < lat; t++) { s = fma(ql[t], cache[kb + t], s); }
                for (var t = 0u; t < rope; t++) { s = fma(qr[t], cache[kb + lat + t], s); }
                s = s * scale;
                sc[jj] = s;
                lm = max(lm, s);
            }
            let nm = max(m, row_max(lm, lid));
            let f = exp(m - nm);
            l = l * f;
            for (var q = 0u; q < 16u; q++) { acc[q] = acc[q] * f; }
            for (var jj = 0u; jj < cnt; jj++) {
                let p = exp(sc[jj] - nm);
                l += p;
                let vb = (j0 + jj) * row;
                for (var q = 0u; q < 16u; q++) {
                    let t = lid + q * 64u;
                    if (t < lat) { acc[q] = fma(p, cache[vb + t], acc[q]); }
                }
            }
            m = nm;
            workgroupBarrier();
        }
        for (var q = 0u; q < 16u; q++) {
            let t = lid + q * 64u;
            if (t < lat) { ql[t] = acc[q] / l; }
        }
        workgroupBarrier();
        for (var c = lid; c < vd; c += 64u) {
            let vb = hb + (nope + c) * lat;
            var s = 0.0;
            for (var t = 0u; t < lat; t++) { s = fma(kvb[vb + t], ql[t], s); }
            o[r * vd + c] = s;
        }
        workgroupBarrier();
    }
}
", ROW_SUM),
    trusted: false,
};

/// [`ATTEND_CACHED`] for queries [T, heads * head size] apart from the keys,
/// where each group of query heads reads one key/value head, and a query sees
/// only the last `window` positions when window is not 0.
///
/// `ex` holds the extras: with ALiBi, each head's slope from 0, and a key's
/// score gains the slope times its position (rounded to bfloat16, as
/// transformers keeps it) times the scale; with spans, from the span offset
/// two values (start, end) for each query, a span of positions it sees:
/// added to what it sees (mode 1, a picture's tokens seeing each other both
/// ways), or all it sees (mode 2, the windows of a vision tower). In place
/// of ALiBi (bias 2), a table of `width` values a head from 0: a key's score
/// gains the head's value at the key's position minus the query's plus
/// `center` (T5's buckets of the distance), not scaled.
/// params: T * heads, heads, head size, heads per key/value head, capacity,
/// past, scale, window, soft cap of the scores (0 = none), bias (0 none, 1
/// ALiBi, 2 table), span mode (0 none, 1 added, 2 all), span offset, table
/// width, table center
pub static ATTEND_GQA: Kernel = Kernel {
    name: "attend_gqa",
    src: const_format_concat!(r"
@group(0) @binding(1) var<storage, read> qv: array<f32>;
@group(0) @binding(2) var<storage, read> kc: array<f32>;
@group(0) @binding(3) var<storage, read> vc: array<f32>;
@group(0) @binding(4) var<storage, read_write> o: array<f32>;
@group(0) @binding(5) var<storage, read> ex: array<f32>;
var<workgroup> qs: array<f32, 256>;
var<workgroup> sc: array<f32, 256>;
fn bf16(x: f32) -> f32 {
    let b = bitcast<u32>(x);
    return bitcast<f32>((b + 0x7fffu + ((b >> 16u) & 1u)) & 0xffff0000u);
}
@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let rows = pu(0u);
    let heads = pu(1u);
    let d = pu(2u);
    let group = pu(3u);
    let cap = pu(4u);
    let scale = pf(6u);
    let window = pu(7u);
    let softcap = pf(8u);
    let alibi = pu(9u);
    let spans = pu(10u);
    let soff = pu(11u);
    for (var r = wg.x; r < rows; r += nw.x) {
        let i = r / heads;
        let hh = r % heads;
        let kh = hh / group;
        var seen = pu(5u) + i + 1u;
        var start = 0u;
        if (window != 0u && seen > window) { start = seen - window; }
        if (spans != 0u) {
            let lo = u32(ex[soff + 2u * i]);
            let hi = u32(ex[soff + 2u * i + 1u]);
            if (spans == 2u) {
                start = lo;
                seen = hi;
            } else if (hi > lo) {
                start = min(start, lo);
                seen = max(seen, hi);
            }
        }
        var slope = 0.0;
        if (alibi == 1u) { slope = ex[hh]; }
        for (var t = lid; t < d; t += 64u) { qs[t] = qv[r * d + t]; }
        workgroupBarrier();
        var m = -inf();
        var l = 0.0;
        var acc = vec4<f32>(0.0);
        for (var j0 = start; j0 < seen; j0 += 256u) {
            let cnt = min(256u, seen - j0);
            var lm = -inf();
            for (var jj = lid; jj < cnt; jj += 64u) {
                let kb = (kh * cap + j0 + jj) * d;
                var s = 0.0;
                for (var t = 0u; t < d; t++) { s = fma(qs[t], kc[kb + t], s); }
                s = s * scale;
                if (alibi == 1u) { s += bf16(slope * f32(j0 + jj)) * scale; }
                if (alibi == 2u) { s += ex[hh * pu(12u) + j0 + jj + pu(13u) - (pu(5u) + i)]; }
                if (softcap != 0.0) { s = softcap * tanh(s / softcap); }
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
                let vb = (kh * cap + j0 + jj) * d;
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
            if (t < d) { o[r * d + t] = acc[q] / l; }
        }
        workgroupBarrier();
    }
}
", ROW_SUM),
    trusted: false,
};

// ------------------------------------------------------------ training extras
//
// Kernels that let a training or evaluation loop stay on the GPU: picking
// classes, counting hits, one-hot rows, selecting by a mask, batch norm in a
// few dispatches, and Adam over every parameter at once.

// params: count (outer * inner), n, inner, largest; the position of the largest
// (largest 1) or smallest value along the middle axis of (outer, n, inner), the
// first one on ties, as the CPU picks it
grid_kernel!(ARG_AXIS, "arg_axis", r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read_write> o: array<f32>;
fn body(e: u32) {
    let n = pu(1u);
    let inner = pu(2u);
    let big = pu(3u) == 1u;
    let base = (e / inner) * n * inner + e % inner;
    var best = 0u;
    var bv = x[base];
    for (var i = 1u; i < n; i++) {
        let v = x[base + i * inner];
        if ((big && v > bv) || (!big && v < bv)) { bv = v; best = i; }
    }
    o[e] = f32(best);
}
");

// params: rows, C; 1 where the row's prediction is its target, else 0: the
// largest of C scores, or for C = 1 whether the score is above 0
grid_kernel!(HITS, "hits", r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read> y: array<f32>;
@group(0) @binding(3) var<storage, read_write> o: array<f32>;
fn body(r: u32) {
    let c = pu(1u);
    var cls = 0.0;
    if (c == 1u) {
        cls = select(0.0, 1.0, x[r] > 0.0);
    } else {
        let base = r * c;
        var best = 0u;
        var bv = x[base];
        for (var i = 1u; i < c; i++) {
            let v = x[base + i];
            if (v > bv) { bv = v; best = i; }
        }
        cls = f32(best);
    }
    o[r] = select(0.0, 1.0, abs(cls - y[r]) < 0.5);
}
");

// params: count (rows * classes), classes; one-hot rows of class numbers (cut
// toward zero, as the CPU reads them). A row whose class is out of range is NaN:
// the GPU cannot stop with an error, and NaN shows up in whatever uses it.
grid_kernel!(ONE_HOT, "one_hot", r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read_write> o: array<f32>;
fn body(e: u32) {
    let classes = pu(1u);
    let v = x[e / classes];
    let t = select(trunc(v), 0.0, v != v);
    var r = 0.0;
    if (t < 0.0 || t >= f32(classes)) {
        r = nan();
    } else if (u32(t) == e % classes) {
        r = 1.0;
    }
    o[e] = r;
}
");

// params: n; a where cond is not 0, else b (all the same shape)
grid_kernel!(WHERE, "where", r"
@group(0) @binding(1) var<storage, read> cond: array<f32>;
@group(0) @binding(2) var<storage, read> a: array<f32>;
@group(0) @binding(3) var<storage, read> b: array<f32>;
@group(0) @binding(4) var<storage, read_write> o: array<f32>;
fn body(i: u32) { o[i] = select(b[i], a[i], cond[i] != 0.0); }
");

/// Batch norm statistics, first pass: x is (N, C, S) and each channel's m =
/// N * S values are cut into P parts of `chunk`; a workgroup per (channel,
/// part) gives the part's mean and sum of squared differences from it (two
/// passes over the part, so no precision is lost to large means).
/// params: C, S, m, P, chunk
pub static BN_PART: Kernel = Kernel {
    name: "bn_part",
    src: const_format_concat!(r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read_write> part: array<f32>;
@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let ch = pu(0u);
    let s = pu(1u);
    let m = pu(2u);
    let parts = pu(3u);
    let chunk = pu(4u);
    for (var t = wg.x; t < ch * parts; t += nw.x) {
        let c = t / parts;
        let q0 = (t % parts) * chunk;
        let q1 = min(m, q0 + chunk);
        var acc = 0.0;
        for (var q = q0 + lid; q < q1; q += 64u) { acc += x[((q / s) * ch + c) * s + q % s]; }
        let mean = row_sum(vec2<f32>(acc, 0.0), lid).x / f32(max(q1 - min(q0, q1), 1u));
        var d = 0.0;
        for (var q = q0 + lid; q < q1; q += 64u) {
            let v = x[((q / s) * ch + c) * s + q % s] - mean;
            d += v * v;
        }
        let m2 = row_sum(vec2<f32>(d, 0.0), lid).x;
        if (lid == 0u) { part[2u * t] = mean; part[2u * t + 1u] = m2; }
    }
}
", ROW_SUM),
    trusted: false,
};

// params: C, P, m, chunk, eps, momentum, unbias (m / (m - 1)); each channel's
// parts merged (Chan's pairwise rule): stats (mean, 1 / sqrt(var + eps)) and
// the running mean and variance moved toward the batch's
grid_kernel!(BN_FINAL, "bn_final", r"
@group(0) @binding(1) var<storage, read> part: array<f32>;
@group(0) @binding(2) var<storage, read> rm: array<f32>;
@group(0) @binding(3) var<storage, read> rv: array<f32>;
@group(0) @binding(4) var<storage, read_write> stats: array<f32>;
@group(0) @binding(5) var<storage, read_write> rm_out: array<f32>;
@group(0) @binding(6) var<storage, read_write> rv_out: array<f32>;
fn body(c: u32) {
    let parts = pu(1u);
    let m = pu(2u);
    let chunk = pu(3u);
    let mom = pf(5u);
    var n = 0.0;
    var mean = 0.0;
    var m2 = 0.0;
    for (var p = 0u; p < parts; p++) {
        let nb = f32(min(chunk, m - min(m, p * chunk)));
        if (nb == 0.0) { continue; }
        let at = 2u * (c * parts + p);
        let tot = n + nb;
        let delta = part[at] - mean;
        mean += delta * (nb / tot);
        m2 += part[at + 1u] + delta * delta * (n * nb / tot);
        n = tot;
    }
    let vr = m2 / max(n, 1.0);
    stats[2u * c] = mean;
    stats[2u * c + 1u] = 1.0 / sqrt(vr + pf(4u));
    rm_out[c] = rm[c] * (1.0 - mom) + mean * mom;
    rv_out[c] = rv[c] * (1.0 - mom) + (vr * pf(6u)) * mom;
}
");

// params: count (N * C * S), C, S; (x - mean) / std * gamma + beta per channel
grid_kernel!(BN_APPLY, "bn_apply", r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(2) var<storage, read> stats: array<f32>;
@group(0) @binding(3) var<storage, read> gm: array<f32>;
@group(0) @binding(4) var<storage, read> bt: array<f32>;
@group(0) @binding(5) var<storage, read_write> y: array<f32>;
fn body(e: u32) {
    let c = (e / pu(2u)) % pu(1u);
    y[e] = ((x[e] - stats[2u * c]) * stats[2u * c + 1u]) * gm[c] + bt[c];
}
");

/// Batch norm's gradient, first pass: per (channel, part) the sums of g and
/// of g * xhat. params: C, S, m, P, chunk
pub static BN_BWD_PART: Kernel = Kernel {
    name: "bn_bwd_part",
    src: const_format_concat!(r"
@group(0) @binding(1) var<storage, read> g: array<f32>;
@group(0) @binding(2) var<storage, read> x: array<f32>;
@group(0) @binding(3) var<storage, read> stats: array<f32>;
@group(0) @binding(4) var<storage, read_write> part: array<f32>;
@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let ch = pu(0u);
    let s = pu(1u);
    let m = pu(2u);
    let parts = pu(3u);
    let chunk = pu(4u);
    for (var t = wg.x; t < ch * parts; t += nw.x) {
        let c = t / parts;
        let mean = stats[2u * c];
        let rs = stats[2u * c + 1u];
        let q0 = (t % parts) * chunk;
        let q1 = min(m, q0 + chunk);
        var acc = vec2<f32>(0.0);
        for (var q = q0 + lid; q < q1; q += 64u) {
            let at = ((q / s) * ch + c) * s + q % s;
            let gv = g[at];
            acc += vec2<f32>(gv, gv * ((x[at] - mean) * rs));
        }
        let r = row_sum(acc, lid);
        if (lid == 0u) { part[2u * t] = r.x; part[2u * t + 1u] = r.y; }
    }
}
", ROW_SUM),
    trusted: false,
};

// params: C, P; the parts added up: the shift's gradient (sum of g) and the
// scale's (sum of g * xhat) per channel
grid_kernel!(BN_BWD_FINAL, "bn_bwd_final", r"
@group(0) @binding(1) var<storage, read> part: array<f32>;
@group(0) @binding(2) var<storage, read_write> dgamma: array<f32>;
@group(0) @binding(3) var<storage, read_write> dbeta: array<f32>;
fn body(c: u32) {
    let parts = pu(1u);
    var acc = vec2<f32>(0.0);
    for (var p = 0u; p < parts; p++) {
        let at = 2u * (c * parts + p);
        acc += vec2<f32>(part[at], part[at + 1u]);
    }
    dbeta[c] = acc.x;
    dgamma[c] = acc.y;
}
");

// params: count, C, S, 1 / m; the input gradient
// gamma / std * (g - sum g / m - xhat * sum(g xhat) / m)
grid_kernel!(BN_BWD_APPLY, "bn_bwd_apply", r"
@group(0) @binding(1) var<storage, read> g: array<f32>;
@group(0) @binding(2) var<storage, read> x: array<f32>;
@group(0) @binding(3) var<storage, read> stats: array<f32>;
@group(0) @binding(4) var<storage, read> gm: array<f32>;
@group(0) @binding(5) var<storage, read> dgamma: array<f32>;
@group(0) @binding(6) var<storage, read> dbeta: array<f32>;
@group(0) @binding(7) var<storage, read_write> dx: array<f32>;
fn body(e: u32) {
    let c = (e / pu(2u)) % pu(1u);
    let rs = stats[2u * c + 1u];
    let inv_m = pf(3u);
    let xh = (x[e] - stats[2u * c]) * rs;
    dx[e] = gm[c] * rs * (g[e] - dbeta[c] * inv_m - xh * (dgamma[c] * inv_m));
}
");

// params: n, lr, weight decay, beta1, beta2, eps, bias correction 1, 2,
// decoupled; Adam over every parameter at once, in place: the weights, their
// gradients and both moments each packed into one buffer (the math of ADAM)
grid_kernel!(ADAM_FLAT, "adam_flat", r"
@group(0) @binding(1) var<storage, read_write> w: array<f32>;
@group(0) @binding(2) var<storage, read> g: array<f32>;
@group(0) @binding(3) var<storage, read_write> m: array<f32>;
@group(0) @binding(4) var<storage, read_write> v: array<f32>;
fn body(i: u32) {
    let lr = pf(1u); let wd = pf(2u); let b1 = pf(3u); let b2 = pf(4u);
    var wv = w[i];
    var gr = g[i];
    if (wd != 0.0) {
        if (pu(8u) == 1u) { wv = wv * (1.0 - lr * wd); } else { gr = gr + wv * wd; }
    }
    let mm = m[i] * b1 + gr * (1.0 - b1);
    let vv = v[i] * b2 + (gr * gr) * (1.0 - b2);
    w[i] = wv - lr * (mm / pf(6u)) / (sqrt(vv / pf(7u)) + pf(5u));
    m[i] = mm;
    v[i] = vv;
}
");

/// Reading weights kept as their file's bytes (`wq`, binding 2) where the
/// kernel needs them, one value at a time: `deq(row, j)` is value `j` of the
/// row starting at byte `row`, for the kind in parameter 2 (1 f16, 2 bf16,
/// 3 q8_0, 4 q4_0, 5 q4_k, 6 q5_k, 7 q6_k, 8 q4_1, 9 q5_0, 10 q5_1, 11 q8_1,
/// 12 q8_k, 13 q2_k, 14 q3_k, 15 iq4_nl, 16 iq4_xs, 17 iq2_xxs, 18 iq2_xs,
/// 19 iq2_s, 20 iq3_xxs, 21 iq3_s, 22 iq1_s, 23 iq1_m), by the formulas of
/// `dequantize_row_*` in ggml that the CPU path uses.
const QUANT_SUM: &str = const_format_concat!(r"
@group(0) @binding(2) var<storage, read> wq: array<u32>;
fn byte(o: u32) -> u32 { return (wq[o >> 2u] >> ((o & 3u) * 8u)) & 0xffu; }
// every 16-bit value of these kinds starts at an even byte, so it never spans two words
fn h16(o: u32) -> u32 { return (wq[o >> 2u] >> ((o & 2u) * 8u)) & 0xffffu; }
fn f16at(o: u32) -> f32 { return unpack2x16float(h16(o)).x; }
fn i8at(o: u32) -> f32 { return f32(bitcast<i32>(byte(o) << 24u) >> 24u); }
fn scale_min(sb: u32, j: u32) -> vec2<f32> {
    if (j < 4u) { return vec2<f32>(f32(byte(sb + j) & 63u), f32(byte(sb + j + 4u) & 63u)); }
    let a = byte(sb + j + 4u);
    return vec2<f32>(f32((a & 15u) | ((byte(sb + j - 4u) >> 6u) << 4u)), f32((a >> 4u) | ((byte(sb + j) >> 6u) << 4u)));
}
fn deq(row: u32, j: u32) -> f32 {
    switch pu(2u) {
        case 1u: { return f16at(row + 2u * j); }
        case 2u: { return bitcast<f32>(h16(row + 2u * j) << 16u); }
        case 3u: {
            let b = row + (j / 32u) * 34u;
            return f16at(b) * i8at(b + 2u + j % 32u);
        }
        case 4u: {
            let b = row + (j / 32u) * 18u;
            let i = j % 32u;
            let q = byte(b + 2u + i % 16u);
            return f16at(b) * (f32(select(q & 15u, q >> 4u, i >= 16u)) - 8.0);
        }
        case 5u, 6u: {
            let q5 = pu(2u) == 6u;
            let b = row + (j / 256u) * select(144u, 176u, q5);
            let i = j % 256u;
            let g = i / 64u;
            let hi = (i % 64u) / 32u;
            let l = i % 32u;
            let sm = scale_min(b + 4u, 2u * g + hi);
            let q = byte(b + select(16u, 48u, q5) + 32u * g + l);
            var v = select(q & 15u, q >> 4u, hi == 1u);
            if (q5 && (byte(b + 16u + l) & (1u << (2u * g + hi))) != 0u) { v += 16u; }
            return f16at(b) * sm.x * f32(v) - f16at(b + 2u) * sm.y;
        }
        case 7u: {
            let b = row + (j / 256u) * 210u;
            let i = j % 256u;
            let n = i / 128u;
            let quarter = (i % 128u) / 32u;
            let l = i % 32u;
            let ql = byte(b + 64u * n + l + 32u * (quarter & 1u));
            let low = select(ql & 15u, ql >> 4u, quarter >= 2u);
            let h = (byte(b + 128u + 32u * n + l) >> (2u * quarter)) & 3u;
            let q = i32(low | (h << 4u)) - 32;
            return f16at(b + 208u) * i8at(b + 192u + 8u * n + l / 16u + 2u * quarter) * f32(q);
        }
        // blocks of 32: q4_1 is d, m, 16 bytes of nibbles; q5_0 is d, 4 bytes of
        // fifth bits, the nibbles; q5_1 is d, m, the fifth bits, the nibbles
        case 8u, 9u, 10u: {
            let kd = pu(2u);
            let has_m = kd != 9u;
            let b = row + (j / 32u) * select(select(24u, 22u, kd == 9u), 20u, kd == 8u);
            let i = j % 32u;
            let q = byte(b + select(6u, select(8u, 4u, kd == 8u), has_m) + i % 16u);
            var v = select(q & 15u, q >> 4u, i >= 16u);
            if (kd != 8u && ((byte(b + select(2u, 4u, has_m) + i / 8u) >> (i % 8u)) & 1u) != 0u) { v += 16u; }
            if (has_m) { return f16at(b) * f32(v) + f16at(b + 2u); }
            return f16at(b) * (f32(v) - 16.0);
        }
        // q8_1: d, d times the sum (not needed), 32 bytes
        case 11u: {
            let b = row + (j / 32u) * 36u;
            return f16at(b) * i8at(b + 4u + j % 32u);
        }
        // q8_k: an f32 d, 256 bytes, the sums (not needed); 292 bytes keep d on a word
        case 12u: {
            let b = row + (j / 256u) * 292u;
            return bitcast<f32>(wq[b >> 2u]) * i8at(b + 4u + j % 256u);
        }
        // q2_k: 16 scale bytes (scale, min), 64 bytes of 2-bit quants, d, dmin
        case 13u: {
            let b = row + (j / 256u) * 84u;
            let i = j % 256u;
            let g = i / 16u;
            let sc = byte(b + g);
            let q = byte(b + 16u + 32u * (g / 8u) + 16u * (g % 2u) + i % 16u);
            let s = 2u * ((g / 2u) % 4u);
            return f16at(b + 80u) * f32(sc & 15u) * f32((q >> s) & 3u) - f16at(b + 82u) * f32(sc >> 4u);
        }
        // q3_k: 32 bytes of high bits, 64 of 2-bit quants, 12 of 6-bit scales, d
        case 14u: {
            let b = row + (j / 256u) * 110u;
            let i = j % 256u;
            let g = i / 16u;
            let kq = g / 4u;
            let lo = (byte(b + 96u + (kq % 2u) * 4u + g % 4u) >> (4u * (kq / 2u))) & 15u;
            let hi = (byte(b + 104u + g % 4u) >> (2u * kq)) & 3u;
            let off = 16u * (g % 2u);
            let q = byte(b + 32u + 32u * (g / 8u) + off + i % 16u);
            let h = byte(b + off + i % 16u);
            let v = i32((q >> (2u * ((g / 2u) % 4u))) & 3u) - select(4, 0, (h & (1u << (g / 2u))) != 0u);
            return f16at(b + 108u) * f32(i32(lo | (hi << 4u)) - 32) * f32(v);
        }
        case 15u: {
            let b = row + (j / 32u) * 18u;
            let i = j % 32u;
            let q = byte(b + 2u + i % 16u);
            return f16at(b) * kv4(select(q & 15u, q >> 4u, i >= 16u));
        }
        case 16u: {
            let b = row + (j / 256u) * 136u;
            let i = j % 256u;
            let ib = i / 32u;
            let l = i % 32u;
            let ls = ((byte(b + 4u + ib / 2u) >> (4u * (ib % 2u))) & 15u) | (((h16(b + 2u) >> (2u * ib)) & 3u) << 4u);
            let q = byte(b + 8u + 16u * ib + l % 16u);
            return f16at(b) * f32(i32(ls) - 32) * kv4(select(q & 15u, q >> 4u, l >= 16u));
        }
        default: { return deq_grid(row, j); }
    }
}
fn kv4(n: u32) -> f32 {
    var t = array<f32, 16>(-127.0, -104.0, -83.0, -65.0, -49.0, -35.0, -22.0, -10.0, 1.0, 13.0, 25.0, 38.0, 53.0, 69.0, 89.0, 113.0);
    return t[n];
}
fn u32at(o: u32) -> u32 { return h16(o) | (h16(o + 2u) << 16u); }
fn sgn(v: f32, s: u32, j: u32) -> f32 { return select(v, -v, ((s >> j) & 1u) != 0u); }
// The i-quants with grids. The tables come first in wq (packed_words): the
// sign patterns at byte 0, the grids of IQ2_XXS at 128, IQ2_XS at 2176,
// IQ2_S at 6272, IQ3_XXS at 14464, IQ3_S at 15488 and IQ1_S at 17536; the
// matrix starts at 33920. Each block of 256 is 8 groups of 32 (ib), each
// 4 runs of 8 (l), value jj of its run.
fn deq_grid(row: u32, j: u32) -> f32 {
    let i = j % 256u;
    let ib = i / 32u;
    let l = (i % 32u) / 8u;
    let jj = i % 8u;
    switch pu(2u) {
        case 17u: {
            let b = 33920u + row + (j / 256u) * 66u;
            let at = b + 2u + 8u * ib;
            let aux = u32at(at + 4u);
            let db = f16at(b) * (0.5 + f32(aux >> 28u)) * 0.25;
            return sgn(db * f32(byte(128u + 8u * byte(at + l) + jj)), byte((aux >> (7u * l)) & 127u), jj);
        }
        case 18u: {
            let b = 33920u + row + (j / 256u) * 74u;
            let sc = byte(b + 66u + ib);
            let db = f16at(b) * (0.5 + f32(select(sc & 15u, sc >> 4u, l >= 2u))) * 0.25;
            let q = h16(b + 2u + 2u * (4u * ib + l));
            return sgn(db * f32(byte(2176u + 8u * (q & 511u) + jj)), byte(q >> 9u), jj);
        }
        case 19u: {
            let b = 33920u + row + (j / 256u) * 82u;
            let sc = byte(b + 74u + ib);
            let db = f16at(b) * (0.5 + f32(select(sc & 15u, sc >> 4u, l >= 2u))) * 0.25;
            let idx = byte(b + 2u + 4u * ib + l) | ((byte(b + 66u + ib) << (8u - 2u * l)) & 768u);
            return sgn(db * f32(byte(6272u + 8u * idx + jj)), byte(b + 34u + 4u * ib + l), jj);
        }
        case 20u: {
            let b = 33920u + row + (j / 256u) * 98u;
            let aux = u32at(b + 66u + 4u * ib);
            let db = f16at(b) * (0.5 + f32(aux >> 28u)) * 0.5;
            let qi = byte(b + 2u + 8u * ib + 2u * l + jj / 4u);
            return sgn(db * f32(byte(14464u + 4u * qi + jj % 4u)), byte((aux >> (7u * l)) & 127u), jj);
        }
        case 21u: {
            let b = 33920u + row + (j / 256u) * 110u;
            let sc = (byte(b + 106u + ib / 2u) >> (4u * (ib % 2u))) & 15u;
            let db = f16at(b) * f32(1u + 2u * sc);
            let hf = jj / 4u;
            let qi = byte(b + 2u + 8u * ib + 2u * l + hf) | ((byte(b + 66u + ib) << (8u - 2u * l - hf)) & 256u);
            return sgn(db * f32(byte(15488u + 4u * qi + jj % 4u)), byte(b + 74u + 4u * ib + l), jj);
        }
        case 22u: {
            let b = 33920u + row + (j / 256u) * 50u;
            let qh = h16(b + 34u + 2u * ib);
            let dl = f16at(b) * f32(2u * ((qh >> 12u) & 7u) + 1u);
            let delta = select(0.125, -0.125, (qh & 32768u) != 0u);
            let gi = byte(b + 2u + 4u * ib + l) | (((qh >> (3u * l)) & 7u) << 8u);
            return dl * (i8at(17536u + 8u * gi + jj) + delta);
        }
        case 23u: {
            let b = 33920u + row + (j / 256u) * 56u;
            // the block's f16 scale is spread over the top four bits of the four scale words
            let bits = (h16(b + 48u) >> 12u) | ((h16(b + 50u) >> 8u) & 240u) | ((h16(b + 52u) >> 4u) & 3840u) | (h16(b + 54u) & 61440u);
            let s = h16(b + 48u + 2u * (ib / 2u)) >> (6u * (ib % 2u));
            let dl = unpack2x16float(bits).x * f32(2u * ((s >> (3u * (l / 2u))) & 7u) + 1u);
            let hb = byte(b + 32u + 2u * ib + l / 2u) >> (4u * (l % 2u));
            let gi = byte(b + 4u * ib + l) | ((hb & 7u) << 8u);
            let delta = select(0.125, -0.125, (hb & 8u) != 0u);
            return dl * (i8at(17536u + 8u * gi + jj) + delta);
        }
        default: { return 0.0; }
    }
}
", ROW_SUM);

/// Rows of `x` [m, K] (from value xoff) times each of the `N` rows of a
/// matrix kept as its file's bytes (row_bytes a row), plus the bias (flags
/// bit 1) and `res` (flags bit 0): [m, N]. A workgroup takes two rows of
/// the matrix for one row of `x`.
/// params: N, K, kind, row_bytes, xoff, flags, m
pub static QMATVEC: Kernel = Kernel {
    name: "qmatvec",
    src: const_format_concat!(r"
@group(0) @binding(1) var<storage, read> x: array<f32>;
@group(0) @binding(3) var<storage, read> bias: array<f32>;
@group(0) @binding(4) var<storage, read> res: array<f32>;
@group(0) @binding(5) var<storage, read_write> o: array<f32>;
@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let n = pu(0u);
    let k = pu(1u);
    let rb = pu(3u);
    let flags = pu(5u);
    let m = pu(6u);
    for (var i = wg.y; i < m; i += nw.y) {
        let xb = pu(4u) + i * k;
        for (var r = wg.x * 2u; r < n; r += nw.x * 2u) {
            let r1 = min(r + 1u, n - 1u);
            var s = vec2<f32>(0.0);
            for (var j = lid; j < k; j += 64u) {
                s = fma(vec2<f32>(x[xb + j]), vec2<f32>(deq(r * rb, j), deq(r1 * rb, j)), s);
            }
            s = row_sum(s, lid);
            if (lid == 0u) {
                if ((flags & 2u) != 0u) { s += vec2<f32>(bias[r], bias[r1]); }
                if ((flags & 1u) != 0u) { s += vec2<f32>(res[i * n + r], res[i * n + r1]); }
                o[i * n + r] = s.x;
                o[i * n + r1] = s.y;
            }
        }
    }
}
", QUANT_SUM),
    trusted: false,
};

/// Rows of `dy` [m, N] times a matrix kept as its file's bytes [N, K]
/// (row_bytes a row): [m, K], the gradient of a product's input. A
/// workgroup takes two columns of the matrix for one row of `dy`.
/// params: N, K, kind, row_bytes, m
pub static QMATVEC_T: Kernel = Kernel {
    name: "qmatvec_t",
    src: const_format_concat!(r"
@group(0) @binding(1) var<storage, read> dy: array<f32>;
@group(0) @binding(3) var<storage, read_write> o: array<f32>;
@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) wg: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>, @builtin(local_invocation_index) lid: u32) {
    let n = pu(0u);
    let k = pu(1u);
    let rb = pu(3u);
    let m = pu(4u);
    for (var i = wg.y; i < m; i += nw.y) {
        for (var c = wg.x * 2u; c < k; c += nw.x * 2u) {
            let c1 = min(c + 1u, k - 1u);
            var s = vec2<f32>(0.0);
            for (var r = lid; r < n; r += 64u) {
                s = fma(vec2<f32>(dy[i * n + r]), vec2<f32>(deq(r * rb, c), deq(r * rb, c1)), s);
            }
            s = row_sum(s, lid);
            if (lid == 0u) {
                o[i * k + c] = s.x;
                o[i * k + c1] = s.y;
            }
        }
    }
}
", QUANT_SUM),
    trusted: false,
};

/// Rows of an embedding kept as its file's bytes for token numbers `ids`.
/// params: count (T * C), C, kind, row_bytes
pub static EMBED_Q: Kernel = Kernel {
    name: "embed_q",
    src: const_format_concat!(r"
@group(0) @binding(1) var<storage, read> ids: array<u32>;
@group(0) @binding(3) var<storage, read_write> o: array<f32>;
@compute @workgroup_size(256)
fn main(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nw: vec3<u32>) {
    let count = pu(0u);
    let c = pu(1u);
    for (var e = gid.x; e < count; e += nw.x * 256u) {
        o[e] = deq(ids[e / c] * pu(3u), e % c);
    }
}
", QUANT_SUM),
    trusted: false,
};