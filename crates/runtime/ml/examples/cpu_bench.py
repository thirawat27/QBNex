"""torch.mm GFLOPS on the shapes cpu_bench.rs times (one thread and the default).

    python cpu_bench.py
"""

import time

import torch

SHAPES = [
    ("square 1024", 1024, 1024, 1024, False, False),
    ("mlp fc2 fwd x W^T", 256, 1024, 1024, False, True),
    ("mlp fc2 dW = g^T x", 1024, 256, 1024, True, False),
    ("mlp fc1 fwd", 256, 784, 1024, False, True),
    ("gpt fc fwd", 4096, 256, 1024, False, False),
    ("gpt proj dX = g W^T", 4096, 1024, 256, False, True),
    ("gpt fc dW = x^T g", 256, 4096, 1024, True, False),
    ("gpt qkv fwd", 4096, 256, 768, False, False),
    ("cnn conv2 fwd (one image)", 64, 288, 784, False, False),
    ("cnn fc1 fwd", 128, 12544, 128, False, True),
    ("cnn fc1 dW", 128, 128, 12544, True, False),
]


def best_ms(reps, f):
    f()
    best = 1e30
    for _ in range(reps):
        t = time.perf_counter()
        f()
        best = min(best, (time.perf_counter() - t) * 1000)
    return best


def main():
    default = torch.get_num_threads()
    print(f"torch {torch.__version__}, {default} threads")
    for name, m, k, n, ta, tb in SHAPES:
        a = torch.randn(k, m).t() if ta else torch.randn(m, k)
        b = torch.randn(n, k).t() if tb else torch.randn(k, n)
        flop = 2.0 * m * k * n
        row = f"{name:28} {m:5}x{k:5}x{n:5}"
        for threads in (1, default):
            torch.set_num_threads(threads)
            ms = best_ms(3 if threads == 1 else 20, lambda: torch.mm(a, b))
            row += f"  {threads:3} thr {flop / ms / 1e6:7.1f} GFLOPS"
        torch.set_num_threads(default)
        print(row)


if __name__ == "__main__":
    main()
