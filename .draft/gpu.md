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
convolution (im2col / col2im), max and average pooling, embedding lookup and
its gradient, dropout, permute, index-select, concat, every optimizer as one
fused kernel, and gradient clipping. Layer norm and batch norm are built from
those ops. Anything else runs on the CPU and its result goes back to the GPU.

Benchmark: `cargo run --release -p qb-ml --features gpu --example gpu_bench`.
