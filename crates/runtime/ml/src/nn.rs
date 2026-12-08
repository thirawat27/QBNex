//! Neural networks on the autograd [`Graph`]: layers stacked in a [`Model`]
//! (like PyTorch's `nn.Sequential` or a Keras `Sequential`), losses,
//! optimizers, a training loop and weights saved as safetensors.
//!
//! Weights use PyTorch's layouts and names, so a `nn.Sequential` trained in
//! Python loads here and the other way round: a linear layer's weight is
//! [out, in], a convolution's [out, in, kh, kw], and the tensors of layer `i`
//! are `i.weight`, `i.bias`, `i.running_mean`, `i.running_var`.

use std::sync::Arc;

use crate::autograd::{Graph, Unary};
use crate::backend::Device;
use crate::cpu;
use crate::gpu;
use crate::gpu::kernels as kern;
use crate::tensor::{Tensor, fmt_shape};
use crate::{MlError, Result, bail, rng};

pub mod rnn;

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
    /// Learned positions added to a sequence: [N, T, C] + `w`[0..T]; `w` [context, C].
    PosEmbedding { w: usize },
    /// Causal multi-head self-attention over [N, T, C].
    SelfAttention(Attention),
    /// A GPT-2 (pre-norm) Transformer block over [N, T, C].
    TransformerBlock(Block),
    /// Scores over a vocabulary from the weight of an embedding layer of the same
    /// model (tied weights, as in GPT-2): [.., C] -> [.., count]. It owns no tensor.
    TiedHead { w: usize },
    /// RNN, LSTM or GRU over [N, T, F] (PyTorch's, batch first); see [rnn].
    Recurrent(rnn::Rnn),
    /// [N, T, F] -> [N, F]: the last time step.
    LastStep,
    /// A loaded decoder-only language model (Llama and its relatives): token
    /// numbers (N, T) in, scores (N, T, vocab) out. Its weights live in the
    /// decoder, not in the graph, and it is never trained.
    Decoder(Arc<crate::llm::Decoder>),
    /// A loaded encoder-decoder language model (T5): it answers an input
    /// through generation (the input goes to the encoder, the answer comes
    /// from the decoder), runs on the CPU and is never trained.
    Seq2Seq(Arc<crate::llm::t5::T5>),
}

/// Causal multi-head self-attention, GPT-2's `attn`: one product makes the
/// queries, keys and values (`c_attn`), one mixes the heads (`c_proj`).
/// Weights are [in, out], the layout of GPT-2's `Conv1D`, so GPT-2 files load
/// as they are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attention {
    pub qkv_w: usize,
    pub qkv_b: usize,
    pub proj_w: usize,
    pub proj_b: usize,
    pub heads: usize,
    /// On the attention weights and the output, while training.
    pub dropout: f32,
}

/// A pre-norm Transformer block as GPT-2 has it:
/// `x + attn(ln_1(x))`, then `x + mlp(ln_2(x))` with `mlp` = c_fc, GELU, c_proj
/// (4 times the width inside). Weights [in, out] like [`Attention`]'s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub ln1: (usize, usize),
    pub attn: Attention,
    pub ln2: (usize, usize),
    pub fc_w: usize,
    pub fc_b: usize,
    pub proj_w: usize,
    pub proj_b: usize,
    pub eps: f32,
}

impl Attention {
    fn tensors(&self, prefix: Prefix) -> Vec<(&'static str, usize, bool)> {
        let names = match prefix {
            Prefix::None => ["c_attn.weight", "c_attn.bias", "c_proj.weight", "c_proj.bias"],
            Prefix::Attn => ["attn.c_attn.weight", "attn.c_attn.bias", "attn.c_proj.weight", "attn.c_proj.bias"],
        };
        vec![(names[0], self.qkv_w, true), (names[1], self.qkv_b, true), (names[2], self.proj_w, true), (names[3], self.proj_b, true)]
    }
}

#[derive(Clone, Copy)]
enum Prefix {
    None,
    Attn,
}

impl Block {
    /// The block's tensors with GPT-2's names (`h.{i}.` left out).
    pub fn tensors(&self) -> Vec<(&'static str, usize, bool)> {
        let mut v = vec![("ln_1.weight", self.ln1.0, true), ("ln_1.bias", self.ln1.1, true)];
        v.extend(self.attn.tensors(Prefix::Attn));
        v.extend([
            ("ln_2.weight", self.ln2.0, true),
            ("ln_2.bias", self.ln2.1, true),
            ("mlp.c_fc.weight", self.fc_w, true),
            ("mlp.c_fc.bias", self.fc_b, true),
            ("mlp.c_proj.weight", self.proj_w, true),
            ("mlp.c_proj.bias", self.proj_b, true),
        ]);
        v
    }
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
            Layer::PosEmbedding { .. } => "PosEmbedding".into(),
            Layer::SelfAttention(_) => "SelfAttention".into(),
            Layer::TransformerBlock(_) => "Transformer".into(),
            Layer::TiedHead { .. } => "TiedHead".into(),
            Layer::Recurrent(r) => r.name().into(),
            Layer::LastStep => "LastStep".into(),
            Layer::Decoder(d) => d.name(),
            Layer::Seq2Seq(_) => "T5".into(),
        }
    }

    /// Named tensors: (suffix, slot, trainable).
    fn tensors(&self) -> Vec<(&'static str, usize, bool)> {
        match *self {
            Layer::Recurrent(ref r) => r.tensors(),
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
            Layer::Embedding { w } | Layer::PosEmbedding { w } => vec![("weight", w, true)],
            Layer::SelfAttention(a) => a.tensors(Prefix::None),
            Layer::TransformerBlock(b) => b.tensors(),
            // the embedding layer it shares the weight with saves and trains it
            Layer::TiedHead { .. } => vec![],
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

/// GPT-2's initialization: normal values with standard deviation `std`.
pub fn normal_init(shape: &[usize], std: f32) -> Tensor {
    Tensor::randn(shape).mul_scalar(std)
}

/// Learned positions for sequences of up to `context` steps.
pub fn pos_embedding(g: &mut Graph, context: usize, dim: usize) -> Result<Layer> {
    if context == 0 || dim == 0 {
        bail!("position embeddings need a context and a size of at least 1");
    }
    Ok(Layer::PosEmbedding { w: param(g, normal_init(&[context, dim], 0.02), true) })
}

/// Causal self-attention of `heads` heads over `dim` features (GPT-2's
/// initialization; `proj_std` is the spread of the output weights, which GPT-2
/// shrinks in deep stacks).
pub fn attention(g: &mut Graph, dim: usize, heads: usize, dropout: f32, proj_std: f32) -> Result<Attention> {
    if dim == 0 || heads == 0 || !dim.is_multiple_of(heads) {
        bail!("attention over {dim} features needs a number of heads that divides it, got {heads}");
    }
    Ok(Attention {
        qkv_w: param(g, normal_init(&[dim, 3 * dim], 0.02), true),
        qkv_b: param(g, Tensor::zeros(&[3 * dim]), true),
        proj_w: param(g, normal_init(&[dim, dim], proj_std), true),
        proj_b: param(g, Tensor::zeros(&[dim]), true),
        heads,
        dropout,
    })
}

/// A GPT-2 Transformer block; `depth` (the number of blocks in the model) sets
/// the spread of the output weights to 0.02 / sqrt(2 * depth), as GPT-2 does.
pub fn transformer_block(g: &mut Graph, dim: usize, heads: usize, dropout: f32, depth: usize) -> Result<Block> {
    let proj_std = 0.02 / ((2 * depth.max(1)) as f32).sqrt();
    let attn = attention(g, dim, heads, dropout, proj_std)?;
    Ok(Block {
        ln1: (param(g, Tensor::ones(&[dim]), true), param(g, Tensor::zeros(&[dim]), true)),
        attn,
        ln2: (param(g, Tensor::ones(&[dim]), true), param(g, Tensor::zeros(&[dim]), true)),
        fc_w: param(g, normal_init(&[dim, 4 * dim], 0.02), true),
        fc_b: param(g, Tensor::zeros(&[4 * dim]), true),
        proj_w: param(g, normal_init(&[4 * dim, dim], proj_std), true),
        proj_b: param(g, Tensor::zeros(&[dim]), true),
        eps: 1e-5,
    })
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

    /// Number of trainable values, and the weights of any loaded decoder.
    pub fn param_count(&self, g: &Graph) -> usize {
        self.params().iter().map(|(_, id)| g.value(*id).map_or(0, Tensor::numel)).sum::<usize>() + self.decoder_params()
    }

    fn decoder_params(&self) -> usize {
        self.layers.iter().map(|l| match l { Layer::Decoder(d) => d.params(), Layer::Seq2Seq(t) => t.params(), _ => 0 }).sum()
    }

    /// An error when the model holds a loaded decoder, whose weights are not
    /// in the graph and have no gradients: an optimizer would train nothing.
    pub fn check_trainable(&self) -> Result<()> {
        if self.layers.iter().any(|l| matches!(l, Layer::Decoder(_) | Layer::Seq2Seq(_))) {
            bail!("a loaded decoder model cannot be trained");
        }
        Ok(())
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
            let mut n: usize = ts.iter().filter(|t| t.2).map(|t| g.value(t.1).map_or(0, Tensor::numel)).sum();
            match l {
                Layer::Decoder(d) => n = d.params(),
                Layer::Seq2Seq(t) => n = t.params(),
                _ => {}
            }
            total += n;
            s.push_str(&format!("{:<4} {:<14} {:<28} {:>10}\n", i, l.name(), shapes.join(" "), n));
        }
        s.push_str(&"-".repeat(59));
        s.push_str(&format!("\nTrainable params: {total}\n"));
        s
    }

    /// Moves every tensor of the model (weights, running statistics and any
    /// gradients) to `d`, like PyTorch's `model.to(device)`. Without a GPU,
    /// `Gpu` leaves them on the CPU. A loaded decoder moves its own weights.
    pub fn to(&self, g: &mut Graph, d: Device) -> Result<()> {
        for l in &self.layers {
            match l {
                Layer::Decoder(dec) => dec.to_device(d)?,
                Layer::Seq2Seq(_) if d == Device::Gpu && crate::gpu::available() => bail!("T5 models run on the CPU only for now"),
                _ => {}
            }
        }
        for (_, id, _) in self.state() {
            let v = g.value(id)?.to_device(d);
            g.set_value(id, v)?;
            if let Some(gr) = g.grad(id)?.map(|t| t.to_device(d)) {
                g.set_grad(id, Some(gr))?;
            }
        }
        Ok(())
    }

    /// Where the model's weights live (the CPU for a model without any).
    pub fn device(&self, g: &Graph) -> Device {
        if self.layers.iter().any(|l| matches!(l, Layer::Decoder(d) if d.on_gpu())) {
            return Device::Gpu;
        }
        self.state().first().and_then(|s| g.value(s.1).ok()).map_or(Device::Cpu, Tensor::device)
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
            let d = cur.device();
            g.set_value(id, t.to_device(d))?;
        }
        Ok(())
    }
}

fn layer_forward(g: &mut Graph, l: &Layer, x: usize, training: bool) -> Result<usize> {
    match *l {
        Layer::Recurrent(ref r) => rnn::forward(g, r, x, training),
        Layer::LastStep => rnn::last_step(g, x),
        Layer::Decoder(ref d) => {
            let y = d.logits(g.value(x)?)?;
            Ok(g.leaf(y, false))
        }
        Layer::Seq2Seq(_) => bail!("a T5 model answers an input through generation (LLM_Generate$ or a bot), not a forward pass"),
        Layer::Linear { w, b } => g.linear(x, w, b, true),
        Layer::Conv2d { w, b, stride, pad } => g.conv2d_bias(x, w, b, stride, pad),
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
        Layer::Dropout(p) => dropout(g, x, p, training),
        Layer::BatchNorm { gamma, beta, mean, var, momentum, eps } => batch_norm_forward(g, x, [gamma, beta, mean, var], momentum, eps, training),
        Layer::LayerNorm { gamma, beta, eps } => layer_norm_forward(g, x, gamma, beta, eps),
        Layer::PosEmbedding { w } => {
            let s = g.value(x)?.shape().to_vec();
            let ctx = g.value(w)?.shape()[0];
            if s.len() < 2 {
                bail!("position embeddings need (N, T, C), got {}", fmt_shape(&s));
            }
            let t = s[s.len() - 2];
            if t > ctx {
                bail!("a sequence of {t} steps is longer than the {ctx} positions the model has");
            }
            let pos = g.slice(w, 0, 0, t as isize, 1)?;
            g.add(x, pos)
        }
        Layer::SelfAttention(a) => attention_forward(g, &a, x, training),
        Layer::TransformerBlock(b) => block_forward(g, &b, x, training),
        Layer::TiedHead { w } => g.matmul_bt(x, w),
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

/// Inverted dropout: while training, a fraction `p` of the values become 0 and
/// the rest are scaled up so the expected sum stays.
fn dropout(g: &mut Graph, x: usize, p: f32, training: bool) -> Result<usize> {
    if !training || p <= 0.0 {
        return Ok(x);
    }
    let shape = g.value(x)?.shape().to_vec();
    if p >= 1.0 {
        return g.mask(x, Tensor::zeros(&shape));
    }
    let mask = Tensor::dropout_mask(&shape, p, g.value(x)?.is_gpu());
    g.mask(x, mask)
}

/// Normalizes the last axis, then scales and shifts it.
pub fn layer_norm_forward(g: &mut Graph, x: usize, gamma: usize, beta: usize, eps: f32) -> Result<usize> {
    g.layer_norm(x, gamma, beta, eps)
}

/// `x w + b` with `w` [in, out] (GPT-2's Conv1D).
fn conv1d(g: &mut Graph, x: usize, w: usize, b: usize) -> Result<usize> {
    g.linear(x, w, Some(b), false)
}

/// Causal multi-head self-attention: [N, T, C] -> [N, T, C].
pub fn attention_forward(g: &mut Graph, a: &Attention, x: usize, training: bool) -> Result<usize> {
    let s = g.value(x)?.shape().to_vec();
    let &[n, t, c] = s.as_slice() else { bail!("attention needs (N, T, C), got {}", fmt_shape(&s)) };
    let h = a.heads;
    if h == 0 || !c.is_multiple_of(h) {
        bail!("{h} heads do not divide {c} features");
    }
    let d = c / h;
    let (n, t, h, d) = (n as isize, t as isize, h as isize, d as isize);
    let qkv = conv1d(g, x, a.qkv_w, a.qkv_b)?; // [N, T, 3C]
    // without dropout on the weights, the GPU reads the heads in place
    if (a.dropout <= 0.0 || !training)
        && let Some(y) = g.causal_attention(qkv, h as usize)?
    {
        let y = conv1d(g, y, a.proj_w, a.proj_b)?;
        return dropout(g, y, a.dropout, training);
    }
    let r = g.reshape(qkv, &[n, t, 3, h, d])?;
    let p = g.permute(r, &[2, 0, 3, 1, 4])?; // [3, N, H, T, D]
    let mut qkv3 = [0usize; 3];
    for (i, part) in qkv3.iter_mut().enumerate() {
        let one = g.select(p, 0, &[i])?;
        *part = g.reshape(one, &[n, h, t, d])?;
    }
    let [q, k, v] = qkv3;
    let att = g.matmul_bt(q, k)?; // [N, H, T, T]
    let att = g.scaled_causal_softmax(att, 1.0 / (d as f32).sqrt())?;
    let att = dropout(g, att, a.dropout, training)?;
    let y = g.matmul(att, v)?; // [N, H, T, D]
    let y = g.permute(y, &[0, 2, 1, 3])?; // [N, T, H, D]
    let y = g.reshape(y, &[n, t, h * d])?;
    let y = conv1d(g, y, a.proj_w, a.proj_b)?;
    dropout(g, y, a.dropout, training)
}

/// GPT-2's block: `x + attn(ln_1(x))`, then `x + mlp(ln_2(x))`.
pub fn block_forward(g: &mut Graph, b: &Block, x: usize, training: bool) -> Result<usize> {
    let h = layer_norm_forward(g, x, b.ln1.0, b.ln1.1, b.eps)?;
    let a = attention_forward(g, &b.attn, h, training)?;
    let x = g.add(x, a)?;
    let h = layer_norm_forward(g, x, b.ln2.0, b.ln2.1, b.eps)?;
    let f = conv1d(g, h, b.fc_w, b.fc_b)?;
    let f = g.unary(f, Unary::Gelu)?;
    let f = conv1d(g, f, b.proj_w, b.proj_b)?;
    let f = dropout(g, f, b.attn.dropout, training)?;
    g.add(x, f)
}

pub(crate) fn batch_norm_forward(g: &mut Graph, x: usize, p: [usize; 4], momentum: f32, eps: f32, training: bool) -> Result<usize> {
    let [gamma, beta, rmean, rvar] = p;
    if training && let Some(y) = g.batch_norm_train_gpu(x, gamma, beta, rmean, rvar, momentum, eps)? {
        return Ok(y);
    }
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

/// Adam's state packed so one kernel updates every parameter: the weights live
/// in the arena `w` (each parameter's value is a view of its slot), the
/// moments in `m` and `v` with the same layout, and `g` takes the gradients
/// each step. Slots start at multiples of [`gpu::VIEW_ALIGN`] bytes.
#[derive(Clone)]
struct Packed {
    w: Arc<gpu::Buf>,
    g: Arc<gpu::Buf>,
    m: Arc<gpu::Buf>,
    v: Arc<gpu::Buf>,
    slots: Vec<Slot>,
    total: usize,
}

#[derive(Clone)]
struct Slot {
    /// First value in the arenas.
    at: usize,
    shape: Vec<usize>,
    /// The parameter's value while it is packed.
    view: Arc<gpu::Buf>,
}

impl std::fmt::Debug for Packed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Packed({} parameters, {} values)", self.slots.len(), self.total)
    }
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
    /// Adam's state when every parameter lives on the GPU (see [`Packed`]).
    packed: Option<Packed>,
}

impl Optimizer {
    pub fn new(params: Vec<usize>, kind: OptKind, lr: f32, weight_decay: f32) -> Optimizer {
        let n = params.len();
        Optimizer { params, lr, weight_decay, kind, m: vec![None; n], v: vec![None; n], t: 0, packed: None }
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
        if self.step_packed(g)? {
            return Ok(());
        }
        // the CPU parameters are taken out of the graph and updated together,
        // in place when nothing else holds their storage
        let mut taken: Vec<(usize, Tensor, Tensor)> = Vec::new();
        let found = self.take_cpu_params(g, &mut taken);
        if found.is_ok() {
            self.step_cpu(&mut taken);
        }
        for (k, w, _) in taken {
            g.set_value(self.params[k], w)?;
        }
        found
    }

    /// Runs the GPU updates and moves each CPU parameter that has a gradient
    /// into `taken` as (index, weight, gradient).
    fn take_cpu_params(&mut self, g: &mut Graph, taken: &mut Vec<(usize, Tensor, Tensor)>) -> Result<()> {
        for k in 0..self.params.len() {
            let id = self.params[k];
            let Some(grad) = g.grad(id)?.cloned() else { continue };
            if let Some(new_w) = self.step_gpu(k, g.value(id)?, &grad) {
                g.set_value(id, new_w)?;
                continue;
            }
            if grad.shape() != g.value(id)?.shape() {
                bail!("the gradient {} of a parameter {} has another shape", fmt_shape(grad.shape()), fmt_shape(g.value(id)?.shape()));
            }
            let w = std::mem::replace(g.value_mut(id)?, Tensor::from_vec(Vec::new()));
            taken.push((k, w, grad));
        }
        Ok(())
    }

    /// The update of the CPU parameters: one fused pass per value, spread over
    /// the cores across and within the tensors.
    fn step_cpu(&mut self, taken: &mut [(usize, Tensor, Tensor)]) {
        let decoupled = matches!(self.kind, OptKind::Adam { decoupled: true, .. });
        let wd = if decoupled { 0.0 } else { self.weight_decay };
        let lr = self.lr;
        let (rule, uses_m, uses_v) = match self.kind {
            OptKind::Sgd { momentum, nesterov } => (cpu::OptRule::Sgd { lr, momentum, nesterov }, momentum != 0.0, false),
            OptKind::Adam { beta1, beta2, eps, decoupled } => {
                let decay = if decoupled && self.weight_decay != 0.0 { 1.0 - lr * self.weight_decay } else { 1.0 };
                let (bc1, bc2) = (1.0 - beta1.powi(self.t), 1.0 - beta2.powi(self.t));
                (cpu::OptRule::Adam { lr, beta1, beta2, eps, bc1, bc2, decay }, true, true)
            }
            OptKind::RmsProp { alpha, eps } => (cpu::OptRule::RmsProp { lr, alpha, eps }, false, true),
        };
        // state starts at zero, which gives the same first step as starting from the gradient
        let state = |slot: &mut Option<Tensor>, used: bool, shape: &[usize]| -> Option<Tensor> {
            used.then(|| match slot.take() {
                Some(t) if t.shape() == shape => t.to_device(Device::Cpu),
                _ => Tensor::zeros(shape),
            })
        };
        let mut states: Vec<(Option<Tensor>, Option<Tensor>)> = taken
            .iter()
            .map(|(k, w, _)| (state(&mut self.m[*k], uses_m, w.shape()), state(&mut self.v[*k], uses_v, w.shape())))
            .collect();
        let slices = taken
            .iter_mut()
            .zip(states.iter_mut())
            .map(|((_, w, grad), (m, v))| cpu::OptSlices {
                w: w.data_mut(),
                g: grad.data(),
                m: m.as_mut().map_or(&mut [][..], Tensor::data_mut),
                v: v.as_mut().map_or(&mut [][..], Tensor::data_mut),
            })
            .collect();
        cpu::optimize(rule, wd, slices);
        for ((k, ..), (m, v)) in taken.iter().zip(states) {
            if m.is_some() {
                self.m[*k] = m;
            }
            if v.is_some() {
                self.v[*k] = v;
            }
        }
    }

    /// The update of parameter `k` as one fused kernel, when the weight lives
    /// on the GPU: the new weight (the state is updated here); `None` otherwise.
    fn step_gpu(&mut self, k: usize, w: &Tensor, grad: &Tensor) -> Option<Tensor> {
        if !w.is_gpu() || !Tensor::gpu_ok(&[w, grad]) || w.shape() != grad.shape() {
            return None;
        }
        let (n, shape) = (w.numel(), w.shape().to_vec());
        let zeros = || Tensor::full_on(&shape, 0.0, true);
        let on = |t: Option<Tensor>| t.map_or_else(zeros, |t| if t.is_gpu() { t } else { t.to_device(Device::Gpu) });
        let (lr, wd) = (self.lr, self.weight_decay);
        let out = |b| Tensor::from_buf(&shape, b);
        Some(match self.kind {
            OptKind::Sgd { momentum, nesterov } if momentum != 0.0 => {
                let m = on(self.m[k].take());
                let (wo, mo) = kern::sgd_momentum(w.buf(), grad.buf(), m.buf(), n, lr, wd, momentum, nesterov);
                self.m[k] = Some(out(mo));
                out(wo)
            }
            OptKind::Sgd { .. } => out(kern::sgd(w.buf(), grad.buf(), n, lr, wd)),
            OptKind::Adam { beta1, beta2, eps, decoupled } => {
                let (m, v) = (on(self.m[k].take()), on(self.v[k].take()));
                let hp = [lr, wd, beta1, beta2, eps, 1.0 - beta1.powi(self.t), 1.0 - beta2.powi(self.t)];
                let (wo, mo, vo) = kern::adam(w.buf(), grad.buf(), m.buf(), v.buf(), n, hp, decoupled);
                self.m[k] = Some(out(mo));
                self.v[k] = Some(out(vo));
                out(wo)
            }
            OptKind::RmsProp { alpha, eps } => {
                let v = on(self.v[k].take());
                let (wo, vo) = kern::rmsprop(w.buf(), grad.buf(), v.buf(), n, lr, wd, alpha, eps);
                self.v[k] = Some(out(vo));
                out(wo)
            }
        })
    }

    /// Adam on the GPU for every parameter at once: one kernel per step over
    /// the packed weights, gradients and moments, instead of one per
    /// parameter. The first step (and any step after the parameters were
    /// replaced) packs the weights into one arena and gives each parameter a
    /// view of its part, so the kernel updates them in place, as PyTorch's
    /// optimizers do: a tensor that shares a parameter's storage (a detached
    /// copy) sees the new values too. `false` (nothing done) when some
    /// parameter is not on the GPU, has no gradient or appears twice; the
    /// state then goes back to one tensor per parameter.
    fn step_packed(&mut self, g: &mut Graph) -> Result<bool> {
        let OptKind::Adam { beta1, beta2, eps, decoupled } = self.kind else { return Ok(false) };
        let mut ok = !self.params.is_empty();
        let mut seen = std::collections::HashSet::new();
        for &id in &self.params {
            let (w, gr) = (g.value(id)?, g.grad(id)?);
            ok &= seen.insert(id) && w.is_gpu() && gr.is_some_and(|gr| gr.shape() == w.shape() && Tensor::gpu_ok(&[w, gr]));
        }
        let total = self.params.iter().map(|&id| g.value(id).map_or(0, |w| w.numel().next_multiple_of(gpu::VIEW_ALIGN / 4))).sum::<usize>();
        if !ok || total > gpu::max_elems() {
            self.unpack();
            return Ok(false);
        }
        let current = self.packed.as_ref().is_some_and(|p| {
            p.slots.len() == self.params.len()
                && self.params.iter().zip(&p.slots).all(|(&id, s)| g.value(id).is_ok_and(|w| w.shape() == s.shape.as_slice() && w.is_view_of(&s.view)))
        });
        if !current {
            self.unpack();
            self.pack(g, total)?;
        }
        let p = self.packed.as_ref().expect("packed above");
        for (&id, s) in self.params.iter().zip(&p.slots) {
            let gr = g.grad(id)?.expect("checked above");
            gpu::copy_buf(gr.buf(), 0, &p.g, s.at, s.view.len());
        }
        let hp = [self.lr, self.weight_decay, beta1, beta2, eps, 1.0 - beta1.powi(self.t), 1.0 - beta2.powi(self.t)];
        kern::adam_flat(&p.w, &p.g, &p.m, &p.v, p.total, hp, decoupled);
        // fresh tensors over the same views: a host copy read before the step is stale now
        for (&id, s) in self.params.iter().zip(&p.slots) {
            g.set_value(id, Tensor::from_buf(&s.shape, s.view.clone()))?;
        }
        Ok(true)
    }

    /// Packs the parameters (all on the GPU) and their moments (zero, or the
    /// per-parameter state so far) into arenas of `total` values.
    fn pack(&mut self, g: &mut Graph, total: usize) -> Result<()> {
        let w = gpu::alloc_buf(total);
        let (m, v) = (kern::fill(total, 0.0), kern::fill(total, 0.0));
        let mut slots = Vec::with_capacity(self.params.len());
        let mut at = 0;
        for k in 0..self.params.len() {
            let id = self.params[k];
            let value = g.value(id)?;
            let (n, shape) = (value.numel(), value.shape().to_vec());
            gpu::copy_buf(value.buf(), 0, &w, at, n);
            for (state, arena) in [(self.m[k].take(), &m), (self.v[k].take(), &v)] {
                if let Some(s) = state.filter(|s| s.numel() == n) {
                    gpu::copy_buf(s.to_device(Device::Gpu).buf(), 0, arena, at, n);
                }
            }
            let view = gpu::view_buf(&w, at, n);
            g.set_value(id, Tensor::from_buf(&shape, view.clone()))?;
            slots.push(Slot { at, shape, view });
            at += n.next_multiple_of(gpu::VIEW_ALIGN / 4);
        }
        self.packed = Some(Packed { g: gpu::alloc_buf(total), w, m, v, slots, total });
        Ok(())
    }

    /// Back to one state tensor per parameter (copies of the packed moments).
    /// The parameters keep their views, which stay valid on their own.
    fn unpack(&mut self) {
        let Some(p) = self.packed.take() else { return };
        for (k, s) in p.slots.iter().enumerate() {
            let n = s.view.len();
            for (arena, state) in [(&p.m, &mut self.m[k]), (&p.v, &mut self.v[k])] {
                let b = gpu::alloc_buf(n);
                gpu::copy_buf(arena, s.at, &b, 0, n);
                *state = Some(Tensor::from_buf(&s.shape, b));
            }
        }
    }

    /// Moves the optimizer's state (momentum, moments) to `d`.
    pub fn to(&mut self, d: Device) {
        self.unpack();
        for s in self.m.iter_mut().chain(self.v.iter_mut()).flatten() {
            *s = s.to_device(d);
        }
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
    clip_grad_norm_t(g, params, max)?.item()
}

/// [`clip_grad_norm`] with the length as a one-value tensor: when the
/// gradients live on the GPU everything stays there and nothing waits for it.
pub fn clip_grad_norm_t(g: &mut Graph, params: &[usize], max: f32) -> Result<Tensor> {
    let mut on_gpu = false;
    for &id in params {
        on_gpu |= g.grad(id)?.is_some_and(Tensor::is_gpu);
    }
    if on_gpu {
        let mut total: Option<Tensor> = None;
        for &id in params {
            if let Some(gr) = g.grad(id)? {
                let s = gr.sum_all_scaled(kern::SUM_SQUARES, 1.0);
                total = Some(match total {
                    Some(t) => t.add(&s)?,
                    None => s,
                });
            }
        }
        let Some(total) = total else { return Ok(Tensor::scalar(0.0)) };
        let coef = total.clip_coef(max);
        for &id in params {
            if let Some(gr) = g.grad(id)?.cloned() {
                g.set_grad(id, Some(gr.mul(&coef)?))?;
            }
        }
        return Ok(total.unary(Unary::Sqrt));
    }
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
    Ok(Tensor::scalar(norm))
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
    let dev = model.device(g);
    // On the GPU the losses are summed there and read once at the end, so the
    // steps run back to back instead of waiting for each other.
    let mut total = 0.0f64;
    let mut total_dev: Option<Tensor> = None;
    let was = g.set_grad_enabled(true);
    let result = (|| -> Result<()> {
        for idx in order.chunks(batch) {
            let mark = g.mark();
            let step = (|| -> Result<Tensor> {
                let xb = g.leaf_placed(x.index_select(0, idx)?.into_device(dev), false);
                let yb = y.index_select(0, idx)?;
                let out = model.forward_mode(g, xb, true)?;
                let l = loss.apply(g, out, &yb)?;
                let lt = g.value(l)?.clone();
                if !lt.is_gpu() {
                    let lv = lt.item()?;
                    if !lv.is_finite() {
                        bail!("the loss became {lv}; try a smaller learning rate or scale the inputs");
                    }
                }
                g.backward(l)?;
                opt.step(g)?;
                opt.zero_grad(g)?;
                Ok(lt)
            })();
            g.collect(mark);
            let lt = step?;
            let w = idx.len() as f32;
            if lt.is_gpu() {
                let part = lt.mul_scalar(w);
                total_dev = Some(match total_dev.take() {
                    Some(t) => t.add(&part)?,
                    None => part,
                });
            } else {
                total += lt.item()? as f64 * w as f64;
            }
        }
        Ok(())
    })();
    g.set_grad_enabled(was);
    result?;
    if let Some(t) = total_dev {
        total += t.item()? as f64;
        if !total.is_finite() {
            bail!("the loss became {total}; try a smaller learning rate or scale the inputs");
        }
    }
    Ok((total / n as f64) as f32)
}

/// The model's outputs for every row of `x`, computed in batches without recording.
pub fn predict(g: &mut Graph, model: &Model, x: &Tensor, batch: usize) -> Result<Tensor> {
    let n = x.shape().first().copied().unwrap_or(0);
    let dev = model.device(g);
    let was = g.set_grad_enabled(false);
    let result = (|| -> Result<Tensor> {
        let mut parts = Vec::new();
        let idx: Vec<usize> = (0..n).collect();
        for chunk in idx.chunks(batch.max(1)) {
            let mark = g.mark();
            let xb = g.leaf_placed(x.index_select(0, chunk)?.into_device(dev), false);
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
    if pred.is_gpu() && Tensor::gpu_ok(&[pred, y]) {
        // the rows are picked and counted on the GPU: one value comes back
        let (rows, c) = if pred.ndim() == 2 && pred.shape()[1] > 1 { (pred.shape()[0], pred.shape()[1]) } else { (pred.numel(), 1) };
        if rows != y.numel() {
            bail!("{rows} predictions for {} targets", y.numel());
        }
        let hits = Tensor::from_buf(&[], kern::count_hits(pred.buf(), y.buf(), rows, c)).item()?;
        return Ok(hits / rows.max(1) as f32);
    }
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
    use crate::tensor::numel;

    /// The optimizers written one value at a time, state starting from the
    /// first gradient: what the fused, threaded update must reproduce.
    #[allow(clippy::too_many_arguments)]
    fn reference_step(kind: OptKind, lr: f32, wd: f32, t: i32, w: &mut [f32], g: &[f32], m: &mut Option<Vec<f32>>, v: &mut Option<Vec<f32>>) {
        let decoupled = matches!(kind, OptKind::Adam { decoupled: true, .. });
        let g: Vec<f32> = g.iter().zip(w.iter()).map(|(&g, &w)| if wd != 0.0 && !decoupled { g + w * wd } else { g }).collect();
        match kind {
            OptKind::Sgd { momentum, nesterov } => {
                let step: Vec<f32> = if momentum != 0.0 {
                    let buf: Vec<f32> = match m.take() {
                        Some(b) => b.iter().zip(&g).map(|(&b, &g)| b * momentum + g).collect(),
                        None => g.clone(),
                    };
                    let s = if nesterov { g.iter().zip(&buf).map(|(&g, &b)| g + b * momentum).collect() } else { buf.clone() };
                    *m = Some(buf);
                    s
                } else {
                    g
                };
                for (w, s) in w.iter_mut().zip(step) {
                    *w += s * -lr;
                }
            }
            OptKind::Adam { beta1, beta2, eps, decoupled } => {
                if decoupled && wd != 0.0 {
                    w.iter_mut().for_each(|w| *w *= 1.0 - lr * wd);
                }
                let nm: Vec<f32> = match m.take() {
                    Some(m) => m.iter().zip(&g).map(|(&m, &g)| m * beta1 + g * (1.0 - beta1)).collect(),
                    None => g.iter().map(|&g| g * (1.0 - beta1)).collect(),
                };
                let nv: Vec<f32> = match v.take() {
                    Some(v) => v.iter().zip(&g).map(|(&v, &g)| v * beta2 + g * g * (1.0 - beta2)).collect(),
                    None => g.iter().map(|&g| g * g * (1.0 - beta2)).collect(),
                };
                let (bc1, bc2) = (1.0 - beta1.powi(t), 1.0 - beta2.powi(t));
                for ((w, &mv), &vv) in w.iter_mut().zip(&nm).zip(&nv) {
                    *w -= lr * (mv / bc1) / ((vv / bc2).sqrt() + eps);
                }
                (*m, *v) = (Some(nm), Some(nv));
            }
            OptKind::RmsProp { alpha, eps } => {
                let nv: Vec<f32> = match v.take() {
                    Some(v) => v.iter().zip(&g).map(|(&v, &g)| v * alpha + g * g * (1.0 - alpha)).collect(),
                    None => g.iter().map(|&g| g * g * (1.0 - alpha)).collect(),
                };
                for ((w, &g), &vv) in w.iter_mut().zip(&g).zip(&nv) {
                    *w -= lr * g / (vv.sqrt() + eps);
                }
                *v = Some(nv);
            }
        }
    }

    #[test]
    fn fused_cpu_optimizers_match_the_reference() {
        rng::seed(21);
        // one tensor large enough to be split over threads, a few small ones
        let shapes: [&[usize]; 4] = [&[300, 700], &[7], &[33, 5], &[1]];
        let kinds = [
            OptKind::Sgd { momentum: 0.0, nesterov: false },
            OptKind::Sgd { momentum: 0.9, nesterov: false },
            OptKind::Sgd { momentum: 0.9, nesterov: true },
            OptKind::Adam { beta1: 0.9, beta2: 0.999, eps: 1e-8, decoupled: false },
            OptKind::Adam { beta1: 0.9, beta2: 0.95, eps: 1e-8, decoupled: true },
            OptKind::RmsProp { alpha: 0.99, eps: 1e-8 },
        ];
        for kind in kinds {
            for wd in [0.0, 0.01] {
                let mut g = Graph::new();
                let ids: Vec<usize> = shapes.iter().map(|s| g.leaf_placed(Tensor::randn(s), true)).collect();
                let mut want: Vec<Vec<f32>> = ids.iter().map(|&i| g.value(i).unwrap().data().to_vec()).collect();
                let mut state = vec![(None, None); ids.len()];
                let mut opt = Optimizer::new(ids.clone(), kind, 1e-2, wd);
                for t in 1..=4 {
                    for (k, &i) in ids.iter().enumerate() {
                        // the last parameter gets no gradient in the second step
                        if k == 3 && t == 2 {
                            g.set_grad(i, None).unwrap();
                            continue;
                        }
                        let gr = Tensor::randn(shapes[k]);
                        let (m, v) = &mut state[k];
                        reference_step(kind, 1e-2, wd, t, &mut want[k], gr.data(), m, v);
                        g.set_grad(i, Some(gr)).unwrap();
                    }
                    opt.step(&mut g).unwrap();
                    for (k, &i) in ids.iter().enumerate() {
                        let got = g.value(i).unwrap().data();
                        assert_eq!(got.len(), want[k].len());
                        for (j, (a, b)) in got.iter().zip(&want[k]).enumerate() {
                            assert!(a == b, "{kind:?} wd {wd} step {t} tensor {k} value {j}: {a} vs {b}");
                        }
                    }
                }
            }
        }
    }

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

    /// Compares backward's gradient of `loss` with central differences, for every
    /// value of every tensor in `ids` (weights or an input that requires a gradient).
    fn check_grads(g: &mut Graph, ids: &[usize], loss: impl Fn(&mut Graph) -> usize) {
        let mark = g.mark();
        let out = loss(g);
        g.backward(out).unwrap();
        let analytic: Vec<Tensor> = ids.iter().map(|&id| g.grad(id).unwrap().unwrap().clone()).collect();
        for &id in ids {
            g.set_grad(id, None).unwrap();
        }
        g.collect(mark);
        let eps = 1e-2f32;
        let eval = |g: &mut Graph, id: usize, i: usize, delta: f32| -> f64 {
            g.value_mut(id).unwrap().data_mut()[i] += delta;
            let mark = g.mark();
            let o = loss(g);
            let v = g.value(o).unwrap().item().unwrap() as f64;
            g.collect(mark);
            g.value_mut(id).unwrap().data_mut()[i] -= delta;
            v
        };
        for (k, &id) in ids.iter().enumerate() {
            for i in 0..g.value(id).unwrap().numel() {
                let num = ((eval(g, id, i, eps) - eval(g, id, i, -eps)) / (2.0 * eps as f64)) as f32;
                let a = analytic[k].data()[i];
                let tol = 2e-2 * (1.0 + num.abs().max(a.abs()));
                assert!((a - num).abs() <= tol, "tensor {k} value {i}: backward {a}, numeric {num}");
            }
        }
    }

    /// The sum of tanh of the layers' output: a loss that depends on every output value differently.
    fn tanh_sum(g: &mut Graph, m: &Model, x: usize) -> usize {
        let y = m.forward(g, x).unwrap();
        let t = g.unary(y, Unary::Tanh).unwrap();
        let shape = g.value(t).unwrap().shape().to_vec();
        let weights = Tensor::linspace(-1.0, 1.0, numel(&shape)).reshape_dims(&shape).unwrap();
        let w = g.leaf(weights, false);
        let p = g.mul(t, w).unwrap();
        g.sum(p).unwrap()
    }

    #[test]
    fn grads_of_causal_self_attention() {
        rng::seed(16);
        let mut g = Graph::new();
        let mut m = Model::new();
        let a = attention(&mut g, 8, 2, 0.0, 0.5).unwrap();
        // larger weights than GPT-2 starts with, so the attention is not almost uniform
        for (_, id, _) in a.tensors(Prefix::None) {
            let v = Tensor::randn(g.value(id).unwrap().shape()).mul_scalar(0.4);
            g.set_value(id, v).unwrap();
        }
        m.add(Layer::SelfAttention(a));
        let x = g.leaf(Tensor::randn(&[2, 3, 8]), true);
        g.set_keep(x, true).unwrap();
        let mut ids: Vec<usize> = m.params().into_iter().map(|p| p.1).collect();
        ids.push(x);
        check_grads(&mut g, &ids, |g| tanh_sum(g, &m, x));
    }

    #[test]
    fn attention_is_causal() {
        rng::seed(17);
        let mut g = Graph::new();
        let a = attention(&mut g, 8, 4, 0.0, 0.5).unwrap();
        let x = Tensor::randn(&[1, 5, 8]);
        let mut x2 = x.clone();
        // changing the last step must leave the outputs of the steps before it alone
        for v in &mut x2.data_mut()[4 * 8..] {
            *v += 1.0;
        }
        let i1 = g.leaf(x, false);
        let i2 = g.leaf(x2, false);
        let y1 = attention_forward(&mut g, &a, i1, false).unwrap();
        let y2 = attention_forward(&mut g, &a, i2, false).unwrap();
        let (v1, v2) = (g.value(y1).unwrap().data().to_vec(), g.value(y2).unwrap().data().to_vec());
        for i in 0..4 * 8 {
            assert!((v1[i] - v2[i]).abs() < 1e-6, "step {} saw the future", i / 8);
        }
        assert!(v1[4 * 8..].iter().zip(&v2[4 * 8..]).any(|(a, b)| (a - b).abs() > 1e-4));
    }

    #[test]
    fn grads_of_a_transformer_block_and_a_tiny_gpt() {
        rng::seed(18);
        let mut g = Graph::new();
        let mut m = Model::new();
        let b = transformer_block(&mut g, 8, 2, 0.0, 1).unwrap();
        for (name, id, _) in b.tensors() {
            let s = g.value(id).unwrap().shape().to_vec();
            let v = Tensor::randn(&s).mul_scalar(0.4);
            let v = if name.starts_with("ln_") && name.ends_with("weight") { v.add_scalar(1.0) } else { v };
            g.set_value(id, v).unwrap();
        }
        m.add(Layer::TransformerBlock(b));
        let x = g.leaf(Tensor::randn(&[2, 3, 8]), true);
        g.set_keep(x, true).unwrap();
        let mut ids: Vec<usize> = m.params().into_iter().map(|p| p.1).collect();
        ids.push(x);
        check_grads(&mut g, &ids, |g| tanh_sum(g, &m, x));

        // token ids -> embeddings + positions -> block -> layer norm -> tied scores -> cross entropy
        let mut gpt = Model::new();
        let wte = param(&mut g, Tensor::randn(&[7, 8]).mul_scalar(0.5), true);
        gpt.add(Layer::Embedding { w: wte });
        gpt.add(pos_embedding(&mut g, 4, 8).unwrap());
        gpt.add(Layer::TransformerBlock(transformer_block(&mut g, 8, 2, 0.0, 1).unwrap()));
        gpt.add(layer_norm(&mut g, 8));
        gpt.add(Layer::TiedHead { w: wte });
        let names: Vec<String> = gpt.state().into_iter().map(|s| s.0).collect();
        assert_eq!(names.iter().filter(|n| n.ends_with("weight") && n.starts_with("0.")).count(), 1, "the tied weight is listed once");
        assert!(names.contains(&"2.attn.c_attn.weight".to_string()));
        let ids_in = g.leaf(Tensor::parse("[[1, 2, 3, 4], [6, 5, 0, 0]]").unwrap(), false);
        g.set_keep(ids_in, true).unwrap();
        let target = Tensor::parse("[[2, 3, 4, 5], [5, 0, 0, 1]]").unwrap();
        let out = gpt.forward(&mut g, ids_in).unwrap();
        assert_eq!(g.value(out).unwrap().shape(), &[2, 4, 7]);
        let params: Vec<usize> = gpt.params().into_iter().map(|p| p.1).collect();
        check_grads(&mut g, &params, |g| {
            let y = gpt.forward(g, ids_in).unwrap();
            Loss::CrossEntropy.apply(g, y, &target).unwrap()
        });
    }
}
