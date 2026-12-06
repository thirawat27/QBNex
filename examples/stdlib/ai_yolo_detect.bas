' Object detection with a YOLO model exported to ONNX, like ultralytics in Python:
' the detections match ultralytics' own on the same picture.
'
' Make the model once with Python (pip install ultralytics):
'   yolo export model=yolov8n.pt format=onnx
' then:
'   ai_yolo_detect yolov8n.onnx picture.jpg [cpu|gpu]
' It prints what it found and saves the picture with boxes as detections.png.
$CONSOLE:ONLY
'$IMPORT:'vision'
'$IMPORT:'onnx'
DEFLNG A-Z
DIM a(3) AS STRING
rest$ = LTRIM$(RTRIM$(COMMAND$))
FOR i = 1 TO 3
    sp = INSTR(rest$, " ")
    IF sp THEN a(i) = LEFT$(rest$, sp - 1): rest$ = LTRIM$(MID$(rest$, sp + 1)) ELSE a(i) = rest$: rest$ = ""
NEXT
IF a(1) = "" OR a(2) = "" THEN PRINT "usage: ai_yolo_detect model.onnx picture.jpg [cpu|gpu]": END
IF a(3) = "" THEN a(3) = "auto"
Tensor_Device a(3)

net = Onnx_Load(a(1))
size = 640
img = Vision_Load(a(2))
PRINT "picture "; Tensor_Shape$(img); "   model input "; Onnx_InputShape$(net, 0)
' resize keeping the aspect ratio and pad to size x size, as ultralytics does
lb = Vision_Letterbox(img, size)
info$ = Vision_LetterboxInfo$
x = Tensor_Unsqueeze(Vision_CHW(lb), 0)
raw = Onnx_Run(net, x)
' score above 0.25, then non-maximum suppression at IoU 0.45, per class
det = Vision_ScaleBoxes(Vision_DecodeYOLO(raw, 0.25, 0.45), info$)

n = Tensor_Size&&(det) \ 6
flat = Tensor_Reshape(det, "-1")
PRINT n; "objects:"
FOR i = 0 TO n - 1
    PRINT USING "  \            \ #.##   box ##### ##### ##### #####";Vision_CocoName$(CLNG(Tensor_At#(flat, i * 6 + 5))); Tensor_At#(flat, i * 6 + 4); Tensor_At#(flat, i * 6); Tensor_At#(flat, i * 6 + 1); Tensor_At#(flat, i * 6 + 2); Tensor_At#(flat, i * 6 + 3)
NEXT

' timing: reading a value waits for the GPU, whose work runs in the background
t# = TIMER(0.001)
FOR r = 1 TO 10: raw = Onnx_Run(net, x): v# = Tensor_At#(Tensor_Reshape(raw, "-1"), 0): NEXT
PRINT USING "one run takes ####.# ms"; (TIMER(0.001) - t#) * 100
Vision_Save Vision_DrawBoxes(img, det, Vision_CocoNames$), "detections.png"
PRINT "saved detections.png"
