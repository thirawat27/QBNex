## onnx

Train in Python, run in BASIC. Export the model from PyTorch:

```python
import torch
model = torch.nn.Sequential(torch.nn.Linear(4, 16), torch.nn.ReLU(), torch.nn.Linear(16, 3))
# ... train it ...
torch.onnx.export(model.eval(), (torch.randn(1, 4),), "iris.onnx",
                  input_names=["x"], output_names=["scores"],
                  dynamic_axes={"x": {0: "batch"}, "scores": {0: "batch"}})
```

<!-- docs-test: skip needs a model file -->
```basic
'$IMPORT:'onnx'
DEFLNG A-Z
model = Onnx_Load("iris.onnx")
PRINT Onnx_Info$(model)
x = Tensor_From("[[5.1, 3.5, 1.4, 0.2], [6.7, 3.0, 5.2, 2.3]]")
scores = Onnx_Run(model, x)
Tensor_Print Tensor_Softmax(scores, -1)
Tensor_Print Tensor_ArgMax(scores, -1)
Onnx_Free model
```

```text
ONNX model: IR version 8, opset 17, made by pytorch 2.8.0
inputs:
  x: float (batch, 4)
outputs:
  scores: float (batch, 3)
nodes: 3 (Gemm 2, Relu 1)
weights: 131 values in 4 tensors
...
```

ONNX is the file format PyTorch (`torch.onnx.export`), TensorFlow
(`tf2onnx`), scikit-learn (`skl2onnx`) and most other frameworks export
trained models to. `'$IMPORT:'onnx'` runs them (inference only); inputs and
outputs are tensors from [tensor](#tensor), so the results work with every
`Tensor_*` call. Large matrix products and convolutions run on the GPU when
one is available, as everywhere in the library.

- Loading: `model = Onnx_Load(fileName$)`. Weights an exporter stored in
  separate files are read from the same folder. A model that uses an
  operator the library does not run fails here, and the message names the
  operators. `Onnx_Free model` frees it.
- One input, one output: `y = Onnx_Run(model, x)` gives `x` to the first
  input and returns the first output.
- Several: `Onnx_SetInput model, inputName$, t` for each input (`""` is the
  first), then `Onnx_RunAll model`, then `Onnx_Output(model, outputName$)` or
  `Onnx_OutputAt(model, index)` (from 0) for each output you want.
- Looking inside: `Onnx_Info$(model)` lists the inputs and outputs with their
  shapes, the opset, the producer and how many nodes of each operator there
  are. `Onnx_InputCount` / `Onnx_OutputCount`, `Onnx_InputName$` /
  `Onnx_OutputName$(model, index)` and `Onnx_InputShape$` /
  `Onnx_OutputShape$(model, index)`. A shape like `(batch, 3, 224, 224)`
  has a name where the size is chosen when the model runs; fixed sizes must
  match, or the run stops with a message that shows the shape it needs.
- Values: every tensor holds `SINGLE` values. Integer inputs (token ids,
  indices, 8-bit quantized data) are tensors of whole numbers; integer and
  bool outputs (class numbers, masks, quantized values) come back the same
  way. Integers are exact up to 16,777,216. float16, bfloat16 and double
  weights are read as `SINGLE`.
- Operators (opsets 7 to 21): `Abs`, `Acos`, `Acosh`, `Add`, `AffineGrid`,
  `And`, `ArgMax`, `ArgMin`, `Asin`, `Asinh`, `Atan`, `Atanh`,
  `AveragePool`, `BatchNormalization`, `Bernoulli`, `Cast`, `CastLike`,
  `Ceil`, `Celu`, `CenterCropPad`, `Clip`, `Col2Im`, `Compress`, `Concat`,
  `Constant`, `ConstantOfShape`, `Conv`, `ConvInteger`, `ConvTranspose`,
  `Cos`, `Cosh`, `CumSum`, `DFT`, `DepthToSpace`, `DequantizeLinear`, `Det`,
  `Div`, `Dropout`, `DynamicQuantizeLinear`, `Einsum`, `Elu`, `Equal`,
  `Erf`, `Exp`, `Expand`, `EyeLike`, `Flatten`, `Floor`, `Gather`,
  `GatherElements`, `GatherND`, `Gelu`, `Gemm`, `GlobalAveragePool`,
  `GlobalMaxPool`, `Greater`, `GreaterOrEqual`, `GridSample`,
  `GroupNormalization`, `HardSigmoid`, `HardSwish`, `Hardmax`, `Identity`,
  `If`, `InstanceNormalization`, `IsInf`, `IsNaN`, `LRN`,
  `LayerNormalization`, `LeakyRelu`, `Less`, `LessOrEqual`, `Log`,
  `LogSoftmax`, `Loop`, `LpNormalization`, `MatMul`, `MatMulInteger`, `Max`,
  `MaxPool`, `Mean`, `MeanVarianceNormalization`, `Min`, `Mish`, `Mod`,
  `Mul`, `Multinomial`, `Neg`, `NonMaxSuppression`, `NonZero`, `Not`,
  `OneHot`, `Or`, `PRelu`, `Pad`, `Pow`, `QLinearConv`, `QLinearMatMul`,
  `QuantizeLinear`, `RandomNormal`, `RandomNormalLike`, `RandomUniform`,
  `RandomUniformLike`, `Range`, `Reciprocal`, `ReduceL1`, `ReduceL2`,
  `ReduceLogSum`, `ReduceLogSumExp`, `ReduceMax`, `ReduceMean`, `ReduceMin`,
  `ReduceProd`, `ReduceSum`, `ReduceSumSquare`, `Relu`, `Reshape`, `Resize`,
  `ReverseSequence`, `RoiAlign`, `Round`, `STFT`, `Scan`, `Scatter`,
  `ScatterElements`, `ScatterND`, `Selu`, `Shape`, `Sigmoid`, `Sign`, `Sin`,
  `Sinh`, `Size`, `Slice`, `Softmax`, `Softplus`, `Softsign`,
  `SpaceToDepth`, `Split`, `Sqrt`, `Squeeze`, `Sub`, `Sum`, `Tan`, `Tanh`,
  `ThresholdedRelu`, `Tile`, `TopK`, `Transpose`, `Trilu`, `Unique`,
  `Unsqueeze`, `Upsample`, `Where`, `Xor`; and from onnxruntime's
  `com.microsoft` domain `Attention`, `BiasGelu`, `FastGelu`, `FusedMatMul`,
  `Gelu`, `QuickGelu`, `SkipLayerNormalization`,
  `SkipSimplifiedLayerNormalization`. That
  covers exported MLPs, CNNs (ResNet and MobileNet style, incl. depthwise,
  grouped and 3-D convolutions), Transformer encoders (also after the
  onnxruntime optimizer fused them), models with `torch.jit.script` loops
  and branches, and quantized models (QDQ and QOperator form, int8 and
  uint8, per-tensor, per-channel and blocked scales).
- Random operators draw from the library's generator (`Tensor_Seed` makes
  them repeat) unless the node has a `seed`.
- Limits: convolutions and pooling take 1-D `(N, C, L)`, 2-D
  `(N, C, H, W)` and 3-D `(N, C, D, H, W)` inputs; `GridSample` and
  `RoiAlign` take 2-D images. Quantized integer sums are exact while they
  stay below 16,777,216; int4, float8 and string tensors, `Scan` of opset 8,
  `Attention` with a past key/value cache, sequence and optional types
  (`SequenceConstruct`, `Optional`, ...) and other `com.microsoft`
  operators are not supported.
