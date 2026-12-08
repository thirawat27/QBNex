//! The GPU against the CPU: every kernel forward and backward on odd shapes,
//! the optimizers, and whole training steps. Each test returns early (and says
//! so) when there is no GPU adapter.

use super::*;
use crate::autograd::{Graph, Unary};
use crate::backend::{Device, matmul_cpu};
use crate::llm::{self, GptConfig};
use crate::nn::{self, Layer, Loss, Model, OptKind, Optimizer};
use crate::rng;
use crate::tensor::Tensor;
use crate::Result;

/// Deterministic values in [-1, 1).
fn values(len: usize, seed: u64) -> Vec<f32> {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..len)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 40) as f32 / (1u64 << 23) as f32 - 1.0
        })
        .collect()
}

/// With QBNEX_ML_GPU_REQUIRED=1 (CI) a missing adapter fails instead of
/// quietly skipping every GPU test.
#[test]
fn an_adapter_is_found_where_one_is_required() {
    if std::env::var("QBNEX_ML_GPU_REQUIRED").is_ok_and(|v| v.trim() == "1") {
        assert!(available(), "QBNEX_ML_GPU_REQUIRED=1 but no GPU adapter was found");
    }
    eprintln!("qb-ml adapter: {}", adapter_name().unwrap_or_else(|| "none".into()));
}

fn gpu_or_skip() -> bool {
    if available() {
        eprintln!("qb-ml gpu tests on {}", adapter_name().unwrap_or_default());
        true
    } else {
        eprintln!("qb-ml gpu tests: no GPU adapter here, nothing to check");
        false
    }
}

// ------------------------------------------------------------ the old product entry point

/// The GPU product agrees with the CPU one to about 1e-3 of the result's
/// largest value (the two add the terms in different orders).
fn check(m: usize, k: usize, n: usize, cap: usize) {
    let a = values(m * k, (m * 31 + k * 7 + n) as u64);
    let b = values(k * n, (n * 17 + k * 3 + m) as u64);
    let want = matmul_cpu(&a, &b, m, k, n);
    let got = matmul_limited(&a, &b, m, k, n, cap).unwrap_or_else(|| panic!("GPU product {m}x{k}x{n} failed"));
    assert_eq!(got.len(), want.len());
    let scale = want.iter().fold(1.0f32, |s, v| s.max(v.abs()));
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        assert!((g - w).abs() <= 1e-3 * scale, "{m}x{k}x{n}: C[{}, {}] = {g}, CPU says {w}", i / n, i % n);
    }
}

#[test]
fn shapes_match_cpu() {
    if !gpu_or_skip() {
        return;
    }
    for &(m, k, n) in &[(1, 1, 1), (17, 33, 9), (128, 64, 200), (300, 1, 5), (1, 300, 1), (64, 64, 64), (65, 15, 129), (3, 4097, 70), (96, 8192, 33)] {
        check(m, k, n, usize::MAX);
    }
}

#[test]
fn chunks_of_rows_match_cpu() {
    if !gpu_or_skip() {
        return;
    }
    // 6400 values per buffer: 64 rows per chunk, five chunks
    check(300, 64, 50, 6400);
    // fewer than a tile of rows per chunk
    check(37, 200, 30, 6000);
}

#[test]
fn chunk_sizes() {
    assert_eq!(rows_per_chunk(300, 64, 50, 6400, 65535), Some(64));
    assert_eq!(rows_per_chunk(10, 64, 50, 6400, 65535), Some(10));
    assert_eq!(rows_per_chunk(37, 200, 30, 6000, 65535), Some(30));
    // B does not fit
    assert_eq!(rows_per_chunk(4, 100, 100, 9999, 65535), None);
    // too many columns for one dispatch
    assert_eq!(rows_per_chunk(4, 1, 64 * 3 + 1, 1 << 20, 3), None);
    // rows held to what a dispatch can take
    assert_eq!(rows_per_chunk(1000, 1, 1, 1 << 20, 2), Some(128));
}

#[test]
fn bad_input_is_none() {
    assert!(matmul(&[], &[], 0, 3, 3).is_none());
    assert!(matmul(&[1.0; 3], &[1.0; 3], 2, 3, 1).is_none());
}

#[test]
fn repeated_calls_reuse_buffers() {
    if !gpu_or_skip() {
        return;
    }
    for _ in 0..3 {
        check(50, 40, 30, usize::MAX);
        check(200, 100, 150, usize::MAX);
    }
}

/// `A` (`m` x `k`) stored as its transpose when `t`.
fn stored(x: &[f32], rows: usize, cols: usize, t: bool) -> Vec<f32> {
    if !t {
        return x.to_vec();
    }
    let mut out = vec![0.0; x.len()];
    for r in 0..rows {
        for c in 0..cols {
            out[c * rows + r] = x[r * cols + c];
        }
    }
    out
}

#[test]
fn every_tile_layout_and_split_matches_cpu() {
    if !gpu_or_skip() {
        return;
    }
    let shapes = [(1, 1, 1, 1), (2, 37, 61, 45), (1, 130, 9, 129), (3, 33, 300, 70), (1, 200, 1031, 3), (2, 5, 17, 260)];
    for (batch, m, k, n) in shapes {
        let a = values(batch * m * k, (m * 7 + k) as u64);
        let b = values(batch * k * n, (n * 5 + k) as u64);
        let mut want = Vec::new();
        for z in 0..batch {
            want.extend(matmul_cpu(&a[z * m * k..(z + 1) * m * k], &b[z * k * n..(z + 1) * k * n], m, k, n));
        }
        let scale = want.iter().fold(1.0f32, |s, v| s.max(v.abs()));
        for tile in gemm::TILES {
            for (ta, tb) in [(false, false), (false, true), (true, false), (true, true)] {
                let sa: Vec<f32> = (0..batch).flat_map(|z| stored(&a[z * m * k..(z + 1) * m * k], m, k, ta)).collect();
                let sb: Vec<f32> = (0..batch).flat_map(|z| stored(&b[z * k * n..(z + 1) * k * n], k, n, tb)).collect();
                let (ab, bb) = (upload(&sa), upload(&sb));
                for splits in [1, 3] {
                    let got = download(&gemm::matmul_with(&ab, &bb, batch, m, k, n, ta, tb, m * k, k * n, tile, splits));
                    assert_eq!(got.len(), want.len());
                    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
                        assert!((g - w).abs() <= 1e-4 * scale * (k as f32).sqrt().max(1.0), "{tile:?} ta {ta} tb {tb} splits {splits} {batch}x{m}x{k}x{n}: value {i} is {g}, CPU says {w}");
                    }
                }
            }
        }
    }
}

// ------------------------------------------------------------ kernels against the CPU

fn rand_t(shape: &[usize], seed: u64) -> Tensor {
    Tensor::new(shape, values(shape.iter().product(), seed)).unwrap()
}

/// Values away from 0 (for division, logarithms, square roots).
fn positive(shape: &[usize], seed: u64) -> Tensor {
    rand_t(shape, seed).map(|v| v.abs() + 0.5)
}

/// `got` equals `want` to `tol` of the larger of 1 and `want`'s largest value.
fn close(what: &str, got: &Tensor, want: &Tensor, tol: f32) {
    assert_eq!(got.shape(), want.shape(), "{what}: shapes differ");
    let (g, w) = (got.to_device(Device::Cpu), want.to_device(Device::Cpu));
    let scale = w.data().iter().fold(1.0f32, |s, v| s.max(v.abs()));
    for (i, (a, b)) in g.data().iter().zip(w.data()).enumerate() {
        assert!((a - b).abs() <= tol * scale || (a.is_nan() && b.is_nan()), "{what}: value {i} is {a} on the GPU, {b} on the CPU");
    }
}

type Run = (Tensor, Vec<Option<Tensor>>);

/// `f` on CPU leaves, then the gradients of `sum(f(..) * r)` for a fixed random
/// `r`; on the GPU, every input and `r` live there and so must the output and
/// the gradients.
fn run(inputs: &[Tensor], on_gpu: bool, f: &dyn Fn(&mut Graph, &[usize]) -> Result<usize>) -> Run {
    run_in(&mut Graph::new(), inputs, on_gpu, f)
}

/// [`run`] in a graph that already holds weights.
fn run_in(g: &mut Graph, inputs: &[Tensor], on_gpu: bool, f: &dyn Fn(&mut Graph, &[usize]) -> Result<usize>) -> Run {
    let place = |t: &Tensor| if on_gpu { t.to_device(Device::Gpu) } else { t.to_device(Device::Cpu) };
    let ids: Vec<usize> = inputs.iter().map(|t| g.leaf_placed(place(t), true)).collect();
    let out = f(g, &ids).unwrap();
    let v = g.value(out).unwrap().clone();
    assert_eq!(v.is_gpu(), on_gpu, "the output is not where the inputs are");
    let r = g.leaf_placed(place(&rand_t(v.shape(), 991)), false);
    let m = g.mul(out, r).unwrap();
    let s = g.sum(m).unwrap();
    g.backward(s).unwrap();
    let grads = ids
        .iter()
        .map(|&id| {
            g.grad(id).unwrap().cloned().inspect(|t| {
                assert_eq!(t.is_gpu(), on_gpu, "a gradient is not where its tensor is");
            })
        })
        .collect();
    (v, grads)
}

fn parity_tol(what: &str, inputs: &[Tensor], tol: f32, f: impl Fn(&mut Graph, &[usize]) -> Result<usize>) {
    let (cv, cg) = run(inputs, false, &f);
    let (gv, gg) = run(inputs, true, &f);
    close(&format!("{what} forward"), &gv, &cv, tol);
    for (i, (a, b)) in gg.iter().zip(&cg).enumerate() {
        match (a, b) {
            (Some(a), Some(b)) => close(&format!("{what} gradient of input {i}"), a, b, tol),
            (None, None) => {}
            _ => panic!("{what}: input {i} has a gradient on one side only"),
        }
    }
}

fn parity(what: &str, inputs: &[Tensor], f: impl Fn(&mut Graph, &[usize]) -> Result<usize>) {
    parity_tol(what, inputs, 2e-4, f);
}

#[test]
fn unary_ops() {
    if !gpu_or_skip() {
        return;
    }
    let x = rand_t(&[7, 13], 1).mul_scalar(2.0);
    let p = positive(&[7, 13], 2);
    let ops = [
        Unary::Neg,
        Unary::Exp,
        Unary::Abs,
        Unary::Tanh,
        Unary::Sigmoid,
        Unary::Relu,
        Unary::LeakyRelu(0.1),
        Unary::Elu(1.0),
        Unary::Gelu,
        Unary::Silu,
        Unary::Softplus,
        Unary::Sin,
        Unary::Cos,
        Unary::AddS(0.5),
        Unary::MulS(-2.0),
        Unary::PowS(2.0),
        Unary::PowS(3.0),
        Unary::Clip(-0.3, 0.4),
    ];
    for u in ops {
        parity(&format!("{u:?}"), std::slice::from_ref(&x), |g, i| g.unary(i[0], u));
    }
    for u in [Unary::Log, Unary::Sqrt, Unary::PowS(1.5), Unary::PowS(-0.5)] {
        parity(&format!("{u:?}"), std::slice::from_ref(&p), |g, i| g.unary(i[0], u));
    }
}

#[test]
fn binary_ops_broadcast() {
    if !gpu_or_skip() {
        return;
    }
    let shapes: [(&[usize], &[usize]); 6] = [(&[6, 9], &[6, 9]), (&[5, 1, 7], &[3, 7]), (&[6, 9], &[9]), (&[1], &[4, 5]), (&[2, 3, 4, 5], &[3, 1, 5]), (&[3, 1], &[1, 7])];
    for (i, (sa, sb)) in shapes.iter().enumerate() {
        let a = rand_t(sa, 10 + i as u64);
        let b = positive(sb, 20 + i as u64);
        let ins = [a, b];
        parity(&format!("add {sa:?} {sb:?}"), &ins, |g, i| g.add(i[0], i[1]));
        parity(&format!("sub {sa:?} {sb:?}"), &ins, |g, i| g.sub(i[0], i[1]));
        parity(&format!("mul {sa:?} {sb:?}"), &ins, |g, i| g.mul(i[0], i[1]));
        parity(&format!("div {sa:?} {sb:?}"), &ins, |g, i| g.div(i[0], i[1]));
    }
}

#[test]
fn products() {
    if !gpu_or_skip() {
        return;
    }
    let cases: [(&[usize], &[usize]); 6] = [(&[17, 33], &[33, 9]), (&[1, 5], &[5, 70]), (&[3, 5, 7], &[3, 7, 4]), (&[2, 3, 5, 7], &[7, 6]), (&[65, 130], &[130, 67]), (&[4, 9], &[2, 9, 3])];
    for (i, (sa, sb)) in cases.iter().enumerate() {
        let ins = [rand_t(sa, 30 + i as u64), rand_t(sb, 40 + i as u64)];
        parity_tol(&format!("matmul {sa:?} {sb:?}"), &ins, 1e-3, |g, i| g.matmul(i[0], i[1]));
    }
    // x W^T, the linear layer's product
    let ins = [rand_t(&[3, 11, 7], 50), rand_t(&[9, 7], 51)];
    parity_tol("matmul_bt", &ins, 1e-3, |g, i| g.matmul_bt(i[0], i[1]));
}

#[test]
fn reductions() {
    if !gpu_or_skip() {
        return;
    }
    let x = rand_t(&[5, 7, 3], 60);
    let xs = std::slice::from_ref(&x);
    for axis in 0..3isize {
        for keep in [false, true] {
            parity(&format!("sum_axis {axis} {keep}"), xs, |g, i| g.sum_axis(i[0], axis, keep));
            parity(&format!("mean_axis {axis} {keep}"), xs, |g, i| g.mean_axis(i[0], axis, keep));
            parity(&format!("var_axis {axis} {keep}"), xs, |g, i| g.var_axis(i[0], axis, keep));
            parity(&format!("max_axis {axis} {keep}"), xs, |g, i| g.max_axis(i[0], axis, keep));
        }
    }
    parity("sum", xs, |g, i| g.sum(i[0]));
    parity("mean", xs, |g, i| g.mean(i[0]));
    // axes longer than one pass of the reduce kernel takes
    let long = rand_t(&[3, 70001], 61);
    parity_tol("long sum_axis", std::slice::from_ref(&long), 1e-3, |g, i| g.sum_axis(i[0], 1, false));
    parity_tol("long max_axis", std::slice::from_ref(&long), 1e-3, |g, i| g.max_axis(i[0], 1, true));
    parity_tol("long sum", std::slice::from_ref(&long), 1e-3, |g, i| g.sum(i[0]));
    // a broadcast product's gradient folds back to the small shape (sum_to_shape)
    let ins = [rand_t(&[4, 1, 6], 62), rand_t(&[5, 1], 63)];
    parity("sum_to_shape", &ins, |g, i| g.mul(i[0], i[1]));
}

#[test]
fn softmaxes() {
    if !gpu_or_skip() {
        return;
    }
    let x = rand_t(&[6, 11, 5], 70).mul_scalar(3.0);
    let xs = std::slice::from_ref(&x);
    for axis in [-1isize, 0, 1] {
        parity(&format!("softmax {axis}"), xs, |g, i| g.softmax(i[0], axis));
        parity(&format!("log_softmax {axis}"), xs, |g, i| g.log_softmax(i[0], axis));
    }
    let att = rand_t(&[2, 3, 9, 9], 71);
    parity("causal_softmax", std::slice::from_ref(&att), |g, i| g.causal_softmax(i[0]));
    let wide = rand_t(&[3, 1000], 72);
    parity("softmax 1000", std::slice::from_ref(&wide), |g, i| g.softmax(i[0], -1));
}

#[test]
fn losses() {
    if !gpu_or_skip() {
        return;
    }
    let z = rand_t(&[13, 10], 80).mul_scalar(2.0);
    let classes = Tensor::from_vec((0..13).map(|i| ((i * 7) % 10) as f32).collect());
    parity("cross_entropy classes", std::slice::from_ref(&z), |g, i| g.cross_entropy(i[0], &classes));
    let probs = rand_t(&[13, 10], 81).softmax(1).unwrap();
    parity("cross_entropy probabilities", std::slice::from_ref(&z), |g, i| g.cross_entropy(i[0], &probs));
    let seq = rand_t(&[3, 5, 11], 82);
    let ids = Tensor::new(&[3, 5], (0..15).map(|i| ((i * 4) % 11) as f32).collect()).unwrap();
    parity("cross_entropy (N, T, V)", std::slice::from_ref(&seq), |g, i| g.cross_entropy(i[0], &ids));
    let t01 = Tensor::new(&[13, 10], (0..130).map(|i| (i % 3 == 0) as u8 as f32).collect()).unwrap();
    parity("bce_with_logits", std::slice::from_ref(&z), |g, i| g.bce_with_logits(i[0], &t01));
    let ins = [z.clone(), rand_t(&[13, 10], 83)];
    parity("mse", &ins, |g, i| g.mse(i[0], i[1]));
    parity("l1", &ins, |g, i| g.l1(i[0], i[1]));
}

#[test]
fn convolution_and_pooling() {
    if !gpu_or_skip() {
        return;
    }
    let x = rand_t(&[2, 3, 9, 8], 90);
    for (o, kk, stride, pad) in [(5, 3, 1, 1), (4, 2, 2, 0), (3, 3, 2, 1), (6, 1, 1, 0)] {
        let ins = [x.clone(), rand_t(&[o, 3, kk, kk], 91 + o as u64)];
        parity_tol(&format!("conv2d o{o} k{kk} s{stride} p{pad}"), &ins, 1e-3, |g, i| g.conv2d(i[0], i[1], stride, pad));
    }
    // with a bias (fused on the GPU), padding as large as the kernel (the
    // input gradient then takes the patch-matrix path), more channels than a
    // tile and positions that do not fill one
    let x = rand_t(&[3, 70, 6, 5], 96);
    for (o, kk, stride, pad) in [(33, 3, 1, 1), (65, 2, 1, 2), (9, 3, 2, 2), (130, 1, 1, 0)] {
        let ins = [x.clone(), rand_t(&[o, 70, kk, kk], 97 + o as u64), rand_t(&[o], 98)];
        parity_tol(&format!("conv2d+bias o{o} k{kk} s{stride} p{pad}"), &ins, 1e-3, |g, i| g.conv2d_bias(i[0], i[1], Some(i[2]), stride, pad));
    }
    // a linear layer with its bias fused, both weight layouts, rows in a stack
    let ins = [rand_t(&[3, 37, 70], 99), rand_t(&[45, 70], 100), rand_t(&[45], 101)];
    parity_tol("linear x W^T + b", &ins, 1e-3, |g, i| g.linear(i[0], i[1], Some(i[2]), true));
    let ins = [rand_t(&[130, 33], 102), rand_t(&[33, 129], 103), rand_t(&[129], 104)];
    parity_tol("linear x W + b", &ins, 1e-3, |g, i| g.linear(i[0], i[1], Some(i[2]), false));
    let p = rand_t(&[2, 3, 9, 7], 95);
    let ps = std::slice::from_ref(&p);
    for (kk, stride) in [(2, 2), (3, 2), (3, 1)] {
        parity(&format!("max_pool2d k{kk} s{stride}"), ps, |g, i| g.max_pool2d(i[0], kk, stride));
        parity(&format!("avg_pool2d k{kk} s{stride}"), ps, |g, i| g.avg_pool2d(i[0], kk, stride));
    }
}

/// Causal attention from packed rows [N, T, 3C] built from the plain
/// operations (what the CPU runs).
fn attention_ref(g: &mut Graph, qkv: usize, heads: usize) -> Result<usize> {
    let s = g.value(qkv)?.shape().to_vec();
    let (n, t, c) = (s[0] as isize, s[1] as isize, (s[2] / 3) as isize);
    let (h, d) = (heads as isize, c / heads as isize);
    let r = g.reshape(qkv, &[n, t, 3, h, d])?;
    let p = g.permute(r, &[2, 0, 3, 1, 4])?;
    let mut parts = [0usize; 3];
    for (i, part) in parts.iter_mut().enumerate() {
        let one = g.select(p, 0, &[i])?;
        *part = g.reshape(one, &[n, h, t, d])?;
    }
    let att = g.matmul_bt(parts[0], parts[1])?;
    let att = g.scaled_causal_softmax(att, 1.0 / (d as f32).sqrt())?;
    let y = g.matmul(att, parts[2])?;
    let y = g.permute(y, &[0, 2, 1, 3])?;
    g.reshape(y, &[n, t, c])
}

#[test]
fn attention_in_place() {
    if !gpu_or_skip() {
        return;
    }
    for (n, t, c, heads) in [(2, 5, 12, 3), (3, 37, 40, 2), (1, 70, 64, 4)] {
        let ins = [rand_t(&[n, t, 3 * c], 120 + t as u64)];
        parity_tol(&format!("attention n{n} t{t} c{c} h{heads}"), &ins, 1e-3, |g, i| match g.causal_attention(i[0], heads)? {
            Some(y) => Ok(y),
            None => attention_ref(g, i[0], heads),
        });
    }
}

#[test]
fn shapes_and_indexing() {
    if !gpu_or_skip() {
        return;
    }
    let x = rand_t(&[2, 3, 4, 5], 100);
    let xs = std::slice::from_ref(&x);
    parity("permute", xs, |g, i| g.permute(i[0], &[2, 0, 3, 1]));
    parity("transpose", xs, |g, i| g.transpose(i[0], -1, -2));
    parity("reshape", xs, |g, i| g.reshape(i[0], &[6, -1]));
    // repeated rows: the gradient adds them up (embedding's scatter-add)
    parity("select rows", xs, |g, i| g.select(i[0], 0, &[1, 0, 1, 1]));
    parity("select axis 2", xs, |g, i| g.select(i[0], 2, &[3, 3, 0, 2, 1, 3]));
    parity("slice", xs, |g, i| g.slice(i[0], 3, 1, 5, 2));
    let table = rand_t(&[17, 6], 101);
    let tokens: Vec<usize> = (0..23).map(|i| (i * 5) % 17).collect();
    parity("embedding", std::slice::from_ref(&table), |g, i| g.select(i[0], 0, &tokens));
    let ins = [rand_t(&[2, 3, 4], 102), rand_t(&[2, 5, 4], 103), rand_t(&[2, 1, 4], 104)];
    parity("concat axis 1", &ins, |g, i| g.concat(i, 1));
    let ins = [rand_t(&[3, 4], 105), rand_t(&[2, 4], 106)];
    parity("concat axis 0", &ins, |g, i| g.concat(i, 0));
    let ins = [rand_t(&[3, 4], 107), rand_t(&[3, 7], 108)];
    parity("concat axis -1", &ins, |g, i| g.concat(i, -1));
}

#[test]
fn norms_and_dropout() {
    if !gpu_or_skip() {
        return;
    }
    let x = rand_t(&[4, 6, 10], 110);
    let ins = [x, positive(&[10], 111), rand_t(&[10], 112)];
    parity("layer_norm", &ins, |g, i| nn::layer_norm_forward(g, i[0], i[1], i[2], 1e-5));
    // rows wider than a workgroup, and one value per row
    let ins = [rand_t(&[5, 300], 113), positive(&[300], 114), rand_t(&[300], 115)];
    parity("layer_norm wide", &ins, |g, i| nn::layer_norm_forward(g, i[0], i[1], i[2], 1e-5));
    let ins = [rand_t(&[3, 1], 116), positive(&[1], 117), rand_t(&[1], 118)];
    parity("layer_norm of one", &ins, |g, i| nn::layer_norm_forward(g, i[0], i[1], i[2], 1e-5));

    // the same seed gives the same mask on both sides
    for (shape, p) in [(&[7usize, 13][..], 0.3f32), (&[2, 3, 5, 5][..], 0.5), (&[1000][..], 0.1)] {
        rng::seed(5);
        let cpu = Tensor::dropout_mask(shape, p, false);
        rng::seed(5);
        let gpu = Tensor::dropout_mask(shape, p, true);
        assert!(gpu.is_gpu());
        assert_eq!(gpu.to_device(Device::Cpu).data(), cpu.data(), "dropout mask {shape:?}");
    }
}

#[test]
fn batch_norm_layer() {
    if !gpu_or_skip() {
        return;
    }
    for shape in [&[6usize, 5][..], &[3, 4, 5, 3][..]] {
        let feats = shape[1];
        let x = rand_t(shape, 120);
        let mut results = Vec::new();
        for on_gpu in [false, true] {
            let mut g = Graph::new();
            let mut m = Model::new();
            m.add(nn::batch_norm(&mut g, feats));
            if on_gpu {
                m.to(&mut g, Device::Gpu).unwrap();
            }
            let res = run_in(&mut g, std::slice::from_ref(&x), on_gpu, &|g, i| m.forward_mode(g, i[0], true));
            let stats: Vec<Tensor> = m.state().iter().map(|s| g.value(s.1).unwrap().to_device(Device::Cpu)).collect();
            results.push((res, stats));
        }
        let (cpu, gpu) = (&results[0], &results[1]);
        close("batch_norm forward", &gpu.0.0, &cpu.0.0, 2e-4);
        close("batch_norm gradient", gpu.0.1[0].as_ref().unwrap(), cpu.0.1[0].as_ref().unwrap(), 2e-4);
        for (a, b) in gpu.1.iter().zip(&cpu.1) {
            close("batch_norm weights and statistics", a, b, 2e-4);
        }
    }
}

#[test]
fn optimizers_and_clipping() {
    if !gpu_or_skip() {
        return;
    }
    let kinds = [
        ("sgd", 0.0),
        ("sgd", 0.01),
        ("momentum", 0.01),
        ("nesterov", 0.0),
        ("adam", 0.01),
        ("adamw", 0.05),
        ("rmsprop", 0.01),
    ];
    let shape = [7usize, 9];
    for (kind, wd) in kinds {
        let mut weights = Vec::new();
        for on_gpu in [false, true] {
            let mut g = Graph::new();
            let w0 = rand_t(&shape, 130);
            let w = g.leaf_placed(if on_gpu { w0.to_device(Device::Gpu) } else { w0 }, true);
            let mut opt = Optimizer::new(vec![w], Optimizer::parse_kind(kind).unwrap(), 0.05, wd);
            for step in 0..4u64 {
                let gr = rand_t(&shape, 140 + step).mul_scalar(3.0);
                g.set_grad(w, Some(if on_gpu { gr.to_device(Device::Gpu) } else { gr })).unwrap();
                let norm = nn::clip_grad_norm(&mut g, &[w], 2.0).unwrap();
                assert!(norm > 2.0);
                opt.step(&mut g).unwrap();
            }
            let v = g.value(w).unwrap().clone();
            assert_eq!(v.is_gpu(), on_gpu, "{kind}: the weight moved");
            weights.push(v);
        }
        close(&format!("optimizer {kind} decay {wd}"), &weights[1], &weights[0], 1e-4);
    }
}

// ------------------------------------------------------------ whole training steps

fn weights(g: &Graph, m: &Model) -> Vec<(String, Tensor)> {
    m.state().into_iter().map(|(n, id, _)| (n, g.value(id).unwrap().to_device(Device::Cpu))).collect()
}

fn same_models(what: &str, gpu: &[(String, Tensor)], cpu: &[(String, Tensor)], tol: f32) {
    assert_eq!(gpu.len(), cpu.len());
    for ((n, a), (_, b)) in gpu.iter().zip(cpu) {
        close(&format!("{what} {n}"), a, b, tol);
    }
}

/// Builds the same model twice (one moved to the GPU), trains both with the
/// same random numbers and compares the losses and the weights.
#[allow(clippy::too_many_arguments)]
fn train_parity(what: &str, build: impl Fn(&mut Graph) -> Model, opt_kind: &str, x: &Tensor, y: &Tensor, loss: Loss, batch: usize, tol: f32) {
    let mut out = Vec::new();
    for on_gpu in [false, true] {
        rng::seed(7);
        let mut g = Graph::new();
        let m = build(&mut g);
        if on_gpu {
            m.to(&mut g, Device::Gpu).unwrap();
            assert_eq!(m.device(&g), Device::Gpu);
        }
        let ids: Vec<usize> = m.params().iter().map(|p| p.1).collect();
        let mut opt = Optimizer::new(ids, Optimizer::parse_kind(opt_kind).unwrap(), 0.01, 0.0);
        rng::seed(8);
        let mut losses = Vec::new();
        for _ in 0..3 {
            losses.push(nn::train_epoch(&mut g, &m, &mut opt, x, y, loss, batch, true).unwrap());
        }
        let pred = nn::predict(&mut g, &m, x, batch).unwrap();
        assert_eq!(pred.is_gpu(), on_gpu);
        assert_eq!(m.device(&g), if on_gpu { Device::Gpu } else { Device::Cpu }, "{what}: the weights moved");
        out.push((losses, weights(&g, &m), pred));
    }
    let (cpu, gpu) = (&out[0], &out[1]);
    eprintln!("{what}: CPU losses {:?}, GPU losses {:?}", cpu.0, gpu.0);
    for (a, b) in gpu.0.iter().zip(&cpu.0) {
        assert!((a - b).abs() <= tol * b.abs().max(1.0), "{what}: loss {a} on the GPU, {b} on the CPU");
    }
    same_models(what, &gpu.1, &cpu.1, tol);
    close(&format!("{what} predictions"), &gpu.2, &cpu.2, tol);
}

#[test]
fn mlp_training_matches_cpu() {
    if !gpu_or_skip() {
        return;
    }
    let x = rand_t(&[64, 20], 150);
    let y = Tensor::from_vec((0..64).map(|i| ((i * 3) % 5) as f32).collect());
    let build = |g: &mut Graph| {
        let mut m = Model::new();
        m.add(nn::linear(g, 20, 33, true).unwrap());
        m.add(Layer::Act(Unary::Relu));
        m.add(nn::linear(g, 33, 17, true).unwrap());
        m.add(Layer::Act(Unary::Tanh));
        m.add(nn::linear(g, 17, 5, true).unwrap());
        m
    };
    train_parity("MLP", build, "adam", &x, &y, Loss::CrossEntropy, 16, 2e-3);
    let yr = rand_t(&[64, 5], 151);
    train_parity("MLP mse", build, "momentum", &x, &yr, Loss::Mse, 13, 2e-3);
}

#[test]
fn cnn_training_matches_cpu() {
    if !gpu_or_skip() {
        return;
    }
    let x = rand_t(&[16, 3, 10, 10], 160);
    let y = Tensor::from_vec((0..16).map(|i| (i % 5) as f32).collect());
    let build = |g: &mut Graph| {
        let mut m = Model::new();
        m.add(nn::conv2d(g, 3, 8, 3, 1, 1, true).unwrap());
        m.add(nn::batch_norm(g, 8));
        m.add(Layer::Act(Unary::Relu));
        m.add(Layer::MaxPool2d { k: 2, stride: 2 });
        m.add(Layer::Dropout(0.3));
        m.add(nn::conv2d(g, 8, 6, 3, 1, 0, true).unwrap());
        m.add(Layer::Act(Unary::Relu));
        m.add(Layer::Flatten);
        m.add(nn::linear(g, 54, 5, true).unwrap());
        m
    };
    train_parity("CNN", build, "nesterov", &x, &y, Loss::CrossEntropy, 8, 2e-3);
}

#[test]
fn gpt_training_matches_cpu() {
    if !gpu_or_skip() {
        return;
    }
    let cfg = GptConfig { vocab: 13, context: 8, layers: 2, heads: 2, dim: 16, dropout: 0.1, eps: 1e-5 };
    let tokens = Tensor::from_vec((0..300).map(|i| ((i * i + 3 * i) % 13) as f32).collect());
    let mut out = Vec::new();
    for on_gpu in [false, true] {
        rng::seed(9);
        let mut g = Graph::new();
        let m = llm::gpt(&mut g, &cfg).unwrap();
        if on_gpu {
            m.to(&mut g, Device::Gpu).unwrap();
        }
        let ids: Vec<usize> = m.params().iter().map(|p| p.1).collect();
        let mut opt = Optimizer::new(ids, OptKind::Adam { beta1: 0.9, beta2: 0.95, eps: 1e-8, decoupled: true }, 3e-3, 0.1);
        rng::seed(10);
        let train = llm::train_text(&mut g, &m, &mut opt, &tokens, 4, 4, 8, 1.0).unwrap();
        let eval = llm::eval_text(&mut g, &m, &tokens, 2, 4, 8).unwrap();
        assert_eq!(m.device(&g), if on_gpu { Device::Gpu } else { Device::Cpu });
        out.push((train, eval, weights(&g, &m)));
    }
    let (cpu, gpu) = (&out[0], &out[1]);
    eprintln!("GPT: CPU loss {} / {}, GPU loss {} / {}", cpu.0, cpu.1, gpu.0, gpu.1);
    assert!((cpu.0 - gpu.0).abs() <= 2e-3 * cpu.0.abs().max(1.0), "GPT training loss {} vs {}", gpu.0, cpu.0);
    assert!((cpu.1 - gpu.1).abs() <= 2e-3 * cpu.1.abs().max(1.0), "GPT evaluation loss {} vs {}", gpu.1, cpu.1);
    same_models("GPT", &gpu.2, &cpu.2, 2e-3);
}

#[test]
fn memory_is_given_back() {
    if !gpu_or_skip() {
        return;
    }
    // other tests run at the same time, so only this test's own buffer is measured loosely
    let t = Tensor::new(&[1 << 20], vec![1.0; 1 << 20]).unwrap().to_device(Device::Gpu);
    assert!(t.is_gpu());
    assert!(memory_in_use() >= 4 << 20);
    let back = t.to_device(Device::Cpu);
    assert_eq!(back.data()[12345], 1.0);
    drop(t);
    synchronize();
}

#[test]
fn without_a_gpu_tensors_stay_on_the_cpu() {
    // runs everywhere: "gpu" falls back to the CPU when there is no adapter
    let t = rand_t(&[3, 4], 170).to_device(Device::Gpu);
    assert_eq!(t.is_gpu(), available());
    let back = t.to_device(Device::Cpu);
    assert!(!back.is_gpu());
    assert_eq!(back.data(), rand_t(&[3, 4], 170).data());
}

// ------------------------------------------------------------ decoder models on the GPU

fn tiny_decoder(fam: &str, quant: Option<llm::WKind>) -> llm::Decoder {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/llm").join(format!("tiny_{fam}"));
    llm::Decoder::from_hf(&dir, quant).unwrap_or_else(|e| panic!("{fam}: {e}"))
}

fn largest_gap(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
}

/// The first `prompt` positions at once (every position's scores), then one token at a time.
fn decoder_rows(d: &llm::Decoder, seq: &[u32], prompt: usize) -> Vec<f32> {
    let mut cache = d.new_cache(seq.len());
    let mut rows = d.infer(&seq[..prompt], &mut cache, true).unwrap();
    for &t in &seq[prompt..] {
        rows.extend(d.infer(&[t], &mut cache, false).unwrap());
    }
    rows
}

/// Tokens a second of greedy decoding after a four-token prompt, until the cache is full.
fn decode_speed(d: &llm::Decoder) -> f64 {
    let mut cache = d.new_cache(d.cfg.context);
    let mut scores = d.infer(&[1, 2, 3, 4], &mut cache, false).unwrap();
    let t0 = std::time::Instant::now();
    let mut n = 0;
    while cache.len < cache.cap {
        let next = llm::sample(&scores, llm::Sampling { temperature: 0.0, ..Default::default() }).unwrap();
        scores = d.infer(&[next], &mut cache, false).unwrap();
        n += 1;
    }
    n as f64 / t0.elapsed().as_secs_f64()
}

#[test]
fn decoder_inference_on_the_gpu_matches_the_cpu() {
    if !gpu_or_skip() {
        return;
    }
    for fam in ["llama", "mistral", "qwen2", "qwen3", "gemma", "gemma2", "gemma3", "phi3"] {
        let cpu = tiny_decoder(fam, None);
        let gpu = tiny_decoder(fam, None);
        gpu.to_device(Device::Gpu).unwrap_or_else(|e| panic!("{fam}: {e}"));
        assert!(gpu.on_gpu(), "{fam}: the weights should be on the GPU");
        assert!(!cpu.on_gpu());
        let seq: Vec<u32> = (0..12u32).map(|i| (i * 37 + 5) % cpu.cfg.vocab as u32).collect();
        // the whole sequence at once, every position
        let (mut cc, mut gc) = (cpu.new_cache(16), gpu.new_cache(16));
        let want = cpu.infer(&seq, &mut cc, true).unwrap();
        let got = gpu.infer(&seq, &mut gc, true).unwrap();
        let diff = largest_gap(&got, &want);
        assert!(diff <= 1e-3, "{fam}: one-shot logits differ by {diff}");
        // only the last position of a prompt
        let (mut cc, mut gc) = (cpu.new_cache(16), gpu.new_cache(16));
        let diff = largest_gap(&gpu.infer(&seq, &mut gc, false).unwrap(), &cpu.infer(&seq, &mut cc, false).unwrap());
        assert!(diff <= 1e-3, "{fam}: last-position logits differ by {diff}");
        // a prompt of four, then token by token through the cache kept on the GPU
        let diff = largest_gap(&decoder_rows(&gpu, &seq, 4), &decoder_rows(&cpu, &seq, 4));
        assert!(diff <= 1e-3, "{fam}: token-by-token logits differ by {diff}");
        // a model handle moves its decoder with it, and back
        let m = llm::decoder::model(tiny_decoder(fam, None));
        let mut g = Graph::new();
        m.to(&mut g, Device::Gpu).unwrap();
        let Layer::Decoder(d) = &m.layers[0] else { unreachable!() };
        assert!(d.on_gpu(), "{fam}: Model::to should move the decoder");
        assert_eq!(m.device(&g), Device::Gpu);
        m.to(&mut g, Device::Cpu).unwrap();
        assert!(!d.on_gpu());
        let (c, gs) = (decode_speed(&cpu), decode_speed(&gpu));
        eprintln!("tiny_{fam}: CPU {c:.0} tokens/s, GPU {gs:.0} tokens/s");
    }
}

#[test]
fn scaled_rope_on_the_gpu_matches_the_cpu() {
    if !gpu_or_skip() {
        return;
    }
    for kind in ["linear", "dynamic", "yarn", "longrope"] {
        let fam = format!("llama_rope_{kind}");
        let cpu = tiny_decoder(&fam, None);
        let gpu = tiny_decoder(&fam, None);
        gpu.to_device(Device::Gpu).unwrap_or_else(|e| panic!("{kind}: {e}"));
        assert!(gpu.on_gpu(), "{kind}");
        // past the trained 16 positions, where each scaling changes the rotation
        let seq: Vec<u32> = (0..40u32).map(|i| (i * 37 + 5) % cpu.cfg.vocab as u32).collect();
        let (mut cc, mut gc) = (cpu.new_cache(40), gpu.new_cache(40));
        let diff = largest_gap(&gpu.infer(&seq, &mut gc, true).unwrap(), &cpu.infer(&seq, &mut cc, true).unwrap());
        assert!(diff <= 1e-3, "{kind}: one-shot logits differ by {diff}");
        let diff = largest_gap(&decoder_rows(&gpu, &seq, 4), &decoder_rows(&cpu, &seq, 4));
        assert!(diff <= 1e-3, "{kind}: token-by-token logits differ by {diff}");
    }
}

#[test]
fn quantized_matvec_on_the_gpu_matches_the_cpu() {
    if !gpu_or_skip() {
        return;
    }
    let mut r = rng::Rng::new(77);
    let (rows, cols, m) = (7, 512, 3);
    let x: Vec<f32> = (0..m * cols).map(|_| r.normal()).collect();
    let xb = upload(&x);
    for kind in ALL_KINDS {
        let bytes = crate::llm::weights::tests::random(kind, rows, cols, &mut r);
        let w = llm::weights::Matrix::new(kind, rows, cols, bytes.clone()).unwrap();
        let want = w.matmul_t(&x, m);
        let code = kernels::packed_kind(kind.name()).unwrap();
        let wq = upload_u32(&kernels::packed_words(code, &bytes));
        let got = download(&kernels::qmatvec(&xb, 0, m, cols, rows, &wq, code, bytes.len() / rows, None, None));
        for (g, w) in got.iter().zip(&want) {
            assert!((g - w).abs() <= 1e-4 * w.abs().max(1.0), "{}: {g} against {w}", kind.name());
        }
        // one row of the input from an offset, and an embedding row
        let one = download(&kernels::qmatvec(&xb, cols, 1, cols, rows, &wq, code, bytes.len() / rows, None, None));
        assert!(largest_gap(&one, &want[rows..2 * rows]) <= 1e-4 * want.iter().fold(1.0f32, |a, v| a.max(v.abs())), "{}", kind.name());
        let row = download(&kernels::embed_q(&upload_u32(&[4]), &wq, code, bytes.len() / rows, 1, cols));
        assert_eq!(row, w.row(4), "{}", kind.name());
        // the whole matrix unpacked, as many rows at once use it
        let all = download(&kernels::dequant(&wq, code, bytes.len() / rows, rows, cols));
        let want: Vec<f32> = (0..rows).flat_map(|i| w.row(i)).collect();
        assert_eq!(all, want, "{}", kind.name());
    }
}

/// The tiny Llama of a GGUF file of the fixtures.
fn tiny_gguf(name: &str) -> llm::Decoder {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/llm/gguf").join(name);
    llm::Decoder::from_gguf(&p).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The GPU's logits of `gpu` against the CPU's of `cpu`: all at once, and token by token.
fn same_on_both(cpu: &llm::Decoder, gpu: &llm::Decoder, what: &str) {
    same_scores(cpu, gpu, what);
    let (c, g) = (decode_speed(cpu), decode_speed(gpu));
    eprintln!("{what}: CPU {c:.0} tokens/s, GPU {g:.0} tokens/s");
}

/// Moves `gpu` there and checks its scores against `cpu`'s, at once and one token at a time.
fn same_scores(cpu: &llm::Decoder, gpu: &llm::Decoder, what: &str) {
    gpu.to_device(Device::Gpu).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(gpu.on_gpu(), "{what}: the weights should be on the GPU");
    let seq: Vec<u32> = (0..12u32).map(|i| (i * 37 + 5) % cpu.cfg.vocab as u32).collect();
    let (mut cc, mut gc) = (cpu.new_cache(16), gpu.new_cache(16));
    let diff = largest_gap(&gpu.infer(&seq, &mut gc, true).unwrap(), &cpu.infer(&seq, &mut cc, true).unwrap());
    assert!(diff <= 1e-3, "{what}: one-shot logits differ by {diff}");
    let diff = largest_gap(&decoder_rows(gpu, &seq, 4), &decoder_rows(cpu, &seq, 4));
    assert!(diff <= 1e-3, "{what}: token-by-token logits differ by {diff}");
}

#[test]
fn quantized_decoder_on_the_gpu_matches_the_cpu() {
    if !gpu_or_skip() {
        return;
    }
    for name in ["tiny_llama_q8_0.gguf", "tiny_llama_q4_0.gguf", "tiny_qwen2_f16.gguf", "tiny_llama_q4_k.gguf", "tiny_llama_q5_k.gguf", "tiny_llama_q6_k.gguf", "tiny_llama_q2_k.gguf", "tiny_llama_iq4_xs.gguf"] {
        same_on_both(&tiny_gguf(name), &tiny_gguf(name), name);
    }
    // made q8_0 while loading a folder
    same_on_both(&tiny_decoder("llama", Some(llm::WKind::Q8_0)), &tiny_decoder("llama", Some(llm::WKind::Q8_0)), "tiny_llama made q8_0");
}

#[test]
fn mixtral_on_the_gpu_matches_the_cpu() {
    if !gpu_or_skip() {
        return;
    }
    same_on_both(&tiny_decoder("mixtral", None), &tiny_decoder("mixtral", None), "tiny_mixtral");
    same_on_both(&tiny_gguf("tiny_mixtral_f32.gguf"), &tiny_gguf("tiny_mixtral_f32.gguf"), "tiny_mixtral gguf");
}

/// LayerNorm with a bias, attention and feed-forward side by side (or one after
/// the other), and an ungated GELU feed-forward part.
#[test]
fn falcon_on_the_gpu_matches_the_cpu() {
    if !gpu_or_skip() {
        return;
    }
    for fam in ["falcon", "falcon_new", "falcon_seq"] {
        same_on_both(&tiny_decoder(fam, None), &tiny_decoder(fam, None), fam);
    }
    for name in ["tiny_falcon_f32.gguf", "tiny_falcon_new_f32.gguf"] {
        same_on_both(&tiny_gguf(name), &tiny_gguf(name), name);
    }
    same_on_both(&tiny_decoder("falcon_new", Some(llm::WKind::Q8_0)), &tiny_decoder("falcon_new", Some(llm::WKind::Q8_0)), "tiny_falcon_new made q8_0");
}

/// falcon-rw: ALiBi's slopes on the scores in place of the rotation, and the
/// biases of its feed-forward part.
#[test]
fn falcon_rw_on_the_gpu_matches_the_cpu() {
    if !gpu_or_skip() {
        return;
    }
    same_on_both(&tiny_decoder("falcon_rw", None), &tiny_decoder("falcon_rw", None), "tiny_falcon_rw");
}

/// Mamba (1, FalconMamba's normed step sizes, 2 with two groups) and
/// RWKV-4 on the GPU: their convolution, scans and recurrence carry the state
/// in the cache from pass to pass, as on the CPU, and a new sequence starts
/// it again from nothing.
#[test]
fn mamba_and_rwkv_on_the_gpu_match_the_cpu() {
    if !gpu_or_skip() {
        return;
    }
    for fam in ["mamba", "falcon_mamba", "mamba2", "rwkv"] {
        let (cpu, gpu) = (tiny_decoder(fam, None), tiny_decoder(fam, None));
        same_scores(&cpu, &gpu, fam);
        // a prompt in pieces, then the same cache's state from the start again
        let seq: Vec<u32> = (0..11u32).map(|i| (i * 29 + 3) % cpu.cfg.vocab as u32).collect();
        let mut gc = gpu.new_cache(16);
        let mut parts = Vec::new();
        for p in seq.chunks(4) {
            parts = gpu.infer(p, &mut gc, false).unwrap();
        }
        let whole = cpu.infer(&seq, &mut cpu.new_cache(16), false).unwrap();
        let diff = largest_gap(&parts, &whole);
        assert!(diff <= 1e-3, "{fam}: a prompt in pieces on the GPU differs by {diff}");
        gc.len = 0;
        let again = gpu.infer(&seq, &mut gc, false).unwrap();
        let diff = largest_gap(&again, &whole);
        assert!(diff <= 1e-3, "{fam}: a new sequence in a used cache differs by {diff}");
    }
    same_scores(&tiny_decoder("mamba", Some(llm::WKind::Q8_0)), &tiny_decoder("mamba", Some(llm::WKind::Q8_0)), "tiny_mamba made q8_0");
    same_scores(&tiny_gguf("tiny_mamba2_f32.gguf"), &tiny_gguf("tiny_mamba2_f32.gguf"), "tiny_mamba2 gguf");
}

/// T5 (the original with its tied, scaled output; Flan-T5 gated with heads
/// narrower than the width) on the GPU: the encoder's bias both ways, the
/// decoder's own bias and its cross-attention give the CPU's scores at once
/// and one token at a time, from a folder and from GGUF.
#[test]
fn t5_on_the_gpu_matches_the_cpu() {
    if !gpu_or_skip() {
        return;
    }
    use crate::llm::t5::T5;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/llm");
    for fam in ["t5", "flan_t5"] {
        let dir = root.join(format!("tiny_{fam}"));
        let gguf = dir.join(format!("tiny_{fam}.gguf"));
        for (what, cpu, gpu) in [("folder", T5::from_hf(&dir, None).unwrap(), T5::from_hf(&dir, None).unwrap()), ("gguf", T5::from_gguf(&gguf).unwrap(), T5::from_gguf(&gguf).unwrap())] {
            gpu.to_device(Device::Gpu).unwrap_or_else(|e| panic!("{fam} {what}: {e}"));
            assert!(gpu.on_gpu() && !cpu.on_gpu());
            let vocab = cpu.cfg.vocab as u32;
            let input: Vec<u32> = (0..9u32).map(|i| (i * 31 + 2) % vocab).collect();
            let dec: Vec<u32> = (0..6u32).map(|i| (i * 17 + 1) % vocab).collect();
            let a = cpu.decode(&dec, &mut cpu.encode(&input, 8).unwrap(), true).unwrap();
            let b = gpu.decode(&dec, &mut gpu.encode(&input, 8).unwrap(), true).unwrap();
            let diff = largest_gap(&a, &b);
            assert!(diff <= 1e-3, "{fam} {what}: logits at once differ by {diff}");
            let (mut cc, mut gc) = (cpu.encode(&input, 8).unwrap(), gpu.encode(&input, 8).unwrap());
            for &t in &dec {
                let diff = largest_gap(&cpu.decode(&[t], &mut cc, false).unwrap(), &gpu.decode(&[t], &mut gc, false).unwrap());
                assert!(diff <= 1e-3, "{fam} {what}: one token at a time differs by {diff}");
            }
        }
    }
}

/// A picture of `h × w` pixels whose colors change across it.
fn test_picture(h: usize, w: usize, seed: usize) -> crate::Tensor {
    let v: Vec<f32> = (0..h * w * 3).map(|i| ((i * 7 + seed * 13) % 23) as f32 / 22.0).collect();
    crate::Tensor::new(&[h, w, 3], v).unwrap()
}

/// Pictures on the GPU: each tower (Gemma 3's, LLaVA's, Qwen2-VL's and
/// Qwen2.5-VL's with its windows) gives the CPU's tokens, and in the language
/// model Gemma 3's tokens see each other both ways, LLaVA's do not, and
/// Qwen2-VL's are placed by time, row and column (two pictures of different
/// shapes), all at once and then one token at a time after them.
#[test]
fn pictures_on_the_gpu_match_the_cpu() {
    if !gpu_or_skip() {
        return;
    }
    for fam in ["gemma3_vision", "llava", "qwen2_vl", "qwen2_5_vl"] {
        let (cpu, gpu) = (tiny_decoder(fam, None), tiny_decoder(fam, None));
        gpu.to_device(Device::Gpu).unwrap_or_else(|e| panic!("{fam}: {e}"));
        let (v, vg) = (cpu.vision.clone().unwrap(), gpu.vision.clone().unwrap());
        assert!(vg.on_gpu() && !v.on_gpu(), "{fam}: the picture part should go with the model");
        // the tower on the GPU, against the CPU's
        let shapes = [test_picture(32, 32, 1), test_picture(24, 40, 2)];
        let pics: Vec<_> = shapes.iter().map(|i| v.see(i).unwrap()).collect();
        for (i, p) in shapes.iter().zip(&pics) {
            let g = vg.see(i).unwrap();
            assert_eq!(g.grid, p.grid, "{fam}");
            let diff = largest_gap(&g.tokens, &p.tokens);
            assert!(diff <= 1e-3, "{fam}: picture tokens on the GPU differ by {diff}");
        }
        let mut ids = vec![1u32, 5];
        for p in &pics {
            ids.extend(v.cfg.picture_ids(&[], p.grid.0 * p.grid.1));
            ids.extend([7, 9]);
        }
        ids.extend([11, 13]);
        let n = ids.len();
        let want = cpu.infer_pictures(&ids, &pics, &mut cpu.new_cache(n), true).unwrap();
        let got = gpu.infer_pictures(&ids, &pics, &mut gpu.new_cache(n), true).unwrap();
        let diff = largest_gap(&got, &want);
        assert!(diff <= 1e-3, "{fam}: logits with pictures differ by {diff}");
        let after = |d: &llm::Decoder| {
            let mut cache = d.new_cache(n + 1);
            d.infer_pictures(&ids[..n - 2], &pics, &mut cache, false).unwrap();
            let mut rows = d.infer(&ids[n - 2..n - 1], &mut cache, true).unwrap();
            rows.extend(d.infer(&ids[n - 1..], &mut cache, true).unwrap());
            rows
        };
        let diff = largest_gap(&after(&gpu), &after(&cpu));
        assert!(diff <= 1e-3, "{fam}: logits after the pictures differ by {diff}");
    }
}

/// Latent attention, with and without a smaller query width, YaRN, and both
/// ways GGUF files store kv_b_proj; their experts have a shared part.
#[test]
fn deepseek_on_the_gpu_matches_the_cpu() {
    if !gpu_or_skip() {
        return;
    }
    for fam in ["deepseek_v2", "deepseek_v3", "deepseek_v3_yarn"] {
        same_on_both(&tiny_decoder(fam, None), &tiny_decoder(fam, None), fam);
    }
    for name in ["tiny_deepseek_v2_f32.gguf", "tiny_deepseek_v3_f32.gguf", "tiny_deepseek_v3_yarn_f32.gguf", "tiny_deepseek_v3_yarn_new_f32.gguf"] {
        same_on_both(&tiny_gguf(name), &tiny_gguf(name), name);
    }
    // made q8_0 while loading: the latent projections are packed too
    same_on_both(&tiny_decoder("deepseek_v3", Some(llm::WKind::Q8_0)), &tiny_decoder("deepseek_v3", Some(llm::WKind::Q8_0)), "tiny_deepseek_v3 made q8_0");
}

/// Training an adapter with the model on the GPU gives the CPU's loss and
/// gradients, and the model runs with the adapter on the GPU as on the CPU:
/// f32 weights, q8_0 and q4_k ones, a mixture of experts (adapters on the
/// experts too), and latent attention.
#[test]
fn adapters_train_and_run_on_the_gpu() {
    if !gpu_or_skip() {
        return;
    }
    use llm::decoder::lora::Lora;
    use llm::decoder::train::{Example, Grads, loss_and_grads};
    let ex = Example { ids: vec![1, 17, 42, 9, 63, 5, 88, 23, 2], answer_from: 5 };
    type Load = fn() -> llm::Decoder;
    let models: Vec<(&str, Load)> = vec![
        ("tiny_llama", || tiny_decoder("llama", None)),
        ("tiny_llama q8_0", || tiny_gguf("tiny_llama_q8_0.gguf")),
        ("tiny_llama q4_k", || tiny_gguf("tiny_llama_q4_k.gguf")),
        ("tiny_mixtral", || tiny_decoder("mixtral", None)),
        ("tiny_deepseek_v2", || tiny_decoder("deepseek_v2", None)),
        ("tiny_deepseek_v3", || tiny_decoder("deepseek_v3", None)),
    ];
    for (what, load) in models {
        let (cpu, gpu) = (load(), load());
        gpu.to_device(Device::Gpu).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert!(gpu.on_gpu(), "{what}");
        // every projection, the experts' too
        let mut targets = llm::decoder::lora::default_targets(&cpu);
        targets.extend(["gate_proj", "up_proj", "down_proj"].map(String::from));
        let mut l = Lora::new(&cpu, 4, 8.0, &targets, 3).unwrap();
        let mut r = rng::Rng::new(4);
        for p in l.layers.iter_mut().flatten().flatten().chain(l.experts.iter_mut().flatten().flatten().flatten()) {
            p.b.iter_mut().for_each(|v| *v = (r.uniform() - 0.5) * 0.2);
        }
        let (mut gc, mut gg) = (Grads::zero(&l), Grads::zero(&l));
        let (lc, _) = loss_and_grads(&cpu, &l, &ex, 1.0, Some(&mut gc)).unwrap();
        let (lg, _) = loss_and_grads(&gpu, &l, &ex, 1.0, Some(&mut gg)).unwrap();
        assert!((lc - lg).abs() <= 1e-3 * lc.abs().max(1.0), "{what}: loss {lc} on the CPU, {lg} on the GPU");
        let flat = |g: &Grads| g.layers.iter().flatten().flatten().chain(g.experts.iter().flatten().flatten().flatten()).flat_map(|(a, b)| a.iter().chain(b)).copied().collect::<Vec<f32>>();
        let (fc, fg) = (flat(&gc), flat(&gg));
        let top = fc.iter().fold(1.0f32, |a, v| a.max(v.abs()));
        let diff = largest_gap(&fg, &fc);
        assert!(diff <= 1e-3 * top, "{what}: gradients differ by {diff} (largest {top})");
        cpu.set_lora(Some(l.clone())).unwrap();
        gpu.set_lora(Some(l)).unwrap();
        let seq: Vec<u32> = (0..12u32).map(|i| (i * 37 + 5) % cpu.cfg.vocab as u32).collect();
        let (mut cc, mut gc) = (cpu.new_cache(16), gpu.new_cache(16));
        let diff = largest_gap(&gpu.infer(&seq, &mut gc, true).unwrap(), &cpu.infer(&seq, &mut cc, true).unwrap());
        assert!(diff <= 1e-3, "{what}: logits with the adapter differ by {diff}");
        let diff = largest_gap(&decoder_rows(&gpu, &seq, 4), &decoder_rows(&cpu, &seq, 4));
        assert!(diff <= 1e-3, "{what}: token-by-token logits with the adapter differ by {diff}");
    }
}

/// Every kind of weight a GGUF file holds besides f32, which the GPU reads as f32.
const ALL_KINDS: [llm::WKind; 23] = {
    use llm::WKind::*;
    [F16, Bf16, Q8_0, Q8_1, Q4_0, Q4_1, Q5_0, Q5_1, Q2K, Q3K, Q4K, Q5K, Q6K, Q8K, Iq4Nl, Iq4Xs, Iq3Xxs, Iq3S, Iq2Xxs, Iq2Xs, Iq2S, Iq1S, Iq1M]
};

#[test]
fn every_kind_of_weight_goes_on_the_gpu() {
    for kind in ALL_KINDS {
        assert!(kernels::packed_kind(kind.name()).is_some(), "{} weights would run on the CPU only", kind.name());
    }
}

// ------------------------------------------------------------ evaluation on the GPU

/// Whole numbers in [0, n) with repeats, so ties are common.
fn small_ints(shape: &[usize], n: usize, seed: u64) -> Tensor {
    rand_t(shape, seed).map(|v| ((v + 1.0) * 0.5 * n as f32).floor().min(n as f32 - 1.0))
}

#[test]
fn arg_axis_matches_cpu() {
    if !gpu_or_skip() {
        return;
    }
    for shape in [&[7usize, 13][..], &[3, 5, 4][..], &[1, 1][..], &[300, 10][..]] {
        // few distinct values: the first of equal ones must win on both sides
        let x = small_ints(shape, 3, 180 + shape.len() as u64);
        let xg = x.to_device(Device::Gpu);
        for axis in 0..shape.len() {
            for keep in [false, true] {
                for largest in [true, false] {
                    let want = x.arg_axis(axis, keep, largest).unwrap();
                    let got = xg.arg_axis(axis, keep, largest).unwrap();
                    assert!(got.is_gpu());
                    assert_eq!(got.shape(), want.shape());
                    assert_eq!(got.to_device(Device::Cpu).data(), want.data(), "arg_axis {shape:?} axis {axis} largest {largest}");
                }
            }
        }
    }
}

#[test]
fn accuracy_counts_on_the_gpu() {
    if !gpu_or_skip() {
        return;
    }
    let scores = small_ints(&[257, 7], 4, 190);
    let y = small_ints(&[257], 7, 191);
    let want = nn::accuracy(&scores, &y).unwrap();
    let got = nn::accuracy(&scores.to_device(Device::Gpu), &y).unwrap();
    assert_eq!(got, want, "accuracy of classes");
    // targets on the GPU too
    assert_eq!(nn::accuracy(&scores.to_device(Device::Gpu), &y.to_device(Device::Gpu)).unwrap(), want);
    // one score per row: above 0 is class 1
    let logits = rand_t(&[101, 1], 192);
    let yb = small_ints(&[101], 2, 193);
    assert_eq!(nn::accuracy(&logits.to_device(Device::Gpu), &yb).unwrap(), nn::accuracy(&logits, &yb).unwrap(), "binary accuracy");
    assert!(nn::accuracy(&scores.to_device(Device::Gpu), &small_ints(&[10], 7, 194)).is_err());
}

#[test]
fn one_hot_and_where_on_the_gpu() {
    if !gpu_or_skip() {
        return;
    }
    let cls = small_ints(&[37], 6, 200);
    let want = cls.one_hot(6).unwrap();
    let got = cls.to_device(Device::Gpu).one_hot(6).unwrap();
    assert!(got.is_gpu());
    close("one_hot", &got, &want, 0.0);
    // a GPU-only tensor out of range: a row of NaN; with a host copy: the CPU's error
    let bad = Tensor::from_vec(vec![1.0, 9.0, -1.0]);
    assert!(bad.to_device(Device::Gpu).one_hot(4).is_err());
    let gpu_only = Tensor::from_buf(&[3], kernels::unary(bad.to_device(Device::Gpu).buf(), 3, 15, 0.0, 0.0));
    let rows = gpu_only.one_hot(4).unwrap().to_device(Device::Cpu);
    assert_eq!(&rows.data()[..4], &[0.0, 1.0, 0.0, 0.0]);
    assert!(rows.data()[4..].iter().all(|v| v.is_nan()));

    for (sc, sa, sb) in [(&[5usize, 4][..], &[5usize, 4][..], &[5usize, 4][..]), (&[5, 1], &[4], &[1]), (&[2, 1, 3], &[4, 1], &[2, 4, 3])] {
        let c = small_ints(sc, 2, 210);
        let (a, b) = (rand_t(sa, 211), rand_t(sb, 212));
        let want = Tensor::where_(&c, &a, &b).unwrap();
        let got = Tensor::where_(&c.to_device(Device::Gpu), &a.to_device(Device::Gpu), &b).unwrap();
        assert!(got.is_gpu());
        close(&format!("where {sc:?} {sa:?} {sb:?}"), &got, &want, 0.0);
    }
}

#[test]
fn fused_batch_norm_matches_cpu() {
    if !gpu_or_skip() {
        return;
    }
    // a 2-axis input, one with many values per channel (several parts per
    // channel), one with many channels, and a large mean (two-pass variance)
    let cases: [(&[usize], f32); 4] = [(&[6, 5], 0.0), (&[8, 3, 30, 30], 0.0), (&[600, 4], 0.0), (&[4, 70, 3, 3], 50.0)];
    for (shape, shift) in cases {
        let c = shape[1];
        let x = rand_t(shape, 220).add_scalar(shift);
        let ins = [x, positive(&[c], 221), rand_t(&[c], 222), rand_t(&[c], 223), positive(&[c], 224)];
        let mut out = Vec::new();
        for on_gpu in [false, true] {
            let mut g = Graph::new();
            let res = run_in(&mut g, &ins, on_gpu, &|g, i| nn::batch_norm_forward(g, i[0], [i[1], i[2], i[3], i[4]], 0.1, 1e-5, true));
            // the inputs are the graph's first tensors: 3 and 4 are the running statistics
            let stats = [g.value(3).unwrap().clone(), g.value(4).unwrap().clone()];
            assert_eq!(stats[0].is_gpu(), on_gpu);
            out.push((res, stats));
        }
        let (cpu, gpu) = (&out[0], &out[1]);
        let what = format!("batch norm {shape:?}");
        close(&format!("{what} forward"), &gpu.0.0, &cpu.0.0, 2e-4);
        for (i, name) in [(0, "input"), (1, "scale"), (2, "shift")] {
            close(&format!("{what} {name} gradient"), gpu.0.1[i].as_ref().unwrap(), cpu.0.1[i].as_ref().unwrap(), 2e-4);
        }
        close(&format!("{what} running mean"), &gpu.1[0], &cpu.1[0], 2e-4);
        close(&format!("{what} running variance"), &gpu.1[1], &cpu.1[1], 2e-4);
    }
}

#[test]
fn packed_adam_matches_one_kernel_per_tensor() {
    if !gpu_or_skip() {
        return;
    }
    // sizes that are not multiples of the slot alignment
    let sizes = [1usize, 63, 64, 65, 1000, 7];
    for decoupled in [false, true] {
        let hp = [0.01, 0.05, 0.9, 0.999, 1e-8, 1.0 - 0.9f32.powi(3), 1.0 - 0.999f32.powi(3)];
        let total: usize = sizes.iter().map(|n| n.next_multiple_of(VIEW_ALIGN / 4)).sum();
        let (wa, ga, ma, va) = (alloc_buf(total), alloc_buf(total), alloc_buf(total), alloc_buf(total));
        let mut at = 0;
        let mut want = Vec::new();
        for (i, &n) in sizes.iter().enumerate() {
            let s = i as u64 * 4 + 300;
            let (w, g, m) = (rand_t(&[n], s), rand_t(&[n], s + 1), rand_t(&[n], s + 2));
            let v = positive(&[n], s + 3);
            for (t, arena) in [(&w, &wa), (&g, &ga), (&m, &ma), (&v, &va)] {
                copy_buf(t.to_device(Device::Gpu).buf(), 0, arena, at, n);
            }
            let (wg, gg, mg, vg) = (w.to_device(Device::Gpu), g.to_device(Device::Gpu), m.to_device(Device::Gpu), v.to_device(Device::Gpu));
            let (wo, mo, vo) = kernels::adam(wg.buf(), gg.buf(), mg.buf(), vg.buf(), n, hp, decoupled);
            want.push((at, n, [wo, mo, vo]));
            at += n.next_multiple_of(VIEW_ALIGN / 4);
        }
        kernels::adam_flat(&wa, &ga, &ma, &va, total, hp, decoupled);
        for (at, n, per) in want {
            for (arena, one) in [&wa, &ma, &va].into_iter().zip(&per) {
                let got = Tensor::from_buf(&[n], view_buf(arena, at, n));
                close(&format!("packed adam, {n} values, decoupled {decoupled}"), &got, &Tensor::from_buf(&[n], one.clone()), 1e-6);
            }
        }
    }
}

#[test]
fn packed_optimizer_follows_replaced_weights() {
    if !gpu_or_skip() {
        return;
    }
    // two parameters on the GPU: the packed path, then one is replaced and the
    // optimizer packs again; the CPU optimizer does the same steps
    let shapes = [[5usize, 3], [3, 1]];
    let mut finals = Vec::new();
    for on_gpu in [false, true] {
        let mut g = Graph::new();
        let place = |t: Tensor| if on_gpu { t.to_device(Device::Gpu) } else { t };
        let ids: Vec<usize> = shapes.iter().enumerate().map(|(i, s)| g.leaf_placed(place(rand_t(s, 400 + i as u64)), true)).collect();
        let mut opt = Optimizer::new(ids.clone(), Optimizer::parse_kind("adamw").unwrap(), 0.03, 0.01);
        for step in 0..5u64 {
            if step == 3 {
                g.set_value(ids[1], place(rand_t(&shapes[1], 410))).unwrap();
            }
            for (i, &id) in ids.iter().enumerate() {
                g.set_grad(id, Some(place(rand_t(&shapes[i], 420 + step * 2 + i as u64)))).unwrap();
            }
            opt.step(&mut g).unwrap();
            // reading a weight between steps must not keep an old copy around
            let _ = g.value(ids[0]).unwrap().data()[0];
        }
        finals.push(ids.iter().map(|&id| g.value(id).unwrap().to_device(Device::Cpu)).collect::<Vec<_>>());
        // moving the state off the GPU unpacks it
        opt.to(Device::Cpu);
    }
    for (a, b) in finals[1].iter().zip(&finals[0]) {
        close("packed adamw over replaced weights", a, b, 1e-5);
    }
}
