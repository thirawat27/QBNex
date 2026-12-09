# Helping test the AI library

The AI library has been checked against PyTorch, transformers and ultralytics on
one Windows laptop with an NVIDIA GPU, and in CI on Linux, Windows and macOS.
Results from other computers, especially AMD and Intel graphics and Macs, tell us
whether it works everywhere.

## 1. Run the self-check

Install the package (`qbit install mlkit`), download
[`ai_selfcheck.bas`](https://github.com/thirawat27/mlkit/blob/main/examples/ai_selfcheck.bas)
from the examples of mlkit, then:

```bash
qb ai_selfcheck.bas -o ai_selfcheck
./ai_selfcheck
```

It runs matrix products, softmax, a convolution, an LSTM, a small GPT and two
short trainings on the CPU and on the GPU, compares them and ends with a
report. Small models are often slower on the GPU than on the CPU: that is
expected; what matters is PASS or FAIL.

## 2. Try the bigger examples (optional)

| Program | Needs | Look for |
| --- | --- | --- |
| [`ai_gpu_train.bas`](https://github.com/thirawat27/mlkit/blob/main/examples/ai_gpu_train.bas) | nothing | the same loss and accuracy on `cpu` and `gpu` |
| [`ai_gpt2_hf.bas`](https://github.com/thirawat27/mlkit/blob/main/examples/ai_gpt2_hf.bas) | GPT-2 small from huggingface.co/openai-community/gpt2 | the text starts "The meaning of life is not the same as the meaning of death." |
| [`ai_yolo_detect.bas`](https://github.com/thirawat27/mlkit/blob/main/examples/ai_yolo_detect.bas) | `yolov8n.onnx` (`pip install ultralytics`, then `yolo export model=yolov8n.pt format=onnx`) and a photo | the same objects `yolo predict model=yolov8n.onnx source=photo.jpg` finds |

## 3. Send the result

Open an issue with: the report printed at the end of `ai_selfcheck`, the
operating system, the graphics card, and for the bigger examples what they
printed (with the times). A FAIL line or a crash is the most useful thing to
send.

To compare with the CPU only, run with `QBNEX_ML_GPU=0`.
