//! Reverse-mode automatic differentiation, like PyTorch's autograd.
//!
//! Tensors live in a [`Graph`] and are named by a slot number. An operation on
//! tensors of which at least one requires a gradient records how it was made;
//! [`Graph::backward`] walks those records from a result (usually a loss) back
//! to the leaves and adds each leaf's gradient to its `grad`.
//!
//! A slot carries a generation number, so a record that names a tensor freed
//! (and its slot reused) since is caught instead of reading the wrong values.
//! [`Graph::mark`] and [`Graph::collect`] free in one go everything a training
//! step made, except the tensors marked to keep (weights, optimizer state).

use std::collections::{HashMap, HashSet};

use crate::backend::Device;
use crate::gpu::{self, gemm, kernels as k};
use crate::tensor::{Tensor, fmt_shape, numel, split_axis};
use crate::{MlError, Result, bail};

/// A recorded input: slot and the generation it had then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct In {
    id: usize,
    generation: u32,
}

/// Elementwise functions of one tensor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unary {
    Neg,
    Exp,
    Log,
    Sqrt,
    Abs,
    Tanh,
    Sigmoid,
    Relu,
    LeakyRelu(f32),
    Elu(f32),
    Gelu,
    Silu,
    Softplus,
    Sin,
    Cos,
    AddS(f32),
    MulS(f32),
    PowS(f32),
    Clip(f32, f32),
}

impl Unary {
    pub fn apply(self, x: f32) -> f32 {
        match self {
            Unary::Neg => -x,
            Unary::Exp => x.exp(),
            Unary::Log => x.ln(),
            Unary::Sqrt => x.sqrt(),
            Unary::Abs => x.abs(),
            Unary::Tanh => x.tanh(),
            Unary::Sigmoid => sigmoid(x),
            Unary::Relu => x.max(0.0),
            Unary::LeakyRelu(a) => {
                if x > 0.0 {
                    x
                } else {
                    a * x
                }
            }
            Unary::Elu(a) => {
                if x > 0.0 {
                    x
                } else {
                    a * (x.exp() - 1.0)
                }
            }
            Unary::Gelu => {
                let t = (GELU_C * (x + 0.044715 * x * x * x)).tanh();
                0.5 * x * (1.0 + t)
            }
            Unary::Silu => x * sigmoid(x),
            Unary::Softplus => softplus(x),
            Unary::Sin => x.sin(),
            Unary::Cos => x.cos(),
            Unary::AddS(s) => x + s,
            Unary::MulS(s) => x * s,
            Unary::PowS(p) => x.powf(p),
            Unary::Clip(lo, hi) => x.clamp(lo, hi),
        }
    }

    /// The GPU kernels' code for the function and its two parameters.
    pub fn code(self) -> (u32, f32, f32) {
        match self {
            Unary::Neg => (0, 0.0, 0.0),
            Unary::Exp => (1, 0.0, 0.0),
            Unary::Log => (2, 0.0, 0.0),
            Unary::Sqrt => (3, 0.0, 0.0),
            Unary::Abs => (4, 0.0, 0.0),
            Unary::Tanh => (5, 0.0, 0.0),
            Unary::Sigmoid => (6, 0.0, 0.0),
            Unary::Relu => (7, 0.0, 0.0),
            Unary::LeakyRelu(a) => (8, a, 0.0),
            Unary::Elu(a) => (9, a, 0.0),
            Unary::Gelu => (10, 0.0, 0.0),
            Unary::Silu => (11, 0.0, 0.0),
            Unary::Softplus => (12, 0.0, 0.0),
            Unary::Sin => (13, 0.0, 0.0),
            Unary::Cos => (14, 0.0, 0.0),
            Unary::AddS(s) => (15, s, 0.0),
            Unary::MulS(s) => (16, s, 0.0),
            Unary::PowS(p) => (17, p, 0.0),
            Unary::Clip(lo, hi) => (18, lo, hi),
        }
    }

    /// d(output)/d(input) at input `x` with output `y`.
    fn derivative(self, x: f32, y: f32) -> f32 {
        match self {
            Unary::Neg => -1.0,
            Unary::Exp => y,
            Unary::Log => 1.0 / x,
            Unary::Sqrt => 0.5 / y,
            Unary::Abs => {
                if x > 0.0 {
                    1.0
                } else if x < 0.0 {
                    -1.0
                } else {
                    0.0
                }
            }
            Unary::Tanh => 1.0 - y * y,
            Unary::Sigmoid => y * (1.0 - y),
            Unary::Relu => {
                if x > 0.0 {
                    1.0
                } else {
                    0.0
                }
            }
            Unary::LeakyRelu(a) => {
                if x > 0.0 {
                    1.0
                } else {
                    a
                }
            }
            Unary::Elu(a) => {
                if x > 0.0 {
                    1.0
                } else {
                    y + a
                }
            }
            Unary::Gelu => {
                let u = GELU_C * (x + 0.044715 * x * x * x);
                let t = u.tanh();
                0.5 * (1.0 + t) + 0.5 * x * (1.0 - t * t) * GELU_C * (1.0 + 3.0 * 0.044715 * x * x)
            }
            Unary::Silu => {
                let s = sigmoid(x);
                s * (1.0 + x * (1.0 - s))
            }
            Unary::Softplus => sigmoid(x),
            Unary::Sin => x.cos(),
            Unary::Cos => -x.sin(),
            Unary::AddS(_) => 1.0,
            Unary::MulS(s) => s,
            Unary::PowS(p) => p * x.powf(p - 1.0),
            Unary::Clip(lo, hi) => {
                if (lo..=hi).contains(&x) {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }
}

const GELU_C: f32 = 0.797_884_6; // sqrt(2 / pi)

pub fn sigmoid(x: f32) -> f32 {
    if x >= 0.0 {
        1.0 / (1.0 + (-x).exp())
    } else {
        let e = x.exp();
        e / (1.0 + e)
    }
}

fn softplus(x: f32) -> f32 {
    x.max(0.0) + (-x.abs()).exp().ln_1p()
}

#[derive(Clone, Debug)]
enum Op {
    Add(In, In),
    Sub(In, In),
    Mul(In, In),
    Div(In, In),
    Unary(In, Unary),
    MatMul(In, In),
    /// `a` times the transpose of the matrix `b` (linear layers).
    MatMulBT(In, In),
    SumAll(In),
    SumAxis(In, usize, bool),
    MaxAxis(In, usize, bool),
    Reshape(In),
    Permute(In, Vec<usize>),
    Softmax(In, usize),
    /// Causal softmax of the input times a factor, over the last axis.
    ScaledCausalSoftmax(In, f32),
    LogSoftmax(In, usize),
    Select(In, usize, Vec<usize>),
    Concat(Vec<In>, usize),
    /// `cols` (the patch matrix) is kept on the CPU only; the GPU reads the
    /// patches from `x` again. `b` is a bias added on the GPU in the same kernel.
    Conv2d { x: In, w: In, b: Option<In>, stride: usize, pad: usize, cols: Option<Tensor> },
    /// `x op(w) + b` in one GPU kernel, `op` transposing `w` [n, k] when `wt`.
    Linear { x: In, w: In, b: In, wt: bool },
    /// Causal self-attention on the GPU from packed query, key and value rows
    /// [N, T, 3C]; `probs` are the attention weights [N, H, T, T].
    Attention { qkv: In, heads: usize, probs: Tensor },
    /// `argmax`: per output, the flat index of the input that won, as the bits of each value.
    MaxPool2d { x: In, k: usize, stride: usize, argmax: Tensor },
    AvgPool2d { x: In, k: usize, stride: usize },
    Mask(In, Tensor),
    Mse(In, In),
    CrossEntropy { logits: In, target: CeTarget, probs: Tensor },
    BceLogits(In, Tensor),
    /// One fused kernel on the GPU, one pass over the rows on the CPU; `stats`
    /// holds each row's mean and 1 / std, where the forward ran.
    LayerNorm { x: In, gamma: In, beta: In, stats: Tensor },
    /// Batch norm in training on the GPU, a few kernels each way; `stats`
    /// holds each channel's batch mean and 1 / std.
    BatchNorm { x: In, gamma: In, beta: In, stats: Tensor },
}

/// What a cross entropy compared against.
#[derive(Clone, Debug)]
enum CeTarget {
    /// A class number per row, as the bits of each value (the GPU reads them as integers).
    Classes(Tensor),
    /// A probability row per row.
    Probs(Tensor),
}

impl Op {
    fn inputs(&self) -> Vec<In> {
        match self {
            Op::Add(a, b) | Op::Sub(a, b) | Op::Mul(a, b) | Op::Div(a, b) | Op::MatMul(a, b) | Op::MatMulBT(a, b) | Op::Mse(a, b) => {
                vec![*a, *b]
            }
            Op::Conv2d { x, w, b, .. } => [*x, *w].into_iter().chain(*b).collect(),
            Op::Linear { x, w, b, .. } => vec![*x, *w, *b],
            Op::Attention { qkv, .. } => vec![*qkv],
            Op::Concat(v, _) => v.clone(),
            Op::Unary(a, _)
            | Op::SumAll(a)
            | Op::SumAxis(a, ..)
            | Op::MaxAxis(a, ..)
            | Op::Reshape(a)
            | Op::Permute(a, _)
            | Op::Softmax(a, _)
            | Op::ScaledCausalSoftmax(a, _)
            | Op::LogSoftmax(a, _)
            | Op::Select(a, ..)
            | Op::Mask(a, _)
            | Op::BceLogits(a, _) => vec![*a],
            Op::MaxPool2d { x, .. } | Op::AvgPool2d { x, .. } => vec![*x],
            Op::CrossEntropy { logits, .. } => vec![*logits],
            Op::LayerNorm { x, gamma, beta, .. } => vec![*x, *gamma, *beta],
            Op::BatchNorm { x, gamma, beta, .. } => vec![*x, *gamma, *beta],
        }
    }
}

struct Node {
    value: Tensor,
    grad: Option<Tensor>,
    requires_grad: bool,
    keep: bool,
    serial: u64,
    op: Option<Op>,
}

pub struct Graph {
    slots: Vec<Option<Node>>,
    generations: Vec<u32>,
    free: Vec<usize>,
    serial: u64,
    grad_enabled: bool,
}

impl Default for Graph {
    fn default() -> Self {
        Graph { slots: Vec::new(), generations: Vec::new(), free: Vec::new(), serial: 0, grad_enabled: true }
    }
}

impl Graph {
    pub fn new() -> Self {
        Self::default()
    }

    // ------------------------------------------------------------ slots

    fn push(&mut self, value: Tensor, op: Option<Op>, requires_grad: bool) -> usize {
        self.serial += 1;
        let node = Node { value, grad: None, requires_grad, keep: false, serial: self.serial, op };
        if let Some(id) = self.free.pop() {
            self.slots[id] = Some(node);
            id
        } else {
            self.slots.push(Some(node));
            self.generations.push(0);
            self.slots.len() - 1
        }
    }

    fn node(&self, id: usize) -> Result<&Node> {
        self.slots.get(id).and_then(Option::as_ref).ok_or_else(|| MlError(format!("tensor {} does not exist", id + 1)))
    }

    fn node_mut(&mut self, id: usize) -> Result<&mut Node> {
        self.slots.get_mut(id).and_then(Option::as_mut).ok_or_else(|| MlError(format!("tensor {} does not exist", id + 1)))
    }

    fn input(&self, id: usize) -> Result<In> {
        self.node(id)?;
        Ok(In { id, generation: self.generations[id] })
    }

    /// Whether backward should compute a gradient for this input.
    fn wants(&self, i: In) -> bool {
        self.node(i.id).is_ok_and(|n| n.requires_grad)
    }

    fn val(&self, i: In) -> Result<&Tensor> {
        if self.generations.get(i.id) != Some(&i.generation) {
            bail!("a tensor this result was computed from was freed before backward");
        }
        Ok(&self.node(i.id)?.value)
    }

    fn record(&mut self, value: Tensor, inputs: &[usize], op: Op) -> Result<usize> {
        let mut rg = false;
        let mut on_gpu = false;
        for &i in inputs {
            let n = self.node(i)?;
            rg |= self.grad_enabled && n.requires_grad;
            on_gpu |= n.value.is_gpu();
        }
        // an operation without a GPU kernel ran on the CPU: its result still
        // belongs with its inputs, so the next operation runs on the GPU again
        let value = if on_gpu && !value.is_gpu() { value.placed_on_gpu() } else { value };
        Ok(self.push(value, if rg { Some(op) } else { None }, rg))
    }

    /// A new tensor that operations start from. With `Tensor_Device "gpu"` it
    /// is placed on the GPU.
    pub fn leaf(&mut self, value: Tensor, requires_grad: bool) -> usize {
        let value = if crate::backend::device() == Device::Gpu && !value.is_gpu() { value.to_device(Device::Gpu) } else { value };
        self.push(value, None, requires_grad)
    }

    /// [`Graph::leaf`] that keeps the tensor where it is, whatever `Tensor_Device` says.
    pub fn leaf_placed(&mut self, value: Tensor, requires_grad: bool) -> usize {
        self.push(value, None, requires_grad)
    }

    pub fn exists(&self, id: usize) -> bool {
        self.node(id).is_ok()
    }

    pub fn value(&self, id: usize) -> Result<&Tensor> {
        Ok(&self.node(id)?.value)
    }

    /// Changes a tensor's values in place (`Tensor_Set`). Records already made from it
    /// keep using the new values.
    pub fn value_mut(&mut self, id: usize) -> Result<&mut Tensor> {
        Ok(&mut self.node_mut(id)?.value)
    }

    /// Replaces a tensor's values (same shape not required).
    pub fn set_value(&mut self, id: usize, v: Tensor) -> Result<()> {
        self.node_mut(id)?.value = v;
        Ok(())
    }

    pub fn grad(&self, id: usize) -> Result<Option<&Tensor>> {
        Ok(self.node(id)?.grad.as_ref())
    }

    pub fn set_grad(&mut self, id: usize, g: Option<Tensor>) -> Result<()> {
        self.node_mut(id)?.grad = g;
        Ok(())
    }

    pub fn requires_grad(&self, id: usize) -> Result<bool> {
        Ok(self.node(id)?.requires_grad)
    }

    /// Makes a tensor a leaf that collects a gradient (or stops it).
    pub fn set_requires_grad(&mut self, id: usize, on: bool) -> Result<()> {
        let n = self.node_mut(id)?;
        if on && n.op.is_some() {
            bail!("only a tensor that was not computed from others can be set to require a gradient; detach it first");
        }
        n.requires_grad = on;
        Ok(())
    }

    /// Kept tensors survive [`Graph::collect`].
    pub fn set_keep(&mut self, id: usize, keep: bool) -> Result<()> {
        self.node_mut(id)?.keep = keep;
        Ok(())
    }

    pub fn free(&mut self, id: usize) {
        if self.exists(id) {
            self.slots[id] = None;
            self.generations[id] = self.generations[id].wrapping_add(1);
            self.free.push(id);
        }
    }

    /// The point to free back to with [`Graph::collect`].
    pub fn mark(&self) -> u64 {
        self.serial + 1
    }

    /// Frees every tensor made at or after `mark` that is not kept.
    pub fn collect(&mut self, mark: u64) -> usize {
        let ids: Vec<usize> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, n)| n.as_ref().filter(|n| n.serial >= mark && !n.keep).map(|_| i))
            .collect();
        for &i in &ids {
            self.free(i);
        }
        ids.len()
    }

    /// Tensors that exist.
    pub fn live(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }

    pub fn set_grad_enabled(&mut self, on: bool) -> bool {
        std::mem::replace(&mut self.grad_enabled, on)
    }

    pub fn grad_enabled(&self) -> bool {
        self.grad_enabled
    }

    /// The same values as a new leaf that records nothing.
    pub fn detach(&mut self, id: usize) -> Result<usize> {
        let v = self.value(id)?.clone();
        Ok(self.leaf(v, false))
    }

    // ------------------------------------------------------------ operations

    pub fn add(&mut self, a: usize, b: usize) -> Result<usize> {
        let v = self.value(a)?.add(self.value(b)?)?;
        let op = Op::Add(self.input(a)?, self.input(b)?);
        self.record(v, &[a, b], op)
    }

    pub fn sub(&mut self, a: usize, b: usize) -> Result<usize> {
        let v = self.value(a)?.sub(self.value(b)?)?;
        let op = Op::Sub(self.input(a)?, self.input(b)?);
        self.record(v, &[a, b], op)
    }

    pub fn mul(&mut self, a: usize, b: usize) -> Result<usize> {
        let v = self.value(a)?.mul(self.value(b)?)?;
        let op = Op::Mul(self.input(a)?, self.input(b)?);
        self.record(v, &[a, b], op)
    }

    pub fn div(&mut self, a: usize, b: usize) -> Result<usize> {
        let v = self.value(a)?.div(self.value(b)?)?;
        let op = Op::Div(self.input(a)?, self.input(b)?);
        self.record(v, &[a, b], op)
    }

    pub fn unary(&mut self, x: usize, u: Unary) -> Result<usize> {
        let v = self.value(x)?.unary(u);
        let op = Op::Unary(self.input(x)?, u);
        self.record(v, &[x], op)
    }

    /// Matrix product (NumPy rules); vectors become one-row or one-column matrices.
    pub fn matmul(&mut self, a: usize, b: usize) -> Result<usize> {
        let (na, nb) = (self.value(a)?.ndim(), self.value(b)?.ndim());
        if na == 0 || nb == 0 {
            bail!("matmul needs at least one axis on each side; use * for scalars");
        }
        let a2 = if na == 1 { self.reshape(a, &[1, -1])? } else { a };
        let b2 = if nb == 1 { self.reshape(b, &[-1, 1])? } else { b };
        let v = self.value(a2)?.matmul(self.value(b2)?)?;
        let op = Op::MatMul(self.input(a2)?, self.input(b2)?);
        let mut r = self.record(v, &[a2, b2], op)?;
        if na == 1 || nb == 1 {
            let mut shape: Vec<isize> = self.value(r)?.shape().iter().map(|&d| d as isize).collect();
            let n = shape.len();
            if nb == 1 {
                shape.remove(n - 1);
            }
            if na == 1 {
                shape.remove(shape.len() - 1 - usize::from(nb != 1));
            }
            r = self.reshape(r, &shape)?;
        }
        Ok(r)
    }

    /// `a` times the transpose of the matrix `b` [n, k] (a linear layer's
    /// `x W^T`), or of each matrix of a stack `b` with the same leading axes
    /// as `a` (attention's `Q K^T`), without copying the transpose.
    pub fn matmul_bt(&mut self, a: usize, b: usize) -> Result<usize> {
        let (va, vb) = (self.value(a)?, self.value(b)?);
        let stacked = va.ndim() > 2 && vb.ndim() == va.ndim() && va.shape()[..va.ndim() - 2] == vb.shape()[..vb.ndim() - 2];
        if (vb.ndim() != 2 && !stacked) || va.ndim() < 2 {
            let bt = self.transpose(b, 0, 1)?;
            return self.matmul(a, bt);
        }
        let v = self.value(a)?.matmul_t(self.value(b)?, false, true)?;
        let op = Op::MatMulBT(self.input(a)?, self.input(b)?);
        self.record(v, &[a, b], op)
    }

    pub fn sum(&mut self, x: usize) -> Result<usize> {
        let v = self.value(x)?.sum_all();
        let op = Op::SumAll(self.input(x)?);
        self.record(v, &[x], op)
    }

    pub fn sum_axis(&mut self, x: usize, axis: isize, keepdim: bool) -> Result<usize> {
        let ax = self.value(x)?.axis(axis)?;
        let v = self.value(x)?.sum_axis(ax, keepdim)?;
        let op = Op::SumAxis(self.input(x)?, ax, keepdim);
        self.record(v, &[x], op)
    }

    pub fn mean(&mut self, x: usize) -> Result<usize> {
        let n = self.value(x)?.numel().max(1) as f32;
        let s = self.sum(x)?;
        self.unary(s, Unary::MulS(1.0 / n))
    }

    pub fn mean_axis(&mut self, x: usize, axis: isize, keepdim: bool) -> Result<usize> {
        let ax = self.value(x)?.axis(axis)?;
        let n = self.value(x)?.shape()[ax].max(1) as f32;
        let s = self.sum_axis(x, axis, keepdim)?;
        self.unary(s, Unary::MulS(1.0 / n))
    }

    /// Variance along an axis (biased, as normalization layers use it).
    pub fn var_axis(&mut self, x: usize, axis: isize, keepdim: bool) -> Result<usize> {
        let m = self.mean_axis(x, axis, true)?;
        let d = self.sub(x, m)?;
        let d2 = self.mul(d, d)?;
        self.mean_axis(d2, axis, keepdim)
    }

    pub fn max_axis(&mut self, x: usize, axis: isize, keepdim: bool) -> Result<usize> {
        let ax = self.value(x)?.axis(axis)?;
        let v = self.value(x)?.max_axis(ax, keepdim)?;
        let op = Op::MaxAxis(self.input(x)?, ax, keepdim);
        self.record(v, &[x], op)
    }

    pub fn reshape(&mut self, x: usize, shape: &[isize]) -> Result<usize> {
        let v = self.value(x)?.reshape(shape)?;
        let op = Op::Reshape(self.input(x)?);
        self.record(v, &[x], op)
    }

    pub fn permute(&mut self, x: usize, perm: &[usize]) -> Result<usize> {
        let v = self.value(x)?.permute(perm)?;
        let op = Op::Permute(self.input(x)?, perm.to_vec());
        self.record(v, &[x], op)
    }

    pub fn transpose(&mut self, x: usize, a: isize, b: isize) -> Result<usize> {
        let t = self.value(x)?;
        let (a, b) = (t.axis(a)?, t.axis(b)?);
        let mut perm: Vec<usize> = (0..t.ndim()).collect();
        perm.swap(a, b);
        self.permute(x, &perm)
    }

    pub fn softmax(&mut self, x: usize, axis: isize) -> Result<usize> {
        let ax = self.value(x)?.axis(axis)?;
        let v = self.value(x)?.softmax(ax)?;
        let op = Op::Softmax(self.input(x)?, ax);
        self.record(v, &[x], op)
    }

    /// Softmax over the last axis with attention's causal mask: row `i` of the
    /// last two axes (Tq, Tk) sees the positions `0 ..= i + Tk - Tq` only, the
    /// others get 0. Masked values add nothing to the sum, so the gradient is
    /// the plain softmax's and the record is one.
    pub fn causal_softmax(&mut self, x: usize) -> Result<usize> {
        let t = self.value(x)?;
        let nd = t.ndim();
        let v = t.causal_softmax()?;
        let op = Op::Softmax(self.input(x)?, nd - 1);
        self.record(v, &[x], op)
    }

    /// [`Graph::causal_softmax`] of `x * scale` (attention's scores) in one
    /// kernel each way on the GPU.
    pub fn scaled_causal_softmax(&mut self, x: usize, scale: f32) -> Result<usize> {
        let t = self.value(x)?;
        let nd = t.ndim();
        if nd < 2 {
            bail!("causal softmax needs (.., queries, keys), got {}", fmt_shape(t.shape()));
        }
        let (tq, tk) = (t.shape()[nd - 2], t.shape()[nd - 1]);
        let v = if Tensor::gpu_ok(&[t]) && tk >= tq {
            Tensor::from_buf(t.shape(), k::softmax_scaled(t.buf(), t.numel() / tk, tk, 2, tq, tk, scale))
        } else {
            t.mul_scalar(scale).causal_softmax()?
        };
        let op = Op::ScaledCausalSoftmax(self.input(x)?, scale);
        self.record(v, &[x], op)
    }

    pub fn log_softmax(&mut self, x: usize, axis: isize) -> Result<usize> {
        let ax = self.value(x)?.axis(axis)?;
        let v = self.value(x)?.log_softmax(ax)?;
        let op = Op::LogSoftmax(self.input(x)?, ax);
        self.record(v, &[x], op)
    }

    /// Rows `idx` of one axis (slicing, embedding lookup, batching).
    pub fn select(&mut self, x: usize, axis: isize, idx: &[usize]) -> Result<usize> {
        let ax = self.value(x)?.axis(axis)?;
        let v = self.value(x)?.index_select(ax, idx)?;
        let op = Op::Select(self.input(x)?, ax, idx.to_vec());
        self.record(v, &[x], op)
    }

    pub fn slice(&mut self, x: usize, axis: isize, start: isize, end: isize, step: usize) -> Result<usize> {
        let t = self.value(x)?;
        let ax = t.axis(axis)?;
        let d = t.shape()[ax] as isize;
        let fix = |v: isize| -> usize { (if v < 0 { v + d } else { v }).clamp(0, d) as usize };
        let (s, e) = (fix(start), fix(end));
        let idx: Vec<usize> = (s..e.max(s)).step_by(step.max(1)).collect();
        self.select(x, axis, &idx)
    }

    pub fn concat(&mut self, xs: &[usize], axis: isize) -> Result<usize> {
        let Some(&first) = xs.first() else { bail!("concat needs at least one tensor") };
        let ax = self.value(first)?.axis(axis)?;
        let parts: Vec<&Tensor> = xs.iter().map(|&i| self.value(i)).collect::<Result<_>>()?;
        let v = Tensor::concat(&parts, ax)?;
        let ins: Vec<In> = xs.iter().map(|&i| self.input(i)).collect::<Result<_>>()?;
        self.record(v, xs, Op::Concat(ins, ax))
    }

    /// Normalizes the last axis of `x`, then scales by `gamma` and shifts by
    /// `beta` (both as long as that axis): one operation each way, a kernel on
    /// the GPU and a pass over the rows on the CPU. Other shapes of `gamma`
    /// and `beta` are built from the elementwise operations.
    pub fn layer_norm(&mut self, x: usize, gamma: usize, beta: usize, eps: f32) -> Result<usize> {
        let (xv, gv, bv) = (self.value(x)?, self.value(gamma)?, self.value(beta)?);
        let d = xv.shape().last().copied().unwrap_or(0);
        if d == 0 || gv.shape() != [d] || bv.shape() != [d] {
            return self.layer_norm_composite(x, gamma, beta, eps);
        }
        let rows = xv.numel() / d;
        let (y, stats) = if Tensor::gpu_ok(&[xv, gv, bv]) {
            let (y, stats) = k::layer_norm(xv.buf(), gv.buf(), bv.buf(), rows, d, eps);
            (Tensor::from_buf(xv.shape(), y), Tensor::from_buf(&[rows, 2], stats))
        } else if xv.is_gpu() || gv.is_gpu() || bv.is_gpu() {
            // too large for a GPU kernel
            return self.layer_norm_composite(x, gamma, beta, eps);
        } else {
            let (y, stats) = crate::cpu::layer_norm(xv.data(), gv.data(), bv.data(), d, eps);
            (Tensor::new(xv.shape(), y)?, Tensor::new(&[rows, 2], stats)?)
        };
        let op = Op::LayerNorm { x: self.input(x)?, gamma: self.input(gamma)?, beta: self.input(beta)?, stats };
        self.record(y, &[x, gamma, beta], op)
    }

    /// [`Graph::layer_norm`] built from the elementwise operations.
    fn layer_norm_composite(&mut self, x: usize, gamma: usize, beta: usize, eps: f32) -> Result<usize> {
        let m = self.mean_axis(x, -1, true)?;
        let v = self.var_axis(x, -1, true)?;
        let d = self.sub(x, m)?;
        let ve = self.unary(v, Unary::AddS(eps))?;
        let inv = self.unary(ve, Unary::PowS(-0.5))?;
        let xh = self.mul(d, inv)?;
        let y = self.mul(xh, gamma)?;
        self.add(y, beta)
    }

    /// Batch norm in training mode on the GPU: `x` (N, C) or (N, C, H, W)
    /// normalized per channel with the batch's statistics, then scaled by
    /// `gamma` and shifted by `beta`; the running statistics `rmean`, `rvar`
    /// move toward the batch's by `momentum` (with the unbiased variance, as
    /// PyTorch keeps it). A few fused kernels each way instead of a dozen
    /// elementwise ones. `None` when `x` is not on the GPU (the caller then
    /// builds it from the elementwise operations).
    #[allow(clippy::too_many_arguments)]
    pub fn batch_norm_train_gpu(&mut self, x: usize, gamma: usize, beta: usize, rmean: usize, rvar: usize, momentum: f32, eps: f32) -> Result<Option<usize>> {
        let (xv, gv, bv) = (self.value(x)?, self.value(gamma)?, self.value(beta)?);
        let (rm, rv) = (self.value(rmean)?, self.value(rvar)?);
        let c = gv.numel();
        let shape = xv.shape().to_vec();
        let fits = matches!(shape.len(), 2 | 4) && shape[1] == c && [bv, rm, rv].iter().all(|t| t.numel() == c);
        if !fits || !xv.is_gpu() || !Tensor::gpu_ok(&[xv, gv, bv, rm, rv]) {
            return Ok(None);
        }
        let (n, s) = (shape[0], xv.numel() / (shape[0] * c));
        let [y, stats, nm, nv] = k::batch_norm(xv.buf(), gv.buf(), bv.buf(), rm.buf(), rv.buf(), n, c, s, eps, momentum);
        let (ms, vs) = (rm.shape().to_vec(), rv.shape().to_vec());
        self.set_value(rmean, Tensor::from_buf(&ms, nm))?;
        self.set_value(rvar, Tensor::from_buf(&vs, nv))?;
        let op = Op::BatchNorm { x: self.input(x)?, gamma: self.input(gamma)?, beta: self.input(beta)?, stats: Tensor::from_buf(&[c, 2], stats) };
        self.record(Tensor::from_buf(&shape, y), &[x, gamma, beta], op).map(Some)
    }

    /// 2D convolution: `x` [N, C, H, W], `w` [O, C, kh, kw] -> [N, O, OH, OW] (no bias).
    pub fn conv2d(&mut self, x: usize, w: usize, stride: usize, pad: usize) -> Result<usize> {
        self.conv2d_bias(x, w, None, stride, pad)
    }

    /// [`Graph::conv2d`] plus a bias `b` [O] per output channel. On the GPU
    /// it is one kernel with no patch matrix in memory.
    pub fn conv2d_bias(&mut self, x: usize, w: usize, b: Option<usize>, stride: usize, pad: usize) -> Result<usize> {
        let (xv, wv) = (self.value(x)?, self.value(w)?);
        let bv = b.map(|b| self.value(b)).transpose()?;
        if let Some(d) = gpu_conv_dims(xv, wv, bv, stride, pad)? {
            let out = k::conv2d(xv.buf(), wv.buf(), bv.map(|t| &**t.buf()), &d);
            let out = Tensor::from_buf(&[d.n, d.o, d.oh, d.ow], out);
            let op = Op::Conv2d { x: self.input(x)?, w: self.input(w)?, b: b.map(|b| self.input(b)).transpose()?, stride, pad, cols: None };
            let ins: Vec<usize> = [x, w].into_iter().chain(b).collect();
            return self.record(out, &ins, op);
        }
        let (out, cols) = conv2d_forward(xv, wv, stride, pad)?;
        let op = Op::Conv2d { x: self.input(x)?, w: self.input(w)?, b: None, stride, pad, cols: Some(cols) };
        let y = self.record(out, &[x, w], op)?;
        match b {
            Some(b) => {
                let o = self.value(b)?.numel() as isize;
                let br = self.reshape(b, &[1, o, 1, 1])?;
                self.add(y, br)
            }
            None => Ok(y),
        }
    }

    /// Causal multi-head self-attention without dropout, on the GPU only:
    /// `qkv` [N, T, 3C] holds each position's query, key and value (GPT-2's
    /// packing), the result is [N, T, C] with the heads side by side. The
    /// heads are read and written in place, so nothing is permuted or copied.
    /// `None` when the tensor is not on the GPU (build it from the other
    /// operations then).
    pub fn causal_attention(&mut self, qkv: usize, heads: usize) -> Result<Option<usize>> {
        let v = self.value(qkv)?;
        let &[n, t, c3] = v.shape() else { return Ok(None) };
        if !Tensor::gpu_ok(&[v]) || heads == 0 || c3 % (3 * heads) != 0 || !fits_gpu(n * heads * t * t) || t.div_ceil(32) > 65535 || n * heads > 65535 {
            return Ok(None);
        }
        let (c, d) = (c3 / 3, c3 / 3 / heads);
        let scale = 1.0 / (d as f32).sqrt();
        let (nh, tt) = (n * heads, t * t);
        let qb = v.buf();
        let rows = |base| gemm::Layout { base, ld: c3, s1: t * c3, s2: d };
        let scores = gpu::alloc_buf(nh * tt);
        let packed = gemm::Layout { base: 0, ld: t, s1: heads * tt, s2: tt };
        gemm::matmul_into((qb, rows(0)), (qb, rows(c)), (&scores, packed), nh, heads, t, d, t, false, true);
        let probs = k::softmax_scaled(&scores, nh * t, t, 2, t, t, scale);
        let y = gpu::alloc_buf(n * t * c);
        let out = gemm::Layout { base: 0, ld: c, s1: t * c, s2: d };
        gemm::matmul_into((&probs, packed), (qb, rows(2 * c)), (&y, out), nh, heads, t, t, d, false, false);
        let op = Op::Attention { qkv: self.input(qkv)?, heads, probs: Tensor::from_buf(&[n, heads, t, t], probs) };
        Ok(Some(self.record(Tensor::from_buf(&[n, t, c], y), &[qkv], op)?))
    }

    /// A linear layer: `x op(w) + b`, where `op(w)` is `w` [k, n], or its
    /// transpose when `wt` (`w` [n, k], PyTorch's layout). With a bias on the
    /// GPU the product and the bias are one kernel.
    pub fn linear(&mut self, x: usize, w: usize, b: Option<usize>, wt: bool) -> Result<usize> {
        if let Some(bi) = b {
            let (xv, wv, bv) = (self.value(x)?, self.value(w)?, self.value(bi)?);
            if Tensor::gpu_ok(&[xv, wv, bv]) && wv.ndim() == 2 && xv.ndim() >= 2 {
                let (n, kk) = if wt { (wv.shape()[0], wv.shape()[1]) } else { (wv.shape()[1], wv.shape()[0]) };
                let rows = xv.numel() / kk.max(1);
                if xv.shape()[xv.ndim() - 1] == kk && bv.shape() == [n] && fits_gpu(rows * n) && rows.div_ceil(32) <= 65535 && n.div_ceil(32) <= 65535 {
                    let mut shape = xv.shape().to_vec();
                    *shape.last_mut().expect("two axes") = n;
                    let y = Tensor::from_buf(&shape, k::matmul_bias(xv.buf(), wv.buf(), bv.buf(), rows, kk, n, wt));
                    let op = Op::Linear { x: self.input(x)?, w: self.input(w)?, b: self.input(bi)?, wt };
                    return self.record(y, &[x, w, bi], op);
                }
            }
        }
        let y = if wt { self.matmul_bt(x, w)? } else { self.matmul(x, w)? };
        match b {
            Some(b) => self.add(y, b),
            None => Ok(y),
        }
    }

    pub fn max_pool2d(&mut self, x: usize, k: usize, stride: usize) -> Result<usize> {
        let (out, argmax) = max_pool2d_forward(self.value(x)?, k, stride)?;
        let op = Op::MaxPool2d { x: self.input(x)?, k, stride, argmax };
        self.record(out, &[x], op)
    }

    pub fn avg_pool2d(&mut self, x: usize, k: usize, stride: usize) -> Result<usize> {
        let out = avg_pool2d_forward(self.value(x)?, k, stride)?;
        let op = Op::AvgPool2d { x: self.input(x)?, k, stride };
        self.record(out, &[x], op)
    }

    /// `x * mask` with a fixed mask (dropout).
    pub fn mask(&mut self, x: usize, mask: Tensor) -> Result<usize> {
        let v = self.value(x)?.mul(&mask)?;
        if v.shape() != self.value(x)?.shape() {
            bail!("mask shape {} does not match {}", fmt_shape(mask.shape()), fmt_shape(self.value(x)?.shape()));
        }
        let op = Op::Mask(self.input(x)?, mask);
        self.record(v, &[x], op)
    }

    /// Mean squared error.
    pub fn mse(&mut self, pred: usize, target: usize) -> Result<usize> {
        let d = self.value(pred)?.sub(self.value(target)?)?;
        let v = d.sum_all_scaled(k::SUM_SQUARES, 1.0 / d.numel().max(1) as f32);
        let op = Op::Mse(self.input(pred)?, self.input(target)?);
        self.record(v, &[pred, target], op)
    }

    /// Mean absolute error.
    pub fn l1(&mut self, pred: usize, target: usize) -> Result<usize> {
        let d = self.sub(pred, target)?;
        let a = self.unary(d, Unary::Abs)?;
        self.mean(a)
    }

    /// Cross entropy of logits [N, C] against class numbers [N] or class
    /// probabilities [N, C] (softmax is part of it, as in PyTorch). Logits with
    /// more axes, like a language model's [N, T, C], go against class numbers
    /// [N, T] (or probabilities [N, T, C]): every position is a row.
    pub fn cross_entropy(&mut self, logits: usize, target: &Tensor) -> Result<usize> {
        let shape = self.value(logits)?.shape().to_vec();
        if shape.len() > 2 {
            let c = shape[shape.len() - 1] as isize;
            let t = if target.shape() == shape.as_slice() {
                target.reshape(&[-1, c])?
            } else if target.shape() == &shape[..shape.len() - 1] {
                target.flatten()
            } else {
                bail!("cross entropy target shape {} does not match logits {}", fmt_shape(target.shape()), fmt_shape(&shape));
            };
            let rows = self.reshape(logits, &[-1, c])?;
            return self.cross_entropy(rows, &t);
        }
        let z = self.value(logits)?;
        if z.ndim() != 2 {
            bail!("cross entropy needs logits of shape (N, C), got {}", fmt_shape(z.shape()));
        }
        let (n, c) = (z.shape()[0], z.shape()[1]);
        let (loss, target, probs) = if target.ndim() <= 1 {
            if target.numel() != n {
                bail!("cross entropy: {} targets for {} rows", target.numel(), n);
            }
            // class numbers stay numbers: one-hot rows of a 50,000-token vocabulary would be huge
            let mut classes = Vec::with_capacity(n);
            for &k in target.data() {
                let k = k as isize;
                if k < 0 || k as usize >= c {
                    bail!("class {k} is out of range for {c} classes");
                }
                classes.push(k as u32);
            }
            if Tensor::gpu_ok(&[z]) {
                let cb = gpu::upload_u32(&classes);
                let (probs, rows) = k::ce_fwd(z.buf(), &cb, n, c);
                let loss = Tensor::from_buf(&[n], rows).sum_all_scaled(k::SUM, 1.0 / n.max(1) as f32);
                (loss, CeTarget::Classes(Tensor::from_buf(&[n], cb)), Tensor::from_buf(&[n, c], probs))
            } else {
                let ls = z.log_softmax(1)?;
                let s: f64 = classes.iter().enumerate().map(|(row, &k)| ls.data()[row * c + k as usize] as f64).sum();
                let bits = Tensor::new(&[n], classes.iter().map(|&k| f32::from_bits(k)).collect())?;
                (Tensor::scalar((-s / n.max(1) as f64) as f32), CeTarget::Classes(bits), ls.map(f32::exp))
            }
        } else if target.shape() == z.shape() {
            let ls = z.log_softmax(1)?;
            let loss = ls.mul(target)?.sum_all_scaled(k::SUM, -1.0 / n.max(1) as f32);
            (loss, CeTarget::Probs(target.clone()), ls.unary(Unary::Exp))
        } else {
            bail!("cross entropy target shape {} does not match logits {}", fmt_shape(target.shape()), fmt_shape(z.shape()));
        };
        let op = Op::CrossEntropy { logits: self.input(logits)?, target, probs };
        self.record(loss, &[logits], op)
    }

    /// Binary cross entropy of logits against 0/1 targets (sigmoid included).
    pub fn bce_with_logits(&mut self, logits: usize, target: &Tensor) -> Result<usize> {
        let x = self.value(logits)?;
        let t = target.broadcast_to(x.shape())?;
        let v = if Tensor::gpu_ok(&[x]) {
            // softplus(x) - x t is the same as max(x, 0) - x t + log(1 + exp(-|x|))
            x.unary(Unary::Softplus).sub(&x.mul(&t)?)?.sum_all_scaled(k::SUM, 1.0 / x.numel().max(1) as f32)
        } else {
            let s: f64 = x.data().iter().zip(t.data()).map(|(&x, &t)| (x.max(0.0) - x * t + (-x.abs()).exp().ln_1p()) as f64).sum();
            Tensor::scalar((s / x.numel().max(1) as f64) as f32)
        };
        let op = Op::BceLogits(self.input(logits)?, t);
        self.record(v, &[logits], op)
    }

    // ------------------------------------------------------------ backward

    /// Computes the gradient of `root` (summed, when it has more than one value)
    /// with respect to every leaf that requires one, adding it to the leaf's grad.
    pub fn backward(&mut self, root: usize) -> Result<()> {
        let rn = self.node(root)?;
        if !rn.requires_grad {
            bail!("backward: this tensor was not computed from any tensor that requires a gradient");
        }
        let seed = Tensor::full_on(rn.value.shape(), 1.0, rn.value.is_gpu());
        // post-order: every input before the tensors made from it
        let mut order = Vec::new();
        let mut seen = HashSet::new();
        let mut stack = vec![(root, false)];
        while let Some((id, done)) = stack.pop() {
            if done {
                order.push(id);
                continue;
            }
            if !seen.insert(id) {
                continue;
            }
            stack.push((id, true));
            if let Some(op) = &self.node(id)?.op {
                for i in op.inputs() {
                    self.val(i)?;
                    if !seen.contains(&i.id) && self.node(i.id)?.requires_grad {
                        stack.push((i.id, false));
                    }
                }
            }
        }
        let mut grads: HashMap<usize, Tensor> = HashMap::new();
        grads.insert(root, seed);
        let mut leaves: Vec<(usize, Tensor)> = Vec::new();
        for &id in order.iter().rev() {
            let Some(g) = grads.remove(&id) else { continue };
            let node = self.node(id)?;
            match &node.op {
                None => leaves.push((id, g)),
                Some(op) => {
                    for (inp, gi) in self.op_backward(node, op, &g)? {
                        if !self.node(inp.id)?.requires_grad {
                            continue;
                        }
                        match grads.get_mut(&inp.id) {
                            Some(acc) => acc.add_scaled_(&gi, 1.0)?,
                            None => {
                                grads.insert(inp.id, gi);
                            }
                        }
                    }
                }
            }
        }
        for (id, g) in leaves {
            let n = self.node_mut(id)?;
            match &mut n.grad {
                Some(acc) if acc.shape() == g.shape() => acc.add_scaled_(&g, 1.0)?,
                slot => *slot = Some(g),
            }
        }
        Ok(())
    }

    fn op_backward(&self, node: &Node, op: &Op, g: &Tensor) -> Result<Vec<(In, Tensor)>> {
        let y = &node.value;
        Ok(match op {
            Op::Add(a, b) => {
                let (sa, sb) = (self.val(*a)?.shape(), self.val(*b)?.shape());
                vec![(*a, g.sum_to_shape(sa)?), (*b, g.sum_to_shape(sb)?)]
            }
            Op::Sub(a, b) => {
                let (sa, sb) = (self.val(*a)?.shape(), self.val(*b)?.shape());
                vec![(*a, g.sum_to_shape(sa)?), (*b, g.mul_scalar(-1.0).sum_to_shape(sb)?)]
            }
            Op::Mul(a, b) => {
                let (va, vb) = (self.val(*a)?, self.val(*b)?);
                vec![(*a, g.mul(vb)?.sum_to_shape(va.shape())?), (*b, g.mul(va)?.sum_to_shape(vb.shape())?)]
            }
            Op::Div(a, b) => {
                let (va, vb) = (self.val(*a)?, self.val(*b)?);
                let ga = g.div(vb)?.sum_to_shape(va.shape())?;
                // d(a/b)/db = -a/b^2 = -y/b
                let gb = g.mul(y)?.div(vb)?.mul_scalar(-1.0).sum_to_shape(vb.shape())?;
                vec![(*a, ga), (*b, gb)]
            }
            Op::Unary(a, u) => {
                let x = self.val(*a)?;
                if Tensor::gpu_ok(&[g, x, y]) {
                    let (code, p, q) = u.code();
                    return Ok(vec![(*a, Tensor::from_buf(x.shape(), k::unary_bwd(g.buf(), x.buf(), y.buf(), x.numel(), code, p, q)))]);
                }
                let data = crate::cpu::unary_grad(*u, g.data(), x.data(), y.data(), |g, x, y| g * u.derivative(x, y));
                vec![(*a, Tensor::new(x.shape(), data)?)]
            }
            Op::MatMul(a, b) => {
                let (va, vb) = (self.val(*a)?, self.val(*b)?);
                let mut out = Vec::with_capacity(2);
                if self.wants(*a) {
                    out.push((*a, g.matmul_t(vb, false, true)?.sum_to_shape(va.shape())?));
                }
                if self.wants(*b) {
                    let gb = if vb.ndim() == 2 && va.ndim() > 2 {
                        let k = va.shape()[va.ndim() - 1];
                        let n = g.shape()[g.ndim() - 1];
                        va.reshape(&[-1, k as isize])?.matmul_t(&g.reshape(&[-1, n as isize])?, true, false)?
                    } else {
                        va.matmul_t(g, true, false)?.sum_to_shape(vb.shape())?
                    };
                    out.push((*b, gb));
                }
                out
            }
            Op::MatMulBT(a, b) => {
                let (va, vb) = (self.val(*a)?, self.val(*b)?);
                let mut out = Vec::with_capacity(2);
                if self.wants(*a) {
                    out.push((*a, g.matmul_t(vb, false, false)?));
                }
                if self.wants(*b) && vb.ndim() > 2 {
                    out.push((*b, g.matmul_t(va, true, false)?));
                } else if self.wants(*b) {
                    let kk = va.shape()[va.ndim() - 1] as isize;
                    let n = g.shape()[g.ndim() - 1] as isize;
                    out.push((*b, g.reshape(&[-1, n])?.matmul_t(&va.reshape(&[-1, kk])?, true, false)?));
                }
                out
            }
            Op::SumAll(a) => {
                let x = self.val(*a)?;
                if x.is_gpu() || g.is_gpu() {
                    let g = if g.is_gpu() { g.clone() } else { g.clone().placed_on_gpu() };
                    vec![(*a, g.reshape(&[])?.broadcast_to(x.shape())?)]
                } else {
                    vec![(*a, Tensor::full(x.shape(), g.item()?))]
                }
            }
            Op::SumAxis(a, axis, keepdim) => {
                let x = self.val(*a)?;
                let gk = if *keepdim { g.clone() } else { g.unsqueeze(*axis as isize)? };
                vec![(*a, gk.broadcast_to(x.shape())?)]
            }
            Op::MaxAxis(a, axis, keepdim) => {
                let x = self.val(*a)?;
                let (gk, mk) = if *keepdim {
                    (g.clone(), y.clone())
                } else {
                    (g.unsqueeze(*axis as isize)?, y.unsqueeze(*axis as isize)?)
                };
                let mask = x.eq_mask(&mk)?;
                let count = mask.sum_axis(*axis, true)?;
                vec![(*a, mask.mul(&gk)?.div(&count)?)]
            }
            Op::Reshape(a) => vec![(*a, g.reshape_dims(self.val(*a)?.shape())?)],
            Op::Permute(a, perm) => {
                let mut inv = vec![0; perm.len()];
                for (i, &p) in perm.iter().enumerate() {
                    inv[p] = i;
                }
                vec![(*a, g.permute(&inv)?)]
            }
            Op::Softmax(a, axis) => {
                if Tensor::gpu_ok(&[g, y]) {
                    let (outer, n, inner) = split_axis(y.shape(), *axis);
                    return Ok(vec![(*a, Tensor::from_buf(y.shape(), k::softmax_bwd(g.buf(), y.buf(), outer * inner, n, inner, 0)))]);
                }
                let s = g.mul(y)?.sum_axis(*axis, true)?;
                vec![(*a, y.mul(&g.sub(&s)?)?)]
            }
            Op::ScaledCausalSoftmax(a, scale) => {
                let n = y.shape()[y.ndim() - 1];
                if Tensor::gpu_ok(&[g, y]) {
                    return Ok(vec![(*a, Tensor::from_buf(y.shape(), k::softmax_scaled_bwd(g.buf(), y.buf(), y.numel() / n, n, 0, *scale)))]);
                }
                let s = g.mul(y)?.sum_axis(y.ndim() - 1, true)?;
                vec![(*a, y.mul(&g.sub(&s)?)?.mul_scalar(*scale))]
            }
            Op::LogSoftmax(a, axis) => {
                if Tensor::gpu_ok(&[g, y]) {
                    let (outer, n, inner) = split_axis(y.shape(), *axis);
                    return Ok(vec![(*a, Tensor::from_buf(y.shape(), k::softmax_bwd(g.buf(), y.buf(), outer * inner, n, inner, 1)))]);
                }
                let sm = y.map(f32::exp);
                let s = g.sum_axis(*axis, true)?;
                vec![(*a, g.sub(&sm.mul(&s)?)?)]
            }
            Op::Select(a, axis, idx) => {
                let x = self.val(*a)?;
                vec![(*a, scatter_rows(x.shape(), *axis, idx, g))]
            }
            Op::Concat(ins, axis) => {
                let mut out = Vec::with_capacity(ins.len());
                let mut at = 0;
                for i in ins {
                    let w = self.val(*i)?.shape()[*axis];
                    let idx: Vec<usize> = (at..at + w).collect();
                    out.push((*i, g.index_select(*axis, &idx)?));
                    at += w;
                }
                out
            }
            Op::Conv2d { x, w, b, stride, pad, cols } => {
                let (vx, vw) = (self.val(*x)?, self.val(*w)?);
                let gpu = match cols {
                    Some(_) => None,
                    None => gpu_conv_dims(vx, vw, None, *stride, *pad)?,
                };
                let Some(d) = gpu else {
                    let (gx, gw) = conv2d_backward(vx.shape(), vw, cols.as_ref(), g, *stride, *pad, self.wants(*x), self.wants(*w))?;
                    return Ok(gx.map(|t| (*x, t)).into_iter().chain(gw.map(|t| (*w, t))).collect());
                };
                let mut out = Vec::with_capacity(3);
                if self.wants(*w) {
                    out.push((*w, Tensor::from_buf(vw.shape(), k::conv2d_wgrad(g.buf(), vx.buf(), &d))));
                }
                if self.wants(*x) {
                    let gx = match k::conv2d_dgrad(g.buf(), vw.buf(), &d) {
                        Some(gx) => Tensor::from_buf(vx.shape(), gx),
                        None => conv2d_backward(vx.shape(), vw, None, g, *stride, *pad, true, false)?.0.expect("the input gradient"),
                    };
                    out.push((*x, gx));
                }
                if let Some(b) = b {
                    let per = g.reshape(&[d.n as isize, d.o as isize, -1])?.sum_axis(2, false)?;
                    out.push((*b, per.sum_axis(0, false)?));
                }
                out
            }
            Op::Attention { qkv, heads, probs } => {
                let v = self.val(*qkv)?;
                let &[n, t, c3] = v.shape() else { bail!("attention input changed shape") };
                let (heads, c) = (*heads, c3 / 3);
                let d = c / heads;
                let scale = 1.0 / (d as f32).sqrt();
                let (nh, tt) = (n * heads, t * t);
                let (qb, gb) = (v.buf(), g.buf());
                let rows = |base| gemm::Layout { base, ld: c3, s1: t * c3, s2: d };
                let packed = gemm::Layout { base: 0, ld: t, s1: heads * tt, s2: tt };
                let heads_of_y = gemm::Layout { base: 0, ld: c, s1: t * c, s2: d };
                // dP = dY V^T, then the softmax's gradient (with the scale)
                let dp = gpu::alloc_buf(nh * tt);
                gemm::matmul_into((gb, heads_of_y), (qb, rows(2 * c)), (&dp, packed), nh, heads, t, d, t, false, true);
                let ds = k::softmax_scaled_bwd(&dp, probs.buf(), nh * t, t, 0, scale);
                // dQ = dS K, dK = dS^T Q, dV = P^T dY, each into its third of the packed rows
                let dqkv = gpu::alloc_buf(n * t * c3);
                gemm::matmul_into((&ds, packed), (qb, rows(c)), (&dqkv, rows(0)), nh, heads, t, t, d, false, false);
                gemm::matmul_into((&ds, packed), (qb, rows(0)), (&dqkv, rows(c)), nh, heads, t, t, d, true, false);
                gemm::matmul_into((probs.buf(), packed), (gb, heads_of_y), (&dqkv, rows(2 * c)), nh, heads, t, t, d, true, false);
                vec![(*qkv, Tensor::from_buf(v.shape(), dqkv))]
            }
            Op::Linear { x, w, b, wt } => {
                let (vx, vw) = (self.val(*x)?, self.val(*w)?);
                let n = g.shape()[g.ndim() - 1] as isize;
                let kk = vx.shape()[vx.ndim() - 1] as isize;
                let g2 = g.reshape(&[-1, n])?;
                let mut out = Vec::with_capacity(3);
                if self.wants(*x) {
                    out.push((*x, g.matmul_t(vw, false, !*wt)?));
                }
                if self.wants(*w) {
                    let x2 = vx.reshape(&[-1, kk])?;
                    out.push((*w, if *wt { g2.matmul_t(&x2, true, false)? } else { x2.matmul_t(&g2, true, false)? }));
                }
                out.push((*b, g2.sum_axis(0, false)?));
                out
            }
            Op::MaxPool2d { x, k: kk, stride, argmax } => {
                let vx = self.val(*x)?;
                if Tensor::gpu_ok(&[g, argmax]) {
                    let d = pool_dims(vx.shape(), *kk, *stride)?;
                    return Ok(vec![(*x, Tensor::from_buf(vx.shape(), k::pool_bwd(g.buf(), Some(argmax.buf()), d)))]);
                }
                vec![(*x, crate::cpu::max_pool2d_backward(vx.shape(), g, argmax)?)]
            }
            Op::AvgPool2d { x, k, stride } => {
                let vx = self.val(*x)?;
                vec![(*x, avg_pool2d_backward(vx.shape(), g, *k, *stride)?)]
            }
            Op::Mask(a, m) => vec![(*a, g.mul(m)?)],
            Op::Mse(a, b) => {
                let (va, vb) = (self.val(*a)?, self.val(*b)?);
                let d = va.sub(vb)?;
                let n = d.numel().max(1) as f32;
                let gd = if Tensor::gpu_ok(&[&d, g]) { d.mul(g)?.mul_scalar(2.0 / n) } else { d.mul_scalar(2.0 * g.item()? / n) };
                vec![(*a, gd.sum_to_shape(va.shape())?), (*b, gd.mul_scalar(-1.0).sum_to_shape(vb.shape())?)]
            }
            Op::CrossEntropy { logits, target, probs } => {
                let rows = probs.shape()[0];
                let n = rows.max(1) as f32;
                let gz = match target {
                    // softmax - one-hot, per row
                    CeTarget::Classes(cls) => {
                        let c = probs.shape()[1];
                        if Tensor::gpu_ok(&[probs, g]) {
                            Tensor::from_buf(probs.shape(), k::ce_bwd(probs.buf(), cls.buf(), g.buf(), rows, c, 1.0 / n))
                        } else {
                            let s = g.item()? / n;
                            let mut gz = probs.clone();
                            let d = gz.data_mut();
                            for (row, &kb) in cls.data().iter().enumerate() {
                                d[row * c + kb.to_bits() as usize] -= 1.0;
                            }
                            gz.mul_scalar(s)
                        }
                    }
                    // softmax * sum(target) - target, per row
                    CeTarget::Probs(t) => {
                        let ts = t.sum_axis(1, true)?;
                        probs.mul(&ts)?.sub(t)?.mul(g)?.mul_scalar(1.0 / n)
                    }
                };
                vec![(*logits, gz)]
            }
            Op::BceLogits(a, t) => {
                let x = self.val(*a)?;
                if Tensor::gpu_ok(&[x, g]) {
                    let gx = x.unary(Unary::Sigmoid).sub(t)?.mul(g)?.mul_scalar(1.0 / x.numel().max(1) as f32);
                    return Ok(vec![(*a, gx)]);
                }
                let s = g.item()? / x.numel().max(1) as f32;
                let data = x.data().iter().zip(t.data()).map(|(&x, &t)| (sigmoid(x) - t) * s).collect();
                vec![(*a, Tensor::new(x.shape(), data)?)]
            }
            Op::LayerNorm { x, gamma, beta, stats } => {
                let (vx, vg) = (self.val(*x)?, self.val(*gamma)?);
                let d = vg.numel();
                if stats.is_gpu() {
                    let rows = vx.numel() / d;
                    let (dx, dg, db) = k::layer_norm_bwd(g.buf(), vx.buf(), vg.buf(), stats.buf(), rows, d);
                    vec![(*x, Tensor::from_buf(vx.shape(), dx)), (*gamma, Tensor::from_buf(&[d], dg)), (*beta, Tensor::from_buf(&[d], db))]
                } else {
                    let (dx, dg, db) = crate::cpu::layer_norm_backward(g.data(), vx.data(), vg.data(), stats.data(), d);
                    vec![(*x, Tensor::new(vx.shape(), dx)?), (*gamma, Tensor::new(&[d], dg)?), (*beta, Tensor::new(&[d], db)?)]
                }
            }
            Op::BatchNorm { x, gamma, beta, stats } => {
                let (vx, vg) = (self.val(*x)?, self.val(*gamma)?);
                let c = vg.numel();
                let (n, s) = (vx.shape()[0], vx.numel() / (vx.shape()[0] * c).max(1));
                let [dx, dg, db] = k::batch_norm_bwd(g.buf(), vx.buf(), vg.buf(), stats.buf(), n, c, s);
                vec![(*x, Tensor::from_buf(vx.shape(), dx)), (*gamma, Tensor::from_buf(&[c], dg)), (*beta, Tensor::from_buf(&[c], db))]
            }
        })
    }
}

/// A zero tensor of `shape` with `g`'s rows added at positions `idx` of `axis`.
fn scatter_rows(shape: &[usize], axis: usize, idx: &[usize], g: &Tensor) -> Tensor {
    let outer = numel(&shape[..axis]);
    let n = shape[axis];
    let inner = numel(&shape[axis + 1..]);
    if Tensor::gpu_ok(&[g]) && numel(shape) <= gpu::max_elems() && numel(shape) > 0 {
        // for each target row, the rows of g that land on it (no atomics: one
        // thread sums each output value)
        let mut offs = vec![0u32; n + 1];
        for &i in idx {
            offs[i + 1] += 1;
        }
        for i in 0..n {
            offs[i + 1] += offs[i];
        }
        let mut fill = offs.clone();
        let mut list = vec![0u32; idx.len()];
        for (kk, &i) in idx.iter().enumerate() {
            list[fill[i] as usize] = kk as u32;
            fill[i] += 1;
        }
        let (ob, lb) = (gpu::upload_u32(&offs), gpu::upload_u32(&list));
        return Tensor::from_buf(shape, k::scatter(g.buf(), &ob, &lb, outer, n, inner, idx.len()));
    }
    crate::cpu::scatter_rows(shape, (outer, n, inner), idx, g)
}

fn dims4(t: &[usize], what: &str) -> Result<[usize; 4]> {
    match t {
        &[a, b, c, d] => Ok([a, b, c, d]),
        _ => bail!("{what} needs a 4-axis tensor (N, C, H, W), got {}", fmt_shape(t)),
    }
}

fn out_size(n: usize, k: usize, stride: usize, pad: usize) -> Result<usize> {
    if stride == 0 {
        bail!("stride must be at least 1");
    }
    let padded = n + 2 * pad;
    if padded < k {
        bail!("kernel {k} is larger than the input {n} (padding {pad})");
    }
    Ok((padded - k) / stride + 1)
}

/// Patches of `x` [N, C, H, W] as columns: [C*kh*kw, N*OH*OW].
pub fn im2col(x: &Tensor, kh: usize, kw: usize, stride: usize, pad: usize) -> Result<(Tensor, usize, usize)> {
    let [n, c, h, w] = dims4(x.shape(), "convolution")?;
    let (oh, ow) = (out_size(h, kh, stride, pad)?, out_size(w, kw, stride, pad)?);
    let ncols = n * oh * ow;
    let total = c * kh * kw * ncols;
    if Tensor::gpu_ok(&[x]) && total > 0 && total <= gpu::max_elems() {
        let b = k::im2col(x.buf(), [n, c, h, w, kh, kw, stride, pad, oh, ow]);
        return Ok((Tensor::from_buf(&[c * kh * kw, ncols], b), oh, ow));
    }
    let mut cols = vec![0.0f32; total];
    let xd = x.data();
    for ci in 0..c {
        for i in 0..kh {
            for j in 0..kw {
                let row = (ci * kh + i) * kw + j;
                let dst = &mut cols[row * ncols..(row + 1) * ncols];
                for b in 0..n {
                    let plane = &xd[(b * c + ci) * h * w..(b * c + ci + 1) * h * w];
                    for oy in 0..oh {
                        let iy = (oy * stride + i) as isize - pad as isize;
                        if iy < 0 || iy >= h as isize {
                            continue;
                        }
                        let src = &plane[iy as usize * w..(iy as usize + 1) * w];
                        let base = (b * oh + oy) * ow;
                        for ox in 0..ow {
                            let ix = (ox * stride + j) as isize - pad as isize;
                            if ix >= 0 && ix < w as isize {
                                dst[base + ox] = src[ix as usize];
                            }
                        }
                    }
                }
            }
        }
    }
    Ok((Tensor::new(&[c * kh * kw, ncols], cols)?, oh, ow))
}

/// The inverse gather of [`im2col`]: adds columns back into an [N, C, H, W] tensor.
fn col2im(cols: &Tensor, shape: [usize; 4], kh: usize, kw: usize, stride: usize, pad: usize) -> Result<Tensor> {
    let [n, c, h, w] = shape;
    let (oh, ow) = (out_size(h, kh, stride, pad)?, out_size(w, kw, stride, pad)?);
    let ncols = n * oh * ow;
    let total = n * c * h * w;
    if Tensor::gpu_ok(&[cols]) && total > 0 && total <= gpu::max_elems() {
        return Ok(Tensor::from_buf(&shape, k::col2im(cols.buf(), [n, c, h, w, kh, kw, stride, pad, oh, ow])));
    }
    let mut x = vec![0.0f32; total];
    let cd = cols.data();
    for ci in 0..c {
        for i in 0..kh {
            for j in 0..kw {
                let row = (ci * kh + i) * kw + j;
                let src = &cd[row * ncols..(row + 1) * ncols];
                for b in 0..n {
                    let plane = &mut x[(b * c + ci) * h * w..(b * c + ci + 1) * h * w];
                    for oy in 0..oh {
                        let iy = (oy * stride + i) as isize - pad as isize;
                        if iy < 0 || iy >= h as isize {
                            continue;
                        }
                        let base = (b * oh + oy) * ow;
                        for ox in 0..ow {
                            let ix = (ox * stride + j) as isize - pad as isize;
                            if ix >= 0 && ix < w as isize {
                                plane[iy as usize * w + ix as usize] += src[base + ox];
                            }
                        }
                    }
                }
            }
        }
    }
    Tensor::new(&[n, c, h, w], x)
}

/// Convolution as one matrix product (so it runs on the GPU when that is on):
/// returns the output [N, O, OH, OW] and what backward needs: the input itself
/// on the threaded CPU path, else the im2col columns.
pub fn conv2d_forward(x: &Tensor, w: &Tensor, stride: usize, pad: usize) -> Result<(Tensor, Tensor)> {
    if let Some(r) = crate::cpu::conv2d_forward(x, w, stride, pad) {
        return r;
    }
    let [n, c, _, _] = dims4(x.shape(), "conv2d input")?;
    let [o, wc, kh, kw] = dims4(w.shape(), "conv2d weight")?;
    if c != wc {
        bail!("conv2d: input has {c} channels, the weight expects {wc}");
    }
    let (cols, oh, ow) = im2col(x, kh, kw, stride, pad)?;
    let wf = w.reshape(&[o as isize, (c * kh * kw) as isize])?;
    let out = wf.matmul(&cols)?; // [O, N*OH*OW]
    let out = out.reshape(&[o as isize, n as isize, oh as isize, ow as isize])?.permute(&[1, 0, 2, 3])?;
    Ok((out, cols))
}

/// The gradients of the input and of the weight, each only when asked for (the
/// first layer's input, the data, needs none).
/// Whether a GPU result of `n` values fits in one buffer.
fn fits_gpu(n: usize) -> bool {
    n > 0 && n <= gpu::max_elems()
}

/// The sizes of a convolution that runs on the GPU without a patch matrix;
/// `None` when it runs elsewhere (an error when the shapes do not fit).
fn gpu_conv_dims(x: &Tensor, w: &Tensor, b: Option<&Tensor>, stride: usize, pad: usize) -> Result<Option<k::Conv>> {
    let on: Vec<&Tensor> = [x, w].into_iter().chain(b).collect();
    if !Tensor::gpu_ok(&on) {
        return Ok(None);
    }
    let [n, c, h, wd] = dims4(x.shape(), "conv2d input")?;
    let [o, wc, kh, kw] = dims4(w.shape(), "conv2d weight")?;
    if c != wc {
        bail!("conv2d: input has {c} channels, the weight expects {wc}");
    }
    if b.is_some_and(|b| b.numel() != o) {
        bail!("conv2d: a bias of {} values for {o} output channels", b.map_or(0, Tensor::numel));
    }
    let (oh, ow) = (out_size(h, kh, stride, pad)?, out_size(wd, kw, stride, pad)?);
    let fits = fits_gpu(n * o * oh * ow) && kh < 65536 && kw < 65536 && (oh * ow).div_ceil(32) <= 65535 && o.div_ceil(32) <= 65535;
    Ok(fits.then_some(k::Conv { n, c, h, w: wd, o, kh, kw, stride, pad_h: pad, pad_w: pad, oh, ow }))
}

#[allow(clippy::too_many_arguments)]
fn conv2d_backward(
    xs: &[usize],
    w: &Tensor,
    cols: Option<&Tensor>,
    g: &Tensor,
    stride: usize,
    pad: usize,
    want_x: bool,
    want_w: bool,
) -> Result<(Option<Tensor>, Option<Tensor>)> {
    // the GPU path keeps nothing (it reads the input from the graph); the CPU path saved its input here
    if let Some(saved) = cols
        && let Some(r) = crate::cpu::conv2d_backward(xs, w, saved, g, stride, pad, want_x, want_w)
    {
        return r;
    }
    let [o, c, kh, kw] = dims4(w.shape(), "conv2d weight")?;
    let g2 = g.permute(&[1, 0, 2, 3])?.reshape(&[o as isize, -1])?; // [O, N*OH*OW]
    let gw = match cols {
        Some(cols) if want_w => Some(g2.matmul_t(cols, false, true)?.reshape_dims(w.shape())?),
        _ => None,
    };
    let gx = if want_x {
        let wf = w.reshape(&[o as isize, (c * kh * kw) as isize])?;
        let gcols = wf.matmul_t(&g2, true, false)?;
        Some(col2im(&gcols, dims4(xs, "conv2d input")?, kh, kw, stride, pad)?)
    } else {
        None
    };
    Ok((gx, gw))
}

/// (planes, h, w, k, stride, oh, ow) of a pooling over [N, C, H, W].
fn pool_dims(xs: &[usize], k: usize, stride: usize) -> Result<[usize; 7]> {
    let [n, c, h, w] = dims4(xs, "pooling")?;
    Ok([n * c, h, w, k, stride, out_size(h, k, stride, 0)?, out_size(w, k, stride, 0)?])
}

/// The output and, per output, the flat index of the input that won (as the bits of each value).
fn max_pool2d_forward(x: &Tensor, k: usize, stride: usize) -> Result<(Tensor, Tensor)> {
    if let Some(r) = crate::cpu::max_pool2d(x, k, stride) {
        return r;
    }
    let [n, c, h, w] = dims4(x.shape(), "max pooling")?;
    let (oh, ow) = (out_size(h, k, stride, 0)?, out_size(w, k, stride, 0)?);
    if Tensor::gpu_ok(&[x]) && n * c * oh * ow > 0 {
        let (o, arg) = crate::gpu::kernels::maxpool(x.buf(), pool_dims(x.shape(), k, stride)?);
        return Ok((Tensor::from_buf(&[n, c, oh, ow], o), Tensor::from_buf(&[n, c, oh, ow], arg)));
    }
    let mut out = Vec::with_capacity(n * c * oh * ow);
    let mut arg = Vec::with_capacity(n * c * oh * ow);
    let xd = x.data();
    for p in 0..n * c {
        let base = p * h * w;
        for oy in 0..oh {
            for ox in 0..ow {
                let mut best = base + oy * stride * w + ox * stride;
                for i in 0..k {
                    for j in 0..k {
                        let at = base + (oy * stride + i) * w + ox * stride + j;
                        if xd[at] > xd[best] {
                            best = at;
                        }
                    }
                }
                out.push(xd[best]);
                arg.push(f32::from_bits(best as u32));
            }
        }
    }
    Ok((Tensor::new(&[n, c, oh, ow], out)?, Tensor::new(&[n, c, oh, ow], arg)?))
}

fn avg_pool2d_forward(x: &Tensor, k: usize, stride: usize) -> Result<Tensor> {
    let [n, c, h, w] = dims4(x.shape(), "average pooling")?;
    let (oh, ow) = (out_size(h, k, stride, 0)?, out_size(w, k, stride, 0)?);
    if Tensor::gpu_ok(&[x]) && n * c * oh * ow > 0 {
        return Ok(Tensor::from_buf(&[n, c, oh, ow], crate::gpu::kernels::avgpool(x.buf(), pool_dims(x.shape(), k, stride)?)));
    }
    let inv = 1.0 / (k * k) as f32;
    let xd = x.data();
    let mut out = Vec::with_capacity(n * c * oh * ow);
    for p in 0..n * c {
        let base = p * h * w;
        for oy in 0..oh {
            for ox in 0..ow {
                let mut s = 0.0;
                for i in 0..k {
                    for j in 0..k {
                        s += xd[base + (oy * stride + i) * w + ox * stride + j];
                    }
                }
                out.push(s * inv);
            }
        }
    }
    Tensor::new(&[n, c, oh, ow], out)
}

fn avg_pool2d_backward(xs: &[usize], g: &Tensor, k: usize, stride: usize) -> Result<Tensor> {
    let [n, c, h, w] = dims4(xs, "average pooling")?;
    let (oh, ow) = (out_size(h, k, stride, 0)?, out_size(w, k, stride, 0)?);
    if Tensor::gpu_ok(&[g]) && n * c * h * w > 0 {
        return Ok(Tensor::from_buf(xs, crate::gpu::kernels::pool_bwd(g.buf(), None, pool_dims(xs, k, stride)?)));
    }
    let inv = 1.0 / (k * k) as f32;
    let mut gx = vec![0.0f32; n * c * h * w];
    let gd = g.data();
    for p in 0..n * c {
        let base = p * h * w;
        for oy in 0..oh {
            for ox in 0..ow {
                let v = gd[(p * oh + oy) * ow + ox] * inv;
                for i in 0..k {
                    for j in 0..k {
                        gx[base + (oy * stride + i) * w + ox * stride + j] += v;
                    }
                }
            }
        }
    }
    Tensor::new(xs, gx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng;

    /// Compares backward's gradient of `f` with central differences, for every input.
    fn check(inputs: &[Tensor], f: impl Fn(&mut Graph, &[usize]) -> usize) {
        let mut g = Graph::new();
        let ids: Vec<usize> = inputs.iter().map(|t| g.leaf(t.clone(), true)).collect();
        let out = f(&mut g, &ids);
        g.backward(out).unwrap();
        let eps = 1e-2f32;
        for (k, t) in inputs.iter().enumerate() {
            let analytic = g.grad(ids[k]).unwrap().unwrap().clone();
            for i in 0..t.numel() {
                let eval = |delta: f32| -> f64 {
                    let mut g2 = Graph::new();
                    let ids2: Vec<usize> = inputs
                        .iter()
                        .enumerate()
                        .map(|(j, t)| {
                            let mut t = t.clone();
                            if j == k {
                                t.data_mut()[i] += delta;
                            }
                            g2.leaf(t, true)
                        })
                        .collect();
                    let o = f(&mut g2, &ids2);
                    g2.value(o).unwrap().sum() as f64
                };
                let num = ((eval(eps) - eval(-eps)) / (2.0 * eps as f64)) as f32;
                let a = analytic.data()[i];
                let tol = 2e-2 * (1.0 + num.abs().max(a.abs()));
                assert!((a - num).abs() <= tol, "input {k} element {i}: backward {a}, numeric {num}");
            }
        }
    }

    fn rnd(shape: &[usize]) -> Tensor {
        Tensor::randn(shape)
    }

    #[test]
    fn grads_of_broadcast_arithmetic() {
        rng::seed(1);
        check(&[rnd(&[3, 4]), rnd(&[4])], |g, x| {
            let a = g.add(x[0], x[1]).unwrap();
            let m = g.mul(a, x[1]).unwrap();
            let s = g.sub(m, x[0]).unwrap();
            g.sum(s).unwrap()
        });
        let pos = Tensor::rand(&[2, 3]).add_scalar(0.5);
        check(&[rnd(&[2, 3]), pos], |g, x| {
            let d = g.div(x[0], x[1]).unwrap();
            g.sum(d).unwrap()
        });
    }

    #[test]
    fn grads_of_unary_functions() {
        rng::seed(2);
        for u in [
            Unary::Tanh,
            Unary::Sigmoid,
            Unary::Exp,
            Unary::Gelu,
            Unary::Silu,
            Unary::Softplus,
            Unary::Sin,
            Unary::Elu(1.0),
            Unary::PowS(3.0),
            Unary::MulS(2.5),
        ] {
            check(&[rnd(&[5])], move |g, x| {
                let y = g.unary(x[0], u).unwrap();
                g.sum(y).unwrap()
            });
        }
        check(&[Tensor::rand(&[5]).add_scalar(0.5)], |g, x| {
            let y = g.unary(x[0], Unary::Log).unwrap();
            let z = g.unary(x[0], Unary::Sqrt).unwrap();
            let s = g.add(y, z).unwrap();
            g.sum(s).unwrap()
        });
    }

    #[test]
    fn grads_of_matmul_in_all_shapes() {
        rng::seed(3);
        check(&[rnd(&[3, 4]), rnd(&[4, 2])], |g, x| {
            let y = g.matmul(x[0], x[1]).unwrap();
            g.sum(y).unwrap()
        });
        check(&[rnd(&[2, 3, 4]), rnd(&[4, 2])], |g, x| {
            let y = g.matmul(x[0], x[1]).unwrap();
            let t = g.unary(y, Unary::Tanh).unwrap();
            g.sum(t).unwrap()
        });
        check(&[rnd(&[2, 3, 4]), rnd(&[2, 4, 5])], |g, x| {
            let y = g.matmul(x[0], x[1]).unwrap();
            let t = g.unary(y, Unary::Sin).unwrap();
            g.sum(t).unwrap()
        });
        check(&[rnd(&[4]), rnd(&[4, 3])], |g, x| {
            let y = g.matmul(x[0], x[1]).unwrap();
            let t = g.unary(y, Unary::Tanh).unwrap();
            g.sum(t).unwrap()
        });
        check(&[rnd(&[3, 4]), rnd(&[4])], |g, x| {
            let y = g.matmul(x[0], x[1]).unwrap();
            let t = g.unary(y, Unary::Tanh).unwrap();
            g.sum(t).unwrap()
        });
        // attention's (N, H, T, D) x (N, H, D, T) stacks
        check(&[rnd(&[2, 2, 3, 4]), rnd(&[2, 2, 3, 4])], |g, x| {
            let kt = g.transpose(x[1], -2, -1).unwrap();
            let y = g.matmul(x[0], kt).unwrap();
            let t = g.unary(y, Unary::Sin).unwrap();
            g.sum(t).unwrap()
        });
    }

    #[test]
    fn causal_softmax_masks_the_future_and_has_softmax_grads() {
        rng::seed(8);
        let mut g = Graph::new();
        let x = g.leaf(rnd(&[2, 3, 3]), false);
        let y = g.causal_softmax(x).unwrap();
        let v = g.value(y).unwrap();
        for b in 0..2 {
            for i in 0..3 {
                let row: Vec<f32> = (0..3).map(|j| v.get(&[b, i, j]).unwrap()).collect();
                assert!((row.iter().sum::<f32>() - 1.0).abs() < 1e-6);
                assert!(row[i as usize + 1..].iter().all(|&p| p == 0.0), "row {i} sees the future: {row:?}");
            }
        }
        // two queries over four keys (a cache of two earlier positions): row 0 sees 3 keys
        let x2 = g.leaf(rnd(&[2, 4]), false);
        let y2 = g.causal_softmax(x2).unwrap();
        let v2 = g.value(y2).unwrap();
        assert_eq!(v2.get(&[0, 3]).unwrap(), 0.0);
        assert!(v2.get(&[1, 3]).unwrap() > 0.0);
        let w = rnd(&[2, 4, 4]);
        check(&[rnd(&[2, 4, 4])], move |g, x| {
            let s = g.causal_softmax(x[0]).unwrap();
            let c = g.leaf(w.clone(), false);
            let m = g.mul(s, c).unwrap();
            g.sum(m).unwrap()
        });
    }

    #[test]
    fn grads_of_reductions_and_shapes() {
        rng::seed(4);
        check(&[rnd(&[3, 4])], |g, x| {
            let m = g.mean_axis(x[0], 0, false).unwrap();
            let v = g.var_axis(x[0], 1, true).unwrap();
            let mx = g.max_axis(x[0], 1, false).unwrap();
            let a = g.sum(m).unwrap();
            let b = g.sum(v).unwrap();
            let c = g.sum(mx).unwrap();
            let ab = g.add(a, b).unwrap();
            g.add(ab, c).unwrap()
        });
        check(&[rnd(&[2, 3, 4])], |g, x| {
            let p = g.permute(x[0], &[2, 0, 1]).unwrap();
            let r = g.reshape(p, &[4, -1]).unwrap();
            let s = g.slice(r, 1, 1, 5, 2).unwrap();
            let t = g.unary(s, Unary::Tanh).unwrap();
            g.sum(t).unwrap()
        });
        check(&[rnd(&[2, 3]), rnd(&[2, 2])], |g, x| {
            let c = g.concat(&[x[0], x[1]], 1).unwrap();
            let t = g.unary(c, Unary::Sin).unwrap();
            g.sum(t).unwrap()
        });
        check(&[rnd(&[5, 3])], |g, x| {
            let e = g.select(x[0], 0, &[1, 1, 4]).unwrap();
            let t = g.unary(e, Unary::Tanh).unwrap();
            g.sum(t).unwrap()
        });
    }

    #[test]
    fn fused_layer_norm_matches_the_composite_form() {
        rng::seed(9);
        // a small one on one thread, one large enough for the threaded passes
        for shape in [vec![3usize, 5, 8], vec![70, 13, 37]] {
            let d = *shape.last().unwrap();
            let (x, gamma, beta) = (rnd(&shape).mul_scalar(3.0).add_scalar(1.5), rnd(&[d]), rnd(&[d]));
            let up = rnd(&shape);
            let run = |fused: bool| {
                let mut g = Graph::new();
                let ids = [g.leaf_placed(x.clone(), true), g.leaf_placed(gamma.clone(), true), g.leaf_placed(beta.clone(), true)];
                let y = if fused { g.layer_norm(ids[0], ids[1], ids[2], 1e-5) } else { g.layer_norm_composite(ids[0], ids[1], ids[2], 1e-5) }.unwrap();
                // a weighted sum, so every output value has its own gradient
                let w = g.leaf_placed(up.clone(), false);
                let p = g.mul(y, w).unwrap();
                let s = g.sum(p).unwrap();
                g.backward(s).unwrap();
                let grads: Vec<Tensor> = ids.iter().map(|&i| g.grad(i).unwrap().unwrap().clone()).collect();
                (g.value(y).unwrap().clone(), grads)
            };
            let (y1, g1) = run(true);
            let (y2, g2) = run(false);
            let close = |a: &Tensor, b: &Tensor, what: &str| {
                assert_eq!(a.shape(), b.shape(), "{what}");
                for (i, (p, q)) in a.data().iter().zip(b.data()).enumerate() {
                    assert!((p - q).abs() <= 1e-4 * (1.0 + q.abs()), "{shape:?} {what} {i}: {p} vs {q}");
                }
            };
            close(&y1, &y2, "output");
            for (k, what) in ["x grad", "gamma grad", "beta grad"].iter().enumerate() {
                close(&g1[k], &g2[k], what);
            }
        }
        // and the fused form against central differences
        check(&[rnd(&[3, 6]), rnd(&[6]), rnd(&[6])], |g, x| {
            let y = g.layer_norm(x[0], x[1], x[2], 1e-5).unwrap();
            let t = g.unary(y, Unary::Tanh).unwrap();
            g.sum(t).unwrap()
        });
    }

    #[test]
    fn grads_of_softmax_family_and_losses() {
        rng::seed(5);
        let w = rnd(&[2, 4]);
        check(&[rnd(&[2, 4])], move |g, x| {
            let s = g.softmax(x[0], 1).unwrap();
            let c = g.leaf(w.clone(), false);
            let m = g.mul(s, c).unwrap();
            g.sum(m).unwrap()
        });
        let w2 = rnd(&[3, 4]);
        check(&[rnd(&[3, 4])], move |g, x| {
            let s = g.log_softmax(x[0], -1).unwrap();
            let c = g.leaf(w2.clone(), false);
            let m = g.mul(s, c).unwrap();
            g.sum(m).unwrap()
        });
        let target = Tensor::from_vec(vec![2.0, 0.0, 1.0]);
        check(&[rnd(&[3, 4])], move |g, x| g.cross_entropy(x[0], &target).unwrap());
        let soft = Tensor::rand(&[3, 4]).softmax(1).unwrap();
        check(&[rnd(&[3, 4])], move |g, x| g.cross_entropy(x[0], &soft).unwrap());
        // a language model's (N, T, V) logits against (N, T) token numbers
        let tokens = Tensor::parse("[[1, 0, 4], [2, 2, 3]]").unwrap();
        check(&[rnd(&[2, 3, 5])], move |g, x| g.cross_entropy(x[0], &tokens).unwrap());
        check(&[rnd(&[3, 2]), rnd(&[3, 2])], |g, x| g.mse(x[0], x[1]).unwrap());
        let bt = Tensor::from_vec(vec![1.0, 0.0, 1.0, 0.0]);
        check(&[rnd(&[4])], move |g, x| g.bce_with_logits(x[0], &bt).unwrap());
    }

    #[test]
    fn grads_of_convolution_and_pooling() {
        rng::seed(6);
        check(&[rnd(&[2, 2, 5, 5]), rnd(&[3, 2, 3, 3])], |g, x| {
            let y = g.conv2d(x[0], x[1], 1, 1).unwrap();
            let t = g.unary(y, Unary::Tanh).unwrap();
            g.sum(t).unwrap()
        });
        check(&[rnd(&[1, 1, 6, 6]), rnd(&[2, 1, 2, 2])], |g, x| {
            let y = g.conv2d(x[0], x[1], 2, 0).unwrap();
            let t = g.unary(y, Unary::Sin).unwrap();
            g.sum(t).unwrap()
        });
        check(&[rnd(&[1, 2, 4, 4])], |g, x| {
            let y = g.avg_pool2d(x[0], 2, 2).unwrap();
            let t = g.unary(y, Unary::Tanh).unwrap();
            g.sum(t).unwrap()
        });
        // max pooling: distinct values so the winner does not change under the probe
        let mut v = Tensor::arange(0.0, 16.0, 1.0).unwrap().reshape(&[1, 1, 4, 4]).unwrap();
        v.data_mut().reverse();
        check(&[v], |g, x| {
            let y = g.max_pool2d(x[0], 2, 2).unwrap();
            let t = g.unary(y, Unary::Sin).unwrap();
            g.sum(t).unwrap()
        });
    }

    #[test]
    fn conv_matches_direct_sum() {
        rng::seed(7);
        let x = rnd(&[1, 2, 4, 4]);
        let w = rnd(&[1, 2, 3, 3]);
        let (y, _) = conv2d_forward(&x, &w, 1, 0).unwrap();
        assert_eq!(y.shape(), &[1, 1, 2, 2]);
        let mut direct = 0.0;
        for c in 0..2 {
            for i in 0..3 {
                for j in 0..3 {
                    direct += x.get(&[0, c, i as isize, j as isize + 1]).unwrap() * w.get(&[0, c, i as isize, j as isize]).unwrap();
                }
            }
        }
        assert!((y.get(&[0, 0, 0, 1]).unwrap() - direct).abs() < 1e-4);
    }

    #[test]
    fn gradients_accumulate_and_collect_frees() {
        let mut g = Graph::new();
        let w = g.leaf(Tensor::from_vec(vec![1.0, 2.0]), true);
        g.set_keep(w, true).unwrap();
        let m = g.mark();
        for _ in 0..2 {
            let y = g.mul(w, w).unwrap();
            let s = g.sum(y).unwrap();
            g.backward(s).unwrap();
        }
        assert_eq!(g.grad(w).unwrap().unwrap().data(), &[4.0, 8.0]);
        assert!(g.collect(m) > 0);
        assert_eq!(g.live(), 1);
    }

    #[test]
    fn freed_input_is_reported() {
        let mut g = Graph::new();
        let a = g.leaf(Tensor::from_vec(vec![1.0]), true);
        let b = g.unary(a, Unary::Exp).unwrap();
        let c = g.unary(b, Unary::Exp).unwrap();
        g.free(b);
        let _reuse = g.leaf(Tensor::scalar(0.0), false);
        assert!(g.backward(c).is_err());
    }

    #[test]
    fn no_grad_records_nothing() {
        let mut g = Graph::new();
        let a = g.leaf(Tensor::from_vec(vec![1.0]), true);
        g.set_grad_enabled(false);
        let b = g.unary(a, Unary::Exp).unwrap();
        assert!(!g.requires_grad(b).unwrap());
        assert!(g.backward(b).is_err());
    }
}
