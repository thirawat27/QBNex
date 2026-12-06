//! Recurrent layers against PyTorch, and learning sequence tasks.
//!
//! The fixtures come from `make_fixtures.py` in this folder: torch.nn.RNN, LSTM
//! and GRU with random weights, their outputs and the gradients of a loss.

use std::path::{Path, PathBuf};

use qb_ml::autograd::Graph;
use qb_ml::io::load_safetensors;
use qb_ml::nn::rnn::{Cell, recurrent};
use qb_ml::nn::{self, Layer, Loss, Model, OptKind, Optimizer};
use qb_ml::{Tensor, rng};

const TOLERANCE: f32 = 1e-4;

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("rnn")
}

struct Case {
    cell: Cell,
    name: &'static str,
    layers: usize,
    bidirectional: bool,
    bias: bool,
}

const CASES: [Case; 7] = [
    Case { name: "rnn_tanh_1", cell: Cell::Rnn { relu: false }, layers: 1, bidirectional: false, bias: true },
    Case { name: "rnn_relu_2_bi", cell: Cell::Rnn { relu: true }, layers: 2, bidirectional: true, bias: true },
    Case { name: "lstm_1", cell: Cell::Lstm, layers: 1, bidirectional: false, bias: true },
    Case { name: "lstm_2_bi", cell: Cell::Lstm, layers: 2, bidirectional: true, bias: true },
    Case { name: "lstm_nobias", cell: Cell::Lstm, layers: 1, bidirectional: false, bias: false },
    Case { name: "gru_1", cell: Cell::Gru, layers: 1, bidirectional: false, bias: true },
    Case { name: "gru_2_bi", cell: Cell::Gru, layers: 2, bidirectional: true, bias: true },
];

fn get<'a>(file: &'a [(String, Tensor)], name: &str) -> &'a Tensor {
    &file.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("fixture has no tensor {name}")).1
}

fn max_diff(a: &Tensor, b: &Tensor, what: &str) -> f32 {
    assert_eq!(a.shape(), b.shape(), "{what}: shapes differ");
    a.data().iter().zip(b.data()).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
}

fn build(g: &mut Graph, c: &Case, last: bool) -> Model {
    let r = recurrent(g, c.cell, 3, 4, c.layers, c.bidirectional, 0.0, c.bias, last).unwrap();
    let mut m = Model::new();
    m.add(Layer::Recurrent(r));
    m
}

#[test]
fn matches_pytorch_forward_and_gradients() {
    let mut worst = 0.0f32;
    for c in &CASES {
        let path = dir().join(format!("{}.safetensors", c.name));
        let file = load_safetensors(&path).unwrap();
        let mut g = Graph::new();
        let model = build(&mut g, c, false);
        model.load(&mut g, &path).unwrap();

        let x = g.leaf(get(&file, "x").clone(), true);
        let proj = g.leaf(get(&file, "proj").clone(), false);
        let y = model.forward_mode(&mut g, x, false).unwrap();
        let d = max_diff(g.value(y).unwrap(), get(&file, "y"), &format!("{} output", c.name));
        assert!(d < TOLERANCE, "{}: output differs by {d}", c.name);
        worst = worst.max(d);

        let weighted = g.mul(y, proj).unwrap();
        let loss = g.sum(weighted).unwrap();
        g.backward(loss).unwrap();

        let dx = g.grad(x).unwrap().expect("no gradient for the input");
        let d = max_diff(dx, get(&file, "gx"), &format!("{} input gradient", c.name));
        assert!(d < TOLERANCE, "{}: input gradient differs by {d}", c.name);
        worst = worst.max(d);

        let params = model.params();
        let expected = file.iter().filter(|(n, _)| n.starts_with("g.")).count();
        assert_eq!(params.len(), expected, "{}: a different set of weights", c.name);
        for (name, id) in params {
            let theirs = get(&file, &format!("g.{}", name.strip_prefix("0.").unwrap()));
            let ours = g.grad(id).unwrap().unwrap_or_else(|| panic!("{}: no gradient for {name}", c.name));
            let d = max_diff(ours, theirs, &format!("{} gradient of {name}", c.name));
            assert!(d < TOLERANCE, "{}: gradient of {name} differs by {d}", c.name);
            worst = worst.max(d);
        }
    }
    eprintln!("largest difference to PyTorch: {worst:e}");
}

#[test]
fn last_only_is_the_final_hidden_state() {
    for c in &CASES {
        let path = dir().join(format!("{}.safetensors", c.name));
        let file = load_safetensors(&path).unwrap();
        let mut g = Graph::new();
        let model = build(&mut g, c, true);
        model.load(&mut g, &path).unwrap();
        let x = g.leaf(get(&file, "x").clone(), false);
        let out = model.forward_mode(&mut g, x, false).unwrap();
        let out = g.value(out).unwrap();

        // h_n of the last layer, forward then backward, side by side
        let hn = get(&file, "hn");
        let (n, h) = (hn.shape()[1], hn.shape()[2]);
        let dirs = if c.bidirectional { 2 } else { 1 };
        let mut want = vec![0.0f32; n * h * dirs];
        for dir in 0..dirs {
            let row = (c.layers - 1) * dirs + dir;
            for b in 0..n {
                for k in 0..h {
                    want[b * h * dirs + dir * h + k] = hn.data()[(row * n + b) * h + k];
                }
            }
        }
        let want = Tensor::new(&[n, h * dirs], want).unwrap();
        let d = max_diff(out, &want, c.name);
        assert!(d < TOLERANCE, "{}: last state differs by {d}", c.name);
    }
}

#[test]
fn names_and_shapes_follow_pytorch() {
    let mut g = Graph::new();
    let r = recurrent(&mut g, Cell::Lstm, 3, 4, 2, true, 0.0, true, false).unwrap();
    let mut m = Model::new();
    m.add(Layer::Recurrent(r));
    let shapes: Vec<(String, Vec<usize>)> = m.state().into_iter().map(|(n, id, _)| (n, g.value(id).unwrap().shape().to_vec())).collect();
    let find = |n: &str| shapes.iter().find(|(name, _)| name == n).unwrap_or_else(|| panic!("no {n}")).1.clone();
    assert_eq!(find("0.weight_ih_l0"), [16, 3]);
    assert_eq!(find("0.weight_hh_l0"), [16, 4]);
    assert_eq!(find("0.bias_ih_l0_reverse"), [16]);
    assert_eq!(find("0.weight_ih_l1"), [16, 8]);
    assert_eq!(find("0.bias_hh_l1_reverse"), [16]);
    assert_eq!(shapes.len(), 16);

    let gru = recurrent(&mut g, Cell::Gru, 5, 6, 1, false, 0.0, true, false).unwrap();
    let mut m = Model::new();
    m.add(Layer::Recurrent(gru));
    let ts = m.state();
    assert_eq!(g.value(ts[0].1).unwrap().shape(), [18, 5]);
}

#[test]
fn shape_errors_are_reported() {
    let mut g = Graph::new();
    let mut m = Model::new();
    m.add(Layer::Recurrent(recurrent(&mut g, Cell::Gru, 3, 4, 1, false, 0.0, true, false).unwrap()));
    let x = g.leaf(Tensor::zeros(&[2, 5, 7]), false);
    assert!(m.forward(&mut g, x).unwrap_err().0.contains("3 features"));
    let x = g.leaf(Tensor::zeros(&[2, 3]), false);
    assert!(m.forward(&mut g, x).is_err());
    assert!(recurrent(&mut g, Cell::Lstm, 3, 4, 0, false, 0.0, true, false).is_err());
}

fn adam(model: &Model, lr: f32) -> Optimizer {
    Optimizer::new(model.params().into_iter().map(|(_, id)| id).collect(), OptKind::Adam { beta1: 0.9, beta2: 0.999, eps: 1e-8, decoupled: false }, lr, 0.0)
}

fn fit(g: &mut Graph, m: &Model, x: &Tensor, y: &Tensor, epochs: usize, lr: f32) -> f32 {
    let mut opt = adam(m, lr);
    let mut last = 0.0;
    for _ in 0..epochs {
        last = nn::train_epoch(g, m, &mut opt, x, y, Loss::CrossEntropy, 32, true).unwrap();
    }
    last
}

fn accuracy_of(g: &mut Graph, m: &Model, x: &Tensor, y: &Tensor) -> f32 {
    let pred = nn::predict(g, m, x, 64).unwrap();
    nn::accuracy(&pred, y).unwrap()
}

/// Does a sequence of numbers add up to more than 0?
fn sum_task(rows: usize, steps: usize) -> (Tensor, Tensor) {
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for _ in 0..rows {
        let seq: Vec<f32> = (0..steps).map(|_| rng::with(|r| r.normal())).collect();
        ys.push(if seq.iter().sum::<f32>() > 0.0 { 1.0 } else { 0.0 });
        xs.extend(seq);
    }
    (Tensor::new(&[rows, steps, 1], xs).unwrap(), Tensor::new(&[rows], ys).unwrap())
}

#[test]
fn lstm_learns_the_sign_of_a_sum() {
    rng::seed(7);
    let (x, y) = sum_task(512, 8);
    let (xt, yt) = sum_task(256, 8);
    let mut g = Graph::new();
    let mut m = Model::new();
    m.add(Layer::Recurrent(recurrent(&mut g, Cell::Lstm, 1, 16, 1, false, 0.0, true, true).unwrap()));
    m.add(nn::linear(&mut g, 16, 2, true).unwrap());
    fit(&mut g, &m, &x, &y, 40, 0.01);
    let acc = accuracy_of(&mut g, &m, &xt, &yt);
    assert!(acc > 0.95, "the LSTM reached only {acc} on new sequences");
}

/// Is the first token of a sequence of tokens 0..5 at least 3? The answer
/// has to be carried over the whole sequence, through an embedding.
fn first_token_task(rows: usize, steps: usize) -> (Tensor, Tensor) {
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for _ in 0..rows {
        let seq: Vec<f32> = (0..steps).map(|_| rng::with(|r| r.below(6)) as f32).collect();
        ys.push(if seq[0] >= 3.0 { 1.0 } else { 0.0 });
        xs.extend(seq);
    }
    (Tensor::new(&[rows, steps], xs).unwrap(), Tensor::new(&[rows], ys).unwrap())
}

#[test]
fn embedding_gru_remembers_the_first_token() {
    rng::seed(11);
    let (x, y) = first_token_task(512, 6);
    let (xt, yt) = first_token_task(256, 6);
    let mut g = Graph::new();
    let mut m = Model::new();
    m.add(nn::embedding(&mut g, 6, 8));
    m.add(Layer::Recurrent(recurrent(&mut g, Cell::Gru, 8, 16, 2, true, 0.0, true, false).unwrap()));
    m.add(Layer::LastStep);
    m.add(nn::linear(&mut g, 32, 2, true).unwrap());
    fit(&mut g, &m, &x, &y, 40, 0.01);
    let acc = accuracy_of(&mut g, &m, &xt, &yt);
    assert!(acc > 0.95, "the GRU reached only {acc} on new sequences");
}

#[test]
fn weights_round_trip_through_safetensors() {
    let mut g = Graph::new();
    let mut m = Model::new();
    m.add(Layer::Recurrent(recurrent(&mut g, Cell::Gru, 3, 4, 2, true, 0.1, true, true).unwrap()));
    let path = std::env::temp_dir().join(format!("qb_rnn_roundtrip_{}.safetensors", std::process::id()));
    m.save(&g, &path).unwrap();
    let mut g2 = Graph::new();
    let mut m2 = Model::new();
    m2.add(Layer::Recurrent(recurrent(&mut g2, Cell::Gru, 3, 4, 2, true, 0.1, true, true).unwrap()));
    m2.load(&mut g2, &path).unwrap();
    std::fs::remove_file(&path).ok();
    let x = Tensor::randn(&[2, 5, 3]);
    let a = nn::predict(&mut g, &m, &x, 2).unwrap();
    let b = nn::predict(&mut g2, &m2, &x, 2).unwrap();
    assert_eq!(a.data(), b.data());
}

#[test]
fn layers_can_be_added_from_text() {
    let m = qb_ml::ffi::qb_ml_model_new();
    assert!(m > 0);
    let add = |s: &str| unsafe { qb_ml::ffi::qb_ml_model_add(m, s.as_ptr(), s.len() as i64) };
    assert_eq!(add("lstm 3 4 layers=2 bidirectional=1 dropout=0.1 last=1"), 0);
    assert_eq!(add("linear 8 2"), 1);
    assert_eq!(add("laststep"), 2);
    assert_eq!(add("rnn 3 4 relu=1"), 3);
    assert_eq!(add("gru 3 4 3 bias=0"), 4);
    // a layer that cannot be built is refused
    assert_eq!(add("lstm 3"), -1);
    assert_eq!(add("gru 3 4 layers=99"), -1);
}
