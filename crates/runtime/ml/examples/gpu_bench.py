"""The steps gpu_bench.rs times, in PyTorch on the CPU (forward, cross entropy,
backward, Adam; the same shapes and batch sizes).

    python gpu_bench.py [mlp|cnn|gpt]
"""

import sys
import time

import torch
import torch.nn as nn
import torch.nn.functional as F


def mlp():
    return nn.Sequential(nn.Linear(784, 1024), nn.ReLU(), nn.Linear(1024, 1024), nn.ReLU(), nn.Linear(1024, 10))


def cnn():
    return nn.Sequential(
        nn.Conv2d(1, 32, 3, padding=1), nn.ReLU(),
        nn.Conv2d(32, 64, 3, padding=1), nn.ReLU(),
        nn.MaxPool2d(2), nn.Flatten(),
        nn.Linear(64 * 14 * 14, 128), nn.ReLU(), nn.Linear(128, 10))


class Block(nn.Module):
    def __init__(self, d, h):
        super().__init__()
        self.ln1, self.ln2 = nn.LayerNorm(d), nn.LayerNorm(d)
        self.qkv, self.proj = nn.Linear(d, 3 * d), nn.Linear(d, d)
        self.fc, self.out = nn.Linear(d, 4 * d), nn.Linear(4 * d, d)
        self.h = h

    def forward(self, x):
        b, t, d = x.shape
        q, k, v = self.qkv(self.ln1(x)).split(d, dim=2)
        q, k, v = (z.view(b, t, self.h, d // self.h).transpose(1, 2) for z in (q, k, v))
        att = (q @ k.transpose(-2, -1)) / (d // self.h) ** 0.5
        mask = torch.triu(torch.ones(t, t, dtype=torch.bool), 1)
        att = att.masked_fill(mask, float("-inf")).softmax(-1)
        y = (att @ v).transpose(1, 2).reshape(b, t, d)
        x = x + self.proj(y)
        return x + self.out(F.gelu(self.fc(self.ln2(x)), approximate="tanh"))


class Gpt(nn.Module):
    def __init__(self, vocab=65, ctx=128, layers=4, heads=4, d=256):
        super().__init__()
        self.wte, self.wpe = nn.Embedding(vocab, d), nn.Embedding(ctx, d)
        self.blocks = nn.ModuleList(Block(d, heads) for _ in range(layers))
        self.ln = nn.LayerNorm(d)

    def forward(self, idx):
        x = self.wte(idx) + self.wpe(torch.arange(idx.shape[1]))
        for b in self.blocks:
            x = b(x)
        return self.ln(x) @ self.wte.weight.T


def bench(name, model, batch, warm, steps):
    opt = torch.optim.Adam(model.parameters(), lr=1e-3)
    for i in range(warm + steps):
        if i == warm:
            t0 = time.perf_counter()
        x, y = batch()
        out = model(x)
        loss = F.cross_entropy(out.reshape(-1, out.shape[-1]), y.reshape(-1))
        opt.zero_grad()
        loss.backward()
        opt.step()
    ms = (time.perf_counter() - t0) * 1000 / steps
    print(f"{name:4} torch cpu: {ms:8.2f} ms/step  ({torch.get_num_threads()} threads)")


def main():
    torch.manual_seed(0)
    want = sys.argv[1:] or ["mlp", "cnn", "gpt"]
    print("torch", torch.__version__)
    if "mlp" in want:
        x, y = torch.randn(60000, 784), torch.randint(0, 10, (60000,))
        def b():
            i = torch.randint(0, 60000, (256,))
            return x[i], y[i]
        bench("mlp", mlp(), b, 3, 20)
    if "cnn" in want:
        x, y = torch.randn(6000, 1, 28, 28), torch.randint(0, 10, (6000,))
        def b():
            i = torch.randint(0, 6000, (128,))
            return x[i], y[i]
        bench("cnn", cnn(), b, 2, 10)
    if "gpt" in want:
        tokens = torch.randint(0, 65, (200000,))
        def b():
            s = torch.randint(0, 200000 - 129, (32,))
            x = torch.stack([tokens[i:i + 128] for i in s])
            y = torch.stack([tokens[i + 1:i + 129] for i in s])
            return x, y
        bench("gpt", Gpt(), b, 2, 6)


if __name__ == "__main__":
    main()
