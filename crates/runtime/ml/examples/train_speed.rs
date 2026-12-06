//! Times the training loop of the digits benchmark (an MLP and a small CNN on
//! 1347 rows of 64 values, batch 32, Adam) and splits each step into its parts.
//!
//!   cargo run --release -p qb-ml --example train_speed

use std::time::{Duration, Instant};

use qb_ml::autograd::{Graph, Unary};
use qb_ml::nn::{self, Layer, Loss, Model, Optimizer};
use qb_ml::{Tensor, rng};

#[derive(Default)]
struct Parts {
    batch: Duration,
    forward: Duration,
    loss: Duration,
    backward: Duration,
    step: Duration,
    collect: Duration,
}

fn run(name: &str, model: &Model, g: &mut Graph, x: &Tensor, y: &Tensor, epochs: usize, lr: f32) {
    let ids: Vec<usize> = model.params().into_iter().map(|(_, id)| id).collect();
    let mut opt = Optimizer::new(ids, Optimizer::parse_kind("adam").unwrap(), lr, 0.0);
    let n = x.shape()[0];
    let mut p = Parts::default();
    let t0 = Instant::now();
    g.set_grad_enabled(true);
    for _ in 0..epochs {
        let mut order: Vec<usize> = (0..n).collect();
        rng::with(|r| r.shuffle(&mut order));
        for idx in order.chunks(32) {
            let mark = g.mark();
            let t = Instant::now();
            let xb = g.leaf(x.index_select(0, idx).unwrap(), false);
            let yb = y.index_select(0, idx).unwrap();
            p.batch += t.elapsed();
            let t = Instant::now();
            let out = model.forward_mode(g, xb, true).unwrap();
            p.forward += t.elapsed();
            let t = Instant::now();
            let l = Loss::CrossEntropy.apply(g, out, &yb).unwrap();
            let _ = g.value(l).unwrap().item().unwrap();
            p.loss += t.elapsed();
            let t = Instant::now();
            g.backward(l).unwrap();
            p.backward += t.elapsed();
            let t = Instant::now();
            opt.step(g).unwrap();
            opt.zero_grad(g).unwrap();
            p.step += t.elapsed();
            let t = Instant::now();
            g.collect(mark);
            p.collect += t.elapsed();
        }
    }
    let total = t0.elapsed();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    println!(
        "{name}: {:.0} ms for {epochs} epochs  (batch {:.0}, forward {:.0}, loss {:.0}, backward {:.0}, step {:.0}, collect {:.0})",
        ms(total),
        ms(p.batch),
        ms(p.forward),
        ms(p.loss),
        ms(p.backward),
        ms(p.step),
        ms(p.collect)
    );
}

fn main() {
    qb_ml::backend::set_device(qb_ml::backend::Device::Cpu);
    rng::seed(0);
    let n = 1347;
    let x = Tensor::rand(&[n, 64]).map(|v| (v * 16.0).floor());
    let y = Tensor::rand(&[n]).map(|v| (v * 10.0).floor());

    let mut g = Graph::new();
    let mut mlp = Model::new();
    mlp.add(nn::linear(&mut g, 64, 128, true).unwrap());
    mlp.add(Layer::Act(Unary::Relu));
    mlp.add(nn::linear(&mut g, 128, 10, true).unwrap());
    run("mlp", &mlp, &mut g, &x, &y, 30, 1e-3);

    let img = x.reshape(&[-1, 1, 8, 8]).unwrap();
    let mut cnn = Model::new();
    cnn.add(nn::conv2d(&mut g, 1, 16, 3, 1, 1, true).unwrap());
    cnn.add(Layer::Act(Unary::Relu));
    cnn.add(Layer::MaxPool2d { k: 2, stride: 2 });
    cnn.add(nn::conv2d(&mut g, 16, 32, 3, 1, 1, true).unwrap());
    cnn.add(Layer::Act(Unary::Relu));
    cnn.add(Layer::MaxPool2d { k: 2, stride: 2 });
    cnn.add(Layer::Flatten);
    cnn.add(nn::linear(&mut g, 128, 10, true).unwrap());
    run("cnn", &cnn, &mut g, &img, &y, 30, 2e-3);

    for &(m, k, nn_) in &[(32usize, 64usize, 128usize), (32, 128, 10), (2048, 9, 16), (512, 144, 32)] {
        let a: Vec<f32> = (0..m * k).map(|i| (i % 7) as f32).collect();
        let b: Vec<f32> = (0..k * nn_).map(|i| (i % 5) as f32).collect();
        let t = Instant::now();
        for _ in 0..1000 {
            std::hint::black_box(qb_ml::backend::matmul_cpu(&a, &b, m, k, nn_));
        }
        println!("matmul {m}x{k}x{nn_}: {:.1} us", t.elapsed().as_secs_f64() * 1000.0);
    }
}
