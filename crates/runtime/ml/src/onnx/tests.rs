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

fn attr_float(name: &str, v: f32) -> Vec<u8> {
    let mut o = [text(1, name), int_field(20, 1)].concat();
    varint((2 << 3) | 5, &mut o);
    o.extend_from_slice(&v.to_le_bytes());
    o
}

fn attr_str(name: &str, v: &str) -> Vec<u8> {
    [text(1, name), int_field(20, 3), text(4, v)].concat()
}

fn attr_ints(name: &str, v: &[i64]) -> Vec<u8> {
    let mut packed = Vec::new();
    for &x in v {
        varint(x as u64, &mut packed);
    }
    [text(1, name), int_field(20, 7), bytes_field(8, &packed)].concat()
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

/// A float tensor whose values live in a file next to the model.
fn external_floats(name: &str, dims: &[i64], entries: &[(&str, &str)]) -> Vec<u8> {
    let mut b: Vec<u8> = dims.iter().flat_map(|&d| int_field(1, d)).collect();
    b.extend(int_field(2, 1));
    b.extend(text(8, name));
    for (k, v) in entries {
        b.extend(bytes_field(13, &[text(1, k), text(2, v)].concat()));
    }
    b.extend(int_field(14, 1));
    b
}

fn load_with_init(init: &[u8], dir: &Path) -> std::result::Result<Model, MlError> {
    let mut g = bytes_field(5, init);
    g.extend(bytes_field(12, &text(1, "w")));
    Model::from_bytes(&[int_field(1, 8), bytes_field(7, &g)].concat(), dir)
}

#[test]
fn external_weights_stay_in_the_model_folder() {
    let dir = std::env::temp_dir().join(format!("qbml-onnx-ext-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("m")).unwrap();
    std::fs::write(dir.join("secret.bin"), [0u8; 8]).unwrap();
    std::fs::write(dir.join("m").join("w.bin"), 1.5f32.to_le_bytes().repeat(2)).unwrap();
    let m = dir.join("m");
    for loc in ["../secret.bin", "sub/../../secret.bin", if cfg!(windows) { r"C:\secret.bin" } else { "/etc/hostname" }] {
        let e = load_with_init(&external_floats("w", &[2], &[("location", loc)]), &m).err().unwrap();
        assert!(e.0.contains("outside the model's folder"), "{loc}: {e}");
    }
    let ok = load_with_init(&external_floats("w", &[2], &[("location", "./w.bin")]), &m).unwrap();
    assert_eq!(ok.graph.consts["w"].t.data(), [1.5, 1.5]);
    // a length or offset past the end of the file is an error, not an allocation of that size
    for (off, len) in [("0", "1000000000000"), ("4", "8"), ("100", "4")] {
        let e = load_with_init(&external_floats("w", &[2], &[("location", "w.bin"), ("offset", off), ("length", len)]), &m).err().unwrap();
        assert!(e.0.contains("past the end"), "offset {off} length {len}: {e}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn deeply_nested_subgraphs_are_an_error_not_a_stack_overflow() {
    let mut g = Vec::new();
    for _ in 0..1000 {
        let attr = [text(1, "body"), int_field(20, 5), bytes_field(6, &g)].concat();
        g = bytes_field(1, &node("Loop", &[], &["y"], &[attr]));
    }
    let e = Model::from_bytes(&[int_field(1, 8), bytes_field(7, &g)].concat(), Path::new(".")).err().unwrap();
    assert!(e.0.contains("nested"), "{e}");
}

#[test]
fn weight_sizes_that_overflow_are_errors() {
    let t = [int_field(1, 1 << 40), int_field(1, 1 << 40), int_field(2, 1), text(8, "w"), bytes_field(9, &[0; 8])].concat();
    let e = load_with_init(&t, Path::new(".")).err().unwrap();
    assert!(e.0.contains("too large"), "{e}");
}

#[test]
fn erf_values() {
    for (x, want) in [(0.0f32, 0.0f64), (0.5, 0.520_499_877_8), (1.0, 0.842_700_792_9), (2.0, 0.995_322_265), (3.5, 0.999_999_256_9), (-1.2, -0.910_313_978_2), (8.0, 1.0)] {
        assert!((f64::from(ops::erf(x)) - want).abs() < 2e-7, "erf({x}) = {}, want {want}", ops::erf(x));
    }
}

#[test]
fn bernoulli_draws_one_with_probability_p() {
    // the ONNX spec (onnxruntime 1.25 gives the opposite for p = 0 and p = 1)
    let m = model(&[node("Bernoulli", &["p"], &["y"], &[])], &[], &[value_info("p", 1, &[6])], &["y"], 20);
    let p = Tensor::from_vec(vec![0.0, 1.0, 1.0, 1.0, 0.0, 0.0]);
    assert_eq!(output(&m, &[("p", &p)], 0), p.data());
    let m = model(&[node("Bernoulli", &["p"], &["y"], &[attr_float("seed", 2.0)])], &[], &[value_info("p", 1, &[4000])], &["y"], 20);
    let half = Tensor::full(&[4000], 0.25);
    let ones: f32 = output(&m, &[("p", &half)], 0).iter().sum();
    assert!((ones / 4000.0 - 0.25).abs() < 0.03, "{ones}");
}

#[test]
fn stft_of_a_complex_signal() {
    // each frame starts at f * step samples (onnxruntime 1.25 starts complex frames at 2 * f * step)
    let m = model(
        &[node("STFT", &["x", "step", "", "len"], &["y"], &[attr_int("onesided", 0)])],
        &[int64s("step", &[], &[3]), int64s("len", &[], &[4])],
        &[value_info("x", 1, &[1, 10, 2])],
        &["y"],
        17,
    );
    let sig: Vec<f32> = (0..20).map(|i| ((i * 7) % 5) as f32 - 1.5).collect();
    let x = Tensor::new(&[1, 10, 2], sig.clone()).unwrap();
    let y = m.run(&[("x", &x)]).unwrap().remove(0).1;
    assert_eq!(y.shape(), &[1, 3, 4, 2]);
    for f in 0..3 {
        for k in 0..4 {
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for t in 0..4 {
                let (a, b) = (f64::from(sig[(f * 3 + t) * 2]), f64::from(sig[(f * 3 + t) * 2 + 1]));
                let (s, c) = (-std::f64::consts::TAU * (t * k) as f64 / 4.0).sin_cos();
                re += a * c - b * s;
                im += a * s + b * c;
            }
            let at = (f * 4 + k) * 2;
            assert!((f64::from(y.data()[at]) - re).abs() < 1e-4 && (f64::from(y.data()[at + 1]) - im).abs() < 1e-4, "frame {f} bin {k}");
        }
    }
}

#[test]
fn random_operators() {
    let m = model(
        &[
            node("RandomNormal", &[], &["n"], &[attr_ints("shape", &[4000]), attr_float("seed", 5.0), attr_float("mean", 1.0), attr_float("scale", 2.0)]),
            node("RandomUniform", &[], &["u"], &[attr_ints("shape", &[4000]), attr_float("low", -1.0), attr_float("high", 3.0)]),
            node("Multinomial", &["logits"], &["k"], &[attr_int("sample_size", 4000)]),
        ],
        &[floats("logits", &[1, 2], &[0.0, 3f32.ln()])],
        &[],
        &["n", "u", "k"],
        20,
    );
    let a = m.run(&[]).unwrap();
    let b = m.run(&[]).unwrap();
    // a seed makes the values repeat; without one each run draws new ones
    assert_eq!(a[0].1.data(), b[0].1.data());
    assert_ne!(a[1].1.data(), b[1].1.data());
    let n = a[0].1.data();
    let mean = n.iter().sum::<f32>() / 4000.0;
    let sd = (n.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / 4000.0).sqrt();
    assert!((mean - 1.0).abs() < 0.15 && (sd - 2.0).abs() < 0.15, "{mean} {sd}");
    let u = a[1].1.data();
    assert!(u.iter().all(|&v| (-1.0..3.0).contains(&v)));
    assert!((u.iter().sum::<f32>() / 4000.0 - 1.0).abs() < 0.15);
    let k = a[2].1.data();
    assert_eq!(a[2].1.shape(), &[1, 4000]);
    let ones = k.iter().filter(|&&v| v == 1.0).count() as f32 / 4000.0;
    assert!((ones - 0.75).abs() < 0.03, "{ones}");
}

#[test]
fn loop_without_iterations_and_unknown_subgraph_values() {
    // a trip count of 0 leaves the loop-carried value as it came in
    let body = [
        bytes_field(1, &node("Add", &["v", "one"], &["v2"], &[])),
        bytes_field(1, &node("Identity", &["c"], &["c2"], &[])),
        bytes_field(11, &value_info("i", 7, &[])),
        bytes_field(11, &value_info("c", 9, &[])),
        bytes_field(11, &value_info("v", 1, &[])),
        bytes_field(12, &text(1, "c2")),
        bytes_field(12, &text(1, "v2")),
    ]
    .concat();
    let loop_attr = [text(1, "body"), int_field(20, 5), bytes_field(6, &body)].concat();
    let m = model(
        &[node("Loop", &["n", "", "x"], &["y"], &[loop_attr])],
        &[floats("one", &[], &[1.0])],
        &[value_info("n", 7, &[]), value_info("x", 1, &[])],
        &["y"],
        17,
    );
    let x = Tensor::scalar(2.5);
    assert_eq!(output(&m, &[("n", &Tensor::scalar(0.0)), ("x", &x)], 0), [2.5]);
    assert_eq!(output(&m, &[("n", &Tensor::scalar(3.0)), ("x", &x)], 0), [5.5]);
    // a subgraph reading a name nothing defines fails at load time
    let bad = [bytes_field(1, &node("Neg", &["nowhere"], &["o"], &[])), bytes_field(12, &text(1, "o"))].concat();
    let then_attr = [text(1, "then_branch"), int_field(20, 5), bytes_field(6, &bad)].concat();
    let else_attr = [text(1, "else_branch"), int_field(20, 5), bytes_field(6, &bad)].concat();
    let mut g = bytes_field(1, &node("If", &["c"], &["y"], &[then_attr, else_attr]));
    g.extend(bytes_field(11, &value_info("c", 9, &[])));
    g.extend(bytes_field(12, &text(1, "y")));
    let e = Model::from_bytes(&[int_field(1, 8), bytes_field(7, &g)].concat(), Path::new(".")).err().unwrap();
    assert!(e.0.contains("nowhere"), "{e}");
}
// ------------------------------------------------------------ fast convolutions

fn conv_node(op: &str, attrs: &[(&str, Attr)]) -> Node {
    Node {
        op: op.into(),
        domain: String::new(),
        name: String::new(),
        inputs: Vec::new(),
        outputs: vec!["y".into()],
        attrs: attrs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
        implicit: Vec::new(),
    }
}

fn ints_attr(v: &[i64]) -> Attr {
    Attr::Ints(v.to_vec())
}

fn pattern(shape: &[usize], seed: usize) -> Tensor {
    let n: usize = shape.iter().product();
    Tensor::new(shape, (0..n).map(|i| (((i * 7 + seed * 13) % 23) as f32 - 11.0) * 0.07).collect()).unwrap()
}

fn assert_close(got: &Tensor, want: &Tensor, what: &str) {
    assert_eq!(got.shape(), want.shape(), "{what}");
    let scale = want.data().iter().fold(1.0f32, |m, v| m.max(v.abs()));
    let diff = got.data().iter().zip(want.data()).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(diff <= 1e-5 * scale * 10.0, "{what}: max difference {diff} (largest value {scale})");
}

/// Input shape, weight shape, whether there is a bias, and the attributes.
type ConvCase = (Vec<usize>, Vec<usize>, bool, Vec<(&'static str, Attr)>);

/// Convolutions the fast paths take: padding on all sides and on some,
/// strides, dilations, groups, 1-D.
fn conv_cases() -> Vec<ConvCase> {
    vec![
        (vec![2, 3, 9, 8], vec![4, 3, 3, 3], true, vec![("pads", ints_attr(&[1, 1, 1, 1]))]),
        (vec![2, 3, 9, 8], vec![4, 3, 3, 3], true, vec![("pads", ints_attr(&[1, 1, 1, 1])), ("strides", ints_attr(&[2, 2]))]),
        (vec![1, 3, 10, 7], vec![5, 3, 3, 2], false, vec![("pads", ints_attr(&[0, 1, 2, 0])), ("strides", ints_attr(&[2, 1]))]),
        (vec![1, 2, 11, 9], vec![3, 2, 3, 3], true, vec![("pads", ints_attr(&[2, 2, 2, 2])), ("dilations", ints_attr(&[2, 2]))]),
        (vec![2, 4, 6, 6], vec![6, 2, 3, 3], true, vec![("pads", ints_attr(&[1, 1, 1, 1])), ("group", Attr::Int(2))]),
        (vec![1, 4, 7, 7], vec![4, 1, 3, 3], false, vec![("pads", ints_attr(&[1, 1, 1, 1])), ("group", Attr::Int(4)), ("strides", ints_attr(&[2, 2]))]),
        (vec![2, 3, 17], vec![4, 3, 5], true, vec![("pads", ints_attr(&[2, 2])), ("strides", ints_attr(&[2]))]),
        (vec![1, 3, 12, 12], vec![2, 3, 1, 1], true, vec![]),
        (vec![1, 3, 9, 9], vec![2, 3, 3, 3], true, vec![("auto_pad", Attr::Str("SAME_UPPER".into())), ("strides", ints_attr(&[2, 2]))]),
        // enough work for the threaded split, several blocks of output positions
        (vec![1, 16, 40, 40], vec![32, 16, 3, 3], true, vec![("pads", ints_attr(&[1, 1, 1, 1]))]),
        (vec![2, 16, 21, 19], vec![24, 16, 3, 3], true, vec![("pads", ints_attr(&[1, 1, 1, 1])), ("strides", ints_attr(&[2, 2]))]),
    ]
}

#[test]
fn fast_convolution_matches_the_general_path() {
    for (i, (xs, ws, bias, attrs)) in conv_cases().into_iter().enumerate() {
        let (x, w) = (pattern(&xs, i), pattern(&ws, i + 5));
        let b = bias.then(|| pattern(&[ws[0]], i + 9));
        let n = conv_node("Conv", &attrs);
        let want = spatial::conv_reference(&n, &x, &w, b.as_ref()).unwrap();
        let got = spatial::conv(&n, &x, &w, b.as_ref()).unwrap();
        assert_close(&got, &want, &format!("case {i}"));
        // SiLU folded into the convolution
        let mut fused = n.clone();
        fused.attrs.insert(FUSED_SILU.into(), Attr::Int(1));
        let want = want.mul(&want.map(ops::sigmoid)).unwrap();
        assert_close(&spatial::conv(&fused, &x, &w, b.as_ref()).unwrap(), &want, &format!("case {i} with SiLU"));
    }
}

#[test]
fn sigmoid_times_input_folds_into_the_convolution() {
    let (w, b) = (pattern(&[2, 1, 3, 3], 1), pattern(&[2], 2));
    let raw = |name: &str, t: &Tensor| floats(name, &t.shape().iter().map(|&d| d as i64).collect::<Vec<_>>(), t.data());
    let build = |extra_reader: bool| {
        let mut nodes = vec![
            node("Conv", &["x", "w", "b"], &["c"], &[attr_ints("pads", &[1, 1, 1, 1])]),
            node("Sigmoid", &["c"], &["s"], &[]),
            node("Mul", &["s", "c"], &["y"], &[]),
        ];
        let mut outs = vec!["y"];
        if extra_reader {
            // the convolution's output is read elsewhere too: nothing folds
            nodes.push(node("Neg", &["c"], &["z"], &[]));
            outs.push("z");
        }
        model(&nodes, &[raw("w", &w), raw("b", &b)], &[value_info("x", 1, &[1, 1, 5, 5])], &outs, 17)
    };
    let x = pattern(&[1, 1, 5, 5], 3);
    let (folded, kept) = (build(false), build(true));
    assert_eq!(folded.op_counts().get("Sigmoid"), None);
    assert_eq!(kept.op_counts().get("Sigmoid"), Some(&1));
    let a = Tensor::new(&[1, 2, 5, 5], output(&folded, &[("x", &x)], 0)).unwrap();
    let b2 = Tensor::new(&[1, 2, 5, 5], output(&kept, &[("x", &x)], 0)).unwrap();
    assert_close(&a, &b2, "folded SiLU");
}

#[test]
fn nearest_resize_is_a_gather() {
    let m = model(
        &[node("Resize", &["x", "", "sc"], &["y"], &[attr_str("mode", "nearest")])],
        &[floats("sc", &[4], &[1.0, 1.0, 2.0, 2.0])],
        &[value_info("x", 1, &[1, 2, 3, 3])],
        &["y"],
        13,
    );
    let x = pattern(&[1, 2, 3, 3], 4);
    let y = output(&m, &[("x", &x)], 0);
    for c in 0..2 {
        for i in 0..6 {
            for j in 0..6 {
                assert_eq!(y[(c * 6 + i) * 6 + j], x.data()[(c * 3 + i / 2) * 3 + j / 2]);
            }
        }
    }
}

#[cfg(feature = "gpu")]
mod on_the_gpu {
    use super::*;
    use crate::backend::Device;

    #[test]
    fn gpu_convolution_matches_the_cpu() {
        if !crate::gpu::available() {
            return;
        }
        for (i, (xs, ws, bias, attrs)) in conv_cases().into_iter().enumerate() {
            let (x, w) = (pattern(&xs, i), pattern(&ws, i + 5));
            let b = bias.then(|| pattern(&[ws[0]], i + 9));
            let mut n = conv_node("Conv", &attrs);
            n.attrs.insert(FUSED_SILU.into(), Attr::Int(i64::from(i % 2 == 0)));
            let cpu = spatial::conv(&n, &x, &w, b.as_ref()).unwrap();
            let gpu = spatial::conv(&n, &x.to_device(Device::Gpu), &w, b.as_ref()).unwrap();
            // the result stays on the GPU, whichever kernel made it
            assert!(gpu.is_gpu(), "case {i}");
            assert_close(&gpu.to_device(Device::Cpu), &cpu, &format!("case {i}"));
        }
    }

    #[test]
    fn gpu_max_pool_and_resize_match_the_cpu() {
        if !crate::gpu::available() {
            return;
        }
        let x = pattern(&[1, 3, 9, 8], 6);
        for attrs in [
            vec![("kernel_shape", ints_attr(&[5, 5])), ("pads", ints_attr(&[2, 2, 2, 2]))],
            vec![("kernel_shape", ints_attr(&[3, 3])), ("strides", ints_attr(&[2, 2])), ("pads", ints_attr(&[0, 1, 1, 0]))],
            vec![("kernel_shape", ints_attr(&[2, 2])), ("strides", ints_attr(&[2, 2]))],
        ] {
            let n = conv_node("MaxPool", &attrs);
            let cpu = spatial::pool(&n, &x, true).unwrap().remove(0).t;
            let gpu = spatial::pool(&n, &x.to_device(Device::Gpu), true).unwrap().remove(0).t;
            assert!(gpu.is_gpu());
            assert_eq!(gpu.to_device(Device::Cpu).data(), cpu.data(), "{attrs:?}");
        }
        let m = model(
            &[node("Resize", &["x", "", "sc"], &["y"], &[attr_str("mode", "nearest")]), node("Sigmoid", &["y"], &["z"], &[])],
            &[floats("sc", &[4], &[1.0, 1.0, 2.0, 2.0])],
            &[value_info("x", 1, &[1, 3, 9, 8])],
            &["z"],
            13,
        );
        let cpu = m.run(&[("x", &x)]).unwrap().remove(0).1;
        // an input on the GPU keeps the run there (as Tensor_Device "gpu" places it)
        let gpu = m.run(&[("x", &x.to_device(Device::Gpu))]).unwrap().remove(0).1;
        assert!(gpu.is_gpu());
        assert_close(&gpu.to_device(Device::Cpu), &cpu, "Resize then Sigmoid");
    }
}
