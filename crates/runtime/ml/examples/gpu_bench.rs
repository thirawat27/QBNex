//! Steady-state time of one training step (forward, loss, backward, Adam) on
//! the CPU and on the GPU, for three models:
//!
//!   mlp  784-1024-1024-10, batch 256, 60,000 random rows
//!   cnn  28x28: conv 32, conv 64, max pool, fc 128, batch 128
//!   gpt  characters: vocabulary 65, context 128, 4 layers, 4 heads, 256 wide, batch 32
//!
//!   cargo run --release -p qb-ml --features gpu --example gpu_bench [mlp|cnn|gpt] [cpu|gpu]
//!   cargo run --release -p qb-ml --features gpu --example gpu_bench matmul
//!
//! With `QBNEX_ML_GPU_PROFILE=1` each GPU run also prints the time per kernel.
//!
//! `gpu_bench.py` next to this file times the same steps in PyTorch.

use std::time::Instant;

use qb_ml::autograd::{Graph, Unary};
use qb_ml::backend::{self, Device};
use qb_ml::llm::{self, GptConfig};
use qb_ml::nn::{self, Layer, Loss, Model, OptKind, Optimizer};
use qb_ml::{Tensor, gpu, rng};

struct Job {
    name: &'static str,
    build: fn(&mut Graph) -> Model,
    /// The inputs and targets of one step, on `dev`.
    batch: Box<dyn Fn(Device) -> (Tensor, Tensor)>,
    warm: usize,
    cpu_steps: usize,
    gpu_steps: usize,
}

fn mlp(g: &mut Graph) -> Model {
    let mut m = Model::new();
    m.add(nn::linear(g, 784, 1024, true).unwrap());
    m.add(Layer::Act(Unary::Relu));
    m.add(nn::linear(g, 1024, 1024, true).unwrap());
    m.add(Layer::Act(Unary::Relu));
    m.add(nn::linear(g, 1024, 10, true).unwrap());
    m
}

fn cnn(g: &mut Graph) -> Model {
    let mut m = Model::new();
    m.add(nn::conv2d(g, 1, 32, 3, 1, 1, true).unwrap());
    m.add(Layer::Act(Unary::Relu));
    m.add(nn::conv2d(g, 32, 64, 3, 1, 1, true).unwrap());
    m.add(Layer::Act(Unary::Relu));
    m.add(Layer::MaxPool2d { k: 2, stride: 2 });
    m.add(Layer::Flatten);
    m.add(nn::linear(g, 64 * 14 * 14, 128, true).unwrap());
    m.add(Layer::Act(Unary::Relu));
    m.add(nn::linear(g, 128, 10, true).unwrap());
    m
}

fn gpt(g: &mut Graph) -> Model {
    let cfg = GptConfig { vocab: 65, context: 128, layers: 4, heads: 4, dim: 256, dropout: 0.0, eps: 1e-5 };
    llm::gpt(g, &cfg).unwrap()
}

/// Rows of a fixed random table, picked at random each step.
fn rows_of(x: Tensor, y: Tensor, batch: usize) -> Box<dyn Fn(Device) -> (Tensor, Tensor)> {
    let n = x.shape()[0];
    let on_gpu = x.to_device(Device::Gpu);
    Box::new(move |dev| {
        let idx: Vec<usize> = rng::with(|r| (0..batch).map(|_| r.below(n)).collect());
        let src = if dev == Device::Gpu { &on_gpu } else { &x };
        (src.index_select(0, &idx).unwrap(), y.index_select(0, &idx).unwrap())
    })
}

fn labels(n: usize, classes: usize) -> Tensor {
    Tensor::from_vec(rng::with(|r| (0..n).map(|_| r.below(classes) as f32).collect()))
}

fn time(job: &Job, dev: Device) -> f64 {
    // the CPU run is all CPU: "auto" would send its large products to the GPU
    backend::set_device(if dev == Device::Gpu { Device::Auto } else { Device::Cpu });
    rng::seed(1);
    let mut g = Graph::new();
    let m = (job.build)(&mut g);
    m.to(&mut g, dev).unwrap();
    let ids: Vec<usize> = m.params().iter().map(|p| p.1).collect();
    let mut opt = Optimizer::new(ids, OptKind::Adam { beta1: 0.9, beta2: 0.999, eps: 1e-8, decoupled: false }, 1e-3, 0.0);
    g.set_grad_enabled(true);
    let steps = if dev == Device::Gpu { job.gpu_steps } else { job.cpu_steps };
    let mut t0 = Instant::now();
    let mut total: Option<Tensor> = None;
    for i in 0..job.warm + steps {
        if i == job.warm {
            // everything before this point (compiling kernels, filling the
            // buffer cache) is not part of the steady state
            if let Some(t) = total.take() {
                let _ = t.item();
            }
            gpu::synchronize();
            t0 = Instant::now();
        }
        let mark = g.mark();
        let (x, y) = (job.batch)(dev);
        let xi = g.leaf_placed(x, false);
        let out = m.forward_mode(&mut g, xi, true).unwrap();
        let l = Loss::CrossEntropy.apply(&mut g, out, &y).unwrap();
        let lv = g.value(l).unwrap().clone();
        g.backward(l).unwrap();
        opt.step(&mut g).unwrap();
        opt.zero_grad(&mut g).unwrap();
        g.collect(mark);
        total = Some(match total {
            Some(t) => t.add(&lv).unwrap(),
            None => lv,
        });
    }
    let mean = total.map(|t| t.item().unwrap() / steps as f32).unwrap_or(0.0);
    gpu::synchronize();
    let ms = t0.elapsed().as_secs_f64() * 1000.0 / steps as f64;
    println!("{:4} {:3}: {:8.2} ms/step  (mean loss {mean:.4}, {steps} steps)", job.name, if dev == Device::Gpu { "gpu" } else { "cpu" }, ms);
    print_profile(steps);
    ms
}

/// The per-kernel table `QBNEX_ML_GPU_PROFILE=1` collects (each dispatch run
/// alone, so the total is larger than a normal step).
fn print_profile(steps: usize) {
    let p = gpu::profile_take();
    if p.is_empty() {
        return;
    }
    let total: f64 = p.iter().map(|e| e.2).sum();
    println!("     kernel            calls/step  ms/step   share");
    for (name, n, t) in p.iter().take(25) {
        println!("     {name:18} {:9.1} {:8.3} {:6.1}%", *n as f64 / steps as f64, t * 1000.0 / steps as f64, 100.0 * t / total);
    }
}

/// Achieved rate of the matrix product on shapes the models use.
fn matmul_rates() {
    // (label, batch, m, k, n, transpose a, transpose b)
    let shapes: [(&str, usize, usize, usize, usize, bool, bool); 25] = [
        ("square 1024", 1, 1024, 1024, 1024, false, false),
        ("4096x1024x1024", 1, 4096, 1024, 1024, false, false),
        ("square 2048", 1, 2048, 2048, 2048, false, false),
        ("mlp fc1 x W^T", 1, 256, 784, 1024, false, true),
        ("mlp fc2 x W^T", 1, 256, 1024, 1024, false, true),
        ("mlp fc3 x W^T", 1, 256, 1024, 10, false, true),
        ("mlp dX g W", 1, 256, 1024, 1024, false, false),
        ("mlp dW g^T x", 1, 1024, 256, 1024, true, false),
        ("mlp dW1 g^T x", 1, 1024, 256, 784, true, false),
        ("cnn conv2 W cols", 1, 64, 288, 100_352, false, false),
        ("cnn conv2 dW g cols^T", 1, 64, 100_352, 288, false, true),
        ("cnn conv2 dcols W^T g", 1, 288, 64, 100_352, true, false),
        ("cnn fc1 x W^T", 1, 128, 12_544, 128, false, true),
        ("cnn fc1 dW g^T x", 1, 128, 128, 12_544, true, false),
        ("gpt fc x W", 1, 4096, 256, 1024, false, false),
        ("gpt proj x W", 1, 4096, 1024, 256, false, false),
        ("gpt dW x^T g", 1, 256, 4096, 1024, true, false),
        ("gpt head x E^T", 1, 4096, 256, 65, false, true),
        ("gpt dWqkv x^T g", 1, 256, 4096, 768, true, false),
        ("gpt dWproj2 x^T g", 1, 1024, 4096, 256, true, false),
        ("gpt dX g W^T", 1, 4096, 768, 256, false, true),
        ("gpt att dV p^T g", 128, 128, 128, 64, true, false),
        ("cnn dgrad conv (as mm)", 128, 32, 576, 784, false, false),
        ("gpt att q k^T", 128, 128, 64, 128, false, true),
        ("gpt att p v", 128, 128, 128, 64, false, false),
    ];
    println!("matrix products on the GPU:");
    for (label, batch, m, k, n, ta, tb) in shapes {
        let sa = if ta { [batch, k, m] } else { [batch, m, k] };
        let sb = if tb { [batch, n, k] } else { [batch, k, n] };
        let a = Tensor::randn(&sa).to_device(Device::Gpu);
        let b = Tensor::randn(&sb).to_device(Device::Gpu);
        let (a, b) = if batch == 1 {
            (a.reshape(&[sa[1] as isize, sa[2] as isize]).unwrap(), b.reshape(&[sb[1] as isize, sb[2] as isize]).unwrap())
        } else {
            (a, b)
        };
        let flop = 2.0 * (batch * m * k * n) as f64;
        let reps = ((2e11 / flop) as usize).clamp(3, 200);
        let _ = a.matmul_t(&b, ta, tb).unwrap().data()[0];
        gpu::synchronize();
        let t0 = Instant::now();
        for i in 0..reps {
            drop(a.matmul_t(&b, ta, tb).unwrap());
            if i % 4 == 3 {
                // a dropped result is reused only after a submit
                gpu::synchronize();
            }
        }
        gpu::synchronize();
        let s = t0.elapsed().as_secs_f64() / reps as f64;
        println!("  {label:24} {batch:4}x{m:5}x{k:6}x{n:6}  {:8.3} ms  {:6.2} TFLOPS", s * 1000.0, flop / s / 1e12);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let want = |s: &str| args.iter().all(|a| a == "cpu" || a == "gpu") || args.iter().any(|a| a == s);
    let dev_ok = |s: &str| !args.iter().any(|a| a == "cpu" || a == "gpu") || args.iter().any(|a| a == s);
    if gpu::available() {
        println!("GPU: {}", gpu::adapter_name().unwrap_or_default());
    } else {
        println!("no GPU adapter: only the CPU is timed");
    }
    rng::seed(0);
    if args.iter().any(|a| a == "matmul") {
        if gpu::available() {
            matmul_rates();
        }
        return;
    }
    let mut jobs = Vec::new();
    if want("mlp") {
        let x = Tensor::randn(&[60_000, 784]);
        jobs.push(Job { name: "mlp", build: mlp, batch: rows_of(x, labels(60_000, 10), 256), warm: 3, cpu_steps: 10, gpu_steps: 50 });
    }
    if want("cnn") {
        let x = Tensor::randn(&[6_000, 1, 28, 28]);
        jobs.push(Job { name: "cnn", build: cnn, batch: rows_of(x, labels(6_000, 10), 128), warm: 2, cpu_steps: 5, gpu_steps: 30 });
    }
    if want("gpt") {
        let tokens = Tensor::from_vec(rng::with(|r| (0..200_000).map(|_| r.below(65) as f32).collect()));
        let batch = Box::new(move |dev: Device| {
            let (x, y) = llm::batch(&tokens, 32, 128).unwrap();
            (x.to_device(dev), y)
        });
        jobs.push(Job { name: "gpt", build: gpt, batch, warm: 2, cpu_steps: 4, gpu_steps: 20 });
    }
    for job in &jobs {
        let cpu = dev_ok("cpu").then(|| time(job, Device::Cpu));
        let gpu_ms = (dev_ok("gpu") && gpu::available()).then(|| time(job, Device::Gpu));
        if let (Some(c), Some(g)) = (cpu, gpu_ms) {
            println!("{:4}: the GPU is {:.1}x the CPU", job.name, c / g);
        }
    }
}
