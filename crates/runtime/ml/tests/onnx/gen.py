"""Makes the ONNX test models of qb-ml and their reference outputs.

    python crates/runtime/ml/tests/onnx/gen.py

Needs torch and onnxruntime (not the onnx package). Models come from two places:

- torch.onnx.export with the TorchScript exporter (dynamo=False): an MLP, a CNN,
  a small Transformer encoder (at two opsets), an upsampling decoder, a model\n  of opset 9 forms and a model
  that touches many operators. That exporter only needs the onnx package to
  splice in custom functions, which these models do not have, so that step is
  replaced by one that returns the bytes unchanged.
- a small protobuf writer below, for operators, attributes and weight encodings
  torch does not produce (float16 / double / int32 / int8 weights, a weight in a
  separate file, Gelu of opset 20, TopK, Resize modes, padded pooling, ...).

For each model, onnxruntime (graph optimizations off) computes the outputs; the
inputs and outputs go to <name>.ref, which tests/onnx/main.rs reads:

    b"QBREF1", u32 count, then per tensor:
    u8 role (0 input, 1 output), u32 name length, name (UTF-8),
    u8 kind (0 float, 1 integer), u32 rank, u32 sizes..., f32 values
"""

import os
import struct
import sys
import warnings

import numpy as np
import onnxruntime as ort
import torch
import torch.nn as nn
import torch.nn.functional as F

warnings.filterwarnings("ignore")
HERE = os.path.dirname(os.path.abspath(__file__))

from torch.onnx._internal import onnx_proto_utils  # noqa: E402

onnx_proto_utils._add_onnxscript_fn = lambda model_bytes, custom_opsets: model_bytes


# --------------------------------------------------------------------- reference files


def write_ref(name, inputs, outputs):
    out = bytearray(b"QBREF1")
    items = [(0, k, v) for k, v in inputs.items()] + [(1, k, v) for k, v in outputs]
    out += struct.pack("<I", len(items))
    for role, key, arr in items:
        arr = np.asarray(arr)
        kind = 0 if arr.dtype.kind == "f" else 1
        nb = key.encode()
        out += struct.pack("<BI", role, len(nb)) + nb
        out += struct.pack("<BI", kind, arr.ndim)
        out += struct.pack("<%dI" % arr.ndim, *arr.shape)
        out += np.ascontiguousarray(arr, dtype="<f4").tobytes()
    with open(os.path.join(HERE, name + ".ref"), "wb") as f:
        f.write(out)


def reference(name, inputs):
    path = os.path.join(HERE, name + ".onnx")
    so = ort.SessionOptions()
    so.graph_optimization_level = ort.GraphOptimizationLevel.ORT_DISABLE_ALL
    s = ort.InferenceSession(path, so, providers=["CPUExecutionProvider"])
    names = [o.name for o in s.get_outputs()]
    res = s.run(None, inputs)
    write_ref(name, inputs, list(zip(names, res)))
    size = os.path.getsize(path)
    print(f"{name}: {size} bytes, {len(names)} outputs")
    return res


def export(name, model, args, input_names, output_names, opset, dynamic_axes=None):
    model.eval()
    path = os.path.join(HERE, name + ".onnx")
    torch.onnx.export(
        model,
        args,
        path,
        dynamo=False,
        input_names=input_names,
        output_names=output_names,
        opset_version=opset,
        dynamic_axes=dynamic_axes,
        do_constant_folding=True,
    )
    feeds = {k: v.numpy() for k, v in zip(input_names, args)}
    res = reference(name, feeds)
    with torch.no_grad():
        want = model(*args)
    if not isinstance(want, (tuple, list)):
        want = [want]
    worst = max(float(np.max(np.abs(r.astype(np.float64) - w.numpy().astype(np.float64)))) if r.size else 0.0 for r, w in zip(res, want))
    print(f"  torch vs onnxruntime: {worst:.2e}")


# --------------------------------------------------------------------- torch models


class Cnn(nn.Module):
    def __init__(self):
        super().__init__()
        self.c1 = nn.Conv2d(3, 8, 3, padding=1)
        self.b1 = nn.BatchNorm2d(8)
        self.c2 = nn.Conv2d(8, 16, 3, stride=2, padding=1)
        self.dw = nn.Conv2d(16, 16, 3, padding=2, dilation=2, groups=16)
        self.b2 = nn.BatchNorm2d(16)
        self.pw = nn.Conv2d(16, 24, 1)
        self.g2 = nn.Conv2d(24, 24, 3, padding=1, groups=4, bias=False)
        self.fc = nn.Linear(24, 10)

    def forward(self, x):
        x = F.relu(self.b1(self.c1(x)))
        x = F.max_pool2d(x, 2)
        x = F.relu6(self.c2(x))
        x = self.b2(F.relu(self.dw(x)))  # a BatchNormalization the exporter cannot fold into a conv
        x = F.hardswish(self.pw(x))
        x = F.avg_pool2d(self.g2(x), 3, stride=1, padding=1)
        x = F.adaptive_avg_pool2d(x, 1).flatten(1)
        return F.softmax(self.fc(x), dim=1)


class Decoder(nn.Module):
    def __init__(self):
        super().__init__()
        self.up = nn.ConvTranspose2d(4, 6, 3, stride=2, padding=1, output_padding=1)
        self.upg = nn.ConvTranspose2d(6, 6, 4, stride=2, padding=1, groups=2)
        self.inorm = nn.InstanceNorm2d(6, affine=True)
        self.gnorm = nn.GroupNorm(3, 6)
        self.c1d = nn.Conv1d(6, 5, 3, padding=1)
        self.prelu = nn.PReLU(6)

    def forward(self, x):
        a = self.prelu(self.up(x))
        b = self.gnorm(self.inorm(self.upg(a)))
        near = F.interpolate(x, scale_factor=2, mode="nearest")
        lin = F.interpolate(x, size=(7, 9), mode="bilinear", align_corners=False)
        corners = F.interpolate(x, scale_factor=1.5, mode="bilinear", align_corners=True)
        cubic = F.interpolate(x, scale_factor=2, mode="bicubic", align_corners=False)
        seq = b.mean(dim=2)
        seq = F.max_pool1d(self.c1d(seq), 2, ceil_mode=True)
        refl = F.pad(x, (2, 1, 1, 2), mode="reflect")
        edge = F.pad(x, (1, 1, 2, 0), mode="replicate")
        shuffle = F.pixel_shuffle(a[:, :4], 2)
        unshuffle = F.pixel_unshuffle(x, 2)
        return b, near, lin, corners, cubic, seq, refl, edge, shuffle, unshuffle


class Encoder(nn.Module):
    def __init__(self, vocab=50, d=32):
        super().__init__()
        self.emb = nn.Embedding(vocab, d)
        self.pos = nn.Parameter(torch.randn(16, d) * 0.1)
        self.layer = nn.TransformerEncoderLayer(d, 4, 64, dropout=0.1, activation="gelu", batch_first=True)
        self.norm = nn.LayerNorm(d)
        self.head = nn.Linear(d, 3)

    def forward(self, tokens, mask):
        n = tokens.shape[1]
        h = self.emb(tokens) + self.pos[:n]
        h = self.layer(h, src_key_padding_mask=mask > 0.5)
        h = self.norm(h)
        return self.head(h.mean(dim=1)), h


class Old(nn.Module):
    """Operators in their old forms (opset 9: attributes where later opsets take inputs)."""

    def __init__(self):
        super().__init__()
        self.fc = nn.Linear(6, 4)
        self.conv = nn.Conv2d(2, 3, 3, padding=1)

    def forward(self, x):
        y = F.interpolate(self.conv(x), scale_factor=2, mode="nearest")
        y = F.pad(y, (1, 1, 0, 0))[:, :, 1:5, 2:-1]
        z = self.fc(x).clamp(-1, 1)
        s = F.softmax(z, dim=1)
        u = z.sum(dim=2, keepdim=False).unsqueeze(1).squeeze(1)
        return y, s, u


class Ops(nn.Module):
    def forward(self, x, idx):
        o = {}
        o["where"] = torch.where(x > 0, x, x * 0.5)
        o["eqmax"] = (x == x.max()).float()
        o["abs_sqrt"] = x.abs().sqrt()
        o["log1p"] = torch.exp(-x.abs()).log1p()
        o["erf"] = torch.erf(x)
        o["powdiv"] = x.pow(2) / (x.abs() + 1) - x.pow(3)
        o["clip"] = torch.clamp(x, -0.5, 0.5)
        o["pad"] = F.pad(x, (1, 2, 0, 1), value=0.25)
        o["perm"] = x.permute(0, 2, 1, 3).reshape(2, 4, -1)
        o["cat"] = torch.cat([x, x * 2], dim=1)
        a, b = x.split([1, 2], dim=1)
        o["split"] = a * 2 + b.sum(dim=1, keepdim=True)
        o["slice"] = x[:, 1:, ::2, -3:]
        o["flip"] = x.flip(-1)
        o["squeeze"] = x[:, :1].squeeze(1).unsqueeze(-1)
        o["gather"] = x.index_select(1, idx % 3)
        o["embed"] = x[:, 0, 0][idx % 2]
        o["view"] = x.view(x.size(0), -1)[:, : x.size(-1)]
        o["zeros"] = torch.zeros(x.size(0), x.size(3)) + x[:, 0, 0]
        o["arange"] = torch.arange(x.size(-1)).float() * x[0, 0, 0]
        o["expand"] = x[:, :1].expand(-1, 3, -1, -1) + 1
        o["tile"] = x.repeat(1, 2, 1, 1)
        o["argmax"] = x.argmax(dim=-1)
        o["argmin"] = x.argmin(dim=1, keepdim=True)
        o["mean"] = x.mean(dim=(2, 3))
        o["amax"] = x.amax(-1) + x.amin(1).sum()
        o["prod"] = x.prod(dim=1)
        o["lse"] = torch.logsumexp(x, dim=2)
        o["norm"] = x.norm(dim=-1)
        o["acts"] = F.leaky_relu(x, 0.1) + torch.sigmoid(x) + F.hardsigmoid(x) + F.elu(x) + F.selu(x) + F.softplus(x) + F.silu(x) + F.softsign(x) + F.celu(x, 0.7)
        o["gelu"] = F.gelu(x) + F.gelu(x, approximate="tanh") + F.mish(x)
        o["softmax"] = F.softmax(x, dim=1) + F.log_softmax(x, dim=-1)
        o["tril"] = torch.tril(x, diagonal=1) + torch.triu(x, -1)
        o["cumsum"] = x.cumsum(dim=2)
        v, i = x.topk(2, dim=-1)
        o["topk_v"] = v
        o["topk_i"] = i
        o["cast"] = (x * 3).to(torch.int64)
        o["rounding"] = x.floor() + (x * 2).ceil() + (x * 3).round() + x.sign() - x.neg() + (x.abs() + 1).reciprocal() + x.sin() + x.cos()
        o["minmax"] = torch.minimum(x, x * x) + torch.maximum(x, -x)
        o["logic"] = (((x > 0) & (x < 1)) | ((x < -1) ^ (x < -2)) | ~(x != x)).float()
        o["intdiv"] = idx // 2 + torch.div(idx * 7, 3, rounding_mode="trunc")
        o["shape"] = torch.tensor(x.shape)
        o["gathel"] = torch.gather(x, 3, (x.argsort(dim=3) % 5)[..., :2])
        o["nonzero"] = torch.nonzero(x > 1)
        o["matmul"] = x @ x.transpose(-1, -2)
        o["bmm"] = torch.matmul(x[0], x[1].transpose(-1, -2)[..., :2])
        o["div_sub"] = (x - x.mean()) / (x.std() + 1e-3)
        return tuple(o.values())


def torch_models():
    torch.manual_seed(7)
    mlp = nn.Sequential(nn.Linear(8, 32), nn.ReLU(), nn.Linear(32, 16), nn.Tanh(), nn.Linear(16, 4), nn.Softmax(dim=-1))
    x = torch.randn(5, 8)
    export("mlp", mlp, (x,), ["x"], ["probs"], 17, {"x": {0: "batch"}, "probs": {0: "batch"}})

    cnn = Cnn()
    for m in cnn.modules():
        if isinstance(m, nn.BatchNorm2d):
            m.running_mean.uniform_(-0.5, 0.5)
            m.running_var.uniform_(0.5, 2.0)
            m.weight.data.uniform_(0.5, 1.5)
            m.bias.data.uniform_(-0.2, 0.2)
    x = torch.randn(2, 3, 16, 16)
    export("cnn", cnn, (x,), ["image"], ["probs"], 13, {"image": {0: "batch"}, "probs": {0: "batch"}})

    dec = Decoder()
    x = torch.randn(1, 4, 6, 6)
    outs = ["b", "near", "lin", "corners", "cubic", "seq", "refl", "edge", "shuffle", "unshuffle"]
    export("decoder", dec, (x,), ["x"], outs, 17)

    enc = Encoder()
    tokens = torch.randint(0, 50, (2, 7))
    mask = torch.zeros(2, 7)
    mask[1, 5:] = 1.0
    dyn = {"tokens": {0: "batch", 1: "seq"}, "mask": {0: "batch", 1: "seq"}}
    export("transformer", enc, (tokens, mask), ["tokens", "mask"], ["logits", "hidden"], 17, dyn)
    export("transformer14", enc, (tokens, mask), ["tokens", "mask"], ["logits", "hidden"], 14, dyn)

    old = Old()
    x = torch.randn(2, 2, 4, 6)
    export("old9", old, (x,), ["x"], ["y", "s", "u"], 9)

    ops = Ops()
    x = torch.randn(2, 3, 4, 5)
    idx = torch.tensor([2, 0, 4], dtype=torch.int64)
    names = ["where", "eqmax", "abs_sqrt", "log1p", "erf", "powdiv", "clip", "pad", "perm", "cat", "split", "slice", "flip", "squeeze", "gather", "embed", "view", "zeros", "arange", "expand", "tile", "argmax", "argmin", "mean", "amax", "prod", "lse", "norm", "acts", "gelu", "softmax", "tril", "cumsum", "topk_v", "topk_i", "cast", "rounding", "minmax", "logic", "intdiv", "shape", "gathel", "nonzero", "matmul", "bmm", "div_sub"]
    export("ops", ops, (x, idx), ["x", "idx"], names, 17, {"x": {0: "batch"}})


# --------------------------------------------------------------------- protobuf writer


def varint(n):
    n &= (1 << 64) - 1
    out = bytearray()
    while True:
        b = n & 0x7F
        n >>= 7
        if n:
            out.append(b | 0x80)
        else:
            out.append(b)
            return bytes(out)


def key(field, wire):
    return varint(field << 3 | wire)


def f_int(field, v):
    return key(field, 0) + varint(v)


def f_bytes(field, b):
    if isinstance(b, str):
        b = b.encode()
    return key(field, 2) + varint(len(b)) + b


def f_float(field, v):
    return key(field, 5) + struct.pack("<f", v)


def f_packed_ints(field, vals):
    return f_bytes(field, b"".join(varint(v) for v in vals))


def f_packed_floats(field, vals):
    return f_bytes(field, struct.pack("<%df" % len(vals), *vals))


FLOAT, UINT8, INT8, INT32, INT64, BOOL, FLOAT16, DOUBLE, BFLOAT16 = 1, 2, 3, 6, 7, 9, 10, 11, 16


def tensor(name, arr, dtype=FLOAT, how="raw", unpacked_dims=False, ext=None):
    """A TensorProto; how: raw (raw_data), field (the typed repeated field) or external."""
    arr = np.asarray(arr)
    b = b"".join(f_int(1, d) for d in arr.shape) if unpacked_dims else (f_packed_ints(1, arr.shape) if arr.ndim else b"")
    b += f_int(2, dtype) + f_bytes(8, name)
    flat = arr.reshape(-1)
    if dtype == FLOAT16:
        bits = flat.astype(np.float16).view(np.uint16)
        raw, field = bits.tobytes(), f_packed_ints(5, bits.tolist())
    elif dtype == BFLOAT16:
        bits = (flat.astype(np.float32).view(np.uint32) >> 16).astype(np.uint16)
        raw, field = bits.tobytes(), f_packed_ints(5, bits.tolist())
    elif dtype == DOUBLE:
        raw = flat.astype("<f8").tobytes()
        field = f_bytes(10, raw)
    elif dtype == INT64:
        raw, field = flat.astype("<i8").tobytes(), f_packed_ints(7, flat.astype(np.int64).tolist())
    elif dtype in (INT32, INT8, UINT8, BOOL):
        np_t = {INT32: "<i4", INT8: "i1", UINT8: "u1", BOOL: "?"}[dtype]
        raw, field = flat.astype(np_t).tobytes(), f_packed_ints(5, flat.astype(np.int64).tolist())
    else:
        raw, field = flat.astype("<f4").tobytes(), f_packed_floats(4, flat.astype(np.float32).tolist())
    if how == "raw":
        b += f_bytes(9, raw)
    elif how == "field":
        b += field
    else:
        fname, offset = ext
        with open(os.path.join(HERE, fname), "r+b" if os.path.exists(os.path.join(HERE, fname)) and offset else "wb") as f:
            f.seek(offset)
            f.write(raw)
        entry = lambda k, v: f_bytes(13, f_bytes(1, k) + f_bytes(2, v))  # noqa: E731
        b += entry("location", fname) + entry("offset", str(offset)) + entry("length", str(len(raw))) + f_int(14, 1)
    return b


def attr(name, v):
    b = f_bytes(1, name)
    if isinstance(v, float):
        return b + f_int(20, 1) + f_float(2, v)
    if isinstance(v, bool) or isinstance(v, int):
        return b + f_int(20, 2) + f_int(3, int(v))
    if isinstance(v, str):
        return b + f_int(20, 3) + f_bytes(4, v)
    if isinstance(v, bytes):  # an encoded TensorProto
        return b + f_int(20, 4) + f_bytes(5, v)
    if isinstance(v, list) and v and isinstance(v[0], float):
        return b + f_int(20, 6) + f_packed_floats(7, v)
    if isinstance(v, list):
        return b + f_int(20, 7) + f_packed_ints(8, v)
    raise TypeError(v)


def node(op, inputs, outputs, **attrs):
    b = b"".join(f_bytes(1, i) for i in inputs) + b"".join(f_bytes(2, o) for o in outputs)
    b += f_bytes(3, outputs[0] + "_node") + f_bytes(4, op)
    b += b"".join(f_bytes(5, attr(k, v)) for k, v in attrs.items())
    return b


def value_info(name, elem, dims):
    shape = b""
    for d in dims or []:
        shape += f_bytes(1, f_int(1, d) if isinstance(d, int) else f_bytes(2, d))
    tt = f_int(1, elem)
    if dims is not None:
        tt += f_bytes(2, shape)
    return f_bytes(1, name) + f_bytes(2, f_bytes(1, tt))


def model_bytes(nodes, inits, inputs, outputs, opset):
    g = b"".join(f_bytes(1, n) for n in nodes) + f_bytes(2, "handmade")
    g += b"".join(f_bytes(5, t) for t in inits)
    g += b"".join(f_bytes(11, i) for i in inputs) + b"".join(f_bytes(12, o) for o in outputs)
    m = f_int(1, 9) + f_bytes(2, "qb-ml gen.py") + f_bytes(3, "1") + f_bytes(7, g)
    m += f_bytes(8, f_bytes(1, "") + f_int(2, opset))
    return m


def save_handmade(name, nodes, inits, inputs, outputs, opset, feeds):
    with open(os.path.join(HERE, name + ".onnx"), "wb") as f:
        f.write(model_bytes(nodes, inits, inputs, outputs, opset))
    reference(name, feeds)


def handmade():
    rng = np.random.default_rng(3)
    x = rng.standard_normal((1, 4, 6, 7)).astype(np.float32)
    v = rng.standard_normal((3, 5)).astype(np.float32)
    out_names = []
    nodes = []

    def out(n, elem=FLOAT):
        out_names.append((n, elem))
        return n

    # weights in every encoding, each used so a wrong value shows in an output
    w16 = rng.standard_normal((5,)).astype(np.float16).astype(np.float32)
    wbf = np.array([1.5, -2.25, 0.125, 3.0, -0.5], dtype=np.float32)
    w64 = rng.standard_normal((5,))
    wi32 = np.array([1, -2, 3, -4, 5])
    wi8 = np.array([-7, 3, 0, 127, -128])
    wu8 = np.array([0, 9, 200, 255, 1])
    wb = np.array([True, False, True, True, False])
    wext = rng.standard_normal((5,)).astype(np.float32)
    wext2 = rng.standard_normal((3, 1)).astype(np.float32)
    inits = [
        tensor("w16", w16, FLOAT16, "field"),
        tensor("w16raw", w16, FLOAT16, "raw"),
        tensor("wbf", wbf, BFLOAT16, "field"),
        tensor("w64", w64, DOUBLE, "field"),
        tensor("w64raw", w64, DOUBLE, "raw"),
        tensor("wi32", wi32, INT32, "field", unpacked_dims=True),
        tensor("wi8", wi8, INT8, "raw"),
        tensor("wi8f", wi8, INT8, "field"),
        tensor("wu8", wu8, UINT8, "raw"),
        tensor("wb", wb, BOOL, "raw"),
        tensor("wext", wext, FLOAT, "external", ext=("handmade.bin", 0)),
        tensor("wext2", wext2, FLOAT, "external", ext=("handmade.bin", 64)),
        tensor("wf", v, FLOAT, "field"),
        tensor("k2", np.array([2]), INT64, "raw"),
        tensor("k3", np.array([3]), INT32, "raw"),
        tensor("ax1", np.array([1]), INT64, "raw"),
        tensor("ax23", np.array([2, 3]), INT64, "field"),
        tensor("cumax", np.array(1), INT64, "raw"),
        tensor("trik", np.array(-1), INT64, "raw"),
        tensor("rsizes", np.array([1, 4, 9, 5]), INT64, "raw"),
        tensor("rscales", np.array([1.0, 1.0, 1.5, 0.75], dtype=np.float32), FLOAT, "raw"),
        tensor("rscales2", np.array([1.0, 1.0, 2.0, 2.0], dtype=np.float32), FLOAT, "raw"),
        tensor("empty", np.zeros((0,), dtype=np.float32), FLOAT, "raw"),
        tensor("cw", rng.standard_normal((6, 4, 3, 3)).astype(np.float32) * 0.3, FLOAT, "raw"),
        tensor("cb", rng.standard_normal((6,)).astype(np.float32), FLOAT, "raw"),
        tensor("tw", rng.standard_normal((4, 3, 3, 2)).astype(np.float32) * 0.3, FLOAT, "raw"),
        tensor("pads", np.array([0, 0, 1, 2, 0, 0, 2, 1]), INT64, "raw"),
        tensor("crop", np.array([0, 0, -1, 1, 0, 0, 0, -2]), INT64, "raw"),
        tensor("padval", np.array(0.5, dtype=np.float32), FLOAT, "raw"),
        tensor("cshape", np.array([2, 3]), INT64, "raw"),
        tensor("lnw", rng.standard_normal((7,)).astype(np.float32), FLOAT, "raw"),
        tensor("lnw2", rng.standard_normal((6, 7)).astype(np.float32), FLOAT, "raw"),
        tensor("lnb", rng.standard_normal((7,)).astype(np.float32), FLOAT, "raw"),
        tensor("gidx", np.array([[0, 2, 1], [1, 1, 0], [2, 0, 2]]), INT64, "raw"),
    ]
    one5 = ["w16", "w16raw", "wbf", "w64", "w64raw", "wi32", "wi8", "wi8f", "wu8", "wb", "wext"]
    casted = []
    for w in one5:
        nodes.append(node("Cast", [w], [w + "_f"], to=FLOAT))
        casted.append(w + "_f")
    nodes.append(node("Concat", casted, [out("weights")], axis=0))
    nodes.append(node("Mul", ["wf", "wext2"], [out("ext_mul")]))

    # activations and math with attributes
    nodes.append(node("Gelu", ["x"], [out("gelu")]))
    nodes.append(node("Gelu", ["x"], [out("gelu_tanh")], approximate="tanh"))
    nodes.append(node("HardSigmoid", ["x"], [out("hsig")], alpha=0.3, beta=0.4))
    nodes.append(node("Elu", ["x"], [out("elu")], alpha=0.7))
    nodes.append(node("Selu", ["x"], [out("selu")]))
    nodes.append(node("ThresholdedRelu", ["x"], [out("trelu")], alpha=0.4))
    nodes.append(node("Mish", ["x"], [out("mish")]))
    nodes.append(node("Hardmax", ["x"], [out("hardmax")], axis=1))
    nodes.append(node("Softmax", ["x"], [out("softmax2")], axis=2))
    nodes.append(node("LogSoftmax", ["x"], [out("logsoftmax")], axis=-1))
    nodes.append(node("Mod", ["wi32", "k3"], [out("imod", INT32)]))
    nodes.append(node("Mod", ["x", "padval"], [out("fmod")], fmod=1))
    nodes.append(node("Round", ["x"], [out("round")]))
    nodes.append(node("IsNaN", ["x"], ["isnan"]))
    nodes.append(node("Cast", ["isnan"], [out("isnan_f")], to=FLOAT))
    nodes.append(node("IsInf", ["x"], ["isinf"]))
    nodes.append(node("Cast", ["isinf"], [out("isinf_f")], to=FLOAT))

    # reductions with axes as an input (opset 18 and later)
    nodes.append(node("ReduceLogSumExp", ["x", "ax1"], [out("rlse")]))
    nodes.append(node("ReduceL2", ["x", "ax23"], [out("rl2")], keepdims=0))
    nodes.append(node("ReduceL1", ["x", "ax1"], [out("rl1")]))
    nodes.append(node("ReduceProd", ["v", "ax1"], [out("rprod")]))
    nodes.append(node("ReduceSumSquare", ["x", "ax23"], [out("rss")]))
    nodes.append(node("ReduceMin", ["x"], [out("rmin_all")], keepdims=0))
    nodes.append(node("ReduceMean", ["x", "empty_i"], [out("rmean_noop")], noop_with_empty_axes=1))
    nodes.append(node("Constant", [], ["empty_i"], value=tensor("e", np.zeros((0,), dtype=np.int64), INT64, "raw")))
    nodes.append(node("ArgMax", ["x"], [out("argmax_last", INT64)], axis=3, keepdims=0, select_last_index=1))

    # indexing
    nodes.append(node("TopK", ["v", "k2"], [out("topk_v"), out("topk_i", INT64)], axis=1, largest=0))
    nodes.append(node("CumSum", ["x", "cumax"], [out("cumsum_ex_rev")], exclusive=1, reverse=1))
    nodes.append(node("Trilu", ["x", "trik"], [out("tril")], upper=0))
    nodes.append(node("NonZero", ["v"], [out("nonzero", INT64)]))
    nodes.append(node("GatherElements", ["v", "gidx"], [out("gathel")], axis=0))
    nodes.append(node("DepthToSpace", ["x"], [out("d2s_crd")], blocksize=2, mode="CRD"))
    nodes.append(node("DepthToSpace", ["x"], [out("d2s_dcr")], blocksize=2, mode="DCR"))
    nodes.append(node("SpaceToDepth", ["x6"], [out("s2d")], blocksize=2))
    nodes.append(node("Slice", ["x", "ax1", "k2", "ax1"], ["x6pre"]))
    nodes.append(node("Pad", ["x6pre", "padsx6"], ["x6"]))
    nodes.append(node("Constant", [], ["padsx6"], value_ints=[0, 0, 0, 0, 0, 0, 0, 1]))
    nodes.append(node("ConstantOfShape", ["cshape"], [out("cos")], value=tensor("val", np.array([2.5], dtype=np.float32))))
    nodes.append(node("Constant", [], [out("cfloats")], value_floats=[1.0, 2.5, -3.0]))
    nodes.append(node("Constant", [], [out("cfloat")], value_float=0.75))
    nodes.append(node("Split", ["x", "s22"], [out("split_a"), out("split_b")], axis=3))
    nodes.append(node("Constant", [], ["s22"], value_ints=[3, 4]))
    nodes.append(node("Split", ["x"], [out("split_n1"), out("split_n2"), out("split_n3")], axis=2, num_outputs=3))
    nodes.append(node("Pad", ["x", "pads", "padval"], [out("pad_const")]))
    nodes.append(node("Pad", ["x", "pads"], [out("pad_wrap")], mode="wrap"))
    nodes.append(node("Pad", ["x", "crop"], [out("pad_crop")], mode="edge"))

    # windows
    nodes.append(node("Conv", ["x", "cw", "cb"], [out("conv_same")], auto_pad="SAME_UPPER", strides=[2, 2]))
    nodes.append(node("Conv", ["x", "cw"], [out("conv_asym")], pads=[0, 1, 2, 0], dilations=[1, 2]))
    nodes.append(node("ConvTranspose", ["x", "tw"], [out("convt_shape")], strides=[2, 3], output_shape=[12, 19]))
    nodes.append(node("ConvTranspose", ["x", "tw"], [out("convt_dil")], dilations=[2, 1], pads=[1, 0, 0, 1]))
    nodes.append(node("MaxPool", ["x"], [out("maxpool"), out("maxpool_idx", INT64)], kernel_shape=[3, 2], strides=[2, 2], pads=[1, 0, 1, 1], dilations=[1, 2]))
    nodes.append(node("MaxPool", ["x"], [out("maxpool_ceil")], kernel_shape=[2, 2], strides=[2, 2], ceil_mode=1))
    nodes.append(node("AveragePool", ["x"], [out("avg_incl")], kernel_shape=[3, 3], strides=[2, 2], pads=[1, 1, 1, 1], count_include_pad=1))
    nodes.append(node("AveragePool", ["x"], [out("avg_ceil")], kernel_shape=[2, 3], strides=[2, 2], ceil_mode=1))
    nodes.append(node("AveragePool", ["x"], [out("avg_same")], kernel_shape=[3, 3], auto_pad="SAME_LOWER"))
    nodes.append(node("GlobalMaxPool", ["x"], [out("gmax")]))
    nodes.append(node("LayerNormalization", ["x", "lnw", "lnb"], [out("ln"), out("ln_mean"), out("ln_inv")], axis=-1, epsilon=1e-3))
    nodes.append(node("LayerNormalization", ["x", "lnw2"], [out("ln_axis2")], axis=2))
    nodes.append(node("Resize", ["x", "", "", "rsizes"], [out("rs_nearest_ceil")], mode="nearest", nearest_mode="ceil", coordinate_transformation_mode="asymmetric"))
    nodes.append(node("Resize", ["x", "", "rscales"], [out("rs_linear")], mode="linear"))
    nodes.append(node("Resize", ["x", "", "rscales"], [out("rs_cubic_excl")], mode="cubic", exclude_outside=1, cubic_coeff_a=-0.5))
    nodes.append(node("Resize", ["x", "", "rscales2"], [out("rs_pytorch")], mode="linear", coordinate_transformation_mode="pytorch_half_pixel"))
    nodes.append(node("Resize", ["x", "", "", "rsizes"], [out("rs_corners")], mode="cubic", coordinate_transformation_mode="align_corners"))
    nodes.append(node("Resize", ["x", "", "rscales"], [out("rs_floor")], mode="nearest", nearest_mode="floor", coordinate_transformation_mode="half_pixel"))

    inputs = [value_info("x", FLOAT, [1, 4, 6, 7]), value_info("v", FLOAT, ["rows", 5])]
    outputs = [value_info(n, elem, None) for n, elem in out_names]
    # the nodes go in reversed: the loader must sort them itself
    save_handmade("handmade", list(reversed(nodes)), inits, inputs, outputs, 20, {"x": x, "v": v})


def unsupported():
    """A model with operators qb-ml does not run (loading must fail and name them)."""
    nodes = [node("Einsum", ["a", "a"], ["b"], equation="ij,ij->i"), node("Relu", ["b"], ["c"]), node("Unique", ["c"], ["d"])]
    m = model_bytes(nodes, [], [value_info("a", FLOAT, [2, 2])], [value_info("d", FLOAT, None)], 17)
    with open(os.path.join(HERE, "unsupported.onnx"), "wb") as f:
        f.write(m)


if __name__ == "__main__":
    which = sys.argv[1:] or ["torch", "handmade"]
    if "torch" in which:
        torch_models()
    if "handmade" in which:
        handmade()
        unsupported()
