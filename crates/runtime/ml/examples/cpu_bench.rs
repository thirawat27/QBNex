//! GFLOPS of the CPU matrix product on the shapes of the training benchmarks
//! (`gpu_bench.rs`), one thread and all of them. `cpu_bench.py` times the same
//! shapes with `torch.mm`.
//!
//!   cargo run --release -p qb-ml --example cpu_bench

use std::time::Instant;

use qb_ml::gemm::{self, View};

fn best_ms(reps: usize, mut f: impl FnMut()) -> f64 {
    f();
    let mut best = f64::MAX;
    for _ in 0..reps {
        let t = Instant::now();
        f();
        best = best.min(t.elapsed().as_secs_f64() * 1000.0);
    }
    best
}

fn main() {
    // (name, m, k, n, A transposed, B transposed)
    let shapes: &[(&str, usize, usize, usize, bool, bool)] = &[
        ("square 1024", 1024, 1024, 1024, false, false),
        ("mlp fc2 fwd x W^T", 256, 1024, 1024, false, true),
        ("mlp fc2 dW = g^T x", 1024, 256, 1024, true, false),
        ("mlp fc1 fwd", 256, 784, 1024, false, true),
        ("gpt fc fwd", 4096, 256, 1024, false, false),
        ("gpt proj dX = g W^T", 4096, 1024, 256, false, true),
        ("gpt fc dW = x^T g", 256, 4096, 1024, true, false),
        ("gpt qkv fwd", 4096, 256, 768, false, false),
        ("cnn conv2 fwd (one image)", 64, 288, 784, false, false),
        ("cnn fc1 fwd", 128, 12544, 128, false, true),
        ("cnn fc1 dW", 128, 128, 12544, true, false),
    ];
    let all = rayon::current_num_threads();
    println!("{all} threads");
    for &(name, m, k, n, ta, tb) in shapes {
        let a: Vec<f32> = (0..m * k).map(|i| (i % 7) as f32 * 0.1).collect();
        let b: Vec<f32> = (0..k * n).map(|i| (i % 5) as f32 * 0.1).collect();
        let mut c = vec![0.0f32; m * n];
        let flop = 2.0 * (m * k * n) as f64;
        let mut row = format!("{name:28} {m:5}x{k:5}x{n:5}");
        for threads in [1, all] {
            let reps = if threads == 1 { 3 } else { 20 };
            let ms = best_ms(reps, || gemm::gemm(m, k, n, View::new(&a, m, k, ta), View::new(&b, k, n, tb), &mut c, threads));
            row += &format!("  {:3} thr {:7.1} GFLOPS", threads, flop / ms / 1e6);
        }
        println!("{row}");
    }
}
