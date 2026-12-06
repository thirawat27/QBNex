## Object detection (module `vision`)

Run a YOLO model exported to ONNX (YOLOv5, v8, v11) and get boxes, scores and
class ids, with the same post-processing as ultralytics and torchvision.

```basic
'$IMPORT:'vision'
'$IMPORT:'onnx'

model = Onnx_Load("yolov8n.onnx")
img   = Vision_Load("street.jpg")
inp   = Vision_Letterbox(img, 640)                       ' keeps the aspect ratio, pads with gray
info$ = Vision_LetterboxInfo$                            ' scale and padding of this call
x     = Tensor_Unsqueeze(Vision_CHW(inp), 0)             ' (1, 3, 640, 640)
raw   = Onnx_Run(model, x)                               ' (1, 84, 8400)
det   = Vision_DecodeYOLO(raw, 0.25, 0.45)               ' (M, 6): x1 y1 x2 y2 score class
det   = Vision_ScaleBoxes(det, info$)                    ' back to the original image
Vision_Save Vision_DrawBoxes(img, det, Vision_CocoNames$), "out.png"
```

| Call | What it does |
| --- | --- |
| `Vision_Letterbox(img, size[, rgb$[, frameWidth]])` | Resize to `size` x `size` without changing the aspect ratio, pad the rest (default gray 114/255, as ultralytics). |
| `Vision_LetterboxInfo$` | `"scale,left,top,srcH,srcW,dstH,dstW"` of the last letterbox. |
| `Vision_ScaleBoxes(boxes[, info$])` | Undo the letterbox on boxes or detections: remove padding, divide by the scale, clip to the image. Empty `info$` = the last letterbox. |
| `Vision_BoxConvert(boxes, from$, to$)` | Formats `"xyxy"` (corners), `"xywh"` (top-left and size), `"cxcywh"` (center and size), like `torchvision.ops.box_convert`. Extra columns are kept. Shortcuts: `Vision_XYWHToXYXY`, `Vision_XYXYToXYWH`, `Vision_CenterToCorners`, `Vision_CornersToCenter`. |
| `Vision_IoU(a, b)` | (N, M) matrix of intersection over union, like `torchvision.ops.box_iou`. |
| `Vision_NMS(boxes, scores, iou[, scoreThreshold[, maxDetections]])` | Indices (0-based tensor) of the kept boxes, best score first, like `torchvision.ops.nms`. Equal scores: lower index first. Boxes need a score above `scoreThreshold`. |
| `Vision_BatchedNMS(boxes, scores, classes, iou[, ...])` | The same within each class (`torchvision.ops.batched_nms`). |
| `Vision_DecodeYOLO(raw, conf, iou[, maxDet[, layout$]])` | `(M, 6)` detections. `layout$`: `"auto"` ((1, 4+classes, N) is v8/v11, (1, N, 5+classes) is v5 with objectness), `"v8"`, `"v8rows"` ((1, N, 4+classes)), `"v5"`. `maxDet` 0 = 300. Boxes are in the pixels of the letterboxed picture. |
| `Vision_DrawBoxes(img, det[, labels$[, thickness]])` | Boxes in a color per class with a label strip (class name and score). `labels$` = names one per line. |
| `Vision_DrawText(img, x, y, message$[, rgb$[, scale]])` | Text from a built-in 5x7 font at the top-left corner x, y. |
| `Vision_CocoNames$`, `Vision_CocoName$(i)` | The 80 COCO class names (0 = person). |

Tests: `crates/runtime/ml/tests/detect/` (`gen.py` makes the references with NumPy
following torchvision and ultralytics; it checks them against torchvision when
that is installed).
