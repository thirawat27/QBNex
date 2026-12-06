//! Small models written here byte by byte, for what the exported test models in
//! `tests/onnx` do not reach: integer semantics, odd field encodings, node order.

use std::path::Path;

use super::*;

fn varint(mut v: u64, out: &mut Vec<u8>) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn bytes_field(num: u64, b: &[u8]) -> Vec<u8> {
    let mut o = Vec::new();
    varint((num << 3) | 2, &mut o);
    varint(b.len() as u64, &mut o);
    o.extend_from_slice(b);
    o
}

fn int_field(num: u64, v: i64) -> Vec<u8> {
    let mut o = Vec::new();
    varint(num << 3, &mut o);
    varint(v as u64, &mut o);
    o
}

fn text(num: u64, s: &str) -> Vec<u8> {
    bytes_field(num, s.as_bytes())
}

/// A float tensor with packed sizes and values.
fn floats(name: &str, dims: &[i64], vals: &[f32]) -> Vec<u8> {
    let mut d = Vec::new();
    for &x in dims {
        varint(x as u64, &mut d);
    }
    let raw: Vec<u8> = vals.iter().flat_map(|v| v.to_le_bytes()).collect();
    [bytes_field(1, &d), int_field(2, 1), text(8, name), bytes_field(4, &raw)].concat()
}

/// An int64 tensor with one field per size and per value (not packed).
fn int64s(name: &str, dims: &[i64], vals: &[i64]) -> Vec<u8> {
    let mut b: Vec<u8> = dims.iter().flat_map(|&d| int_field(1, d)).collect();
    b.extend(int_field(2, 7));
    b.extend(text(8, name));
    for &v in vals {
        b.extend(int_field(7, v));
    }
    b
}

fn attr_int(name: &str, v: i64) -> Vec<u8> {
    [text(1, name), int_field(20, 2), int_field(3, v)].concat()
}

fn node(op: &str, ins: &[&str], outs: &[&str], attrs: &[Vec<u8>]) -> Vec<u8> {
    let mut b = Vec::new();
    for i in ins {
        b.extend(text(1, i));
    }
    for o in outs {
        b.extend(text(2, o));
    }
    b.extend(text(4, op));
    for a in attrs {
        b.extend(bytes_field(5, a));
    }
    b
}

fn value_info(name: &str, elem: i64, dims: &[i64]) -> Vec<u8> {
    let shape: Vec<u8> = dims.iter().flat_map(|&d| bytes_field(1, &int_field(1, d))).collect();
    let tensor_type = [int_field(1, elem), bytes_field(2, &shape)].concat();
    [text(1, name), bytes_field(2, &bytes_field(1, &tensor_type))].concat()
}

fn model(nodes: &[Vec<u8>], inits: &[Vec<u8>], inputs: &[Vec<u8>], outputs: &[&str], opset: i64) -> Model {
    let mut g = Vec::new();
    for n in nodes {
        g.extend(bytes_field(1, n));
    }
    for t in inits {
        g.extend(bytes_field(5, t));
    }
    for i in inputs {
        g.extend(bytes_field(11, i));
    }
    for o in outputs {
        g.extend(bytes_field(12, &text(1, o)));
    }
    let opsets = bytes_field(8, &[text(1, ""), int_field(2, opset)].concat());
    let m = [int_field(1, 8), bytes_field(7, &g), opsets].concat();
    Model::from_bytes(&m, Path::new(".")).unwrap()
}

fn output(m: &Model, feeds: &[(&str, &Tensor)], i: usize) -> Vec<f32> {
    m.run(feeds).unwrap()[i].1.data().to_vec()
}

#[test]
fn integer_division_and_modulo() {
    let m = model(
        &[node("Div", &["a", "b"], &["q"], &[]), node("Mod", &["a", "b"], &["r"], &[]), node("Mod", &["a", "b"], &["f"], &[attr_int("fmod", 1)])],
        &[int64s("b", &[3], &[2, 2, -4])],
        &[value_info("a", 7, &[3])],
        &["q", "r", "f"],
        17,
    );
    let a = Tensor::from_vec(vec![7.0, -7.0, 9.0]);
    assert_eq!(output(&m, &[("a", &a)], 0), [3.0, -3.0, -2.0]);
    assert_eq!(output(&m, &[("a", &a)], 1), [1.0, 1.0, -3.0]);
    assert_eq!(output(&m, &[("a", &a)], 2), [1.0, -1.0, 1.0]);
}

#[test]
fn slice_with_negative_steps_and_huge_bounds() {
    let m = model(
        &[node("Slice", &["x", "s", "e", "ax", "st"], &["y"], &[])],
        &[int64s("s", &[1], &[-1]), int64s("e", &[1], &[i64::MIN]), int64s("ax", &[1], &[0]), int64s("st", &[1], &[-2])],
        &[value_info("x", 1, &[6])],
        &["y"],
        13,
    );
    let x = Tensor::from_vec(vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
    assert_eq!(output(&m, &[("x", &x)], 0), [5.0, 3.0, 1.0]);
}

#[test]
fn nodes_out_of_order_and_a_shared_gemm_weight() {
    // the Gemm keeps its weight transposed after loading; the MatMul that
    // shares the weight must still see it as stored
    let w = floats("w", &[2, 3], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    let m = model(
        &[
            node("Add", &["g", "one"], &["y"], &[]),
            node("Gemm", &["x", "w"], &["g"], &[attr_int("transB", 1)]),
            node("MatMul", &["x2", "w"], &["z"], &[]),
        ],
        &[w, floats("one", &[], &[1.0])],
        &[value_info("x", 1, &[1, 3]), value_info("x2", 1, &[1, 2])],
        &["y", "z"],
        17,
    );
    let x = Tensor::new(&[1, 3], vec![1.0, 0.0, -1.0]).unwrap();
    let x2 = Tensor::new(&[1, 2], vec![1.0, 1.0]).unwrap();
    let out = m.run(&[("x", &x), ("x2", &x2)]).unwrap();
    assert_eq!(out[0].1.data(), [-1.0, -1.0]);
    assert_eq!(out[1].1.data(), [5.0, 7.0, 9.0]);
    assert_eq!(m.op_counts().get("Gemm"), Some(&1));
}

#[test]
fn a_cycle_or_missing_value_is_reported() {
    let mut g = bytes_field(1, &node("Relu", &["nothing"], &["y"], &[]));
    g.extend(bytes_field(12, &text(1, "y")));
    let m = [int_field(1, 8), bytes_field(7, &g)].concat();
    let e = Model::from_bytes(&m, Path::new(".")).err().unwrap();
    assert!(e.0.contains("nothing"), "{e}");
}

#[test]
fn damaged_files_are_errors() {
    let e = Model::from_bytes(&[0x0a, 0xff], Path::new(".")).err().unwrap();
    assert!(e.0.contains("damaged"), "{e}");
    let e = Model::from_bytes(b"", Path::new(".")).err().unwrap();
    assert!(e.0.contains("no ONNX graph"), "{e}");
}

#[test]
fn erf_values() {
    for (x, want) in [(0.0f32, 0.0f64), (0.5, 0.520_499_877_8), (1.0, 0.842_700_792_9), (2.0, 0.995_322_265), (3.5, 0.999_999_256_9), (-1.2, -0.910_313_978_2), (8.0, 1.0)] {
        assert!((f64::from(ops::erf(x)) - want).abs() < 2e-7, "erf({x}) = {}, want {want}", ops::erf(x));
    }
}
