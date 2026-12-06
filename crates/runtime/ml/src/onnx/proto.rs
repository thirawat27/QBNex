//! The protobuf messages of an `.onnx` file, read by hand: an ONNX file is one
//! `ModelProto`, and the few messages and fields an executor needs are simple
//! enough that a general protobuf library would be the larger part of the code.
//!
//! Field numbers follow `onnx.proto3`. Fields this reader does not know are
//! skipped, the way protobuf readers treat fields of newer versions.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path};

use std::sync::Arc;

use super::{Attr, Dim, Graph, Kind, Node, Port, Value};
use crate::io::f16_to_f32;
use crate::tensor::{Tensor, fmt_shape};
use crate::{MlError, Result, bail};

/// One field's payload on the wire.
#[derive(Clone, Copy)]
pub(crate) enum Wire<'a> {
    Varint(u64),
    I64(u64),
    Bytes(&'a [u8]),
    I32(u32),
}

/// Walks the fields of one message.
pub(crate) struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

const CUT: &str = "the ONNX file is damaged or cut short";

impl<'a> Reader<'a> {
    pub(crate) fn new(buf: &'a [u8]) -> Self {
        Reader { buf, pos: 0 }
    }

    fn varint(&mut self) -> Result<u64> {
        let mut v = 0u64;
        let mut shift = 0u32;
        loop {
            let Some(&b) = self.buf.get(self.pos) else { bail!("{CUT} (a number runs past the end)") };
            self.pos += 1;
            if shift < 64 {
                v |= u64::from(b & 0x7f) << shift;
            }
            if b & 0x80 == 0 {
                return Ok(v);
            }
            shift += 7;
            if shift >= 70 {
                bail!("{CUT} (a number is too long)");
            }
        }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.buf.len()).ok_or_else(|| MlError(format!("{CUT} (a field runs past the end)")))?;
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    /// The next (field number, payload), or `None` at the end of the message.
    pub(crate) fn field(&mut self) -> Result<Option<(u32, Wire<'a>)>> {
        if self.pos >= self.buf.len() {
            return Ok(None);
        }
        let key = self.varint()?;
        let num = (key >> 3) as u32;
        let w = match key & 7 {
            0 => Wire::Varint(self.varint()?),
            1 => Wire::I64(u64::from_le_bytes(self.take(8)?.try_into().unwrap_or([0; 8]))),
            2 => {
                let n = usize::try_from(self.varint()?).map_err(|_| MlError(CUT.into()))?;
                Wire::Bytes(self.take(n)?)
            }
            5 => Wire::I32(u32::from_le_bytes(self.take(4)?.try_into().unwrap_or([0; 4]))),
            t => bail!("{CUT} (protobuf wire type {t}); is this really an .onnx file?"),
        };
        Ok(Some((num, w)))
    }
}

fn int(w: Wire<'_>) -> i64 {
    match w {
        Wire::Varint(v) | Wire::I64(v) => v as i64,
        Wire::I32(v) => i64::from(v as i32),
        Wire::Bytes(_) => 0,
    }
}

fn bytes<'a>(w: Wire<'a>) -> &'a [u8] {
    match w {
        Wire::Bytes(b) => b,
        _ => &[],
    }
}

fn string(w: Wire<'_>) -> String {
    String::from_utf8_lossy(bytes(w)).into_owned()
}

fn float(w: Wire<'_>) -> f32 {
    match w {
        Wire::I32(v) => f32::from_bits(v),
        Wire::I64(v) => f64::from_bits(v) as f32,
        _ => 0.0,
    }
}

/// A repeated integer field, packed or one value per field.
fn push_ints(w: Wire<'_>, out: &mut Vec<i64>) -> Result<()> {
    match w {
        Wire::Bytes(b) => {
            let mut r = Reader::new(b);
            while r.pos < b.len() {
                out.push(r.varint()? as i64);
            }
        }
        other => out.push(int(other)),
    }
    Ok(())
}

fn push_f32s(w: Wire<'_>, out: &mut Vec<f32>) {
    match w {
        Wire::Bytes(b) => out.extend(b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c))),
        other => out.push(float(other)),
    }
}

fn push_f64s(w: Wire<'_>, out: &mut Vec<f64>) {
    match w {
        Wire::Bytes(b) => out.extend(b.as_chunks::<8>().0.iter().map(|c| f64::from_le_bytes(*c))),
        Wire::I64(v) => out.push(f64::from_bits(v)),
        other => out.push(f64::from(float(other))),
    }
}

// ------------------------------------------------------------------ ModelProto

/// What [`super::Model`] is built from.
pub(crate) struct ModelParts {
    pub ir_version: i64,
    pub producer: String,
    /// (domain, version) of each operator set the model uses.
    pub opsets: Vec<(String, i64)>,
    pub graph: GraphParts,
}

pub(crate) struct GraphParts {
    pub nodes: Vec<Node>,
    pub inits: Vec<(String, Value)>,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
}

/// Reads a whole model; `dir` is where external weight files are looked up.
pub(crate) fn model(buf: &[u8], dir: &Path) -> Result<ModelParts> {
    let mut r = Reader::new(buf);
    let mut m = ModelParts { ir_version: 0, producer: String::new(), opsets: Vec::new(), graph: GraphParts { nodes: Vec::new(), inits: Vec::new(), inputs: Vec::new(), outputs: Vec::new() } };
    let mut version = String::new();
    let mut saw_graph = false;
    while let Some((num, w)) = r.field()? {
        match num {
            1 => m.ir_version = int(w),
            2 => m.producer = string(w),
            3 => version = string(w),
            7 => {
                m.graph = graph(bytes(w), dir, 0)?;
                saw_graph = true;
            }
            8 => {
                let mut o = Reader::new(bytes(w));
                let (mut domain, mut ver) = (String::new(), 0);
                while let Some((n, v)) = o.field()? {
                    match n {
                        1 => domain = string(v),
                        2 => ver = int(v),
                        _ => {}
                    }
                }
                m.opsets.push((domain, ver));
            }
            _ => {}
        }
    }
    if !saw_graph {
        bail!("the file holds no ONNX graph; is it really an .onnx model?");
    }
    if !version.is_empty() {
        m.producer = format!("{} {version}", m.producer).trim().to_string();
    }
    Ok(m)
}

/// Deepest nesting of subgraphs (`Loop` / `If` / `Scan` bodies) read: each
/// level is a few frames of recursion, and real models nest a handful deep.
const MAX_GRAPH_DEPTH: u32 = 64;

fn graph(buf: &[u8], dir: &Path, depth: u32) -> Result<GraphParts> {
    let mut r = Reader::new(buf);
    let mut g = GraphParts { nodes: Vec::new(), inits: Vec::new(), inputs: Vec::new(), outputs: Vec::new() };
    while let Some((num, w)) = r.field()? {
        match num {
            1 => g.nodes.push(node(bytes(w), dir, depth)?),
            5 => {
                let (name, v) = tensor(bytes(w), dir)?;
                g.inits.push((name, v));
            }
            11 => g.inputs.push(port(bytes(w))?),
            12 => g.outputs.push(port(bytes(w))?),
            15 => bail!("sparse weights (sparse_initializer) are not supported"),
            _ => {}
        }
    }
    Ok(g)
}

fn node(buf: &[u8], dir: &Path, depth: u32) -> Result<Node> {
    let mut r = Reader::new(buf);
    let mut n = Node { op: String::new(), domain: String::new(), name: String::new(), inputs: Vec::new(), outputs: Vec::new(), attrs: HashMap::new(), implicit: Vec::new() };
    while let Some((num, w)) = r.field()? {
        match num {
            1 => n.inputs.push(string(w)),
            2 => n.outputs.push(string(w)),
            3 => n.name = string(w),
            4 => n.op = string(w),
            7 => n.domain = string(w),
            5 => {
                let (name, a) = attribute(bytes(w), dir, depth)?;
                n.attrs.insert(name, a);
            }
            _ => {}
        }
    }
    Ok(n)
}

fn attribute(buf: &[u8], dir: &Path, depth: u32) -> Result<(String, Attr)> {
    let mut r = Reader::new(buf);
    let mut name = String::new();
    let mut kind = 0i64;
    let (mut f, mut i, mut s, mut t) = (None, None, None, None);
    let (mut floats, mut ints, mut strings) = (Vec::new(), Vec::new(), false);
    let mut graph: Option<&[u8]> = None;
    let mut graphs = false;
    while let Some((num, w)) = r.field()? {
        match num {
            1 => name = string(w),
            20 => kind = int(w),
            2 => f = Some(float(w)),
            3 => i = Some(int(w)),
            4 => s = Some(string(w)),
            5 => t = Some(tensor(bytes(w), dir)?.1),
            6 => graph = Some(bytes(w)),
            11 => graphs = true,
            7 => push_f32s(w, &mut floats),
            8 => push_ints(w, &mut ints)?,
            9 => strings = true,
            _ => {}
        }
    }
    // the type field says which value is meant (a default 0 or "" is not sent on
    // the wire); old files without it are told apart by the field that is there
    let a = match kind {
        1 => Attr::Float(f.unwrap_or(0.0)),
        2 => Attr::Int(i.unwrap_or(0)),
        3 => Attr::Str(s.unwrap_or_default()),
        4 => Attr::Tensor(t.ok_or_else(|| MlError(format!("attribute {name} has no tensor")))?),
        5 => Attr::Graph(Arc::new(subgraph(graph, &name, dir, depth)?)),
        10 => Attr::Other,
        6 => Attr::Floats(floats),
        7 => Attr::Ints(ints),
        8 => Attr::Other,
        _ if graph.is_some() => Attr::Graph(Arc::new(subgraph(graph, &name, dir, depth)?)),
        _ if graphs => Attr::Other,
        _ => {
            if let Some(t) = t {
                Attr::Tensor(t)
            } else if let Some(s) = s {
                Attr::Str(s)
            } else if let Some(f) = f {
                Attr::Float(f)
            } else if let Some(i) = i {
                Attr::Int(i)
            } else if !floats.is_empty() {
                Attr::Floats(floats)
            } else if strings {
                Attr::Other
            } else {
                Attr::Ints(ints)
            }
        }
    };
    Ok((name, a))
}

fn subgraph(buf: Option<&[u8]>, name: &str, dir: &Path, depth: u32) -> Result<Graph> {
    let Some(b) = buf else { bail!("attribute {name} has no graph") };
    if depth >= MAX_GRAPH_DEPTH {
        bail!("attribute {name}: subgraphs are nested more than {MAX_GRAPH_DEPTH} deep");
    }
    Graph::build(graph(b, dir, depth + 1)?, true)
}

fn port(buf: &[u8]) -> Result<Port> {
    let mut r = Reader::new(buf);
    let mut p = Port { name: String::new(), elem: 0, dims: None };
    while let Some((num, w)) = r.field()? {
        match num {
            1 => p.name = string(w),
            2 => {
                // TypeProto: 1 = tensor_type { 1 = elem_type, 2 = shape { 1 = dim } }
                let mut tr = Reader::new(bytes(w));
                while let Some((tn, tw)) = tr.field()? {
                    if tn != 1 {
                        continue;
                    }
                    let mut tt = Reader::new(bytes(tw));
                    while let Some((n, v)) = tt.field()? {
                        match n {
                            1 => p.elem = int(v) as i32,
                            2 => {
                                let mut dims = Vec::new();
                                let mut sr = Reader::new(bytes(v));
                                while let Some((sn, sv)) = sr.field()? {
                                    if sn != 1 {
                                        continue;
                                    }
                                    let mut d = Dim::Any;
                                    let mut dr = Reader::new(bytes(sv));
                                    while let Some((dn, dv)) = dr.field()? {
                                        match dn {
                                            1 => d = Dim::Size(int(dv)),
                                            2 => d = Dim::Named(string(dv)),
                                            _ => {}
                                        }
                                    }
                                    dims.push(d);
                                }
                                p.dims = Some(dims);
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Ok(p)
}

// ------------------------------------------------------------------ TensorProto

/// ONNX element types.
pub(crate) mod dt {
    pub const FLOAT: i32 = 1;
    pub const UINT8: i32 = 2;
    pub const INT8: i32 = 3;
    pub const UINT16: i32 = 4;
    pub const INT16: i32 = 5;
    pub const INT32: i32 = 6;
    pub const INT64: i32 = 7;
    pub const STRING: i32 = 8;
    pub const BOOL: i32 = 9;
    pub const FLOAT16: i32 = 10;
    pub const DOUBLE: i32 = 11;
    pub const UINT32: i32 = 12;
    pub const UINT64: i32 = 13;
    pub const BFLOAT16: i32 = 16;
}

/// The name ONNX gives an element type.
pub(crate) fn type_name(t: i32) -> &'static str {
    match t {
        dt::FLOAT => "float",
        dt::UINT8 => "uint8",
        dt::INT8 => "int8",
        dt::UINT16 => "uint16",
        dt::INT16 => "int16",
        dt::INT32 => "int32",
        dt::INT64 => "int64",
        dt::STRING => "string",
        dt::BOOL => "bool",
        dt::FLOAT16 => "float16",
        dt::DOUBLE => "double",
        dt::UINT32 => "uint32",
        dt::UINT64 => "uint64",
        dt::BFLOAT16 => "bfloat16",
        _ => "unknown",
    }
}

/// How an ONNX element type is held: every value is an `f32`, and the kind
/// keeps integer arithmetic (division) and comparisons right.
pub(crate) fn kind_of(t: i32) -> Result<Kind> {
    Ok(match t {
        dt::FLOAT | dt::FLOAT16 | dt::DOUBLE | dt::BFLOAT16 | 0 => Kind::Float,
        dt::UINT8 | dt::INT8 | dt::UINT16 | dt::INT16 | dt::INT32 | dt::INT64 | dt::UINT32 | dt::UINT64 => Kind::Int,
        dt::BOOL => Kind::Bool,
        other => bail!("{} tensors are not supported", type_name(other)),
    })
}

/// Bytes per element of the types stored as raw little-endian data.
fn width(t: i32) -> Option<usize> {
    Some(match t {
        dt::UINT8 | dt::INT8 | dt::BOOL => 1,
        dt::UINT16 | dt::INT16 | dt::FLOAT16 | dt::BFLOAT16 => 2,
        dt::FLOAT | dt::INT32 | dt::UINT32 => 4,
        dt::INT64 | dt::DOUBLE | dt::UINT64 => 8,
        _ => return None,
    })
}

fn from_raw(t: i32, b: &[u8]) -> Vec<f32> {
    match t {
        dt::FLOAT => b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect(),
        dt::DOUBLE => b.as_chunks::<8>().0.iter().map(|c| f64::from_le_bytes(*c) as f32).collect(),
        dt::FLOAT16 => b.as_chunks::<2>().0.iter().map(|c| f16_to_f32(u16::from_le_bytes(*c))).collect(),
        dt::BFLOAT16 => b.as_chunks::<2>().0.iter().map(|c| f32::from_bits(u32::from(u16::from_le_bytes(*c)) << 16)).collect(),
        dt::INT64 => b.as_chunks::<8>().0.iter().map(|c| i64::from_le_bytes(*c) as f32).collect(),
        dt::UINT64 => b.as_chunks::<8>().0.iter().map(|c| u64::from_le_bytes(*c) as f32).collect(),
        dt::INT32 => b.as_chunks::<4>().0.iter().map(|c| i32::from_le_bytes(*c) as f32).collect(),
        dt::UINT32 => b.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c) as f32).collect(),
        dt::INT16 => b.as_chunks::<2>().0.iter().map(|c| f32::from(i16::from_le_bytes(*c))).collect(),
        dt::UINT16 => b.as_chunks::<2>().0.iter().map(|c| f32::from(u16::from_le_bytes(*c))).collect(),
        dt::INT8 => b.iter().map(|&v| f32::from(v as i8)).collect(),
        dt::UINT8 => b.iter().map(|&v| f32::from(v)).collect(),
        dt::BOOL => b.iter().map(|&v| if v != 0 { 1.0 } else { 0.0 }).collect(),
        _ => Vec::new(),
    }
}

/// The values of an `int32_data` field, which also carries the small integer
/// types, bools, and the bit patterns of float16 / bfloat16.
fn from_int32_field(t: i32, v: &[i64]) -> Vec<f32> {
    match t {
        dt::FLOAT16 => v.iter().map(|&x| f16_to_f32(x as u16)).collect(),
        dt::BFLOAT16 => v.iter().map(|&x| f32::from_bits(u32::from(x as u16) << 16)).collect(),
        dt::BOOL => v.iter().map(|&x| if x != 0 { 1.0 } else { 0.0 }).collect(),
        dt::INT8 => v.iter().map(|&x| f32::from(x as i8)).collect(),
        dt::UINT8 => v.iter().map(|&x| f32::from(x as u8)).collect(),
        dt::INT16 => v.iter().map(|&x| f32::from(x as i16)).collect(),
        dt::UINT16 => v.iter().map(|&x| f32::from(x as u16)).collect(),
        _ => v.iter().map(|&x| x as i32 as f32).collect(),
    }
}

/// Reads `length` bytes at `offset` of a weight file next to the model.
fn external(dir: &Path, entries: &[(String, String)], name: &str) -> Result<Vec<u8>> {
    let get = |k: &str| entries.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str());
    let Some(loc) = get("location") else { bail!("weight {name} is stored outside the model but names no file") };
    let num = |k: &str| -> Result<Option<u64>> {
        match get(k) {
            None => Ok(None),
            Some(s) => s.trim().parse::<u64>().map(Some).map_err(|_| MlError(format!("weight {name}: bad {k} \"{s}\""))),
        }
    };
    let (offset, length) = (num("offset")?.unwrap_or(0), num("length")?);
    // As in ONNX Runtime: a plain relative path, so a model cannot read any file it names.
    if !Path::new(loc).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
        bail!("weight {name} names the file \"{loc}\", outside the model's folder");
    }
    let file = dir.join(loc);
    let mut f = std::fs::File::open(&file).map_err(|e| MlError(format!("cannot open the weight file {} of {name}: {e}", file.display())))?;
    let io = |e: std::io::Error| MlError(format!("cannot read the weight file {} of {name}: {e}", file.display()));
    let size = f.metadata().map_err(io)?.len();
    let past_end = || MlError(format!("weight {name} runs past the end of {} ({size} bytes)", file.display()));
    let n = match length {
        Some(n) => n,
        None => size.checked_sub(offset).ok_or_else(past_end)?,
    };
    if offset.checked_add(n).is_none_or(|end| end > size) {
        return Err(past_end());
    }
    f.seek(SeekFrom::Start(offset)).map_err(io)?;
    let mut out = vec![0; usize::try_from(n).map_err(|_| MlError(format!("weight {name} is too large")))?];
    f.read_exact(&mut out).map_err(io)?;
    Ok(out)
}

/// A `TensorProto` as (name, value).
pub(crate) fn tensor(buf: &[u8], dir: &Path) -> Result<(String, Value)> {
    let mut r = Reader::new(buf);
    let mut name = String::new();
    let mut dims: Vec<i64> = Vec::new();
    let mut ty = 0i32;
    let mut floats = Vec::new();
    let mut int32s = Vec::new();
    let mut int64s = Vec::new();
    let mut doubles = Vec::new();
    let mut uint64s = Vec::new();
    let mut raw: Option<&[u8]> = None;
    let mut ext: Vec<(String, String)> = Vec::new();
    let mut location = 0;
    while let Some((num, w)) = r.field()? {
        match num {
            1 => push_ints(w, &mut dims)?,
            2 => ty = int(w) as i32,
            4 => push_f32s(w, &mut floats),
            5 => push_ints(w, &mut int32s)?,
            7 => push_ints(w, &mut int64s)?,
            8 => name = string(w),
            9 => raw = Some(bytes(w)),
            10 => push_f64s(w, &mut doubles),
            11 => push_ints(w, &mut uint64s)?,
            13 => {
                let mut e = Reader::new(bytes(w));
                let (mut k, mut v) = (String::new(), String::new());
                while let Some((n, x)) = e.field()? {
                    match n {
                        1 => k = string(x),
                        2 => v = string(x),
                        _ => {}
                    }
                }
                ext.push((k, v));
            }
            14 => location = int(w),
            _ => {}
        }
    }
    let kind = kind_of(ty).map_err(|e| MlError(format!("weight {name}: {e}")))?;
    if dims.iter().any(|&d| d < 0) {
        bail!("weight {name} has a negative size");
    }
    let shape: Vec<usize> = dims.iter().map(|&d| d as usize).collect();
    let too_large = || MlError(format!("weight {name} {} is too large", fmt_shape(&shape)));
    let count = shape.iter().try_fold(1usize, |n, &d| n.checked_mul(d)).ok_or_else(too_large)?;
    let file_bytes;
    let raw = if location == 1 {
        file_bytes = external(dir, &ext, &name)?;
        Some(file_bytes.as_slice())
    } else {
        raw
    };
    let data: Vec<f32> = if let Some(b) = raw {
        let Some(wd) = width(ty) else { bail!("weight {name}: {} tensors are not supported", type_name(ty)) };
        let need = count.checked_mul(wd).ok_or_else(too_large)?;
        if b.len() < need {
            bail!("weight {name} {} needs {need} bytes, the file has {}", fmt_shape(&shape), b.len());
        }
        from_raw(ty, &b[..need])
    } else {
        match ty {
            dt::FLOAT => floats,
            dt::DOUBLE => doubles.iter().map(|&v| v as f32).collect(),
            dt::INT64 => int64s.iter().map(|&v| v as f32).collect(),
            dt::UINT32 | dt::UINT64 => uint64s.iter().map(|&v| v as u64 as f32).collect(),
            _ => from_int32_field(ty, &int32s),
        }
    };
    if data.len() != count {
        bail!("weight {name} {} needs {count} values, the file has {}", fmt_shape(&shape), data.len());
    }
    Ok((name, Value { t: Tensor::new(&shape, data)?, kind, elem: ty }))
}
