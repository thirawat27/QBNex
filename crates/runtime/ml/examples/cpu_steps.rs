//! Splits one CPU training step of the `gpu_bench.rs` models into its parts
//! (batch, forward, loss, backward, optimizer, collect) and times the tensor
//! operations those parts are made of at the models' sizes.
//!
//!   cargo run --release -p qb-ml --example cpu_steps [mlp|cnn|gpt]

use std::time::{Duration, Instant};

use qb_ml::autograd::{Graph, Unary};
use qb_ml::backend::{self, Device};
use qb_ml::llm::{self, GptConfig};
use qb_ml::nn::{self, Layer, Loss, Model, OptKind, Optimizer};
use qb_ml::{Tensor, rng};

fn model(name: &str, g: &mut Graph) -> Model {
    let mut m = Model::new();
    match name {
        "mlp" => {
            m.add(nn::linear(g, 784, 1024, true).unwrap());
            m.add(Layer::Act(Unary::Relu));
            m.add(nn::linear(g, 1024, 1024, true).unwrap());
            m.add(Layer::Act(Unary::Relu));
            m.add(nn::linear(g, 1024, 10, true).unwrap());
        }
        "cnn" => {
            m.add(nn::conv2d(g, 1, 32, 3, 1, 1, true).unwrap());
            m.add(Layer::Act(Unary::Relu));
            m.add(nn::conv2d(g, 32, 64, 3, 1, 1, true).unwrap());
            m.add(Layer::Act(Unary::Relu));
            m.add(Layer::MaxPool2d { k: 2, stride: 2 });
            m.add(Layer::Flatten);
            m.add(nn::linear(g, 64 * 14 * 14, 128, true).unwrap());
            m.add(Layer::Act(Unary::Relu));
            m.add(nn::linear(g, 128, 10, true).unwrap());
        }
        _ => {
            let cfg = GptConfig { vocab: 65, context: 128, layers: 4, heads: 4, dim: 256, dropout: 0.0, eps: 1e-5 };
            m = llm::gpt(g, &cfg).unwrap();
        }
    }
    m
}

fn batch(name: &str) -> (Tensor, Tensor) {
    let labels = |n: usize, c: usize| Tensor::from_vec(rng::with(|r| (0..n).map(|_| r.below(c) as f32).collect()));
    match name {
        "mlp" => (Tensor::randn(&[256, 784]), labels(256, 10)),
        "cnn" => (Tensor::randn(&[128, 1, 28, 28]), labels(128, 10)),
        _ => {
            let x = Tensor::new(&[32, 128], (0..32 * 128).map(|i| (i % 65) as f32).collect()).unwrap();
            (x, labels(32 * 128, 65).reshape(&[32, 128]).unwrap())
        }
    }
}

fn main() {
    backend::set_device(Device::Cpu);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let names: Vec<&str> = if args.is_empty() { vec!["mlp", "cnn", "gpt"] } else { args.iter().map(String::as_str).collect() };
    for name in names {
        rng::seed(1);
        let mut g = Graph::new();
        let m = model(name, &mut g);
        let ids: Vec<usize> = m.params().iter().map(|p| p.1).collect();
        let mut opt = Optimizer::new(ids, OptKind::Adam { beta1: 0.9, beta2: 0.999, eps: 1e-8, decoupled: false }, 1e-3, 0.0);
        g.set_grad_enabled(true);
        let mut parts = [Duration::ZERO; 5];
        let steps = 6;
        for i in 0..steps + 2 {
            let (x, y) = batch(name);
            let mark = g.mark();
            let mut t = Instant::now();
            let mut lap = |k: usize, t: &mut Instant| {
                if i >= 2 {
                    parts[k] += t.elapsed();
                }
                *t = Instant::now();
            };
            let xi = g.leaf(x, false);
            let out = m.forward_mode(&mut g, xi, true).unwrap();
            lap(0, &mut t);
            let l = Loss::CrossEntropy.apply(&mut g, out, &y).unwrap();
            lap(1, &mut t);
            g.backward(l).unwrap();
            lap(2, &mut t);
            opt.step(&mut g).unwrap();
            opt.zero_grad(&mut g).unwrap();
            lap(3, &mut t);
            g.collect(mark);
            lap(4, &mut t);
        }
        let ms = |d: Duration| d.as_secs_f64() * 1000.0 / steps as f64;
        println!(
            "{name}: forward {:.2}  loss {:.2}  backward {:.2}  optimizer {:.2}  collect {:.2}  = {:.2} ms/step",
            ms(parts[0]),
            ms(parts[1]),
            ms(parts[2]),
            ms(parts[3]),
            ms(parts[4]),
            ms(parts.iter().sum())
        );
    }

    // single operations at the models' sizes
    let time = |what: &str, reps: usize, f: &mut dyn FnMut()| {
        f();
        let mut best = f64::MAX;
        for _ in 0..reps {
            let t = Instant::now();
            f();
            best = best.min(t.elapsed().as_secs_f64() * 1000.0);
        }
        println!("  {what:44} {best:8.3} ms");
    };
    let a = Tensor::randn(&[32, 128, 1024]);
    let b = Tensor::randn(&[32, 128, 1024]);
    let row = Tensor::randn(&[1024]);
    let col = Tensor::randn(&[32, 128, 1]);
    let big = Tensor::randn(&[128, 64, 28, 28]);
    let w = Tensor::randn(&[1024, 1024]);
    time("clone [32,128,1024]", 10, &mut || drop(std::hint::black_box(a.clone())));
    time("reshape [32,128,1024]", 10, &mut || drop(std::hint::black_box(a.reshape(&[-1, 1024]).unwrap())));
    time("add same shape [32,128,1024]", 10, &mut || drop(a.add(&b).unwrap()));
    time("add row [32,128,1024] + [1024]", 10, &mut || drop(a.add(&row).unwrap()));
    time("mul col [32,128,1024] * [32,128,1]", 10, &mut || drop(a.mul(&col).unwrap()));
    time("mul_scalar [32,128,1024]", 10, &mut || drop(a.mul_scalar(0.5)));
    time("gelu [32,128,1024]", 10, &mut || drop(a.unary(Unary::Gelu)));
    time("relu [128,64,28,28]", 10, &mut || drop(big.unary(Unary::Relu)));
    time("sum_axis 0 of [4096,1024]", 10, &mut || drop(a.reshape(&[-1, 1024]).unwrap().sum_axis(0, false).unwrap()));
    time("sum_to_shape [32,128,1024] -> [1024]", 10, &mut || drop(a.sum_to_shape(&[1024]).unwrap()));
    time("mean_axis -1 of [32,128,1024]", 10, &mut || drop(a.mean_axis(2, true).unwrap()));
    time("softmax -1 of [32,128,1024]", 10, &mut || drop(a.softmax(2).unwrap()));
    time("causal_softmax [32,4,128,128]", 10, &mut || drop(Tensor::randn(&[32, 4, 128, 128]).causal_softmax().unwrap()));
    time("permute (0,2,1,3) [32,128,4,256]", 10, &mut || drop(a.reshape(&[32, 128, 4, 256]).unwrap().permute(&[0, 2, 1, 3]).unwrap()));
    time("transpose last two [32,4,128,256]", 10, &mut || drop(a.reshape(&[32, 4, 128, 256]).unwrap().t().unwrap()));
    time("permute (1,0,2,3) [128,64,28,28]", 10, &mut || drop(big.permute(&[1, 0, 2, 3]).unwrap()));
    let mut acc = w.clone();
    time("add_scaled_ [1024,1024]", 10, &mut || acc.add_scaled_(&w, 0.5).unwrap());
    let x = Tensor::randn(&[6000, 784]);
    let idx: Vec<usize> = (0..256).map(|i| i * 23 % 6000).collect();
    time("index_select 256 rows of [6000,784]", 10, &mut || drop(x.index_select(0, &idx).unwrap()));
    // the products of a GPT block, through the tensor API
    let x = Tensor::randn(&[32, 128, 256]);
    let wq = Tensor::randn(&[256, 768]);
    let gq = Tensor::randn(&[32, 128, 768]);
    let gflops = |ms: f64, macs: usize| 2.0 * macs as f64 / ms / 1e6;
    let run = |what: &str, macs: usize, f: &mut dyn FnMut()| {
        f();
        let mut best = f64::MAX;
        for _ in 0..10 {
            let t = Instant::now();
            f();
            best = best.min(t.elapsed().as_secs_f64() * 1000.0);
        }
        println!("  {what:44} {best:8.3} ms {:7.1} GFLOPS", gflops(best, macs));
    };
    run("x[32,128,256] @ W[256,768]", 4096 * 256 * 768, &mut || drop(x.matmul(&wq).unwrap()));
    run("g[32,128,768] @ W^T (dX)", 4096 * 256 * 768, &mut || drop(gq.matmul_t(&wq, false, true).unwrap()));
    let x2 = x.reshape(&[-1, 256]).unwrap();
    let g2 = gq.reshape(&[-1, 768]).unwrap();
    run("x^T @ g (dW)", 4096 * 256 * 768, &mut || drop(x2.matmul_t(&g2, true, false).unwrap()));
    let q = Tensor::randn(&[32, 4, 128, 64]);
    let kt = Tensor::randn(&[32, 4, 64, 128]);
    let a = Tensor::randn(&[32, 4, 128, 128]);
    run("q @ k^T [32,4,128,64]x[..,64,128]", 128 * 128 * 64 * 128, &mut || drop(q.matmul(&kt).unwrap()));
    run("att @ v^T... g @ v^T (ta=0 tb=1)", 128 * 128 * 64 * 128, &mut || drop(a.matmul_t(&q, false, false).unwrap()));
    run("att^T @ g (ta=1)", 128 * 128 * 64 * 128, &mut || drop(a.matmul_t(&q, true, false).unwrap()));
    run("g @ kt^T (tb=1)", 128 * 128 * 64 * 128, &mut || drop(a.matmul_t(&kt, false, true).unwrap()));
    // the small products of the MLP's 10-class head
    let (xh, wh, gh) = (Tensor::randn(&[256, 1024]), Tensor::randn(&[10, 1024]), Tensor::randn(&[256, 10]));
    run("head x[256,1024] @ W^T [1024,10]", 256 * 1024 * 10, &mut || drop(xh.matmul_t(&wh, false, true).unwrap()));
    run("head g[256,10] @ W[10,1024] (dX)", 256 * 1024 * 10, &mut || drop(gh.matmul(&wh).unwrap()));
    run("head g^T @ x (dW)", 256 * 1024 * 10, &mut || drop(gh.matmul_t(&xh, true, false).unwrap()));
    // the CNN's convolutions, forward and both gradients
    for (what, xs, ws) in [("conv1 1->32", [128, 1, 28, 28], [32, 1, 3, 3]), ("conv2 32->64", [128, 32, 28, 28], [64, 32, 3, 3])] {
        let (x, w) = (Tensor::randn(&xs), Tensor::randn(&ws));
        let macs = xs[0] * ws[0] * xs[2] * xs[3] * ws[1] * 9;
        let (y, saved) = qb_ml::autograd::conv2d_forward(&x, &w, 1, 1).unwrap();
        run(&format!("{what} forward"), macs, &mut || drop(qb_ml::autograd::conv2d_forward(&x, &w, 1, 1).unwrap()));
        let want_x = xs[1] > 1;
        run(&format!("{what} backward (x: {want_x})"), macs * if want_x { 2 } else { 1 }, &mut || {
            drop(qb_ml::cpu::conv2d_backward(&xs, &w, &saved, &y, 1, 1, want_x, true).unwrap().unwrap())
        });
    }
    // Adam on the MLP's parameters
    {
        let mut g = Graph::new();
        let ids: Vec<usize> = [vec![1024usize, 784], vec![1024, 1024]].iter().map(|s| g.leaf(Tensor::randn(s), true)).collect();
        let mut opt = Optimizer::new(ids.clone(), OptKind::Adam { beta1: 0.9, beta2: 0.999, eps: 1e-8, decoupled: false }, 1e-3, 0.0);
        let grads: Vec<Tensor> = ids.iter().map(|&i| Tensor::randn(g.value(i).unwrap().shape())).collect();
        time("Adam step, 1.85M parameters", 10, &mut || {
            for (&i, gr) in ids.iter().zip(&grads) {
                g.set_grad(i, Some(gr.clone())).unwrap();
            }
            opt.step(&mut g).unwrap();
        });
    }
    let att = Tensor::randn(&[32, 4, 128, 128]);
    time("causal_softmax only [32,4,128,128]", 10, &mut || drop(att.causal_softmax().unwrap()));
}
