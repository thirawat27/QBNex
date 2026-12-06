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


FLOAT, UINT8, INT8, UINT16, INT16, INT32, INT64, BOOL, FLOAT16, DOUBLE, BFLOAT16 = 1, 2, 3, 4, 5, 6, 7, 9, 10, 11, 16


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
    elif dtype in (INT32, INT16, UINT16, INT8, UINT8, BOOL):
        np_t = {INT32: "<i4", INT16: "<i2", UINT16: "<u2", INT8: "i1", UINT8: "u1", BOOL: "?"}[dtype]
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


class Graph(bytes):
    """An encoded GraphProto, for the subgraph attributes of If, Loop and Scan."""


def attr(name, v):
    b = f_bytes(1, name)
    if isinstance(v, Graph):
        return b + f_int(20, 5) + f_bytes(6, v)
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


def node(op, inputs, outputs, _domain=None, **attrs):
    b = b"".join(f_bytes(1, i) for i in inputs) + b"".join(f_bytes(2, o) for o in outputs)
    b += f_bytes(3, outputs[0] + "_node") + f_bytes(4, op)
    b += b"".join(f_bytes(5, attr(k, v)) for k, v in attrs.items())
    if _domain:
        b += f_bytes(7, _domain)
    return b


def value_info(name, elem, dims):
    shape = b""
    for d in dims or []:
        shape += f_bytes(1, f_int(1, d) if isinstance(d, int) else f_bytes(2, d))
    tt = f_int(1, elem)
    if dims is not None:
        tt += f_bytes(2, shape)
    return f_bytes(1, name) + f_bytes(2, f_bytes(1, tt))


def graph_bytes(nodes, inits, inputs, outputs, name="handmade"):
    g = b"".join(f_bytes(1, n) for n in nodes) + f_bytes(2, name)
    g += b"".join(f_bytes(5, t) for t in inits)
    g += b"".join(f_bytes(11, i) for i in inputs) + b"".join(f_bytes(12, o) for o in outputs)
    return Graph(g)


def model_bytes(nodes, inits, inputs, outputs, opset, domains=()):
    g = graph_bytes(nodes, inits, inputs, outputs)
    m = f_int(1, 10 if opset >= 21 else 9) + f_bytes(2, "qb-ml gen.py") + f_bytes(3, "1") + f_bytes(7, g)
    m += f_bytes(8, f_bytes(1, "") + f_int(2, opset))
    for d, v in domains:
        m += f_bytes(8, f_bytes(1, d) + f_int(2, v))
    return m


def save_handmade(name, nodes, inits, inputs, outputs, opset, feeds, domains=()):
    with open(os.path.join(HERE, name + ".onnx"), "wb") as f:
        f.write(model_bytes(nodes, inits, inputs, outputs, opset, domains))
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


# --------------------------------------------------------------------- 3-D windows, control flow, quantization, more operators


class Outs:
    """Collects the names (and element types) of a handmade model's outputs."""

    def __init__(self):
        self.items = []

    def __call__(self, name, elem=FLOAT):
        self.items.append((name, elem))
        return name

    def infos(self):
        return [value_info(n, e, None) for n, e in self.items]


def f32(a):
    return np.asarray(a, dtype=np.float32)


def spatial3d():
    rng = np.random.default_rng(11)
    x = rng.standard_normal((1, 4, 5, 6, 7)).astype(np.float32)
    out = Outs()
    inits = [
        tensor("w1", rng.standard_normal((6, 4, 3, 3, 3)).astype(np.float32) * 0.2),
        tensor("b1", rng.standard_normal((6,)).astype(np.float32)),
        tensor("w2", rng.standard_normal((6, 2, 2, 2, 3)).astype(np.float32) * 0.3),
        tensor("tw1", rng.standard_normal((4, 3, 2, 3, 2)).astype(np.float32) * 0.3),
        tensor("tb1", rng.standard_normal((3,)).astype(np.float32)),
        tensor("tw2", rng.standard_normal((4, 2, 3, 2, 2)).astype(np.float32) * 0.3),
    ]
    nodes = [
        node("Conv", ["x", "w1", "b1"], [out("conv_pad")], pads=[1, 0, 1, 1, 2, 0], strides=[1, 2, 2]),
        node("Conv", ["x", "w2"], [out("conv_group")], group=2, dilations=[2, 1, 1], pads=[1, 0, 1, 1, 0, 2], strides=[2, 1, 2]),
        node("Conv", ["x", "w2"], [out("conv_same")], group=2, auto_pad="SAME_UPPER", strides=[2, 1, 2]),
        node("ConvTranspose", ["x", "tw1", "tb1"], [out("convt")], strides=[2, 1, 2], pads=[0, 1, 0, 1, 0, 0], output_padding=[1, 0, 1]),
        node("ConvTranspose", ["x", "tw2"], [out("convt_group")], group=2, strides=[2, 2, 1], dilations=[1, 2, 1], output_shape=[10, 12, 8]),
        node("MaxPool", ["x"], [out("maxpool"), out("maxpool_idx", INT64)], kernel_shape=[2, 3, 2], strides=[2, 2, 2], pads=[1, 0, 1, 0, 1, 1], dilations=[1, 1, 2]),
        node("MaxPool", ["x"], [out("maxpool_ceil")], kernel_shape=[2, 2, 2], strides=[2, 2, 2], ceil_mode=1),
        node("AveragePool", ["x"], [out("avg_incl")], kernel_shape=[3, 3, 3], strides=[2, 2, 2], pads=[1, 1, 1, 1, 1, 1], count_include_pad=1),
        node("AveragePool", ["x"], [out("avg_ceil")], kernel_shape=[2, 3, 3], strides=[2, 2, 2], ceil_mode=1),
        node("AveragePool", ["x"], [out("avg_same")], kernel_shape=[3, 2, 3], auto_pad="SAME_UPPER"),
        node("GlobalAveragePool", ["x"], [out("gavg")]),
        node("GlobalMaxPool", ["x"], [out("gmax")]),
    ]
    save_handmade("spatial3d", nodes, inits, [value_info("x", FLOAT, [1, 4, 5, 6, 7])], out.infos(), 19, {"x": x})


def control():
    """If, Loop and Scan, with subgraphs that read values of the graphs around them."""
    rng = np.random.default_rng(5)
    x = rng.standard_normal((3, 4)).astype(np.float32)
    out = Outs()
    vi = value_info
    inits = [
        tensor("W", rng.standard_normal((4, 4)).astype(np.float32) * 0.5),
        tensor("bias", rng.standard_normal((4,)).astype(np.float32)),
        tensor("k5", f32(5.0)),
        tensor("one", f32(1.0)),
        tensor("half", f32(0.5)),
        tensor("two", f32(2.0)),
        tensor("zero_s", f32(0.0)),
        tensor("zero4", np.zeros(4, dtype=np.float32)),
        tensor("t", np.array(True), BOOL),
        tensor("axes1", np.array([1]), INT64),
    ]
    nodes = []
    # If on an input flag: the then branch reads x and an outer weight, the else branch has its own weight
    then1 = graph_bytes([node("Add", ["x", "bias"], ["t_out"])], [], [], [vi("t_out", FLOAT, None)], "then1")
    else1 = graph_bytes([node("Mul", ["x", "c2"], ["e_out"])], [tensor("c2", f32(2.0))], [], [vi("e_out", FLOAT, None)], "else1")
    nodes.append(node("If", ["flag"], [out("if_flag")], then_branch=then1, else_branch=else1))
    # If on a condition computed from the data
    nodes.append(node("ReduceSum", ["x"], ["xsum"], keepdims=0))
    nodes.append(node("Greater", ["xsum", "zero_s"], ["xpos"]))
    then2 = graph_bytes([node("Relu", ["x"], ["r_out"])], [], [], [vi("r_out", FLOAT, None)], "then2")
    else2 = graph_bytes([node("Neg", ["x"], ["n_out"])], [], [], [vi("n_out", FLOAT, None)], "else2")
    nodes.append(node("If", ["xpos"], [out("if_data")], then_branch=then2, else_branch=else2))
    # Loop with a trip count and a condition, a loop-carried value and a scan output
    body = graph_bytes(
        [
            node("MatMul", ["h_in", "W"], ["mm"]),
            node("Cast", ["i"], ["fi"], to=FLOAT),
            node("Add", ["mm", "fi"], ["a"]),
            node("Tanh", ["a"], ["h_out"]),
            node("ReduceSum", ["h_out"], ["s"], keepdims=0),
            node("Less", ["s", "k5"], ["c_out"]),
            node("ReduceSum", ["h_out", "axes1"], ["row"], keepdims=0),
        ],
        [],
        [vi("i", INT64, []), vi("c_in", BOOL, []), vi("h_in", FLOAT, [3, 4])],
        [vi("c_out", BOOL, []), vi("h_out", FLOAT, [3, 4]), vi("row", FLOAT, [3])],
        "body1",
    )
    nodes.append(node("Loop", ["n", "t", "x"], [out("loop_h"), out("loop_rows")], body=body))
    # Loop on a condition alone (no trip count)
    body2 = graph_bytes(
        [node("Add", ["c_in2", "one"], ["c_out2"]), node("Less", ["c_out2", "k5"], ["go"])],
        [],
        [vi("i2", INT64, []), vi("cond2", BOOL, []), vi("c_in2", FLOAT, [])],
        [vi("go", BOOL, []), vi("c_out2", FLOAT, [])],
        "body2",
    )
    nodes.append(node("Loop", ["", "t", "zero_s"], [out("loop_while")], body=body2))
    # Loop on a trip count alone, whose body holds an If that reads the body's input and a top-level weight
    inner_then = graph_bytes([node("Sub", ["h3", "bias"], ["it"])], [], [], [vi("it", FLOAT, None)], "inner_then")
    inner_else = graph_bytes([node("Add", ["h3", "bias"], ["ie"])], [], [], [vi("ie", FLOAT, None)], "inner_else")
    body3 = graph_bytes(
        [
            node("ReduceSum", ["h3"], ["s3"], keepdims=0),
            node("Greater", ["s3", "zero_s"], ["p3"]),
            node("If", ["p3"], ["ib"], then_branch=inner_then, else_branch=inner_else),
            node("Mul", ["ib", "half"], ["h3_out"]),
            node("Identity", ["cond3"], ["cond3_out"]),
        ],
        [],
        [vi("i3", INT64, []), vi("cond3", BOOL, []), vi("h3", FLOAT, [3, 4])],
        [vi("cond3_out", BOOL, []), vi("h3_out", FLOAT, [3, 4])],
        "body3",
    )
    nodes.append(node("Loop", ["n", "", "x"], [out("loop_nested")], body=body3))
    # Scan: one input forward along axis 0, one backward along axis 1; outputs stacked on other axes
    nodes.append(node("Transpose", ["x"], ["xt"]))
    sbody = graph_bytes(
        [node("Add", ["s_in", "row_in"], ["s1"]), node("Add", ["s1", "col_in"], ["s_out"]), node("Mul", ["s_out", "two"], ["y"]), node("Neg", ["row_in"], ["z"])],
        [],
        [vi("s_in", FLOAT, [4]), vi("row_in", FLOAT, [4]), vi("col_in", FLOAT, [4])],
        [vi("s_out", FLOAT, [4]), vi("y", FLOAT, [4]), vi("z", FLOAT, [4])],
        "scan_body",
    )
    nodes.append(
        node(
            "Scan",
            ["zero4", "x", "xt"],
            [out("scan_s"), out("scan_y"), out("scan_z")],
            body=sbody,
            num_scan_inputs=2,
            scan_input_axes=[0, 1],
            scan_input_directions=[0, 1],
            scan_output_axes=[1, 0],
            scan_output_directions=[1, 0],
        )
    )
    inputs = [vi("x", FLOAT, [3, 4]), vi("n", INT64, []), vi("flag", BOOL, [])]
    feeds = {"x": x, "n": np.array(4, dtype=np.int64), "flag": np.array(True)}
    save_handmade("control", nodes, inits, inputs, out.infos(), 17, feeds)
    feeds["flag"] = np.array(False)
    feeds["x"] = -x
    save_handmade("control_else", nodes, inits, inputs, out.infos(), 17, feeds)


def quant():
    """Quantized operators at opset 21 (per-tensor, per-axis and blocked)."""
    rng = np.random.default_rng(9)
    out = Outs()
    # quarter steps land exactly between two integers at scale 0.5: rounding must go to even
    xf = f32([[0.25, 0.75, -0.25, -0.75, 1.25, 63.9], [-70.0, 2.6, -1.3, 0.0, 100.0, -0.5]])
    a8 = rng.integers(0, 256, (3, 4)).astype(np.uint8)
    xq = rng.integers(0, 256, (1, 2, 5, 5)).astype(np.uint8)
    inits = [
        tensor("s_t", f32(0.5)),
        tensor("zp_u8", np.array(128), UINT8),
        tensor("s_axis", f32([0.5, 0.25, 1.0, 0.1, 2.0, 0.3])),
        tensor("zp_i8", np.array([0, -3, 5, 10, -128, 127]), INT8),
        tensor("s_blk", f32([[0.5, 0.2, 1.5], [0.25, 0.4, 0.7]])),
        tensor("zp_blk", np.array([[3, 200, 0], [128, 10, 255]]), UINT8),
        tensor("zp_i16", np.array(-300), INT16),
        tensor("i32", np.array([[-5, 0, 7], [1000, -2000, 3]]), INT32),
        tensor("b8u", rng.integers(0, 256, (4, 5)), UINT8),
        tensor("a_zp", np.array(120), UINT8),
        tensor("b_zp", np.array([0, 10, 128, 255, 77]), UINT8),
        tensor("wq", rng.integers(0, 256, (3, 2, 3, 3)), UINT8),
        tensor("x_zp", np.array(100), UINT8),
        tensor("w_zp", np.array(130), UINT8),
        tensor("xs", f32(0.02)),
        tensor("wq8", rng.integers(-128, 128, (3, 2, 3, 3)), INT8),
        tensor("ws", f32([0.01, 0.03, 0.002])),
        tensor("wzp8", np.zeros(3), INT8),
        tensor("ys", f32(0.1)),
        tensor("yzp", np.array(128), UINT8),
        tensor("qbias", np.array([500, -3000, 70]), INT32),
        tensor("as", f32(0.05)),
        tensor("b8", rng.integers(-128, 128, (4, 5)), INT8),
        tensor("bs", f32(0.02)),
        tensor("bzp8", np.array(0), INT8),
        tensor("mys", f32(0.7)),
        tensor("myzp", np.array(5), UINT8),
        tensor("gshape", np.array([1, 3, 5, 1]), INT64),
        tensor("gn_s", f32([0.5, 1.5, -1.0])),
        tensor("gn_b", f32([0.1, -0.2, 0.3])),
    ]
    nodes = [
        node("QuantizeLinear", ["xf", "s_t", "zp_u8"], [out("q_u8", UINT8)]),
        node("QuantizeLinear", ["xf", "s_axis", "zp_i8"], [out("q_axis", INT8)], axis=1),
        node("QuantizeLinear", ["xf", "s_blk", "zp_blk"], [out("q_blk", UINT8)], axis=1, block_size=2),
        node("QuantizeLinear", ["xf", "s_t"], [out("q_default", UINT8)]),
        node("QuantizeLinear", ["xf", "s_t", "zp_i16"], [out("q_i16", INT16)]),
        node("DequantizeLinear", ["q_u8", "s_t", "zp_u8"], [out("dq")]),
        node("DequantizeLinear", ["q_axis", "s_axis", "zp_i8"], [out("dq_axis")], axis=1),
        node("DequantizeLinear", ["q_blk", "s_blk", "zp_blk"], [out("dq_blk")], axis=1, block_size=2),
        node("DequantizeLinear", ["i32", "s_t"], [out("dq_i32")]),
        node("DynamicQuantizeLinear", ["xf"], [out("dyn_y", UINT8), out("dyn_s"), out("dyn_zp", UINT8)]),
        node("DynamicQuantizeLinear", ["xg"], [out("dyn2_y", UINT8), out("dyn2_s"), out("dyn2_zp", UINT8)]),
        node("MatMulInteger", ["a8", "b8u", "a_zp", "b_zp"], [out("mmi", INT32)]),
        node("ConvInteger", ["xq", "wq", "x_zp", "w_zp"], [out("convi", INT32)], pads=[1, 1, 1, 1]),
        node("QLinearConv", ["xq", "xs", "x_zp", "wq8", "ws", "wzp8", "ys", "yzp", "qbias"], [out("qconv", UINT8)], pads=[1, 1, 1, 1], strides=[2, 2]),
        node("QLinearMatMul", ["a8", "as", "a_zp", "b8", "bs", "bzp8", "mys", "myzp"], [out("qmm", UINT8)]),
        # GroupNormalization of opset 21: one scale per channel
        node("Reshape", ["xg", "gshape"], ["xg4"]),
        node("GroupNormalization", ["xg4", "gn_s", "gn_b"], [out("groupnorm21")], num_groups=1, epsilon=1e-4),
    ]
    inputs = [value_info("xf", FLOAT, [2, 6]), value_info("xg", FLOAT, [3, 5]), value_info("a8", UINT8, [3, 4]), value_info("xq", UINT8, [1, 2, 5, 5])]
    xg = (rng.standard_normal((3, 5)) * 3 + 2).astype(np.float32)
    save_handmade("quant", nodes, inits, inputs, out.infos(), 21, {"xf": xf, "xg": xg, "a8": a8, "xq": xq})


def quant10():
    """The opset 10 forms: per-tensor only, no axis."""
    rng = np.random.default_rng(10)
    out = Outs()
    xf = f32([[0.3, -0.75, 1.25, 40.0], [-40.0, 2.5, 3.5, -0.1]])
    inits = [
        tensor("s", f32(0.25)),
        tensor("zp", np.array(-10), INT8),
        tensor("b", rng.integers(0, 256, (4, 3)), UINT8),
        tensor("azp", np.array(3), UINT8),
        tensor("bzp", np.array(250), UINT8),
        tensor("as", f32(0.1)),
        tensor("bs", f32(0.05)),
        tensor("ys", f32(0.3)),
        tensor("yzp", np.array(17), UINT8),
    ]
    nodes = [
        node("QuantizeLinear", ["xf", "s", "zp"], [out("q", INT8)]),
        node("DequantizeLinear", ["q", "s", "zp"], [out("dq")]),
        node("QuantizeLinear", ["xf", "s"], [out("q_u8", UINT8)]),
        node("DequantizeLinear", ["q_u8", "s"], [out("dq_u8")]),
        node("MatMulInteger", ["a", "b", "azp", "bzp"], [out("mmi", INT32)]),
        node("QLinearMatMul", ["a", "as", "azp", "b", "bs", "bzp", "ys", "yzp"], [out("qmm", UINT8)]),
    ]
    a = rng.integers(0, 256, (2, 4)).astype(np.uint8)
    inputs = [value_info("xf", FLOAT, [2, 4]), value_info("a", UINT8, [2, 4])]
    save_handmade("quant10", nodes, inits, inputs, out.infos(), 10, {"xf": xf, "a": a})


def qdq():
    """A quantized CNN in the QDQ form quantization tools write: integer weights
    with per-channel scales, QuantizeLinear / DequantizeLinear pairs around the
    float operators."""
    rng = np.random.default_rng(12)
    out = Outs()
    x = rng.standard_normal((1, 3, 8, 8)).astype(np.float32)
    ws = (rng.random(8) * 0.01 + 0.005).astype(np.float32)
    s0 = np.float32(0.02)
    inits = [
        tensor("s0", f32(s0)),
        tensor("z0", np.array(128), UINT8),
        tensor("wq", rng.integers(-127, 128, (8, 3, 3, 3)), INT8),
        tensor("ws", ws),
        tensor("wz", np.zeros(8), INT8),
        tensor("bq", rng.integers(-2000, 2000, (8,)), INT32),
        tensor("bs", (ws * s0).astype(np.float32)),
        tensor("s1", f32(0.03)),
        tensor("z1", np.array(0), UINT8),
        tensor("s2", f32(0.01)),
        tensor("z2", np.array(0), UINT8),
        tensor("w2q", rng.integers(-127, 128, (8, 4)), INT8),
        tensor("w2s", f32(0.004)),
        tensor("b2", rng.standard_normal(4).astype(np.float32) * 0.1),
    ]
    nodes = [
        node("QuantizeLinear", ["x", "s0", "z0"], ["q0"]),
        node("DequantizeLinear", ["q0", "s0", "z0"], ["d0"]),
        node("DequantizeLinear", ["wq", "ws", "wz"], ["wd"], axis=0),
        node("DequantizeLinear", ["bq", "bs"], ["bd"], axis=0),
        node("Conv", ["d0", "wd", "bd"], ["c"], pads=[1, 1, 1, 1]),
        node("Relu", ["c"], ["r"]),
        node("QuantizeLinear", ["r", "s1", "z1"], [out("q1", UINT8)]),
        node("DequantizeLinear", ["q1", "s1", "z1"], ["d1"]),
        node("GlobalAveragePool", ["d1"], ["p"]),
        node("Flatten", ["p"], ["f"]),
        node("QuantizeLinear", ["f", "s2", "z2"], ["q2"]),
        node("DequantizeLinear", ["q2", "s2", "z2"], ["d2"]),
        node("DequantizeLinear", ["w2q", "w2s"], ["w2d"]),
        node("MatMul", ["d2", "w2d"], ["m"]),
        node("Add", ["m", "b2"], [out("logits")]),
    ]
    save_handmade("qdq", nodes, inits, [value_info("x", FLOAT, [1, 3, 8, 8])], out.infos(), 13, {"x": x})


def ops2():
    """The operators added after the first set, at opset 20."""
    rng = np.random.default_rng(21)
    out = Outs()
    rn = lambda *s: rng.standard_normal(s).astype(np.float32)  # noqa: E731
    x, v, m, img = rn(2, 3, 4, 5), rn(3, 5), rn(2, 3, 3), rn(1, 2, 6, 7)
    boxes = f32([[[0, 0, 1, 1], [0, 0.1, 1, 1.1], [0, -0.1, 1, 0.9], [0, 10, 1, 11], [0, 10.1, 1, 11.1], [0, 100, 1, 101]]])
    scores = f32([[[0.9, 0.75, 0.6, 0.95, 0.5, 0.3], [0.1, 0.2, 0.85, 0.05, 0.4, 0.7]]])
    grid = (rng.random((1, 3, 4, 2)) * 2.6 - 1.3).astype(np.float32)
    i64 = lambda name, a: tensor(name, np.array(a), INT64)  # noqa: E731
    inits = [
        tensor("ea", rn(2, 3, 4)), tensor("eb", rn(2, 4, 5)), tensor("sq", rn(4, 4)), tensor("vec", rn(4)),
        tensor("ebA", rn(2, 1, 3, 4)), tensor("ebB", rn(1, 5, 4, 2)), tensor("eq", rn(1, 2, 3, 4)), tensor("ek", rn(1, 2, 3, 4)),
        tensor("e3", rn(4, 2)),
        i64("snd_i", [[0, 1], [2, 4]]), tensor("snd_u", f32([10, 20])), i64("snd_i2", [[1], [0]]), tensor("snd_u2", rn(2, 5)),
        i64("se_i", [[1, 0, 2], [0, 2, -1]]), tensor("se_u", rn(2, 3)),
        i64("gnd_i", [[0, 1], [1, 2]]), i64("gnd_ib", [[[1, 2], [0, 3]], [[2, 0], [1, 1]]]),
        i64("oh_i", [[1, -1], [3, 0]]), i64("oh_d", 4), tensor("oh_v", f32([0.5, 2.0])),
        tensor("rois", f32([[0.5, 1, 4.2, 5.1], [1, 0, 6, 3.5], [-1, -1, 3, 2]])), i64("rbi", [0, 0, 0]),
        i64("nms_max", 3), tensor("nms_iou", f32(0.4)), tensor("nms_sc", f32(0.1)), i64("nms_max2", 2), tensor("nms_iou2", f32(0.0)),
        tensor("cboxes", f32([[[0.5, 0.5, 1, 1], [0.6, 0.55, 1, 1], [5, 5, 2, 2], [5.1, 5, 2, 2]]])), tensor("cscores", f32([[[0.6, 0.9, 0.5, 0.7]]])),
        tensor("crop_roi", f32([0, 0, 0.1, 0.2, 1, 1, 0.9, 1.3])), i64("crop_sizes", [1, 2, 5, 6]), tensor("crop_scales", f32([1, 1, 0.8, 0.7])),
        tensor("aa_scales", f32([1, 1, 0.5, 0.6])), i64("aa_sizes", [1, 2, 3, 3]),
        tensor("rs_in", rn(4, 3)), i64("rs_len", [4, 2, 1]),
        tensor("cmp_c", np.array([True, False, True]), BOOL), tensor("cmp_c2", np.array([False, True, True, False, True, True, False]), BOOL),
        tensor("u_in", f32([2, 1, 1, 3, 4, 3])), tensor("u_mat", f32([[1, 2], [3, 4], [1, 2], [0, 1]])),
        tensor("mult_l", f32([[0, -1000, -1000], [-1000, -1000, 0]])),
        i64("ccp_s", [4, 9]), i64("ccp_s2", [5, 4]),
        tensor("theta", f32([[[0.9, -0.2, 0.1], [0.3, 1.1, -0.2]]])), i64("ag_size", [1, 1, 3, 4]),
        tensor("theta3", rn(1, 3, 4)), i64("ag_size3", [1, 1, 2, 3, 4]),
        tensor("cols", rn(1, 8, 6)), i64("c2i_img", [3, 4]), i64("c2i_blk", [2, 2]), tensor("cols2", rn(1, 8, 8)),
        tensor("dft_x", rn(2, 6, 1)), tensor("dft_c", rn(2, 5, 2)), i64("dft_len", 6), i64("dft_ax", 1),
        tensor("x2", rn(2, 3, 4, 5)), tensor("b5", rn(5)), i64("ax1", [1]), i64("int_like", [0]),
        tensor("gn_s", rn(3)), tensor("gn_b", rn(3)),
    ]
    nodes = []
    add = nodes.append
    for k, (eq, ins) in enumerate([
        ("bij,bjk->bik", ["ea", "eb"]), ("ii->i", ["sq"]), ("ii", ["sq"]), ("ij->ji", ["sq"]), ("i,i->", ["vec", "vec"]),
        ("...ij,...jk->...ik", ["ebA", "ebB"]), ("bhid,bhjd->bhij", ["eq", "ek"]), ("ij,jk", ["sq", "sq"]), ("ab,ab->a", ["sq", "sq"]),
        ("ij,jk,kl->il", ["sq", "sq", "e3"]), ("abc->", ["ea"]), ("iij->j", ["ea2"]),
    ]):
        add(node("Einsum", ins, [out(f"einsum{k}")], equation=eq))
    add(node("Slice", ["ea", "s00", "s33", "s01"], ["ea2"]))
    inits += [i64("s00", [0, 0]), i64("s33", [2, 2]), i64("s01", [0, 1])]
    add(node("ScatterND", ["v", "snd_i", "snd_u"], [out("scatter_nd")]))
    add(node("ScatterND", ["v", "snd_i2", "snd_u2"], [out("scatter_nd_add")], reduction="add"))
    add(node("ScatterElements", ["v", "se_i", "se_u"], [out("scatter_el_max")], axis=1, reduction="max"))
    add(node("ScatterElements", ["v", "se_i", "se_u"], [out("scatter_el")], axis=1))
    add(node("GatherND", ["x", "gnd_i"], [out("gather_nd")]))
    add(node("GatherND", ["x", "gnd_ib"], [out("gather_nd_b")], batch_dims=1))
    add(node("OneHot", ["oh_i", "oh_d", "oh_v"], [out("onehot")]))
    add(node("OneHot", ["oh_i", "oh_d", "oh_v"], [out("onehot_ax0")], axis=0))
    add(node("LRN", ["img"], [out("lrn")], size=3, alpha=0.01, beta=0.6, bias=2.0))
    add(node("NonMaxSuppression", ["boxes", "scores", "nms_max", "nms_iou", "nms_sc"], [out("nms", INT64)]))
    add(node("NonMaxSuppression", ["cboxes", "cscores", "nms_max2", "nms_iou2"], [out("nms_center", INT64)], center_point_box=1))
    add(node("RoiAlign", ["img", "rois", "rbi"], [out("roi_avg")], output_height=3, output_width=2, sampling_ratio=2, spatial_scale=0.9))
    add(node("RoiAlign", ["img", "rois", "rbi"], [out("roi_max")], output_height=2, output_width=3, mode="max", coordinate_transformation_mode="output_half_pixel"))
    add(node("Resize", ["img", "crop_roi", "", "crop_sizes"], [out("rs_crop")], mode="linear", coordinate_transformation_mode="tf_crop_and_resize", extrapolation_value=9.0))
    add(node("Resize", ["img", "crop_roi", "crop_scales"], [out("rs_crop_near")], mode="nearest", coordinate_transformation_mode="tf_crop_and_resize"))
    add(node("Resize", ["img", "", "aa_scales"], [out("rs_aa_linear")], mode="linear", antialias=1))
    add(node("Resize", ["img", "", "", "aa_sizes"], [out("rs_aa_cubic")], mode="cubic", antialias=1))
    add(node("ReverseSequence", ["rs_in", "rs_len"], [out("revseq")], time_axis=0, batch_axis=1))
    add(node("Compress", ["v", "cmp_c"], [out("compress_ax")], axis=0))
    add(node("Compress", ["v", "cmp_c2"], [out("compress_flat")]))
    add(node("Unique", ["u_in"], [out("uniq_y"), out("uniq_i", INT64), out("uniq_inv", INT64), out("uniq_n", INT64)]))
    add(node("Unique", ["u_mat"], [out("uniqa_y"), out("uniqa_i", INT64), out("uniqa_inv", INT64), out("uniqa_n", INT64)], axis=0, sorted=0))
    add(node("Det", ["m"], [out("det")]))
    add(node("LpNormalization", ["x"], [out("lp1")], axis=1, p=1))
    add(node("LpNormalization", ["x"], [out("lp2")]))
    add(node("MeanVarianceNormalization", ["x"], [out("mvn")]))
    add(node("MeanVarianceNormalization", ["x"], [out("mvn_ax")], axes=[1, 3]))
    add(node("EyeLike", ["v"], [out("eye")], k=1))
    add(node("EyeLike", ["v"], [out("eye_i", INT64)], k=-1, dtype=INT64))
    add(node("RandomUniform", [], [out("runi")], shape=[2, 3], low=3.0, high=3.0))
    add(node("RandomNormal", [], [out("rnorm")], shape=[3], mean=1.5, scale=0.0))
    add(node("RandomNormalLike", ["v"], [out("rnorm_like")], mean=-2.0, scale=0.0))
    add(node("RandomUniformLike", ["v"], [out("runi_like")], low=0.5, high=0.5, seed=3.0))
    # Bernoulli is not compared: onnxruntime 1.25 gives 1 where p = 0 and 0 where p = 1 (the spec says the opposite)
    add(node("Multinomial", ["mult_l"], [out("mult", INT32)], sample_size=3))
    add(node("CenterCropPad", ["img", "ccp_s"], [out("ccp")], axes=[2, 3]))
    add(node("CenterCropPad", ["img", "ccp_s2"], [out("ccp2")], axes=[-2, -1]))
    add(node("GridSample", ["img", "grid"], [out("gs_linear")], mode="linear"))
    add(node("GridSample", ["img", "grid"], [out("gs_nearest_border")], mode="nearest", padding_mode="border", align_corners=1))
    add(node("GridSample", ["img", "grid"], [out("gs_cubic_refl")], mode="cubic", padding_mode="reflection"))
    add(node("GridSample", ["img", "grid"], [out("gs_linear_refl_ac")], mode="linear", padding_mode="reflection", align_corners=1))
    add(node("AffineGrid", ["theta", "ag_size"], [out("agrid")]))
    add(node("AffineGrid", ["theta", "ag_size"], [out("agrid_ac")], align_corners=1))
    add(node("AffineGrid", ["theta3", "ag_size3"], [out("agrid3")]))
    add(node("Col2Im", ["cols", "c2i_img", "c2i_blk"], [out("col2im")]))
    add(node("Col2Im", ["cols2", "c2i_img", "c2i_blk"], [out("col2im_pad")], pads=[1, 0, 1, 0], dilations=[1, 2]))
    add(node("DFT", ["dft_x", "", "dft_ax"], [out("dft_onesided")], onesided=1))
    add(node("DFT", ["dft_c", "dft_len"], [out("dft_inv")], inverse=1))
    # the operators of the first set that had no onnxruntime comparison yet
    add(node("Tanh", ["x"], ["th"]))
    add(node("Mul", ["th", "nine"], ["th9"]))
    inits.append(tensor("nine", f32(0.9)))
    for op in ["Asin", "Acos", "Atan", "Atanh", "Tan", "Sinh", "Cosh", "Asinh"]:
        add(node(op, ["th9"], [out(op.lower())]))
    add(node("Abs", ["x"], ["ax"]))
    add(node("Add", ["ax", "one"], ["ax1p"]))
    inits.append(tensor("one", f32(1.0)))
    add(node("Acosh", ["ax1p"], [out("acosh")]))
    add(node("Sum", ["x", "x2", "b5"], [out("sum3")]))
    add(node("Mean", ["x", "x2", "b5"], [out("mean3")]))
    add(node("Sum", ["x"], [out("sum1")]))
    add(node("ReduceLogSum", ["ax1p", "ax1"], [out("rlogsum")]))
    add(node("ReduceLogSum", ["ax1p"], [out("rlogsum_all")], keepdims=0))
    add(node("Mul", ["x", "three"], ["x3"]))
    inits.append(tensor("three", f32(3.0)))
    add(node("CastLike", ["x3", "int_like"], [out("castlike_i", INT64)]))
    add(node("CastLike", ["castlike_i", "x"], [out("castlike_f")]))
    add(node("Size", ["x"], [out("size", INT64)]))
    add(node("GroupNormalization", ["x", "gn_s", "gn_b"], [out("groupnorm")], num_groups=3, epsilon=1e-3))
    inputs = [
        value_info("x", FLOAT, [2, 3, 4, 5]), value_info("v", FLOAT, [3, 5]), value_info("m", FLOAT, [2, 3, 3]), value_info("img", FLOAT, [1, 2, 6, 7]),
        value_info("boxes", FLOAT, [1, 6, 4]), value_info("scores", FLOAT, [1, 2, 6]), value_info("grid", FLOAT, [1, 3, 4, 2]),
    ]
    feeds = {"x": x, "v": v, "m": m, "img": img, "boxes": boxes, "scores": scores, "grid": grid}
    save_handmade("ops2", nodes, inits, inputs, out.infos(), 20, feeds)


def signal17():
    """DFT and STFT of opset 17 and GridSample of opset 16 (mode names bilinear / bicubic)."""
    rng = np.random.default_rng(17)
    out = Outs()
    rn = lambda *s: rng.standard_normal(s).astype(np.float32)  # noqa: E731
    sig = rn(1, 32, 1)
    hann = (0.5 - 0.5 * np.cos(2 * np.pi * np.arange(8) / 8)).astype(np.float32)
    inits = [
        tensor("dx", rn(2, 8, 1)), tensor("dc", rn(1, 6, 2)), tensor("dlen", np.array(10), INT64),
        tensor("step", np.array(4), INT64), tensor("win", hann), tensor("step5", np.array(5), INT64),
        tensor("flen6", np.array(6), INT64), tensor("img", rn(1, 2, 5, 6)), tensor("grid", (rng.random((1, 4, 3, 2)) * 2.4 - 1.2).astype(np.float32)),
    ]
    nodes = [
        node("DFT", ["dx"], [out("dft")], axis=1),
        node("DFT", ["dc"], [out("idft")], axis=1, inverse=1),
        node("DFT", ["dx", "dlen"], [out("dft_len_onesided")], axis=1, onesided=1),
        node("STFT", ["sig", "step", "win"], [out("stft")]),
        # complex signals are not compared: onnxruntime 1.25 starts frame f at sample 2 * f * step for them
        node("STFT", ["sig", "step5", "", "flen6"], [out("stft_plain")], onesided=0),
        node("GridSample", ["img", "grid"], [out("gs_bilinear_border")], mode="bilinear", padding_mode="border", align_corners=1),
        node("GridSample", ["img", "grid"], [out("gs_bicubic")], mode="bicubic"),
        node("GridSample", ["img", "grid"], [out("gs_nearest_refl")], mode="nearest", padding_mode="reflection"),
    ]
    save_handmade("signal17", nodes, inits, [value_info("sig", FLOAT, [1, 32, 1])], out.infos(), 17, {"sig": sig})


def contrib():
    """The com.microsoft operators of exported Transformer models."""
    rng = np.random.default_rng(31)
    out = Outs()
    rn = lambda *s: rng.standard_normal(s).astype(np.float32)  # noqa: E731
    h = rn(2, 5, 8)
    mask = np.array([[1, 1, 1, 1, 1], [1, 1, 1, 0, 0]], dtype=np.int32)
    lens = np.array([5, 3], dtype=np.int32)
    ms = "com.microsoft"
    inits = [
        tensor("fb", rn(8)), tensor("skip", rn(2, 5, 8)), tensor("gamma", rn(8)), tensor("beta", rn(8)), tensor("sbias", rn(8)),
        tensor("aw", rn(8, 24) * 0.4), tensor("ab", rn(24) * 0.1), tensor("fw", rn(8, 8)), tensor("fw2", rn(8, 3)),
    ]
    nodes = [
        node("Gelu", ["h"], [out("gelu")], _domain=ms),
        node("FastGelu", ["h", "fb"], [out("fastgelu")], _domain=ms),
        node("FastGelu", ["h"], [out("fastgelu_nobias")], _domain=ms),
        node("BiasGelu", ["h", "fb"], [out("biasgelu")], _domain=ms),
        node("QuickGelu", ["h"], [out("quickgelu")], _domain=ms, alpha=1.5),
        node("SkipLayerNormalization", ["h", "skip", "gamma", "beta", "sbias"], [out("skipln"), "", "", out("skipln_sum")], _domain=ms, epsilon=1e-5),
        node("SkipLayerNormalization", ["h", "skip", "gamma"], [out("skipln_plain")], _domain=ms, epsilon=1e-5),
        node("Attention", ["h", "aw", "ab", "mask"], [out("att_mask")], _domain=ms, num_heads=2),
        node("Attention", ["h", "aw", "ab"], [out("att_causal")], _domain=ms, num_heads=4, unidirectional=1),
        node("Attention", ["h", "aw", "ab", "lens"], [out("att_lens")], _domain=ms, num_heads=2, scale=0.3),
        node("FusedMatMul", ["h", "fw"], [out("fmm")], _domain=ms, transB=1, alpha=0.5),
        node("Transpose", ["h"], ["ht"], perm=[0, 2, 1]),
        node("FusedMatMul", ["ht", "fw2"], [out("fmm_ta")], _domain=ms, transA=1),
        node("LayerNormalization", ["h", "gamma", "beta"], [out("ln")], axis=-1, epsilon=1e-5),
        node("SimplifiedLayerNormalization", ["h", "gamma"], [out("rms"), out("rms_inv")], axis=-1, epsilon=1e-5),
        node("SkipSimplifiedLayerNormalization", ["h", "skip", "gamma", "sbias"], [out("skiprms"), "", "", out("skiprms_sum")], _domain=ms, epsilon=1e-5),
    ]
    inputs = [value_info("h", FLOAT, [2, 5, 8]), value_info("mask", INT32, [2, 5]), value_info("lens", INT32, [2])]
    save_handmade("contrib", nodes, inits, inputs, out.infos(), 13, {"h": h, "mask": mask, "lens": lens}, domains=[(ms, 1)])


class LoopNet(nn.Module):
    """A scripted model: a for loop over a tensor trip count with a branch on
    the data inside, then a while loop on a condition."""

    def __init__(self):
        super().__init__()
        self.fc = nn.Linear(4, 4)

    def forward(self, x, steps):
        h = x
        for i in range(int(steps)):
            h = torch.tanh(self.fc(h)) + i * 0.1
            if bool(h.sum() > 0):
                h = h * 0.5
            else:
                h = h - 1.0
        k = 0
        while bool(h.abs().max() > 0.05) and k < 20:
            h = h * 0.7
            k += 1
        return h, torch.tensor(k)


class Conv3d(nn.Module):
    def __init__(self):
        super().__init__()
        self.c = nn.Conv3d(2, 4, 3, padding=1)
        self.bn = nn.BatchNorm3d(4)
        self.t = nn.ConvTranspose3d(4, 2, 2, stride=2)

    def forward(self, x):
        y = F.max_pool3d(F.relu(self.bn(self.c(x))), 2)
        z = self.t(y)
        return F.avg_pool3d(z, 2, stride=1, padding=1, count_include_pad=False), F.adaptive_avg_pool3d(y, 1).flatten(1)


def torch_models2():
    torch.manual_seed(11)
    net = torch.jit.script(LoopNet().eval())
    export("loop_script", net, (torch.randn(2, 4), torch.tensor(3)), ["x", "steps"], ["h", "k"], 17)
    export("conv3d", Conv3d(), (torch.randn(1, 2, 4, 6, 6),), ["x"], ["pooled", "features"], 17)


def unsupported():
    """A model with operators qb-ml does not run (loading must fail and name them)."""
    nodes = [node("StringNormalizer", ["a"], ["b"]), node("Relu", ["b"], ["c"]), node("TfIdfVectorizer", ["c"], ["d"])]
    m = model_bytes(nodes, [], [value_info("a", FLOAT, [2, 2])], [value_info("d", FLOAT, None)], 17)
    with open(os.path.join(HERE, "unsupported.onnx"), "wb") as f:
        f.write(m)


if __name__ == "__main__":
    which = sys.argv[1:] or ["torch", "handmade", "torch2", "more"]
    if "torch" in which:
        torch_models()
    if "handmade" in which:
        handmade()
        unsupported()
    if "torch2" in which:
        torch_models2()
    if "more" in which:
        spatial3d()
        control()
        quant()
        quant10()
        qdq()
        ops2()
        signal17()
        contrib()