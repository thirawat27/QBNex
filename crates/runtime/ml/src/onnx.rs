//! Running ONNX models: a protobuf reader for `.onnx` files and an executor for
//! their graphs (inference only).
//!
//! ONNX is the file format PyTorch (`torch.onnx.export`), TensorFlow (tf2onnx),
//! scikit-learn (skl2onnx) and most other frameworks export trained models to.
//! [`Model::load`] reads one, checks that every operator in it is one this
//! executor runs (an unknown operator fails at load time, naming it), and
//! [`Model::run`] computes the outputs from named inputs.
//!
//! Every value is an `f32` [`Tensor`]. Integer and bool tensors (shapes,
//! indices, masks) are `f32` too, tagged with a [`Kind`] so integer division
//! and comparisons behave as ONNX says; integers are exact up to 2^24, which
//! covers shapes, token ids and indices. Matrix products (MatMul, Gemm and the
//! convolutions) go through [`crate::backend::matmul`], so large ones run on
//! the GPU when one is available.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use crate::tensor::Tensor;
use crate::{MlError, Result, bail};

mod ops;
mod proto;
mod spatial;

/// How a value's numbers are meant (all are stored as `f32`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Float,
    Int,
    Bool,
}

/// A tensor flowing through the graph.
#[derive(Clone, Debug)]
pub struct Value {
    pub t: Tensor,
    pub kind: Kind,
}

impl Value {
    pub fn float(t: Tensor) -> Value {
        Value { t, kind: Kind::Float }
    }
    pub fn int(t: Tensor) -> Value {
        Value { t, kind: Kind::Int }
    }
    pub fn bool(t: Tensor) -> Value {
        Value { t, kind: Kind::Bool }
    }
}

/// One size of a declared input or output shape.
#[derive(Clone, Debug, PartialEq)]
pub enum Dim {
    Size(i64),
    /// A size chosen at run time, such as "batch".
    Named(String),
    Any,
}

/// A graph input or output as the file declares it.
#[derive(Clone, Debug)]
pub struct Port {
    pub name: String,
    /// The ONNX element type (1 = float, 7 = int64, ...).
    pub elem: i32,
    /// `None` when the file gives no shape.
    pub dims: Option<Vec<Dim>>,
}

impl Port {
    /// `"x: float (batch, 3, 224, 224)"`.
    pub fn describe(&self) -> String {
        format!("{}: {} {}", self.name, proto::type_name(self.elem), self.shape_text())
    }

    /// `"(batch, 3, 224, 224)"`; `"?"` when the file gives no shape.
    pub fn shape_text(&self) -> String {
        let Some(dims) = &self.dims else { return "?".into() };
        let parts: Vec<String> = dims
            .iter()
            .map(|d| match d {
                Dim::Size(n) => n.to_string(),
                Dim::Named(s) => s.clone(),
                Dim::Any => "?".into(),
            })
            .collect();
        if parts.len() == 1 { format!("({},)", parts[0]) } else { format!("({})", parts.join(", ")) }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Attr {
    Float(f32),
    Int(i64),
    Str(String),
    Tensor(Value),
    Floats(Vec<f32>),
    Ints(Vec<i64>),
    /// Strings and the other kinds no supported operator reads.
    Other,
    /// A subgraph (If, Loop, Scan): not run here.
    Graph,
}

#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub op: String,
    pub domain: String,
    pub name: String,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub attrs: HashMap<String, Attr>,
}

impl Node {
    pub(crate) fn int(&self, key: &str, default: i64) -> i64 {
        match self.attrs.get(key) {
            Some(Attr::Int(v)) => *v,
            Some(Attr::Float(v)) => *v as i64,
            _ => default,
        }
    }

    pub(crate) fn float(&self, key: &str, default: f32) -> f32 {
        match self.attrs.get(key) {
            Some(Attr::Float(v)) => *v,
            Some(Attr::Int(v)) => *v as f32,
            _ => default,
        }
    }

    pub(crate) fn text(&self, key: &str, default: &str) -> String {
        match self.attrs.get(key) {
            Some(Attr::Str(s)) => s.clone(),
            _ => default.to_string(),
        }
    }

    pub(crate) fn ints(&self, key: &str) -> Option<Vec<i64>> {
        match self.attrs.get(key) {
            Some(Attr::Ints(v)) => Some(v.clone()),
            Some(Attr::Int(v)) => Some(vec![*v]),
            _ => None,
        }
    }

    pub(crate) fn floats(&self, key: &str) -> Option<Vec<f32>> {
        match self.attrs.get(key) {
            Some(Attr::Floats(v)) => Some(v.clone()),
            Some(Attr::Float(v)) => Some(vec![*v]),
            _ => None,
        }
    }

    pub(crate) fn tensor(&self, key: &str) -> Option<&Value> {
        match self.attrs.get(key) {
            Some(Attr::Tensor(v)) => Some(v),
            _ => None,
        }
    }

    pub(crate) fn has(&self, key: &str) -> bool {
        self.attrs.contains_key(key)
    }

    /// Whether output `i` is wanted (an empty name means it is not).
    pub(crate) fn wants(&self, i: usize) -> bool {
        self.outputs.get(i).is_some_and(|s| !s.is_empty())
    }
}

/// The operators this executor runs (default ONNX domain).
pub const SUPPORTED_OPS: &[&str] = &[
    "Abs", "Acos", "Acosh", "Add", "And", "ArgMax", "ArgMin", "Asin", "Asinh", "Atan", "Atanh", "AveragePool",
    "BatchNormalization", "Cast", "CastLike", "Ceil", "Celu", "Clip", "Concat", "Constant", "ConstantOfShape", "Conv",
    "ConvTranspose", "Cos", "Cosh", "CumSum", "DepthToSpace", "Div", "Dropout", "Elu", "Equal", "Erf", "Exp", "Expand",
    "Flatten", "Floor", "Gather", "GatherElements", "Gelu", "Gemm", "GlobalAveragePool", "GlobalMaxPool", "Greater",
    "GreaterOrEqual", "GroupNormalization", "HardSigmoid", "HardSwish", "Hardmax", "Identity", "InstanceNormalization",
    "IsInf", "IsNaN", "LayerNormalization", "LeakyRelu", "Less", "LessOrEqual", "Log", "LogSoftmax", "MatMul", "Max",
    "MaxPool", "Mean", "Min", "Mish", "Mod", "Mul", "Neg", "NonZero", "Not", "Or", "PRelu", "Pad", "Pow", "Range",
    "Reciprocal", "ReduceL1", "ReduceL2", "ReduceLogSum", "ReduceLogSumExp", "ReduceMax", "ReduceMean", "ReduceMin",
    "ReduceProd", "ReduceSum", "ReduceSumSquare", "Relu", "Reshape", "Resize", "Round", "Selu", "Shape", "Sigmoid",
    "Sign", "Sin", "Sinh", "Size", "Slice", "Softmax", "Softplus", "Softsign", "SpaceToDepth", "Split", "Sqrt",
    "Squeeze", "Sub", "Sum", "Tan", "Tanh", "ThresholdedRelu", "Tile", "TopK", "Transpose", "Trilu", "Unsqueeze",
    "Upsample", "Where", "Xor",
];

/// A loaded ONNX model.
pub struct Model {
    pub ir_version: i64,
    /// The version of the default ONNX operator set the model was made for.
    pub opset: i64,
    pub producer: String,
    /// The inputs a caller gives (graph inputs that are not weights).
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
    nodes: Vec<Node>,
    consts: HashMap<String, Value>,
    /// For each node, the values no later node needs (freed after it runs).
    drops: Vec<Vec<String>>,
}

impl Model {
    /// Reads an `.onnx` file; weights stored in separate files are looked up
    /// next to it.
    pub fn load(path: &Path) -> Result<Model> {
        let buf = std::fs::read(path).map_err(|e| MlError(format!("cannot read {}: {e}", path.display())))?;
        let dir = path.parent().unwrap_or(Path::new("."));
        Model::from_bytes(&buf, dir)
    }

    /// Reads a model from the bytes of an `.onnx` file; `dir` is where
    /// external weight files are.
    pub fn from_bytes(buf: &[u8], dir: &Path) -> Result<Model> {
        let parts = proto::model(buf, dir)?;
        let opset = parts.opsets.iter().find(|(d, _)| d.is_empty() || d == "ai.onnx").map_or(21, |(_, v)| *v);
        let g = parts.graph;

        let mut unknown: Vec<String> = Vec::new();
        for n in &g.nodes {
            let known = (n.domain.is_empty() || n.domain == "ai.onnx") && SUPPORTED_OPS.contains(&n.op.as_str());
            if !known {
                let what = if n.domain.is_empty() || n.domain == "ai.onnx" { n.op.clone() } else { format!("{}:{}", n.domain, n.op) };
                if !unknown.contains(&what) {
                    unknown.push(what);
                }
            }
            if n.attrs.values().any(|a| matches!(a, Attr::Graph)) && !unknown.contains(&n.op) {
                unknown.push(n.op.clone());
            }
        }
        if !unknown.is_empty() {
            unknown.sort();
            bail!("this ONNX model uses operators qb-ml does not run: {}", unknown.join(", "));
        }

        let mut consts: HashMap<String, Value> = HashMap::new();
        for (name, v) in g.inits {
            consts.insert(name, v);
        }
        let inputs: Vec<Port> = g.inputs.into_iter().filter(|p| !consts.contains_key(&p.name)).collect();
        let mut m = Model { ir_version: parts.ir_version, opset, producer: parts.producer, inputs, outputs: g.outputs, nodes: Vec::new(), consts, drops: Vec::new() };
        m.nodes = m.order(g.nodes)?;
        m.prepare();
        m.plan_drops();
        Ok(m)
    }

    /// The nodes in an order where each runs after the nodes it reads from
    /// (files are meant to be in that order already; this also accepts those
    /// that are not).
    fn order(&self, nodes: Vec<Node>) -> Result<Vec<Node>> {
        let mut known: HashSet<String> = self.consts.keys().cloned().collect();
        known.extend(self.inputs.iter().map(|p| p.name.clone()));
        known.insert(String::new());
        let mut pending: Vec<Option<Node>> = nodes.into_iter().map(Some).collect();
        let mut out = Vec::with_capacity(pending.len());
        loop {
            let mut progressed = false;
            for slot in pending.iter_mut() {
                let ready = slot.as_ref().is_some_and(|n| n.inputs.iter().all(|i| known.contains(i)));
                if ready && let Some(n) = slot.take() {
                    known.extend(n.outputs.iter().cloned());
                    out.push(n);
                    progressed = true;
                }
            }
            if !progressed {
                break;
            }
        }
        let stuck: Vec<&Node> = pending.iter().flatten().collect();
        if let Some(n) = stuck.first() {
            let missing: Vec<&String> = n.inputs.iter().filter(|i| !known.contains(*i)).collect();
            bail!("ONNX node {} ({}) reads {:?}, which nothing in the model makes", n.name, n.op, missing);
        }
        Ok(out)
    }

    /// Work done once at load time instead of on every run.
    fn prepare(&mut self) {
        for i in 0..self.nodes.len() {
            // Gemm with transB = 1 (every exported Linear layer): keep the
            // weight transposed so a run multiplies without copying it first
            let n = &self.nodes[i];
            if n.op == "Gemm" && n.int("transB", 0) == 1 && n.inputs.len() > 1 {
                let wname = n.inputs[1].clone();
                let used_elsewhere = self.nodes.iter().enumerate().any(|(j, m)| j != i && m.inputs.contains(&wname));
                if let Some(w) = self.consts.get(&wname)
                    && w.t.ndim() == 2
                    && let Ok(t) = w.t.t()
                {
                    let v = Value { t, kind: w.kind };
                    let name = if used_elsewhere { format!("{wname}\u{0}transposed") } else { wname.clone() };
                    self.consts.insert(name.clone(), v);
                    let n = &mut self.nodes[i];
                    n.inputs[1] = name;
                    n.attrs.insert("transB".into(), Attr::Int(0));
                }
            }
        }
    }

    fn plan_drops(&mut self) {
        let keep: HashSet<&str> = self.outputs.iter().map(|p| p.name.as_str()).collect();
        let mut last: HashMap<&str, usize> = HashMap::new();
        for (i, n) in self.nodes.iter().enumerate() {
            for name in n.inputs.iter().chain(&n.outputs) {
                last.insert(name.as_str(), i);
            }
        }
        let mut drops = vec![Vec::new(); self.nodes.len()];
        for (name, i) in last {
            if !keep.contains(name) && !self.consts.contains_key(name) && !name.is_empty() {
                drops[i].push(name.to_string());
            }
        }
        self.drops = drops;
    }

    /// Computes the outputs from the inputs given by name; returns every graph
    /// output as (name, tensor), in the order the file lists them.
    pub fn run(&self, feeds: &[(&str, &Tensor)]) -> Result<Vec<(String, Tensor)>> {
        let mut env: HashMap<String, Value> = HashMap::new();
        for (name, t) in feeds {
            let Some(p) = self.inputs.iter().find(|p| p.name == *name) else {
                let names: Vec<&str> = self.inputs.iter().map(|p| p.name.as_str()).collect();
                bail!("the model has no input \"{name}\" (inputs: {})", names.join(", "));
            };
            check_input(p, t)?;
            let kind = proto::kind_of(p.elem)?;
            let t = if kind == Kind::Float { (*t).clone() } else { t.map(f32::trunc) };
            env.insert(p.name.clone(), Value { t, kind });
        }
        for p in &self.inputs {
            if !env.contains_key(&p.name) {
                bail!("the model needs input {}", p.describe());
            }
        }
        for (i, n) in self.nodes.iter().enumerate() {
            let outs = {
                let ins: Vec<Option<&Value>> = n.inputs.iter().map(|s| if s.is_empty() { None } else { env.get(s).or_else(|| self.consts.get(s)) }).collect();
                ops::run(n, &ins, self.opset).map_err(|e| {
                    let who = if n.name.is_empty() { n.op.clone() } else { format!("{} ({})", n.name, n.op) };
                    MlError(format!("ONNX node {who}: {e}"))
                })?
            };
            for (name, v) in n.outputs.iter().zip(outs) {
                if !name.is_empty() {
                    env.insert(name.clone(), v);
                }
            }
            for d in &self.drops[i] {
                env.remove(d);
            }
        }
        let mut out = Vec::with_capacity(self.outputs.len());
        for p in &self.outputs {
            let v = env.get(&p.name).or_else(|| self.consts.get(&p.name)).ok_or_else(|| MlError(format!("the model did not compute its output {}", p.name)))?;
            out.push((p.name.clone(), v.t.clone()));
        }
        Ok(out)
    }

    /// The number of weight tensors and of values in them.
    pub fn weight_count(&self) -> (usize, usize) {
        (self.consts.len(), self.consts.values().map(|v| v.t.numel()).sum())
    }

    /// How many nodes of each operator the graph has.
    pub fn op_counts(&self) -> BTreeMap<String, usize> {
        let mut m = BTreeMap::new();
        for n in &self.nodes {
            *m.entry(n.op.clone()).or_insert(0) += 1;
        }
        m
    }

    /// A description: inputs and outputs with shapes, opset, operator counts.
    pub fn info(&self) -> String {
        let mut s = format!("ONNX model: IR version {}, opset {}", self.ir_version, self.opset);
        if !self.producer.is_empty() {
            s.push_str(&format!(", made by {}", self.producer));
        }
        s.push_str("\ninputs:\n");
        for p in &self.inputs {
            s.push_str(&format!("  {}\n", p.describe()));
        }
        s.push_str("outputs:\n");
        for p in &self.outputs {
            s.push_str(&format!("  {}\n", p.describe()));
        }
        let ops: Vec<String> = self.op_counts().iter().map(|(k, v)| format!("{k} {v}")).collect();
        s.push_str(&format!("nodes: {} ({})\n", self.nodes.len(), ops.join(", ")));
        let (tensors, values) = self.weight_count();
        s.push_str(&format!("weights: {values} values in {tensors} tensors"));
        s
    }
}

/// An input whose declared shape has fixed sizes must get those sizes.
fn check_input(p: &Port, t: &Tensor) -> Result<()> {
    let Some(dims) = &p.dims else { return Ok(()) };
    let fits = dims.len() == t.ndim() && dims.iter().zip(t.shape()).all(|(d, &n)| !matches!(d, Dim::Size(s) if *s >= 0 && *s as usize != n));
    if !fits {
        bail!("input {} needs shape {}, got {}", p.name, p.shape_text(), crate::tensor::fmt_shape(t.shape()));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
