# ai: the QBNex AI package

Tensors with autograd, neural networks, classic machine learning, ONNX, images
and computer vision, and language models (on this computer or an online
service), with GPU compute through wgpu (Vulkan, Metal or DirectX 12).

```text
qbit install ai
```

| Module | What |
| --- | --- |
| `tensor` | N-dimensional arrays like NumPy, autograd like PyTorch, GPU training |
| `nn` | Layers (also RNN, LSTM, GRU), losses, optimizers, training, safetensors |
| `ml` | Classic machine learning like scikit-learn |
| `onnx` | Models exported as ONNX |
| `vision` | Images and computer vision; YOLO object detection |
| `llm` | Tokenizers, GPT training, Hugging Face and GGUF models, text generation |
| `ai` | The `AI` TYPE: chat with a local model or an online service |
| `dfai` | Data frames to and from tensors (needs the `dataframe` package) |

```basic
'$IMPORT:'tensor'
a = Tensor_From("[[1, 2], [3, 4]]")
Tensor_Print Tensor_MatMul(a, a)
```

A program that imports these modules needs the library next to it
(`qb_ai.dll`, `libqb_ai.so` or `libqb_ai.dylib`); `qb` copies it there when it
builds the program. The manual: [standard library](https://github.com/thirawat27/QBNex/blob/main/docs/manual/en/stdlib.md#tensor)
(the sections tensor to ai) and [packages](https://github.com/thirawat27/QBNex/blob/main/docs/manual/en/packages.md).

The Rust library is the crate `qb-ai` (`packages/ai`), built on `qb-ml`
(`crates/runtime/ml`). License: GPL-3.0-or-later, like QBNex.
