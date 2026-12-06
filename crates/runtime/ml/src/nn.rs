//! Neural networks on the autograd [`Graph`]: layers stacked in a [`Model`]
//! (like PyTorch's `nn.Sequential` or a Keras `Sequential`), losses,
//! optimizers, a training loop and weights saved as safetensors.
//!
//! Weights use PyTorch's layouts and names, so a `nn.Sequential` trained in
//! Python loads here and the other way round: a linear layer's weight is
//! [out, in], a convolution's [out, in, kh, kw], and the tensors of layer `i`
//! are `i.weight`, `i.bias`, `i.running_mean`, `i.running_var`.

use crate::autograd::{Graph, Unary};
use crate::tensor::{Tensor, fmt_shape};
use crate::{MlError, Result, bail, rng};

#[derive(Clone, Debug)]
pub enum Layer {
    /// `y = x W^T + b`; `w` [out, in].
    Linear { w: usize, b: Option<usize> },
    /// `w` [out, in, kh, kw]; input [N, C, H, W].
    Conv2d { w: usize, b: Option<usize>, stride: usize, pad: usize },
    MaxPool2d { k: usize, stride: usize },
    AvgPool2d { k: usize, stride: usize },
    /// [N, C, H, W] -> [N, C].
    GlobalAvgPool,
    /// Every axis after the first becomes one.
    Flatten,
    Act(Unary),
    Softmax,
    LogSoftmax,
    Dropout(f32),
    /// Over the batch (and the H, W axes of a 4-axis input).
    BatchNorm { gamma: usize, beta: usize, mean: usize, var: usize, momentum: f32, eps: f32 },
    /// Over the last axis.
    LayerNorm { gamma: usize, beta: usize, eps: f32 },
    /// Whole numbers in, vectors out: [..] -> [.., dim]; `w` [count, dim].
    Embedding { w: usize },
}

impl Layer {
    pub fn name(&self) -> String {
        match self {
            Layer::Linear { .. } => "Linear".into(),
            Layer::Conv2d { .. } => "Conv2d".into(),
            Layer::MaxPool2d { .. } => "MaxPool2d".into(),
            Layer::AvgPool2d { .. } => "AvgPool2d".into(),
            Layer::GlobalAvgPool => "GlobalAvgPool".into(),
            Layer::Flatten => "Flatten".into(),
            Layer::Act(u) => match u {
                Unary::Relu => "ReLU".into(),
                Unary::LeakyRelu(_) => "LeakyReLU".into(),
                Unary::Elu(_) => "ELU".into(),
                Unary::Gelu => "GELU".into(),
                Unary::Silu => "SiLU".into(),
                Unary::Sigmoid => "Sigmoid".into(),
                Unary::Tanh => "Tanh".into(),
                Unary::Softplus => "Softplus".into(),
                other => format!("{other:?}"),
            },
            Layer::Softmax => "Softmax".into(),
            Layer::LogSoftmax => "LogSoftmax".into(),
            Layer::Dropout(_) => "Dropout".into(),
            Layer::BatchNorm { .. } => "BatchNorm".into(),
            Layer::LayerNorm { .. } => "LayerNorm".into(),
            Layer::Embedding { .. } => "Embedding".into(),
        }
    }

    /// Named tensors: (suffix, slot, trainable).
    fn tensors(&self) -> Vec<(&'static str, usize, bool)> {
        match *self {
            Layer::Linear { w, b } | Layer::Conv2d { w, b, .. } => {
                let mut v = vec![("weight", w, true)];
                if let Some(b) = b {
                    v.push(("bias", b, true));
                }
                v
            }
            Layer::BatchNorm { gamma, beta, mean, var, .. } => {
                vec![("weight", gamma, true), ("bias", beta, true), ("running_mean", mean, false), ("running_var", var, false)]
            }
            Layer::LayerNorm { gamma, beta, .. } => vec![("weight", gamma, true), ("bias", beta, true)],
            Layer::Embedding { w } => vec![("weight", w, true)],
            _ => vec![],
        }
    }
}

fn param(g: &mut Graph, t: Tensor, trainable: bool) -> usize {
    let id = g.leaf(t, trainable);
    let _ = g.set_keep(id, true);
    id
}

/// PyTorch's default initialization: uniform in ±1/sqrt(fan_in).
fn uniform_init(shape: &[usize], fan_in: usize) -> Tensor {
    let bound = 1.0 / (fan_in.max(1) as f32).sqrt();
    Tensor::rand(shape).map(|u| (2.0 * u - 1.0) * bound)
}

pub fn linear(g: &mut Graph, inputs: usize, outputs: usize, bias: bool) -> Result<Layer> {
    if inputs == 0 || outputs == 0 {
        bail!("a linear layer needs at least 1 input and 1 output");
    }
    let w = param(g, uniform_init(&[outputs, inputs], inputs), true);
    let b = bias.then(|| param(g, uniform_init(&[outputs], inputs), true));
    Ok(Layer::Linear { w, b })
}

pub fn conv2d(g: &mut Graph, cin: usize, cout: usize, k: usize, stride: usize, pad: usize, bias: bool) -> Result<Layer> {
    if cin == 0 || cout == 0 || k == 0 || stride == 0 {
        bail!("conv2d needs channels, kernel size and stride of at least 1");
    }
    let fan = cin * k * k;
    let w = param(g, uniform_init(&[cout, cin, k, k], fan), true);
    let b = bias.then(|| param(g, uniform_init(&[cout], fan), true));
    Ok(Layer::Conv2d { w, b, stride, pad })
}

pub fn batch_norm(g: &mut Graph, features: usize) -> Layer {
    Layer::BatchNorm {
        gamma: param(g, Tensor::ones(&[features]), true),
        beta: param(g, Tensor::zeros(&[features]), true),
        mean: param(g, Tensor::zeros(&[features]), false),
        var: param(g, Tensor::ones(&[features]), false),
        momentum: 0.1,
        eps: 1e-5,
    }
}

pub fn layer_norm(g: &mut Graph, features: usize) -> Layer {
    Layer::LayerNorm { gamma: param(g, Tensor::ones(&[features]), true), beta: param(g, Tensor::zeros(&[features]), true), eps: 1e-5 }
}

pub fn embedding(g: &mut Graph, count: usize, dim: usize) -> Layer {
    Layer::Embedding { w: param(g, Tensor::randn(&[count, dim]), true) }
}

/// Layers applied in order.
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub layers: Vec<Layer>,
    pub training: bool,
}

impl Model {
    pub fn new() -> Self {
        Model { layers: Vec::new(), training: true }
    }

    pub fn add(&mut self, l: Layer) {
        self.layers.push(l);
    }

    pub fn forward(&self, g: &mut Graph, x: usize) -> Result<usize> {
        self.forward_mode(g, x, self.training)
    }

    pub fn forward_mode(&self, g: &mut Graph, x: usize, training: bool) -> Result<usize> {
        let mut h = x;
        for (i, l) in self.layers.iter().enumerate() {
            h = layer_forward(g, l, h, training).map_err(|e| MlError(format!("layer {i} ({}): {}", l.name(), e.0)))?;
        }
        Ok(h)
    }

    /// Trainable tensors with their PyTorch names.
    pub fn params(&self) -> Vec<(String, usize)> {
        self.state().into_iter().filter(|(_, _, t)| *t).map(|(n, id, _)| (n, id)).collect()
    }

    /// Every named tensor, buffers (running statistics) included.
    pub fn state(&self) -> Vec<(String, usize, bool)> {
        let mut out = Vec::new();
        for (i, l) in self.layers.iter().enumerate() {
            for (suffix, id, trainable) in l.tensors() {
                out.push((format!("{i}.{suffix}"), id, trainable));
            }
        }
        out
    }

    /// Number of trainable values.
    pub fn param_count(&self, g: &Graph) -> usize {
        self.params().iter().map(|(_, id)| g.value(*id).map_or(0, Tensor::numel)).sum()
    }

    /// A table of the layers, like Keras's `model.summary()`.
    pub fn summary(&self, g: &Graph) -> String {
        let mut s = format!("{:<4} {:<14} {:<28} {:>10}\n", "#", "Layer", "Weights", "Params");
        s.push_str(&"-".repeat(59));
        s.push('\n');
        let mut total = 0;
        for (i, l) in self.layers.iter().enumerate() {
            let ts = l.tensors();
            let shapes: Vec<String> = ts.iter().filter(|t| t.2).map(|t| g.value(t.1).map_or("?".into(), |v| fmt_shape(v.shape()))).collect();
            let n: usize = ts.iter().filter(|t| t.2).map(|t| g.value(t.1).map_or(0, Tensor::numel)).sum();
            total += n;
            s.push_str(&format!("{:<4} {:<14} {:<28} {:>10}\n", i, l.name(), shapes.join(" "), n));
        }
        s.push_str(&"-".repeat(59));
        s.push_str(&format!("\nTrainable params: {total}\n"));
        s
    }

    /// Frees the model's tensors.
    pub fn free(&self, g: &mut Graph) {
        for (_, id, _) in self.state() {
            g.free(id);
        }
    }

    /// Writes the weights as safetensors with PyTorch's names.
    pub fn save(&self, g: &Graph, path: &std::path::Path) -> Result<()> {
        let st = self.state();
        let named: Vec<(String, &Tensor)> = st.iter().map(|(n, id, _)| Ok((n.clone(), g.value(*id)?))).collect::<Result<_>>()?;
        crate::io::save_safetensors(path, &named)
    }

    /// Reads weights saved by [`Model::save`] or by PyTorch (`safetensors.torch.save_file(model.state_dict(), ...)`).
    /// A name may carry a prefix in the file (`net.0.weight`); extra tensors are ignored.
    pub fn load(&self, g: &mut Graph, path: &std::path::Path) -> Result<()> {
        let file = crate::io::load_safetensors(path)?;
        for (name, id, _) in self.state() {
            let dotted = format!(".{name}");
            let mut found = file.iter().filter(|(n, _)| *n == name);
            let hit = match found.next() {
                Some(h) => Some(h),
                None => {
                    let mut by_suffix = file.iter().filter(|(n, _)| n.ends_with(&dotted));
                    let first = by_suffix.next();
                    if by_suffix.next().is_some() {
                        bail!("{}: more than one tensor ends in \"{name}\"", path.display());
                    }
                    first
                }
            };
            let Some((_, t)) = hit else { bail!("{}: no tensor \"{name}\" in the file", path.display()) };
            let cur = g.value(id)?;
            if cur.shape() != t.shape() {
                bail!("{}: \"{name}\" has shape {} in the file, the model needs {}", path.display(), fmt_shape(t.shape()), fmt_shape(cur.shape()));
            }
            g.set_value(id, t.clone())?;
        }
        Ok(())
    }
}

fn layer_forward(g: &mut Graph, l: &Layer, x: usize, training: bool) -> Result<usize> {
    match *l {
        Layer::Linear { w, b } => {
            let wt = g.transpose(w, 0, 1)?;
            let y = g.matmul(x, wt)?;
            match b {
                Some(b) => g.add(y, b),
                None => Ok(y),
            }
        }
        Layer::Conv2d { w, b, stride, pad } => {
            let y = g.conv2d(x, w, stride, pad)?;
            match b {
                Some(b) => {
                    let o = g.value(b)?.numel() as isize;
                    let br = g.reshape(b, &[1, o, 1, 1])?;
                    g.add(y, br)
                }
                None => Ok(y),
            }
        }
        Layer::MaxPool2d { k, stride } => g.max_pool2d(x, k, stride),
        Layer::AvgPool2d { k, stride } => g.avg_pool2d(x, k, stride),
        Layer::GlobalAvgPool => {
            let s = g.value(x)?.shape().to_vec();
            if s.len() != 4 {
                bail!("global average pooling needs (N, C, H, W), got {}", fmt_shape(&s));
            }
            let r = g.reshape(x, &[s[0] as isize, s[1] as isize, -1])?;
            g.mean_axis(r, 2, false)
        }
        Layer::Flatten => {
            let n = g.value(x)?.shape().first().copied().unwrap_or(1) as isize;
            g.reshape(x, &[n, -1])
        }
        Layer::Act(u) => g.unary(x, u),
        Layer::Softmax => g.softmax(x, -1),
        Layer::LogSoftmax => g.log_softmax(x, -1),
        Layer::Dropout(p) => {
            if !training || p <= 0.0 {
                return Ok(x);
            }
            if p >= 1.0 {
                let shape = g.value(x)?.shape().to_vec();
                return g.mask(x, Tensor::zeros(&shape));
            }
            let shape = g.value(x)?.shape().to_vec();
            let keep = 1.0 / (1.0 - p);
            let mask = Tensor::rand(&shape).map(|u| if u >= p { keep } else { 0.0 });
            g.mask(x, mask)
        }
        Layer::BatchNorm { gamma, beta, mean, var, momentum, eps } => batch_norm_forward(g, x, [gamma, beta, mean, var], momentum, eps, training),
        Layer::LayerNorm { gamma, beta, eps } => {
            let m = g.mean_axis(x, -1, true)?;
            let v = g.var_axis(x, -1, true)?;
            let d = g.sub(x, m)?;
            let ve = g.unary(v, Unary::AddS(eps))?;
            let inv = g.unary(ve, Unary::PowS(-0.5))?;
            let xh = g.mul(d, inv)?;
            let y = g.mul(xh, gamma)?;
            g.add(y, beta)
        }
        Layer::Embedding { w } => {
            let ids = g.value(x)?.clone();
            let count = g.value(w)?.shape()[0];
            let idx: Vec<usize> = ids
                .data()
                .iter()
                .map(|&v| {
                    let i = v as isize;
                    if v != v.trunc() || i < 0 || i as usize >= count {
                        Err(MlError(format!("embedding index {v} is not a whole number in 0 .. {}", count - 1)))
                    } else {
                        Ok(i as usize)
                    }
                })
                .collect::<Result<_>>()?;
            let rows = g.select(w, 0, &idx)?;
            let dim = g.value(w)?.shape()[1] as isize;
            let mut shape: Vec<isize> = ids.shape().iter().map(|&d| d as isize).collect();
            shape.push(dim);
            g.reshape(rows, &shape)
        }
    }
}

fn batch_norm_forward(g: &mut Graph, x: usize, p: [usize; 4], momentum: f32, eps: f32, training: bool) -> Result<usize> {
    let [gamma, beta, rmean, rvar] = p;
    let shape = g.value(x)?.shape().to_vec();
    let c = g.value(gamma)?.numel();
    let (view, flat): (Vec<isize>, bool) = match shape.len() {
        2 if shape[1] == c => (vec![1, c as isize], false),
        4 if shape[1] == c => (vec![1, c as isize, 1, 1], true),
        _ => bail!("batch norm for {c} features needs (N, {c}) or (N, {c}, H, W), got {}", fmt_shape(&shape)),
    };
    let (m, v) = if training {
        // statistics per feature over every other axis
        let cols = if flat {
            let p = g.permute(x, &[1, 0, 2, 3])?;
            g.reshape(p, &[c as isize, -1])?
        } else {
            g.transpose(x, 0, 1)?
        };
        let n = g.value(cols)?.shape()[1];
        let m = g.mean_axis(cols, 1, false)?;
        let v = g.var_axis(cols, 1, false)?;
        // running statistics (the unbiased variance, as PyTorch keeps it)
        let bm = g.value(m)?.clone();
        let bv = g.value(v)?.mul_scalar(n as f32 / (n.max(2) - 1) as f32);
        let nm = g.value(rmean)?.mul_scalar(1.0 - momentum).add(&bm.mul_scalar(momentum))?;
        let nv = g.value(rvar)?.mul_scalar(1.0 - momentum).add(&bv.mul_scalar(momentum))?;
        g.set_value(rmean, nm)?;
        g.set_value(rvar, nv)?;
        (m, v)
    } else {
        (rmean, rvar)
    };
    let mv = g.reshape(m, &view)?;
    let vv = g.reshape(v, &view)?;
    let gv = g.reshape(gamma, &view)?;
    let bv = g.reshape(beta, &view)?;
    let d = g.sub(x, mv)?;
    let ve = g.unary(vv, Unary::AddS(eps))?;
    let inv = g.unary(ve, Unary::PowS(-0.5))?;
    let xh = g.mul(d, inv)?;
    let y = g.mul(xh, gv)?;
    g.add(y, bv)
}

// ------------------------------------------------------------------ losses

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loss {
    /// Mean squared error (regression).
    Mse,
    /// Mean absolute error.
    L1,
    /// Softmax cross entropy: logits [N, C], targets class numbers [N] or probabilities [N, C].
    CrossEntropy,
    /// Sigmoid binary cross entropy on logits, 0/1 targets.
    BinaryCrossEntropy,
}

impl Loss {
    pub fn parse(s: &str) -> Result<Loss> {
        Ok(match s.trim().to_ascii_lowercase().replace(['-', ' '], "_").as_str() {
            "mse" | "mean_squared_error" => Loss::Mse,
            "l1" | "mae" | "mean_absolute_error" => Loss::L1,
            "cross_entropy" | "crossentropy" | "ce" | "categorical_crossentropy" | "sparse_categorical_crossentropy" => {
                Loss::CrossEntropy
            }
            "bce" | "binary_cross_entropy" | "binary_crossentropy" | "bce_with_logits" => Loss::BinaryCrossEntropy,
            other => bail!("unknown loss \"{other}\" (mse, l1, cross_entropy, bce)"),
        })
    }

    pub fn apply(self, g: &mut Graph, pred: usize, target: &Tensor) -> Result<usize> {
        match self {
            Loss::Mse | Loss::L1 => {
                let p = g.value(pred)?.shape().to_vec();
                // a column of predictions against a vector of targets: compare row by row
                let t = if p.len() == 2 && p[1] == 1 && target.ndim() == 1 { target.unsqueeze(1)? } else { target.clone() };
                let tid = g.leaf(t, false);
                if self == Loss::Mse { g.mse(pred, tid) } else { g.l1(pred, tid) }
            }
            Loss::CrossEntropy => g.cross_entropy(pred, target),
            Loss::BinaryCrossEntropy => {
                let p = g.value(pred)?.shape().to_vec();
                let t = if p.len() == 2 && p[1] == 1 && target.ndim() == 1 { target.unsqueeze(1)? } else { target.clone() };
                g.bce_with_logits(pred, &t)
            }
        }
    }
}

// -------------------------------------------------------------- optimizers

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OptKind {
    Sgd { momentum: f32, nesterov: bool },
    /// `decoupled`: AdamW (weight decay applied to the weights, not the gradient).
    Adam { beta1: f32, beta2: f32, eps: f32, decoupled: bool },
    RmsProp { alpha: f32, eps: f32 },
}

#[derive(Clone, Debug)]
pub struct Optimizer {
    pub params: Vec<usize>,
    pub lr: f32,
    pub weight_decay: f32,
    pub kind: OptKind,
    m: Vec<Option<Tensor>>,
    v: Vec<Option<Tensor>>,
    t: i32,
}

impl Optimizer {
    pub fn new(params: Vec<usize>, kind: OptKind, lr: f32, weight_decay: f32) -> Optimizer {
        let n = params.len();
        Optimizer { params, lr, weight_decay, kind, m: vec![None; n], v: vec![None; n], t: 0 }
    }

    /// "sgd", "momentum", "nesterov", "adam", "adamw", "rmsprop".
    pub fn parse_kind(s: &str) -> Result<OptKind> {
        Ok(match s.trim().to_ascii_lowercase().as_str() {
            "sgd" => OptKind::Sgd { momentum: 0.0, nesterov: false },
            "momentum" => OptKind::Sgd { momentum: 0.9, nesterov: false },
            "nesterov" => OptKind::Sgd { momentum: 0.9, nesterov: true },
            "adam" => OptKind::Adam { beta1: 0.9, beta2: 0.999, eps: 1e-8, decoupled: false },
            "adamw" => OptKind::Adam { beta1: 0.9, beta2: 0.999, eps: 1e-8, decoupled: true },
            "rmsprop" => OptKind::RmsProp { alpha: 0.99, eps: 1e-8 },
            other => bail!("unknown optimizer \"{other}\" (sgd, momentum, nesterov, adam, adamw, rmsprop)"),
        })
    }

    /// One update from the gradients now in the parameters. A parameter without
    /// a gradient is left alone.
    pub fn step(&mut self, g: &mut Graph) -> Result<()> {
        self.t += 1;
        for k in 0..self.params.len() {
            let id = self.params[k];
            let Some(grad) = g.grad(id)?.cloned() else { continue };
            let w = g.value(id)?.clone();
            let mut grad = grad;
            let decoupled = matches!(self.kind, OptKind::Adam { decoupled: true, .. });
            if self.weight_decay != 0.0 && !decoupled {
                grad.add_scaled_(&w, self.weight_decay)?;
            }
            let mut new_w = w.clone();
            match self.kind {
                OptKind::Sgd { momentum, nesterov } => {
                    let step = if momentum != 0.0 {
                        let buf = match self.m[k].take() {
                            Some(b) => b.mul_scalar(momentum).add(&grad)?,
                            None => grad.clone(),
                        };
                        let s = if nesterov { grad.add(&buf.mul_scalar(momentum))? } else { buf.clone() };
                        self.m[k] = Some(buf);
                        s
                    } else {
                        grad
                    };
                    new_w.add_scaled_(&step, -self.lr)?;
                }
                OptKind::Adam { beta1, beta2, eps, decoupled } => {
                    if decoupled && self.weight_decay != 0.0 {
                        new_w = new_w.mul_scalar(1.0 - self.lr * self.weight_decay);
                    }
                    let m = match self.m[k].take() {
                        Some(m) => m.mul_scalar(beta1).add(&grad.mul_scalar(1.0 - beta1))?,
                        None => grad.mul_scalar(1.0 - beta1),
                    };
                    let g2 = grad.mul(&grad)?;
                    let v = match self.v[k].take() {
                        Some(v) => v.mul_scalar(beta2).add(&g2.mul_scalar(1.0 - beta2))?,
                        None => g2.mul_scalar(1.0 - beta2),
                    };
                    let bc1 = 1.0 - beta1.powi(self.t);
                    let bc2 = 1.0 - beta2.powi(self.t);
                    let lr = self.lr;
                    for ((wv, &mv), &vv) in new_w.data_mut().iter_mut().zip(m.data()).zip(v.data()) {
                        *wv -= lr * (mv / bc1) / ((vv / bc2).sqrt() + eps);
                    }
                    self.m[k] = Some(m);
                    self.v[k] = Some(v);
                }
                OptKind::RmsProp { alpha, eps } => {
                    let g2 = grad.mul(&grad)?;
                    let v = match self.v[k].take() {
                        Some(v) => v.mul_scalar(alpha).add(&g2.mul_scalar(1.0 - alpha))?,
                        None => g2.mul_scalar(1.0 - alpha),
                    };
                    let lr = self.lr;
                    for ((wv, &gv), &vv) in new_w.data_mut().iter_mut().zip(grad.data()).zip(v.data()) {
                        *wv -= lr * gv / (vv.sqrt() + eps);
                    }
                    self.v[k] = Some(v);
                }
            }
            g.set_value(id, new_w)?;
        }
        Ok(())
    }

    pub fn zero_grad(&self, g: &mut Graph) -> Result<()> {
        for &id in &self.params {
            if g.exists(id) {
                g.set_grad(id, None)?;
            }
        }
        Ok(())
    }
}

/// Scales the gradients down so their joint length is at most `max`; returns the length before.
pub fn clip_grad_norm(g: &mut Graph, params: &[usize], max: f32) -> Result<f32> {
    let mut sq = 0.0f64;
    for &id in params {
        if let Some(gr) = g.grad(id)? {
            sq += gr.data().iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>();
        }
    }
    let norm = sq.sqrt() as f32;
    if norm > max && norm > 0.0 {
        let s = max / norm;
        for &id in params {
            if let Some(gr) = g.grad(id)?.cloned() {
                g.set_grad(id, Some(gr.mul_scalar(s)))?;
            }
        }
    }
    Ok(norm)
}

// ---------------------------------------------------------------- training

/// One pass over `x`/`y` in shuffled mini-batches; returns the mean loss.
#[allow(clippy::too_many_arguments)]
pub fn train_epoch(g: &mut Graph, model: &Model, opt: &mut Optimizer, x: &Tensor, y: &Tensor, loss: Loss, batch: usize, shuffle: bool) -> Result<f32> {
    let n = x.shape().first().copied().unwrap_or(0);
    if n == 0 {
        bail!("no training rows");
    }
    if y.shape().first().copied() != Some(n) {
        bail!("x has {n} rows but y has {}", y.shape().first().copied().unwrap_or(0));
    }
    let mut order: Vec<usize> = (0..n).collect();
    if shuffle {
        rng::with(|r| r.shuffle(&mut order));
    }
    let batch = batch.max(1);
    let mut total = 0.0f64;
    let was = g.set_grad_enabled(true);
    let result = (|| -> Result<()> {
        for idx in order.chunks(batch) {
            let mark = g.mark();
            let step = (|| -> Result<f32> {
                let xb = g.leaf(x.index_select(0, idx)?, false);
                let yb = y.index_select(0, idx)?;
                let out = model.forward_mode(g, xb, true)?;
                let l = loss.apply(g, out, &yb)?;
                let lv = g.value(l)?.item()?;
                if !lv.is_finite() {
                    bail!("the loss became {lv}; try a smaller learning rate or scale the inputs");
                }
                g.backward(l)?;
                opt.step(g)?;
                opt.zero_grad(g)?;
                Ok(lv)
            })();
            g.collect(mark);
            total += step? as f64 * idx.len() as f64;
        }
        Ok(())
    })();
    g.set_grad_enabled(was);
    result?;
    Ok((total / n as f64) as f32)
}

/// The model's outputs for every row of `x`, computed in batches without recording.
pub fn predict(g: &mut Graph, model: &Model, x: &Tensor, batch: usize) -> Result<Tensor> {
    let n = x.shape().first().copied().unwrap_or(0);
    let was = g.set_grad_enabled(false);
    let result = (|| -> Result<Tensor> {
        let mut parts = Vec::new();
        let idx: Vec<usize> = (0..n).collect();
        for chunk in idx.chunks(batch.max(1)) {
            let mark = g.mark();
            let xb = g.leaf(x.index_select(0, chunk)?, false);
            let out = model.forward_mode(g, xb, false).and_then(|o| g.value(o).cloned());
            g.collect(mark);
            parts.push(out?);
        }
        if parts.is_empty() {
            bail!("no rows to predict");
        }
        let refs: Vec<&Tensor> = parts.iter().collect();
        Tensor::concat(&refs, 0)
    })();
    g.set_grad_enabled(was);
    result
}

/// Fraction of rows whose largest output is the target class.
pub fn accuracy(pred: &Tensor, y: &Tensor) -> Result<f32> {
    let classes = if pred.ndim() == 2 && pred.shape()[1] > 1 {
        pred.arg_axis(1, false, true)?
    } else {
        pred.flatten().map(|v| if v > 0.0 { 1.0 } else { 0.0 })
    };
    if classes.numel() != y.numel() {
        bail!("{} predictions for {} targets", classes.numel(), y.numel());
    }
    let hit = classes.data().iter().zip(y.data()).filter(|(a, b)| (*a - *b).abs() < 0.5).count();
    Ok(hit as f32 / y.numel().max(1) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mlp_learns_xor() {
        rng::seed(11);
        let mut g = Graph::new();
        let mut m = Model::new();
        m.add(linear(&mut g, 2, 8, true).unwrap());
        m.add(Layer::Act(Unary::Tanh));
        m.add(linear(&mut g, 8, 2, true).unwrap());
        let x = Tensor::parse("[[0,0],[0,1],[1,0],[1,1]]").unwrap();
        let y = Tensor::from_vec(vec![0.0, 1.0, 1.0, 0.0]);
        let mut opt = Optimizer::new(m.params().into_iter().map(|p| p.1).collect(), Optimizer::parse_kind("adam").unwrap(), 0.05, 0.0);
        let live = g.live();
        let mut last = 0.0;
        for _ in 0..300 {
            last = train_epoch(&mut g, &m, &mut opt, &x, &y, Loss::CrossEntropy, 4, false).unwrap();
        }
        assert_eq!(g.live(), live, "training must not leak tensors");
        assert!(last < 0.05, "loss {last}");
        let p = predict(&mut g, &m, &x, 2).unwrap();
        assert_eq!(accuracy(&p, &y).unwrap(), 1.0);
    }

    #[test]
    fn regression_with_sgd_momentum() {
        rng::seed(12);
        let mut g = Graph::new();
        let mut m = Model::new();
        m.add(linear(&mut g, 1, 1, true).unwrap());
        let x = Tensor::linspace(-1.0, 1.0, 32).reshape(&[32, 1]).unwrap();
        let y = x.map(|v| 3.0 * v + 0.5).flatten();
        let mut opt = Optimizer::new(m.params().into_iter().map(|p| p.1).collect(), Optimizer::parse_kind("momentum").unwrap(), 0.1, 0.0);
        for _ in 0..100 {
            train_epoch(&mut g, &m, &mut opt, &x, &y, Loss::Mse, 8, true).unwrap();
        }
        let Layer::Linear { w, b } = m.layers[0] else { unreachable!() };
        assert!((g.value(w).unwrap().data()[0] - 3.0).abs() < 1e-2);
        assert!((g.value(b.unwrap()).unwrap().data()[0] - 0.5).abs() < 1e-2);
    }

    #[test]
    fn small_cnn_trains_and_keeps_shapes() {
        rng::seed(13);
        let mut g = Graph::new();
        let mut m = Model::new();
        m.add(conv2d(&mut g, 1, 4, 3, 1, 1, true).unwrap());
        m.add(batch_norm(&mut g, 4));
        m.add(Layer::Act(Unary::Relu));
        m.add(Layer::MaxPool2d { k: 2, stride: 2 });
        m.add(Layer::Flatten);
        m.add(Layer::Dropout(0.1));
        m.add(linear(&mut g, 4 * 4 * 4, 2, true).unwrap());
        // class 0: bright left half, class 1: bright right half
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        for i in 0..32 {
            let c = i % 2;
            let mut img = Tensor::rand(&[1, 8, 8]).mul_scalar(0.2);
            for r in 0..8 {
                for col in 0..4 {
                    let cc = if c == 0 { col } else { col + 4 };
                    img.set(&[0, r, cc], 1.0).unwrap();
                }
            }
            xs.push(img);
            ys.push(c as f32);
        }
        let refs: Vec<&Tensor> = xs.iter().collect();
        let x = Tensor::stack(&refs, 0).unwrap();
        let y = Tensor::from_vec(ys);
        let mut opt = Optimizer::new(m.params().into_iter().map(|p| p.1).collect(), Optimizer::parse_kind("adamw").unwrap(), 0.01, 0.01);
        for _ in 0..15 {
            train_epoch(&mut g, &m, &mut opt, &x, &y, Loss::CrossEntropy, 8, true).unwrap();
        }
        let p = predict(&mut g, &m, &x, 16).unwrap();
        assert_eq!(p.shape(), &[32, 2]);
        assert!(accuracy(&p, &y).unwrap() > 0.95);
        assert!(m.summary(&g).contains("Conv2d"));
    }

    #[test]
    fn save_and_load_round_trip_with_pytorch_names() {
        rng::seed(14);
        let mut g = Graph::new();
        let mut m = Model::new();
        m.add(linear(&mut g, 3, 4, true).unwrap());
        m.add(Layer::Act(Unary::Relu));
        m.add(batch_norm(&mut g, 4));
        let names: Vec<String> = m.state().into_iter().map(|s| s.0).collect();
        assert_eq!(names, ["0.weight", "0.bias", "2.weight", "2.bias", "2.running_mean", "2.running_var"]);
        let p = std::env::temp_dir().join(format!("qbml-nn-{}.safetensors", std::process::id()));
        m.save(&g, &p).unwrap();
        let mut m2 = Model::new();
        m2.add(linear(&mut g, 3, 4, true).unwrap());
        m2.add(Layer::Act(Unary::Relu));
        m2.add(batch_norm(&mut g, 4));
        m2.load(&mut g, &p).unwrap();
        let _ = std::fs::remove_file(&p);
        for ((_, a, _), (_, b, _)) in m.state().iter().zip(m2.state().iter()) {
            assert_eq!(g.value(*a).unwrap(), g.value(*b).unwrap());
        }
        let mut m3 = Model::new();
        m3.add(linear(&mut g, 5, 4, true).unwrap());
        let p2 = std::env::temp_dir().join(format!("qbml-nn2-{}.safetensors", std::process::id()));
        m.save(&g, &p2).unwrap();
        assert!(m3.load(&mut g, &p2).unwrap_err().0.contains("shape"));
        let _ = std::fs::remove_file(&p2);
    }

    #[test]
    fn embedding_and_layer_norm_shapes() {
        rng::seed(15);
        let mut g = Graph::new();
        let mut m = Model::new();
        m.add(embedding(&mut g, 10, 6));
        m.add(layer_norm(&mut g, 6));
        let x = g.leaf(Tensor::parse("[[1, 2, 3], [4, 5, 9]]").unwrap(), false);
        let y = m.forward(&mut g, x).unwrap();
        assert_eq!(g.value(y).unwrap().shape(), &[2, 3, 6]);
        let row = &g.value(y).unwrap().data()[..6];
        let mean: f32 = row.iter().sum::<f32>() / 6.0;
        assert!(mean.abs() < 1e-5);
        let bad = g.leaf(Tensor::from_vec(vec![10.0]), false);
        assert!(m.forward(&mut g, bad).is_err());
    }
}
