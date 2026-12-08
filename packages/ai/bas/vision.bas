'===============================================================================
' QBNex Standard Library - vision ('$IMPORT:'vision')
'===============================================================================
' Images and computer vision, like OpenCV, Pillow and torchvision. An image
' is a tensor of shape (H, W, C) with values 0 .. 1 (C = 1 gray, 3 RGB,
' 4 RGBA); a gray image may also be (H, W).
'
'   SCREEN _NEWIMAGE(800, 600, 32)
'   img = Vision_Load("photo.jpg")
'   edges = Vision_Canny(Vision_Gray(img))
'   Vision_Show Vision_Resize(img, 240, 320), 0, 0
'   Vision_Show edges, 330, 0
'   Vision_Save edges, "edges.png"
'
' Neural networks take batches (N, C, H, W): Vision_CHW turns one image
' around, Vision_Batch stacks several. Vision_LoadFolder reads a dataset with
' one folder per class; Vision_LoadMNIST and Vision_LoadCIFAR10 read those files.
' Colors are text "r, g, b" in 0 .. 1.
'===============================================================================

'$IMPORT:'tensor'

DECLARE DYNAMIC LIBRARY "qb_ai"
    FUNCTION qb_ml_vision& (BYVAL h AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL a AS DOUBLE, BYVAL b AS DOUBLE, BYVAL c AS DOUBLE, BYVAL d AS DOUBLE, BYVAL e AS DOUBLE, BYVAL tp AS _OFFSET, BYVAL tl AS _INTEGER64)
    FUNCTION qb_ml_otsu# (BYVAL h AS LONG)
    FUNCTION qb_ml_batch& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_to_rgba32&& (BYVAL h AS LONG, BYVAL dst AS _OFFSET, BYVAL cap AS _INTEGER64)
    FUNCTION qb_ml_from_rgba32& (BYVAL src AS _OFFSET, BYVAL w AS LONG, BYVAL h AS LONG, BYVAL alpha AS LONG)
    FUNCTION qb_ml_dataset& (BYVAL kp AS _OFFSET, BYVAL kl AS _INTEGER64, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL h AS LONG, BYVAL w AS LONG)
    FUNCTION qb_ml_detect_letterbox& (BYVAL h AS LONG, BYVAL newH AS LONG, BYVAL newW AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_detect_info&& ()
    FUNCTION qb_ml_detect_scale_boxes& (BYVAL boxes AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_detect_convert& (BYVAL boxes AS LONG, BYVAL fp AS _OFFSET, BYVAL fl AS _INTEGER64, BYVAL tp AS _OFFSET, BYVAL tl AS _INTEGER64)
    FUNCTION qb_ml_detect_iou& (BYVAL a AS LONG, BYVAL b AS LONG)
    FUNCTION qb_ml_detect_nms& (BYVAL boxes AS LONG, BYVAL scores AS LONG, BYVAL classes AS LONG, BYVAL iou AS DOUBLE, BYVAL scoreThreshold AS DOUBLE, BYVAL maxDetections AS LONG)
    FUNCTION qb_ml_detect_decode& (BYVAL raw AS LONG, BYVAL conf AS DOUBLE, BYVAL iou AS DOUBLE, BYVAL maxDetections AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_detect_draw_text& (BYVAL img AS LONG, BYVAL x AS LONG, BYVAL y AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL cp AS _OFFSET, BYVAL cl AS _INTEGER64, BYVAL scale AS LONG)
    FUNCTION qb_ml_detect_draw_boxes& (BYVAL img AS LONG, BYVAL det AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL thickness AS LONG)
    FUNCTION qb_ml_detect_coco_names&& ()
END DECLARE

DIM SHARED Vision_Names AS STRING

FUNCTION MLx_Vis& (img AS LONG, op AS STRING, a AS DOUBLE, b AS DOUBLE, c AS DOUBLE, d AS DOUBLE, e AS DOUBLE, txt AS STRING)
    MLx_Vis& = MLx_H&(qb_ml_vision&(img, _OFFSET(op), LEN(op), a, b, c, d, e, _OFFSET(txt), LEN(txt)))
END FUNCTION

' ---------------------------------------------------------------- files and screen

' Reads a PNG, JPEG, BMP, PPM or PGM file as (H, W, C) in 0 .. 1.
FUNCTION Vision_Load& (fileName AS STRING)
    Vision_Load& = Tensor_Load&(fileName)
END FUNCTION

' Writes .png, .bmp, .ppm or .pgm.
SUB Vision_Save (img AS LONG, fileName AS STRING)
    Tensor_Save img, fileName
END SUB

' Draws an image on the current destination (a 32-bit screen or image) at x, y.
SUB Vision_Show (img AS LONG, OPTIONAL x AS LONG = 0, OPTIONAL y AS LONG = 0)
    DIM w AS LONG, h AS LONG, tmp AS LONG, m AS _MEM, n AS _INTEGER64
    h = Tensor_Dim&&(img, 0)
    w = Tensor_Dim&&(img, 1)
    IF w <= 0 OR h <= 0 THEN EXIT SUB
    tmp = _NEWIMAGE(w, h, 32)
    m = _MEMIMAGE(tmp)
    n = qb_ml_to_rgba32&&(img, m.OFFSET, w * h)
    _MEMFREE m
    MLx_Sync
    _PUTIMAGE (x, y), tmp
    _FREEIMAGE tmp
END SUB

' An image handle (_LOADIMAGE, _NEWIMAGE, _DEST, 32-bit) as an (H, W, 3) tensor
' ((H, W, 4) with keepAlpha).
FUNCTION Vision_FromImage& (handle AS LONG, OPTIONAL keepAlpha AS LONG = 0)
    DIM m AS _MEM, a AS LONG
    IF keepAlpha THEN a = 1
    m = _MEMIMAGE(handle)
    Vision_FromImage& = MLx_H&(qb_ml_from_rgba32&(m.OFFSET, _WIDTH(handle), _HEIGHT(handle), a))
    _MEMFREE m
END FUNCTION

' ---------------------------------------------------------------- color

' One channel of brightness: (H, W, 1).
FUNCTION Vision_Gray& (img AS LONG)
    Vision_Gray& = MLx_Vis&(img, "gray", 0, 0, 0, 0, 0, "")
END FUNCTION

' Three channels (gray repeated, alpha dropped).
FUNCTION Vision_RGB& (img AS LONG)
    Vision_RGB& = MLx_Vis&(img, "rgb", 0, 0, 0, 0, 0, "")
END FUNCTION

' Hue, saturation, value, each 0 .. 1.
FUNCTION Vision_HSV& (img AS LONG)
    Vision_HSV& = MLx_Vis&(img, "hsv", 0, 0, 0, 0, 0, "")
END FUNCTION

FUNCTION Vision_FromHSV& (img AS LONG)
    Vision_FromHSV& = MLx_Vis&(img, "from_hsv", 0, 0, 0, 0, 0, "")
END FUNCTION

' Brighter (factor > 1) or darker.
FUNCTION Vision_Brightness& (img AS LONG, factor AS DOUBLE)
    Vision_Brightness& = MLx_Vis&(img, "brightness", factor, 0, 0, 0, 0, "")
END FUNCTION

FUNCTION Vision_Contrast& (img AS LONG, factor AS DOUBLE)
    Vision_Contrast& = MLx_Vis&(img, "contrast", factor, 0, 0, 0, 0, "")
END FUNCTION

FUNCTION Vision_Invert& (img AS LONG)
    Vision_Invert& = MLx_Vis&(img, "invert", 0, 0, 0, 0, 0, "")
END FUNCTION

' ---------------------------------------------------------------- geometry

' A new size; method "bilinear" (the default) or "nearest".
FUNCTION Vision_Resize& (img AS LONG, height AS LONG, width AS LONG, OPTIONAL method AS STRING = "bilinear")
    Vision_Resize& = MLx_Vis&(img, "resize", height, width, 0, 0, 0, method)
END FUNCTION

FUNCTION Vision_Crop& (img AS LONG, top AS LONG, left AS LONG, height AS LONG, width AS LONG)
    Vision_Crop& = MLx_Vis&(img, "crop", top, left, height, width, 0, "")
END FUNCTION

FUNCTION Vision_CenterCrop& (img AS LONG, height AS LONG, width AS LONG)
    Vision_CenterCrop& = MLx_Vis&(img, "center_crop", height, width, 0, 0, 0, "")
END FUNCTION

' A border of value around the image.
FUNCTION Vision_Pad& (img AS LONG, top AS LONG, bottom AS LONG, left AS LONG, right AS LONG, OPTIONAL value AS DOUBLE = 0)
    Vision_Pad& = MLx_Vis&(img, "pad", top, bottom, left, right, value, "")
END FUNCTION

' Mirror left-right.
FUNCTION Vision_FlipH& (img AS LONG)
    Vision_FlipH& = MLx_Vis&(img, "flip_h", 0, 0, 0, 0, 0, "")
END FUNCTION

' Mirror top-bottom.
FUNCTION Vision_FlipV& (img AS LONG)
    Vision_FlipV& = MLx_Vis&(img, "flip_v", 0, 0, 0, 0, 0, "")
END FUNCTION

' Quarter turns counter-clockwise (negative: clockwise).
FUNCTION Vision_Rotate90& (img AS LONG, OPTIONAL times AS LONG = 1)
    Vision_Rotate90& = MLx_Vis&(img, "rotate90", times, 0, 0, 0, 0, "")
END FUNCTION

' Turns by degrees counter-clockwise about the center; corners become fill.
FUNCTION Vision_Rotate& (img AS LONG, degrees AS DOUBLE, OPTIONAL fill AS DOUBLE = 0)
    Vision_Rotate& = MLx_Vis&(img, "rotate", degrees, fill, 0, 0, 0, "")
END FUNCTION

' ---------------------------------------------------------------- filters

' Correlation with a kernel tensor (kh, kw) on every channel, edges repeated.
FUNCTION Vision_Filter& (img AS LONG, kernel AS LONG)
    Vision_Filter& = MLx_Vis&(img, "filter", kernel, 0, 0, 0, 0, "")
END FUNCTION

' Gaussian blur.
FUNCTION Vision_Blur& (img AS LONG, sigma AS DOUBLE)
    Vision_Blur& = MLx_Vis&(img, "blur", sigma, 0, 0, 0, 0, "")
END FUNCTION

FUNCTION Vision_BoxBlur& (img AS LONG, size AS LONG)
    Vision_BoxBlur& = MLx_Vis&(img, "box_blur", size, 0, 0, 0, 0, "")
END FUNCTION

' Median of each size x size window (size odd): removes speckle noise.
FUNCTION Vision_Median& (img AS LONG, size AS LONG)
    Vision_Median& = MLx_Vis&(img, "median", size, 0, 0, 0, 0, "")
END FUNCTION

FUNCTION Vision_Sharpen& (img AS LONG, OPTIONAL amount AS DOUBLE = 1)
    Vision_Sharpen& = MLx_Vis&(img, "sharpen", amount, 0, 0, 0, 0, "")
END FUNCTION

' Edge strength (H, W).
FUNCTION Vision_Sobel& (img AS LONG)
    Vision_Sobel& = MLx_Vis&(img, "sobel", 0, 0, 0, 0, 0, "")
END FUNCTION

' The horizontal and vertical gradients (H, W).
SUB Vision_SobelXY (img AS LONG, gx AS LONG, gy AS LONG)
    gx = MLx_Vis&(img, "sobel_xy", 0, 0, 0, 0, 0, "")
    gy = qb_ml_handle&(1)
END SUB

FUNCTION Vision_Laplacian& (img AS LONG)
    Vision_Laplacian& = MLx_Vis&(img, "laplacian", 0, 0, 0, 0, 0, "")
END FUNCTION

' Canny edges (H, W) of 0 and 1; thresholds on the gradient of the 0 .. 1 gray image.
FUNCTION Vision_Canny& (img AS LONG, OPTIONAL low AS DOUBLE = 0.1, OPTIONAL high AS DOUBLE = 0.3)
    Vision_Canny& = MLx_Vis&(img, "canny", low, high, 0, 0, 0, "")
END FUNCTION

' ---------------------------------------------------------------- shapes in images

' 1 where the value is above level, else 0.
FUNCTION Vision_Threshold& (img AS LONG, level AS DOUBLE)
    Vision_Threshold& = MLx_Vis&(img, "threshold", level, 0, 0, 0, 0, "")
END FUNCTION

' Threshold at the level Otsu's method picks for a gray image.
FUNCTION Vision_Otsu& (img AS LONG)
    Vision_Otsu& = MLx_Vis&(img, "otsu", 0, 0, 0, 0, 0, "")
END FUNCTION

' The level Otsu's method picks.
FUNCTION Vision_OtsuLevel# (img AS LONG)
    Vision_OtsuLevel# = MLx_Num#(qb_ml_otsu#(img))
END FUNCTION

' Threshold against the mean of each block x block neighbourhood minus c.
FUNCTION Vision_AdaptiveThreshold& (img AS LONG, block AS LONG, OPTIONAL c AS DOUBLE = 0)
    Vision_AdaptiveThreshold& = MLx_Vis&(img, "adaptive_threshold", block, c, 0, 0, 0, "")
END FUNCTION

FUNCTION Vision_Erode& (img AS LONG, size AS LONG)
    Vision_Erode& = MLx_Vis&(img, "erode", size, 0, 0, 0, 0, "")
END FUNCTION

FUNCTION Vision_Dilate& (img AS LONG, size AS LONG)
    Vision_Dilate& = MLx_Vis&(img, "dilate", size, 0, 0, 0, 0, "")
END FUNCTION

' Erode then dilate: removes small specks.
FUNCTION Vision_Opening& (img AS LONG, size AS LONG)
    Vision_Opening& = MLx_Vis&(img, "opening", size, 0, 0, 0, 0, "")
END FUNCTION

' Dilate then erode: fills small holes.
FUNCTION Vision_Closing& (img AS LONG, size AS LONG)
    Vision_Closing& = MLx_Vis&(img, "closing", size, 0, 0, 0, 0, "")
END FUNCTION

' Numbers the separate shapes of a 0/1 image (H, W): 0 background, 1 .. count.
FUNCTION Vision_Components& (mask AS LONG, count AS LONG)
    Vision_Components& = MLx_Vis&(mask, "components", 0, 0, 0, 0, 0, "")
    count = qb_ml_count&&
END FUNCTION

FUNCTION Vision_Histogram& (img AS LONG, OPTIONAL bins AS LONG = 256)
    Vision_Histogram& = MLx_Vis&(img, "histogram", bins, 0, 0, 0, 0, "")
END FUNCTION

' Spreads the brightness of a gray image over the whole range.
FUNCTION Vision_Equalize& (img AS LONG)
    Vision_Equalize& = MLx_Vis&(img, "equalize", 0, 0, 0, 0, 0, "")
END FUNCTION

' (value - mean) / std per channel: Vision_Normalize(img, "0.485, 0.456, 0.406", "0.229, 0.224, 0.225").
FUNCTION Vision_Normalize& (img AS LONG, means AS STRING, stds AS STRING)
    Vision_Normalize& = MLx_Vis&(img, "normalize", 0, 0, 0, 0, 0, means + "|" + stds)
END FUNCTION

' Sums of every rectangle from the top left corner: (H + 1, W + 1).
FUNCTION Vision_Integral& (img AS LONG)
    Vision_Integral& = MLx_Vis&(img, "integral", 0, 0, 0, 0, 0, "")
END FUNCTION

' ---------------------------------------------------------------- drawing

' A copy with a rectangle outline (a detected object, for example).
FUNCTION Vision_DrawRect& (img AS LONG, top AS LONG, left AS LONG, height AS LONG, width AS LONG, OPTIONAL rgb AS STRING = "1, 0, 0", OPTIONAL thickness AS LONG = 1)
    Vision_DrawRect& = MLx_Vis&(img, "draw_rect", top, left, height, width, 0, rgb + "," + STR$(thickness))
END FUNCTION

FUNCTION Vision_DrawLine& (img AS LONG, y0 AS LONG, x0 AS LONG, y1 AS LONG, x1 AS LONG, OPTIONAL rgb AS STRING = "1, 0, 0")
    Vision_DrawLine& = MLx_Vis&(img, "draw_line", y0, x0, y1, x1, 0, rgb)
END FUNCTION

' ---------------------------------------------------------------- augmentation

' Mirrors left-right with chance p.
FUNCTION Vision_RandomFlip& (img AS LONG, OPTIONAL p AS DOUBLE = 0.5)
    Vision_RandomFlip& = MLx_Vis&(img, "random_flip", p, 0, 0, 0, 0, "")
END FUNCTION

' A random height x width piece, after padding by pad pixels.
FUNCTION Vision_RandomCrop& (img AS LONG, height AS LONG, width AS LONG, OPTIONAL pad AS LONG = 0)
    Vision_RandomCrop& = MLx_Vis&(img, "random_crop", height, width, pad, 0, 0, "")
END FUNCTION

FUNCTION Vision_RandomRotate& (img AS LONG, maxDegrees AS DOUBLE)
    Vision_RandomRotate& = MLx_Vis&(img, "random_rotate", maxDegrees, 0, 0, 0, 0, "")
END FUNCTION

' Random brightness and contrast changes of up to the given fractions.
FUNCTION Vision_ColorJitter& (img AS LONG, brightness AS DOUBLE, contrast AS DOUBLE)
    Vision_ColorJitter& = MLx_Vis&(img, "color_jitter", brightness, contrast, 0, 0, 0, "")
END FUNCTION

' ---------------------------------------------------------------- for neural networks

' (H, W, C) -> (C, H, W).
FUNCTION Vision_CHW& (img AS LONG)
    Vision_CHW& = MLx_Vis&(img, "chw", 0, 0, 0, 0, 0, "")
END FUNCTION

' (C, H, W) -> (H, W, C).
FUNCTION Vision_HWC& (img AS LONG)
    Vision_HWC& = MLx_Vis&(img, "hwc", 0, 0, 0, 0, 0, "")
END FUNCTION

' Images of one size (Tensor_List$(a, b, ...)) as a batch (N, C, H, W).
FUNCTION Vision_Batch& (handles AS STRING)
    Vision_Batch& = MLx_H&(qb_ml_batch&(_OFFSET(handles), LEN(handles)))
END FUNCTION

' ---------------------------------------------------------------- datasets

' A folder with one subfolder of images per class: returns the images
' (N, height, width, 3) in 0 .. 1 and sets labels (N); Vision_ClassName$ names the classes.
FUNCTION Vision_LoadFolder& (folder AS STRING, height AS LONG, width AS LONG, labels AS LONG)
    DIM r AS LONG, k AS STRING
    k = "folder"
    r = qb_ml_dataset&(_OFFSET(k), LEN(k), _OFFSET(folder), LEN(folder), height, width)
    Vision_Names = MLx_Text$(0)
    IF r <> 2 THEN EXIT FUNCTION
    Vision_LoadFolder& = qb_ml_handle&(0)
    labels = qb_ml_handle&(1)
END FUNCTION

' A CIFAR-10 binary batch file: images (N, 32, 32, 3) in 0 .. 1 and labels (N).
FUNCTION Vision_LoadCIFAR10& (fileName AS STRING, labels AS LONG)
    DIM r AS LONG, k AS STRING
    k = "cifar10"
    r = qb_ml_dataset&(_OFFSET(k), LEN(k), _OFFSET(fileName), LEN(fileName), 32, 32)
    Vision_Names = MLx_Text$(0)
    IF r <> 2 THEN EXIT FUNCTION
    Vision_LoadCIFAR10& = qb_ml_handle&(0)
    labels = qb_ml_handle&(1)
END FUNCTION

' MNIST or Fashion-MNIST (uncompressed idx files): images (N, 1, 28, 28) in 0 .. 1
' for a network, and labels (N).
FUNCTION Vision_LoadMNIST& (imagesFile AS STRING, labelsFile AS STRING, labels AS LONG)
    DIM raw AS LONG, shaped AS LONG
    raw = Tensor_Load&(imagesFile)
    IF raw = 0 THEN EXIT FUNCTION
    shaped = Tensor_Reshape&(raw, "-1, 1, 28, 28")
    Tensor_Free raw
    IF shaped = 0 THEN EXIT FUNCTION
    Vision_LoadMNIST& = Tensor_DivS&(shaped, 255)
    Tensor_Free shaped
    labels = Tensor_Load&(labelsFile)
END FUNCTION

' Name of class i (from 0) of the last dataset loaded.
FUNCTION Vision_ClassName$ (i AS LONG)
    DIM p AS LONG, q AS LONG, k AS LONG
    p = 1
    FOR k = 1 TO i
        q = INSTR(p, Vision_Names, CHR$(10))
        IF q = 0 THEN EXIT FUNCTION
        p = q + 1
    NEXT
    q = INSTR(p, Vision_Names, CHR$(10))
    IF q = 0 THEN q = LEN(Vision_Names) + 1
    Vision_ClassName$ = MID$(Vision_Names, p, q - p)
END FUNCTION

' ---------------------------------------------------------------- object detection
' Run a YOLO model exported to ONNX (see 'onnx'): Vision_Letterbox the picture to
' the model's size, Vision_CHW and Tensor_Unsqueeze it into a batch, Onnx_Run, then
' Vision_DecodeYOLO the output. Boxes are rows x1, y1, x2, y2 in pixels; a
' detection row is x1, y1, x2, y2, score, class. Indices count from 0.

' Resizes img to a size x size frame (frameWidth > 0: size high and frameWidth wide)
' keeping its aspect ratio; the rest is filled with rgb ("" = the gray 114/255 that
' ultralytics uses). Vision_LetterboxInfo$ then describes the scale and padding.
FUNCTION Vision_Letterbox& (img AS LONG, size AS LONG, OPTIONAL rgb AS STRING = "", OPTIONAL frameWidth AS LONG = 0)
    Vision_Letterbox& = MLx_H&(qb_ml_detect_letterbox&(img, size, frameWidth, _OFFSET(rgb), LEN(rgb)))
END FUNCTION

' "scale,left,top,srcH,srcW,dstH,dstW" of the last Vision_Letterbox: the scale is
' resized pixels per original pixel; left and top are the padding.
FUNCTION Vision_LetterboxInfo$
    Vision_LetterboxInfo$ = MLx_Text$(qb_ml_detect_info&&)
END FUNCTION

' Boxes (or detections) found in the letterboxed picture, mapped back to the original
' image and clipped to it. info$ = "" uses the last Vision_Letterbox.
FUNCTION Vision_ScaleBoxes& (boxes AS LONG, OPTIONAL info AS STRING = "")
    Vision_ScaleBoxes& = MLx_H&(qb_ml_detect_scale_boxes&(boxes, _OFFSET(info), LEN(info)))
END FUNCTION

' Boxes between "xyxy" (corners), "xywh" (top-left corner and size) and "cxcywh"
' (center and size), like torchvision.ops.box_convert. Extra columns are kept.
FUNCTION Vision_BoxConvert& (boxes AS LONG, fromFormat AS STRING, toFormat AS STRING)
    Vision_BoxConvert& = MLx_H&(qb_ml_detect_convert&(boxes, _OFFSET(fromFormat), LEN(fromFormat), _OFFSET(toFormat), LEN(toFormat)))
END FUNCTION

FUNCTION Vision_XYWHToXYXY& (boxes AS LONG)
    Vision_XYWHToXYXY& = Vision_BoxConvert&(boxes, "xywh", "xyxy")
END FUNCTION

FUNCTION Vision_XYXYToXYWH& (boxes AS LONG)
    Vision_XYXYToXYWH& = Vision_BoxConvert&(boxes, "xyxy", "xywh")
END FUNCTION

' Center and size (what YOLO outputs) to corners and back.
FUNCTION Vision_CenterToCorners& (boxes AS LONG)
    Vision_CenterToCorners& = Vision_BoxConvert&(boxes, "cxcywh", "xyxy")
END FUNCTION

FUNCTION Vision_CornersToCenter& (boxes AS LONG)
    Vision_CornersToCenter& = Vision_BoxConvert&(boxes, "xyxy", "cxcywh")
END FUNCTION

' The (N, M) matrix of intersection over union between boxes a (N, 4) and b (M, 4).
FUNCTION Vision_IoU& (a AS LONG, b AS LONG)
    Vision_IoU& = MLx_H&(qb_ml_detect_iou&(a, b))
END FUNCTION

' Non-maximum suppression: the indices (a tensor, best score first) of the boxes
' kept when a box overlapping a better one by more than iouThreshold is dropped, like
' torchvision.ops.nms. Scores must be above scoreThreshold; maxDetections 0 = all.
FUNCTION Vision_NMS& (boxes AS LONG, scores AS LONG, iouThreshold AS DOUBLE, OPTIONAL scoreThreshold AS DOUBLE = -1, OPTIONAL maxDetections AS LONG = 0)
    Vision_NMS& = MLx_H&(qb_ml_detect_nms&(boxes, scores, 0, iouThreshold, scoreThreshold, maxDetections))
END FUNCTION

' The same within each class only (torchvision.ops.batched_nms); classes holds one
' class number per box.
FUNCTION Vision_BatchedNMS& (boxes AS LONG, scores AS LONG, classes AS LONG, iouThreshold AS DOUBLE, OPTIONAL scoreThreshold AS DOUBLE = -1, OPTIONAL maxDetections AS LONG = 0)
    Vision_BatchedNMS& = MLx_H&(qb_ml_detect_nms&(boxes, scores, classes, iouThreshold, scoreThreshold, maxDetections))
END FUNCTION

' The detections (M, 6) = x1, y1, x2, y2, score, class of a YOLOv5, v8 or v11 output,
' best first: candidates above confThreshold, then NMS per class at iouThreshold.
' maxDet 0 = 300. layout$: "auto" ((1, 4+classes, N) is v8/v11, (1, N, 5+classes) with
' an objectness score is v5), "v8", "v8rows" for (1, N, 4+classes), or "v5". The
' boxes are in pixels of the picture the model saw: use Vision_ScaleBoxes.
FUNCTION Vision_DecodeYOLO& (raw AS LONG, confThreshold AS DOUBLE, iouThreshold AS DOUBLE, OPTIONAL maxDet AS LONG = 0, OPTIONAL layout AS STRING = "auto")
    Vision_DecodeYOLO& = MLx_H&(qb_ml_detect_decode&(raw, confThreshold, iouThreshold, maxDet, _OFFSET(layout), LEN(layout)))
END FUNCTION

' A copy with message written at x, y (its top-left corner) in a built-in 5x7 font;
' scale makes every dot scale pixels wide. Newlines (CHR$(10)) start a new line.
FUNCTION Vision_DrawText& (img AS LONG, x AS LONG, y AS LONG, message AS STRING, OPTIONAL rgb AS STRING = "1, 1, 1", OPTIONAL scale AS LONG = 1)
    Vision_DrawText& = MLx_H&(qb_ml_detect_draw_text&(img, x, y, _OFFSET(message), LEN(message), _OFFSET(rgb), LEN(rgb), scale))
END FUNCTION

' A copy with the detections (M, 6) drawn: a box in a color per class with a strip
' above it holding the class name and the score. labels$ lists the class names, one
' per line (Vision_CocoNames$ for COCO models; empty: the class number).
' thickness 0 = from the image size.
FUNCTION Vision_DrawBoxes& (img AS LONG, detections AS LONG, OPTIONAL labels AS STRING = "", OPTIONAL thickness AS LONG = 0)
    Vision_DrawBoxes& = MLx_H&(qb_ml_detect_draw_boxes&(img, detections, _OFFSET(labels), LEN(labels), thickness))
END FUNCTION

' The 80 COCO class names, one per line, in the order YOLO models use.
FUNCTION Vision_CocoNames$
    Vision_CocoNames$ = MLx_Text$(qb_ml_detect_coco_names&&)
END FUNCTION

' Name of COCO class i (0 = "person"); "" outside 0 .. 79.
FUNCTION Vision_CocoName$ (i AS LONG)
    DIM names AS STRING, p AS LONG, q AS LONG, k AS LONG
    names = Vision_CocoNames$
    IF i < 0 THEN EXIT FUNCTION
    p = 1
    FOR k = 1 TO i
        q = INSTR(p, names, CHR$(10))
        IF q = 0 THEN EXIT FUNCTION
        p = q + 1
    NEXT
    q = INSTR(p, names, CHR$(10))
    IF q = 0 THEN q = LEN(names) + 1
    Vision_CocoName$ = MID$(names, p, q - p)
END FUNCTION