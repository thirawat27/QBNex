//! Steady-state time of one training step (forward, loss, backward, Adam) on
//! the CPU and on the GPU, for three models:
//!
//!   mlp  784-1024-1024-10, batch 256, 60,000 random rows
//!   cnn  28x28: conv 32, conv 64, max pool, fc 128, batch 128
//!   gpt  characters: vocabulary 65, context 128, 4 layers, 4 heads, 256 wide, batch 32
//!
//!   cargo run --release -p qb-ml --features gpu --example gpu_bench [mlp|cnn|gpt] [cpu|gpu]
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
    ms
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
