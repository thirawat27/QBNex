# Training on the GPU

Tensors can live on the GPU (wgpu: Vulkan, DX12 or Metal). Every operation a
training step uses then runs there as a compute kernel, and nothing is copied
back to the CPU until you read a value (a loss, `Tensor_At`, saving).

## BASIC

```basic
'$IMPORT:'nn'
Tensor_Device "gpu"              ' new tensors and models are made on the GPU
model = NN_Model
NN_Linear model, 784, 128: NN_ReLU model: NN_Linear model, 128, 10
PRINT NN_DeviceOf$(model)        ' "gpu" (or "cpu" when there is no GPU)

NN_To model, "cpu"               ' move a model (and its optimizer state)
t = Tensor_To(x, "gpu")          ' a copy of a tensor on the GPU
PRINT Tensor_DeviceOf$(t)
PRINT Tensor_GPUMemory&&         ' bytes tensors hold on the GPU now
Tensor_GPUEmptyCache             ' give cached GPU memory back to the driver
```

- `Tensor_Device "auto"` (the default) keeps tensors on the CPU and sends only
  large single matrix products to the GPU.
- `Tensor_Device "gpu"` without a GPU behaves like `"auto"`: everything runs
  on the CPU with the same results.
- `NN_Fit`, `NN_Predict` and the LLM training calls move each batch to the
  device the model is on.
- Freed tensors (`Tensor_Free`, `Tensor_Release`) give their GPU memory back.

## Rust

`Tensor::to_device(Device::Gpu)`, `Tensor::device()`, `Model::to(&mut g,
Device::Gpu)`, `Model::device(&g)`, `Optimizer::to(d)`, `gpu::memory_in_use()`,
`gpu::synchronize()`.

## What runs on the GPU

Elementwise ops with broadcasting, matrix products (batched, transposed),
reductions, softmax / log-softmax / causal softmax, cross entropy, MSE, BCE,
convolution, max and average pooling, embedding lookup and its gradient,
dropout, permute, index-select, concat, every optimizer as one fused kernel,
and gradient clipping. Layer norm is one kernel each way; batch norm is built
from the ops above. Anything else runs on the CPU and its result goes back to
the GPU.

Matrix products are register-blocked kernels generated per tile size
(128x128, 64x64, 32x32), with transposed and strided operands, split-K for
long sums, and the bias added in the same kernel. Convolutions read patches
straight from the image (no patch matrix); the stride-1 input gradient is a
convolution with the flipped weights. GPT attention reads its heads in place
from the packed query/key/value rows, with scale, causal mask and softmax in
one kernel.

Benchmark: `cargo run --release -p qb-ml --features gpu --example gpu_bench`
(`gpu_bench matmul` prints TFLOPS per shape; `QBNEX_ML_GPU_PROFILE=1` prints
time per kernel). RTX 4050 Laptop, Vulkan, ms per training step:

| model | before | now |
|-------|-------:|----:|
| mlp   |   2.46 | 1.13 |
| cnn   |  42.34 | 6.48 |
| gpt   |  74.31 | 28.7 |

Square 1024 products went from 1.8 to about 4.0-5.0 TFLOPS, 2048 from 2.3 to
about 4.8-5.9.
