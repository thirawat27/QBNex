"""Reference values for the detection helpers of qb-ml (tests/detect/main.rs).

Writes detect.json next to this file. Every reference is a NumPy float32
implementation of the algorithm of torchvision.ops (box_iou, nms, batched_nms,
box_convert) and of ultralytics (LetterBox, scale_boxes, the YOLO decoding in
non_max_suppression). When torchvision is importable the script also checks its
NumPy code against the real operators, so the numbers are torchvision's.

    python gen.py
"""

import json
import os

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
F32 = np.float32
rng = np.random.default_rng(20260612)


def num(a):
    """Nested lists with the shortest decimal text of each float32."""
    a = np.asarray(a, dtype=F32)
    if a.ndim == 0:
        return float(str(a))
    return [num(x) for x in a]


# ---------------------------------------------------------------- torchvision.ops


def box_area(b):
    return (b[:, 2] - b[:, 0]) * (b[:, 3] - b[:, 1])


def box_iou(a, b):
    aa, ab = box_area(a), box_area(b)
    lt = np.maximum(a[:, None, :2], b[None, :, :2])
    rb = np.minimum(a[:, None, 2:], b[None, :, 2:])
    wh = np.clip(rb - lt, 0, None)
    inter = wh[..., 0] * wh[..., 1]
    return inter / (aa[:, None] + ab[None, :] - inter)


def nms(boxes, scores, thr, score_thr=-1.0, max_det=0):
    """torchvision.ops.nms with ties in score resolved by the lower index."""
    thr = F32(thr)
    order = sorted((i for i in range(len(scores)) if scores[i] > F32(score_thr)), key=lambda i: (-float(scores[i]), i))
    gone = set()
    keep = []
    for p, i in enumerate(order):
        if i in gone:
            continue
        keep.append(i)
        ious = box_iou(boxes[i : i + 1], boxes)[0]
        for j in order[p + 1 :]:
            if j not in gone and ious[j] > thr:
                gone.add(j)
    return keep[:max_det] if max_det else keep


def batched_nms(boxes, scores, classes, thr, score_thr=-1.0, max_det=0):
    keep = []
    for c in sorted(set(classes.tolist())):
        members = [i for i in range(len(scores)) if classes[i] == c]
        sub = nms(boxes[members], scores[members], thr, score_thr)
        keep += [members[k] for k in sub]
    keep.sort(key=lambda i: (-float(scores[i]), i))
    return keep[:max_det] if max_det else keep


def check_with_torchvision(cases):
    try:
        import torch
        import torchvision
    except ImportError:
        print("torchvision is not importable: references are the NumPy implementation only")
        return
    from torchvision import ops

    for name, boxes, scores, classes, thr in cases:
        b, s = torch.from_numpy(boxes), torch.from_numpy(scores)
        ref = ops.nms(b, s, thr).tolist() if classes is None else ops.batched_nms(b, s, torch.from_numpy(classes), thr).tolist()
        mine = nms(boxes, scores, thr) if classes is None else batched_nms(boxes, scores, classes, thr)
        assert ref == mine, (name, ref, mine)
    print("matches torchvision", torchvision.__version__)


def make_boxes(n, dup):
    xy = rng.integers(0, 60, size=(n, 2))
    wh = rng.integers(5, 40, size=(n, 2))
    b = np.concatenate([xy, xy + wh], axis=1).astype(F32)
    for k in range(dup):  # exact copies with the same score: ties
        b[n - 1 - k] = b[k]
    s = (np.round(rng.random(n) * 20) / 20).astype(F32)
    for k in range(dup):
        s[n - 1 - k] = s[k]
    return b, s


out = {}

# ---------------------------------------------------------------- iou
a, _ = make_boxes(7, 0)
b, _ = make_boxes(9, 2)
out["iou"] = {"a": num(a), "b": num(b), "expected": num(box_iou(a, b))}

# ---------------------------------------------------------------- nms / batched nms
out["nms"], out["batched"] = [], []
tv = []
for n, thr, sthr, mx in [(64, 0.5, -1.0, 0), (64, 0.3, -1.0, 0), (64, 0.7, 0.2, 0), (48, 0.5, -1.0, 5), (1, 0.5, -1.0, 0), (30, 0.0, -1.0, 0), (30, 1.0, -1.0, 0)]:
    boxes, scores = make_boxes(n, min(4, n // 2))
    out["nms"].append({"boxes": num(boxes), "scores": num(scores), "iou": thr, "score_threshold": sthr, "max_det": mx, "keep": nms(boxes, scores, thr, sthr, mx)})
    if sthr < 0 and mx == 0:
        tv.append(("nms", boxes, scores, None, thr))
for n, thr, sthr, mx, nc in [(64, 0.5, -1.0, 0, 4), (64, 0.4, 0.1, 0, 3), (48, 0.6, -1.0, 7, 5), (40, 0.5, -1.0, 0, 1)]:
    boxes, scores = make_boxes(n, 4)
    classes = rng.integers(0, nc, size=n).astype(F32)
    out["batched"].append({"boxes": num(boxes), "scores": num(scores), "classes": num(classes), "iou": thr, "score_threshold": sthr, "max_det": mx, "keep": batched_nms(boxes, scores, classes, thr, sthr, mx)})
    if sthr < 0 and mx == 0:
        tv.append(("batched", boxes, scores, classes.astype(np.int64), thr))
check_with_torchvision(tv)

# ---------------------------------------------------------------- box_convert
bx, _ = make_boxes(6, 0)
extra = np.concatenate([bx, rng.random((6, 2)).astype(F32)], axis=1)
xywh = np.stack([bx[:, 0], bx[:, 1], bx[:, 2] - bx[:, 0], bx[:, 3] - bx[:, 1]], axis=1)
cxcywh = np.stack([(bx[:, 0] + bx[:, 2]) / F32(2), (bx[:, 1] + bx[:, 3]) / F32(2), bx[:, 2] - bx[:, 0], bx[:, 3] - bx[:, 1]], axis=1)
out["convert"] = {"xyxy": num(bx), "xywh": num(xywh), "cxcywh": num(cxcywh), "extra": num(extra)}

# ---------------------------------------------------------------- letterbox
out["letterbox"] = []
mismatch = 0
for h, w, nh, nw in [(480, 640, 640, 640), (1080, 1920, 640, 640), (500, 375, 640, 640), (333, 500, 320, 320), (100, 100, 64, 64), (720, 1280, 384, 640), (37, 91, 64, 64), (1000, 300, 128, 256), (640, 640, 640, 640)]:
    r = min(nh / h, nw / w)
    uw, uh = int(round(w * r)), int(round(h * r))
    dw, dh = (nw - uw) / 2, (nh - uh) / 2
    left, top = int(round(dw - 0.1)), int(round(dh - 0.1))
    # ultralytics scale_boxes works out the padding from the unrounded size
    if (int(round((nw - w * r) / 2 - 0.1)), int(round((nh - h * r) / 2 - 0.1))) != (left, top):
        mismatch += 1
    n = 6
    bi = np.concatenate([rng.random((n, 2)) * [nw, nh], rng.random((n, 2)) * [nw, nh]], axis=1).astype(F32)
    bi[:, 2:] = np.maximum(bi[:, 2:], bi[:, :2])
    bi[0] = [-5, -5, nw + 9, nh + 9]  # outside: clipped
    bo = bi.copy()
    bo[:, [0, 2]] -= F32(left)
    bo[:, [1, 3]] -= F32(top)
    bo[:, :4] /= F32(r)
    bo[:, [0, 2]] = np.clip(bo[:, [0, 2]], 0, w)
    bo[:, [1, 3]] = np.clip(bo[:, [1, 3]], 0, h)
    out["letterbox"].append({"h": h, "w": w, "new_h": nh, "new_w": nw, "scale": r, "left": left, "top": top, "unpad_h": uh, "unpad_w": uw, "boxes_in": num(bi), "boxes_out": num(bo)})
print("letterbox cases where ultralytics scale_boxes pads differently:", mismatch)


# ---------------------------------------------------------------- YOLO decode
def decode(pred, layout, conf, iou, max_det):
    """pred: (anchors, values) rows; xywh center, then (objectness), classes."""
    if layout == "v5":
        cls = pred[:, 5:] * pred[:, 4:5]
    else:
        cls = pred[:, 4:]
    score = cls.max(1)
    idx = cls.argmax(1)
    m = score > F32(conf)
    p, score, idx = pred[m], score[m], idx[m]
    half = p[:, 2:4] / F32(2)
    boxes = np.concatenate([p[:, :2] - half, p[:, :2] + half], axis=1).astype(F32)
    keep = batched_nms(boxes, score.astype(F32), idx.astype(F32), iou, -1.0, max_det or 300)
    return np.concatenate([boxes[keep], score[keep, None], idx[keep, None].astype(F32)], axis=1)


def synth(anchors, nc, objectness):
    cx = rng.random(anchors) * 600 + 20
    cy = rng.random(anchors) * 600 + 20
    w = rng.random(anchors) * 150 + 10
    h = rng.random(anchors) * 150 + 10
    cls = rng.random((anchors, nc)) ** 3
    cls[rng.random((anchors, nc)) < 0.5] *= 0.1
    rows = np.stack([cx, cy, w, h], axis=1)
    for k in range(anchors // 3):  # near copies of earlier boxes: suppression has work to do
        rows[anchors - 1 - k] = rows[k] + rng.normal(0, 2, 4)
        cls[anchors - 1 - k] = cls[k] * (0.6 + 0.4 * rng.random())
    parts = [rows]
    if objectness:
        parts.append(rng.random((anchors, 1)) ** 0.5)
    parts.append(cls)
    return np.round(np.concatenate(parts, axis=1), 2).astype(F32)


out["decode"] = []
for layout, anchors, nc, conf, iou, mx in [("v8", 60, 6, 0.25, 0.45, 0), ("v8", 60, 6, 0.1, 0.5, 4), ("v8rows", 40, 3, 0.2, 0.45, 0), ("v5", 60, 5, 0.2, 0.45, 0), ("v5", 50, 8, 0.05, 0.6, 0)]:
    pred = synth(anchors, nc, layout == "v5")
    raw = pred.T if layout == "v8" else pred
    exp = decode(pred, layout, conf, iou, mx)
    out["decode"].append({"layout": layout, "shape": [1, raw.shape[0], raw.shape[1]], "data": num(raw.reshape(-1)), "conf": conf, "iou": iou, "max_det": mx, "expected": num(exp)})
    print("decode", layout, "->", len(exp), "detections")

path = os.path.join(HERE, "detect.json")
with open(path, "w") as f:
    json.dump(out, f, separators=(",", ":"))
print(path, os.path.getsize(path), "bytes")
