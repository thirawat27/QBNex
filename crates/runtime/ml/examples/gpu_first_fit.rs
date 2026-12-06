//! What the first GPU fit of a process costs: a 784-1024-1024-10 MLP fit for
//! 3 epochs on 4096 random rows (batch 32, Adam), then evaluated, timed in
//! parts. Run it in a fresh process each time; the first epoch includes
//! compiling the kernels (or loading them from the pipeline cache).
//!
//!   cargo run --release -p qb-ml --features gpu --example gpu_first_fit
//!
//! `QBNEX_ML_GPU_CACHE` points the pipeline cache elsewhere (`0` turns it off).

use std::time::Instant;

use qb_ml::autograd::{Graph, Unary};
use qb_ml::backend::Device;
use qb_ml::nn::{self, Layer, Loss, Model, Optimizer};
use qb_ml::{Tensor, gpu, rng};

fn main() {
    let t0 = Instant::now();
    if !gpu::available() {
        println!("no GPU adapter");
        return;
    }
    let init = t0.elapsed().as_secs_f64();
    rng::seed(0);
    let n = 4096;
    let x = Tensor::randn(&[n, 784]);
    let y = Tensor::from_vec(rng::with(|r| (0..n).map(|_| r.below(10) as f32).collect()));
    let mut g = Graph::new();
    let mut m = Model::new();
    m.add(nn::linear(&mut g, 784, 1024, true).unwrap());
    m.add(Layer::Act(Unary::Relu));
    m.add(nn::linear(&mut g, 1024, 1024, true).unwrap());
    m.add(Layer::Act(Unary::Relu));
    m.add(nn::linear(&mut g, 1024, 10, true).unwrap());
    m.to(&mut g, Device::Gpu).unwrap();
    let ids: Vec<usize> = m.params().into_iter().map(|(_, id)| id).collect();
    let mut opt = Optimizer::new(ids, Optimizer::parse_kind("adam").unwrap(), 1e-3, 0.0);
    let mut epochs = Vec::new();
    let mut loss = 0.0;
    for _ in 0..3 {
        let t = Instant::now();
        loss = nn::train_epoch(&mut g, &m, &mut opt, &x, &y, Loss::CrossEntropy, 32, true).unwrap();
        epochs.push(t.elapsed().as_secs_f64());
    }
    let t = Instant::now();
    let p = nn::predict(&mut g, &m, &x, 256).unwrap();
    let acc = nn::accuracy(&p, &y).unwrap();
    let eval = t.elapsed().as_secs_f64();
    let ms = |s: f64| s * 1000.0;
    println!(
        "device {:.0} ms, epoch 1 {:.0} ms, epochs 2-3 {:.0} ms, evaluate {:.0} ms, total {:.0} ms (loss {loss:.4}, accuracy {acc:.3})",
        ms(init),
        ms(epochs[0]),
        ms(epochs[1] + epochs[2]),
        ms(eval),
        ms(t0.elapsed().as_secs_f64())
    );
}
