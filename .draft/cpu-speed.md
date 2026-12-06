# qb-ml CPU speed

Machine: Ryzen 7 8845HS (Zen 4, 8 cores / 16 threads), Windows. Torch 2.8 CPU, 8 threads.
`gpu_bench` on the CPU, ms per training step, best of runs, measured only while no other build ran.

| model | before | after | torch CPU |
|---|---|---|---|
| mlp 784-1024-1024-10, batch 256 | 50.3 | 12.25 | 9.2 |
| cnn 2 conv + pool + 2 fc, batch 128 | 336 | 47.7 | 49.7 |
| gpt 4 layers, dim 256, ctx 128, batch 32 | 1484 | 292 | 276 |

## SGEMM (`cpu_bench`, GFLOPS: ours 1 thread / 16 threads vs torch 1 / 8)

| shape | ours | torch |
|---|---|---|
| 1024^3 | 121 / 735 | 122 / 553 |
| gpt fc fwd 4096x256x1024 | 127 / 759 | 119 / 456 |
| gpt proj dX 4096x1024x256 | 104 / 731 | 105 / 538 |
| gpt fc dW 256x4096x1024 | 112 / 684 | 112 / 503 |
| mlp fc2 fwd 256x1024x1024 | 118 / 648 | 124 / 784 |
| cnn fc1 fwd 128x12544x128 | 84 / 261 | 109 / 430 |

Single-core peak with AVX2 FMA is about 32 flops/cycle, or ~145 GFLOPS at ~4.5 GHz, so 121 is ~83%.
The all-core figure is ~75% of peak at the all-core clock.

## What changed

- `gemm.rs`: BLIS-style SGEMM.
  - Packed A/B panels, blocking MC=144, KC=256, NC=1024.
  - 6x16 AVX2+FMA kernel chosen at runtime, with a portable kernel elsewhere (it vectorizes to NEON on ARM).
  - Transposes are read in place through strided views.
  - Each thread owns a rectangle of C, sized by work; uses the rayon pool.
- `pool.rs`: large tensor buffers are recycled instead of faulting in fresh pages each step. This was the biggest win after the GEMM.
- `cpu.rs`:
  - Parallel elementwise, folds, softmax and causal softmax, permutes, gathers, scatter, max-pool.
  - SIMD GELU.
  - Convolution as im2col + GEMM per image in L2-sized column chunks. Backward rebuilds the columns, so forward keeps the input and not 100+ MB of columns.
- `tensor.rs`: host storage is shared (`Arc`), so clone and reshape are free. The CPU loops call `cpu.rs`. Batched matmul goes through one packed GEMM.
- `autograd.rs`: one-line hooks only.

## What did not help

- 8 rayon threads instead of 16: gpt went from 277 to 381 ms.
- AVX-512 kernel: skipped. Zen 4 runs 512-bit FMA as two 256-bit halves, so there is no peak gain.

## Open

- Adam in `nn.rs` (`Optimizer::step`) is a serial loop of ~7 tensor passes: ~5.8 ms of the mlp's 12 ms step. A fused parallel update would close most of the gap to torch. It was not done because `nn.rs` belongs to another change.
- Layer norm is built from ~11 small ops in `nn.rs`. A fused kernel would help gpt.
- Very small products (for example 2048x9x16 in `train_speed`) pay the packing cost and became slower: 7 us went to 18 us. A direct loop for tiny shapes would fix it.
- The pool keeps up to 4 GB (512 MB on 32-bit) of freed buffers; `pool::clear()` releases them.
