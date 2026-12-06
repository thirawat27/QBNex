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
//! indices, masks, quantized data) are `f32` too, tagged with a [`Kind`] and
//! their ONNX element type so integer division, comparisons and quantization
//! ranges behave as ONNX says; integers are exact up to 2^24, which covers
//! shapes, token ids, indices and 8-bit quantized values. Matrix products
//! (MatMul, Gemm, ConvTranspose) go through [`crate::backend::matmul`], so
//! large ones run on the GPU when one is available; Conv has its own threaded
//! CPU path and GPU kernel. With the device set to
//! "gpu" the inputs are placed on the GPU, and the operators with GPU kernels
//! (convolutions, element-wise math, pooling, Resize, shapes and joins) keep
//! their results there; the others read the values back and run on the CPU.
//!
//! Control flow (`If`, `Loop`, `Scan`) runs subgraphs, which read values of
//! the graphs around them by name.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use crate::backend::Device;
use crate::tensor::Tensor;
use crate::{MlError, Result, bail};

mod contrib;
mod control;
mod extra;
mod image;
mod ops;
mod proto;
mod quant;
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
    /// The ONNX element type (1 = float, 2 = uint8, 3 = int8, 7 = int64, ...);
    /// quantization reads it for the range of its integers.
    pub elem: i32,
}

impl Value {
    pub fn float(t: Tensor) -> Value {
        Value { t, kind: Kind::Float, elem: proto::dt::FLOAT }
    }
    pub fn int(t: Tensor) -> Value {
        Value { t, kind: Kind::Int, elem: proto::dt::INT64 }
    }
    pub fn bool(t: Tensor) -> Value {
        Value { t, kind: Kind::Bool, elem: proto::dt::BOOL }
    }
    /// A value of ONNX element type `elem`.
    pub(crate) fn typed(t: Tensor, elem: i32) -> Result<Value> {
        Ok(Value { t, kind: proto::kind_of(elem)?, elem })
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
    /// A subgraph (the branches of If, the body of Loop and Scan).
    Graph(Arc<Graph>),
}

#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub op: String,
    pub domain: String,
    pub name: String,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub attrs: HashMap<String, Attr>,
    /// Values of this graph its subgraphs read by name (not listed as inputs).
    pub implicit: Vec<String>,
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

    pub(crate) fn graph(&self, key: &str) -> Result<&Graph> {
        match self.attrs.get(key) {
            Some(Attr::Graph(g)) => Ok(g),
            _ => bail!("{} needs the subgraph attribute {key}", self.op),
        }
    }

    pub(crate) fn has(&self, key: &str) -> bool {
        self.attrs.contains_key(key)
    }

    /// Whether output `i` is wanted (an empty name means it is not).
    pub(crate) fn wants(&self, i: usize) -> bool {
        self.outputs.get(i).is_some_and(|s| !s.is_empty())
    }

    fn is_default_domain(&self) -> bool {
        self.domain.is_empty() || self.domain == "ai.onnx"
    }
}

/// The attribute the loader sets on a `Conv` whose output it passes through
/// SiLU (see `Graph::fuse_silu`); the NUL keeps it apart from any name a file uses.
pub(crate) const FUSED_SILU: &str = "\u{0}silu";

/// The operators this executor runs (default ONNX domain).
pub const SUPPORTED_OPS: &[&str] = &[
    "Abs", "Acos", "Acosh", "Add", "AffineGrid", "And", "ArgMax", "ArgMin", "Asin", "Asinh", "Atan", "Atanh",
    "AveragePool", "BatchNormalization", "Bernoulli", "Cast", "CastLike", "Ceil", "Celu", "CenterCropPad", "Clip",
    "Col2Im", "Compress", "Concat", "Constant", "ConstantOfShape", "Conv", "ConvInteger", "ConvTranspose", "Cos", "Cosh",
    "CumSum", "DFT", "DepthToSpace", "DequantizeLinear", "Det", "Div", "Dropout", "DynamicQuantizeLinear", "Einsum",
    "Elu", "Equal", "Erf", "Exp", "Expand", "EyeLike", "Flatten", "Floor", "Gather", "GatherElements", "GatherND", "Gelu",
    "Gemm", "GlobalAveragePool", "GlobalMaxPool", "Greater", "GreaterOrEqual", "GridSample", "GroupNormalization",
    "HardSigmoid", "HardSwish", "Hardmax", "Identity", "If", "InstanceNormalization", "IsInf", "IsNaN", "LRN",
    "LayerNormalization", "LeakyRelu", "Less", "LessOrEqual", "Log", "LogSoftmax", "Loop", "LpNormalization", "MatMul",
    "MatMulInteger", "Max", "MaxPool", "Mean", "MeanVarianceNormalization", "Min", "Mish", "Mod", "Mul", "Multinomial",
    "Neg", "NonMaxSuppression", "NonZero", "Not", "OneHot", "Or", "PRelu", "Pad", "Pow", "QLinearConv", "QLinearMatMul",
    "QuantizeLinear", "RandomNormal", "RandomNormalLike", "RandomUniform", "RandomUniformLike", "Range", "Reciprocal",
    "ReduceL1", "ReduceL2", "ReduceLogSum", "ReduceLogSumExp", "ReduceMax", "ReduceMean", "ReduceMin", "ReduceProd",
    "ReduceSum", "ReduceSumSquare", "Relu", "Reshape", "Resize", "ReverseSequence", "RoiAlign", "Round", "STFT", "Scan",
    "Scatter", "ScatterElements", "ScatterND", "Selu", "Shape", "Sigmoid", "Sign", "SimplifiedLayerNormalization", "Sin", "Sinh", "Size", "Slice",
    "Softmax", "Softplus", "Softsign", "SpaceToDepth", "Split", "Sqrt", "Squeeze", "Sub", "Sum", "Tan", "Tanh",
    "ThresholdedRelu", "Tile", "TopK", "Transpose", "Trilu", "Unique", "Unsqueeze", "Upsample", "Where", "Xor",
];

/// The operators of the `com.microsoft` domain (onnxruntime's contrib
/// operators) this executor runs: the ones Hugging Face exports and the
/// onnxruntime transformer optimizer commonly leave in a model.
pub const CONTRIB_OPS: &[&str] =
    &["Attention", "BiasGelu", "FastGelu", "FusedMatMul", "Gelu", "QuickGelu", "SkipLayerNormalization", "SkipSimplifiedLayerNormalization"];

/// A graph: the main one of a model, or a subgraph of If, Loop or Scan.
#[derive(Debug)]
pub(crate) struct Graph {
    /// The inputs a caller gives (graph inputs that are not weights).
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
    nodes: Vec<Node>,
    consts: HashMap<String, Value>,
    /// For each node, the values no later node needs (freed after it runs).
    drops: Vec<Vec<String>>,
    /// The names a subgraph reads from the graphs around it.
    free: Vec<String>,
}

/// The values a running graph sees: its own, then those of the graphs around it.
pub(crate) struct Scope<'a> {
    env: &'a HashMap<String, Value>,
    consts: &'a HashMap<String, Value>,
    parent: Option<&'a Scope<'a>>,
}

impl<'a> Scope<'a> {
    fn get(&self, name: &str) -> Option<&'a Value> {
        self.env.get(name).or_else(|| self.consts.get(name)).or_else(|| self.parent.and_then(|p| p.get(name)))
    }
}

impl Graph {
    /// Builds a graph from its parts; `sub` for a subgraph, whose nodes may
    /// read values of the graphs around it.
    pub(crate) fn build(parts: proto::GraphParts, sub: bool) -> Result<Graph> {
        let mut consts: HashMap<String, Value> = HashMap::new();
        for (name, v) in parts.inits {
            consts.insert(name, v);
        }
        let inputs: Vec<Port> = parts.inputs.into_iter().filter(|p| !consts.contains_key(&p.name)).collect();
        let mut nodes = parts.nodes;
        for n in &mut nodes {
            let mut implicit: Vec<String> = Vec::new();
            for a in n.attrs.values() {
                if let Attr::Graph(g) = a {
                    for f in &g.free {
                        if !implicit.contains(f) {
                            implicit.push(f.clone());
                        }
                    }
                }
            }
            n.implicit = implicit;
        }
        let mut g = Graph { inputs, outputs: parts.outputs, nodes: Vec::new(), consts, drops: Vec::new(), free: Vec::new() };
        g.nodes = g.order(nodes, sub)?;
        g.prepare();
        g.plan_drops();
        g.find_free();
        Ok(g)
    }

    /// The nodes in an order where each runs after the nodes it reads from
    /// (files are meant to be in that order already; this also accepts those
    /// that are not).
    fn order(&self, nodes: Vec<Node>, sub: bool) -> Result<Vec<Node>> {
        let mut known: HashSet<String> = self.consts.keys().cloned().collect();
        known.extend(self.inputs.iter().map(|p| p.name.clone()));
        known.insert(String::new());
        if sub {
            // what no node here makes comes from the graphs around
            let made: HashSet<&String> = nodes.iter().flat_map(|n| &n.outputs).collect();
            for n in &nodes {
                for i in n.inputs.iter().chain(&n.implicit) {
                    if !made.contains(i) {
                        known.insert(i.clone());
                    }
                }
            }
        }
        let mut pending: Vec<Option<Node>> = nodes.into_iter().map(Some).collect();
        let mut out = Vec::with_capacity(pending.len());
        loop {
            let mut progressed = false;
            for slot in pending.iter_mut() {
                let ready = slot.as_ref().is_some_and(|n| n.inputs.iter().chain(&n.implicit).all(|i| known.contains(i)));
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
            let missing: Vec<&String> = n.inputs.iter().chain(&n.implicit).filter(|i| !known.contains(*i)).collect();
            bail!("ONNX node {} ({}) reads {:?}, which nothing in the model makes", n.name, n.op, missing);
        }
        Ok(out)
    }

    /// Folds `y = x * Sigmoid(x)` (SiLU, the activation of the YOLO and
    /// EfficientNet families, which exporters write as two nodes) into the
    /// `Conv` that makes `x`: the convolution then applies it while its results
    /// are still in cache, instead of two more passes over a large tensor.
    /// Only when nothing else reads `x` or the sigmoid.
    fn fuse_silu(&mut self) {
        let outputs: HashSet<&str> = self.outputs.iter().map(|p| p.name.as_str()).collect();
        let mut readers: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, n) in self.nodes.iter().enumerate() {
            for name in n.inputs.iter().chain(&n.implicit) {
                readers.entry(name.as_str()).or_default().push(i);
            }
        }
        let only = |name: &str, want: &[usize]| -> bool {
            let mut r = readers.get(name).cloned().unwrap_or_default();
            r.sort_unstable();
            r.dedup();
            !outputs.contains(name) && r == want
        };
        let mut fold: Vec<(usize, usize, usize)> = Vec::new();
        for (c, conv) in self.nodes.iter().enumerate() {
            if conv.op != "Conv" || !conv.is_default_domain() || conv.outputs.len() != 1 || conv.has(FUSED_SILU) {
                continue;
            }
            let x = conv.outputs[0].as_str();
            let Some(r) = readers.get(x) else { continue };
            let sig = r.iter().copied().find(|&i| {
                let n = &self.nodes[i];
                n.op == "Sigmoid" && n.is_default_domain() && n.inputs.len() == 1 && n.outputs.len() == 1
            });
            let Some(s) = sig else { continue };
            let sname = self.nodes[s].outputs[0].as_str();
            let mul = r.iter().copied().find(|&i| {
                let n = &self.nodes[i];
                let ins: Vec<&str> = n.inputs.iter().map(String::as_str).collect();
                n.op == "Mul" && n.is_default_domain() && n.outputs.len() == 1 && (ins == [x, sname] || ins == [sname, x])
            });
            let Some(m) = mul else { continue };
            let mut both = vec![s, m];
            both.sort_unstable();
            if only(x, &both) && only(sname, &[m]) {
                fold.push((c, s, m));
            }
        }
        let mut gone: HashSet<usize> = HashSet::new();
        for &(c, s, m) in &fold {
            let y = self.nodes[m].outputs[0].clone();
            let conv = &mut self.nodes[c];
            conv.outputs[0] = y;
            conv.attrs.insert(FUSED_SILU.into(), Attr::Int(1));
            gone.extend([s, m]);
        }
        if !gone.is_empty() {
            let nodes = std::mem::take(&mut self.nodes);
            self.nodes = nodes.into_iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, n)| n).collect();
        }
    }

    /// Work done once at load time instead of on every run.
    fn prepare(&mut self) {
        self.fuse_silu();
        for i in 0..self.nodes.len() {
            // Gemm with transB = 1 (every exported Linear layer): keep the
            // weight transposed so a run multiplies without copying it first
            let n = &self.nodes[i];
            if n.op == "Gemm" && n.is_default_domain() && n.int("transB", 0) == 1 && n.inputs.len() > 1 {
                let wname = n.inputs[1].clone();
                let used_elsewhere = self.nodes.iter().enumerate().any(|(j, m)| j != i && (m.inputs.contains(&wname) || m.implicit.contains(&wname)));
                if let Some(w) = self.consts.get(&wname)
                    && w.t.ndim() == 2
                    && let Ok(t) = w.t.t()
                {
                    let v = Value { t, kind: w.kind, elem: w.elem };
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
            for name in n.inputs.iter().chain(&n.implicit).chain(&n.outputs) {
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

    fn find_free(&mut self) {
        let mut defined: HashSet<&str> = self.consts.keys().map(String::as_str).collect();
        defined.extend(self.inputs.iter().map(|p| p.name.as_str()));
        defined.insert("");
        for n in &self.nodes {
            defined.extend(n.outputs.iter().map(String::as_str));
        }
        let mut free: Vec<String> = Vec::new();
        let reads = self.nodes.iter().flat_map(|n| n.inputs.iter().chain(&n.implicit)).chain(self.outputs.iter().map(|p| &p.name));
        for r in reads {
            if !defined.contains(r.as_str()) && !free.contains(r) {
                free.push(r.clone());
            }
        }
        self.free = free;
    }

    /// Runs the graph on `env` (its inputs by name); `parent` holds the values
    /// of the graphs around it. Returns the outputs in the order the graph lists them.
    pub(crate) fn exec(&self, mut env: HashMap<String, Value>, parent: Option<&Scope>, opset: i64) -> Result<Vec<Value>> {
        for (i, n) in self.nodes.iter().enumerate() {
            let outs = {
                let scope = Scope { env: &env, consts: &self.consts, parent };
                let ins: Vec<Option<&Value>> = n.inputs.iter().map(|s| if s.is_empty() { None } else { scope.get(s) }).collect();
                let r = if n.is_default_domain() && matches!(n.op.as_str(), "If" | "Loop" | "Scan") { control::run(n, &ins, &scope, opset) } else { ops::run(n, &ins, opset) };
                r.map_err(|e| {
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
        let scope = Scope { env: &env, consts: &self.consts, parent };
        self.outputs
            .iter()
            .map(|p| scope.get(&p.name).cloned().ok_or_else(|| MlError(format!("the graph did not compute its output {}", p.name))))
            .collect()
    }

    /// The operators of this graph and its subgraphs that this executor does not run.
    fn unknown_ops(&self, out: &mut Vec<String>) {
        for n in &self.nodes {
            let known = if n.is_default_domain() {
                SUPPORTED_OPS.contains(&n.op.as_str())
            } else {
                n.domain == "com.microsoft" && CONTRIB_OPS.contains(&n.op.as_str())
            };
            if !known {
                let what = if n.is_default_domain() { n.op.clone() } else { format!("{}:{}", n.domain, n.op) };
                if !out.contains(&what) {
                    out.push(what);
                }
            }
            for a in n.attrs.values() {
                if let Attr::Graph(g) = a {
                    g.unknown_ops(out);
                }
            }
        }
    }
}

/// A loaded ONNX model.
pub struct Model {
    pub ir_version: i64,
    /// The version of the default ONNX operator set the model was made for.
    pub opset: i64,
    pub producer: String,
    /// The inputs a caller gives (graph inputs that are not weights).
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
    graph: Graph,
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
        let graph = Graph::build(parts.graph, false)?;
        let mut unknown: Vec<String> = Vec::new();
        graph.unknown_ops(&mut unknown);
        if !unknown.is_empty() {
            unknown.sort();
            bail!("this ONNX model uses operators qb-ml does not run: {}", unknown.join(", "));
        }
        Ok(Model { ir_version: parts.ir_version, opset, producer: parts.producer, inputs: graph.inputs.clone(), outputs: graph.outputs.clone(), graph })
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
            // with Tensor_Device "gpu" the run starts on the GPU, and the operators
            // with GPU kernels keep their results there until the outputs are read
            let t = if kind == Kind::Float && crate::backend::device() == Device::Gpu { t.into_device(Device::Gpu) } else { t };
            env.insert(p.name.clone(), Value { t, kind, elem: if p.elem == 0 { proto::dt::FLOAT } else { p.elem } });
        }
        for p in &self.inputs {
            if !env.contains_key(&p.name) {
                bail!("the model needs input {}", p.describe());
            }
        }
        let outs = self.graph.exec(env, None, self.opset).map_err(|e| MlError(e.0.replace("the graph did not", "the model did not")))?;
        Ok(self.outputs.iter().zip(outs).map(|(p, v)| (p.name.clone(), v.t)).collect())
    }

    /// The number of weight tensors and of values in them.
    pub fn weight_count(&self) -> (usize, usize) {
        (self.graph.consts.len(), self.graph.consts.values().map(|v| v.t.numel()).sum())
    }

    /// How many nodes of each operator the graph has.
    pub fn op_counts(&self) -> BTreeMap<String, usize> {
        let mut m = BTreeMap::new();
        for n in &self.graph.nodes {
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
        s.push_str(&format!("nodes: {} ({})\n", self.graph.nodes.len(), ops.join(", ")));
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
