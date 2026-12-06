"""Makes the reference files the qb-ml recurrent layer tests compare against.

Run once from this folder (it writes next to itself):

    python make_fixtures.py

Each <name>.safetensors holds, for a small torch.nn.RNN / LSTM / GRU
(batch_first=True) with random weights:

- 0.<param>      the module's state dict, named as qb-ml names a model whose
                 first layer it is (0.weight_ih_l0, 0.bias_hh_l1_reverse, ...)
- x              the input [N, T, F]
- proj           a fixed random tensor the output is weighted with
- y              the output [N, T, H * directions]
- hn             the final hidden states [layers * directions, N, H]
- gx             d loss / d x, with loss = sum(y * proj)
- g.<param>      d loss / d weight for every parameter
"""

import os

import torch
from safetensors.torch import save_file

HERE = os.path.dirname(os.path.abspath(__file__))

N, T, F, H = 2, 5, 3, 4

# name -> (module, options)
CASES = {
    "rnn_tanh_1": ("RNN", dict(num_layers=1)),
    "rnn_relu_2_bi": ("RNN", dict(num_layers=2, bidirectional=True, nonlinearity="relu")),
    "lstm_1": ("LSTM", dict(num_layers=1)),
    "lstm_2_bi": ("LSTM", dict(num_layers=2, bidirectional=True)),
    "lstm_nobias": ("LSTM", dict(num_layers=1, bias=False)),
    "gru_1": ("GRU", dict(num_layers=1)),
    "gru_2_bi": ("GRU", dict(num_layers=2, bidirectional=True)),
}


def make(name, kind, opts):
    torch.manual_seed(sum(map(ord, name)))
    m = getattr(torch.nn, kind)(F, H, batch_first=True, **opts)
    # PyTorch's default init is small; widen it so the gates and the
    # recurrence are well away from their linear range
    with torch.no_grad():
        for p in m.parameters():
            p.mul_(2.5)
    x = torch.randn(N, T, F, requires_grad=True)
    dirs = 2 if opts.get("bidirectional") else 1
    proj = torch.randn(N, T, H * dirs)
    y, h = m(x)
    hn = h[0] if kind == "LSTM" else h
    (y * proj).sum().backward()
    out = {f"0.{k}": v.detach().contiguous() for k, v in m.state_dict().items()}
    out.update({f"g.{k}": p.grad.detach().contiguous() for k, p in m.named_parameters()})
    out["x"] = x.detach()
    out["proj"] = proj
    out["y"] = y.detach().contiguous()
    out["hn"] = hn.detach().contiguous()
    out["gx"] = x.grad.contiguous()
    save_file(out, os.path.join(HERE, name + ".safetensors"))


if __name__ == "__main__":
    for name, (kind, opts) in CASES.items():
        make(name, kind, opts)
    total = sum(os.path.getsize(os.path.join(HERE, f)) for f in os.listdir(HERE) if f.endswith(".safetensors"))
    print("wrote", len(CASES), "files,", total, "bytes")
