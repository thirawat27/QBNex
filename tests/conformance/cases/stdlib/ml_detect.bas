' vision: object detection helpers. Letterbox, box formats, IoU, NMS, decoding a
' YOLOv8-shaped output, mapping boxes back to the picture, drawing them, COCO names.
$CONSOLE:ONLY
'$IMPORT:'vision'
DEFLNG A-Z
Tensor_Device "cpu"
img = Tensor_Full("360, 480, 3", 0.9)
lb = Vision_Letterbox(img, 640)
info$ = Vision_LetterboxInfo$
PRINT Tensor_Shape$(lb); " "; info$
b = Tensor_From("[[10, 10, 110, 110], [12, 12, 112, 112], [200, 50, 300, 150], [205, 55, 290, 140]]")
s = Tensor_From("[0.9, 0.8, 0.7, 0.95]")
Tensor_Print Vision_IoU(Tensor_Slice(b, 0, 0, 2), Tensor_Slice(b, 0, 2, 4))
Tensor_Print Vision_NMS(b, s, 0.5)
Tensor_Print Vision_BatchedNMS(b, s, Tensor_From("[0, 1, 2, 2]"), 0.5)
Tensor_Print Vision_XYXYToXYWH(b)
Tensor_Print Vision_CornersToCenter(Tensor_Slice(b, 0, 0, 1))
' a YOLOv8-style output (1, 4 + 80, 3): three candidates in center form
raw = Tensor_Zeros("1, 84, 3")
FOR i = 0 TO 2
    Tensor_Set raw, "0,0," + STR$(i), 200 + i * 150
    Tensor_Set raw, "0,1," + STR$(i), 320
    Tensor_Set raw, "0,2," + STR$(i), 120
    Tensor_Set raw, "0,3," + STR$(i), 200
    Tensor_Set raw, "0," + STR$(4 + i * 2) + "," + STR$(i), 0.5 + i * 0.2
NEXT
det = Vision_DecodeYOLO(raw, 0.25, 0.45, 0, "v8")
Tensor_Print det
det = Vision_ScaleBoxes(det, info$)
Tensor_Print det
PRINT Vision_CocoName$(0); " "; Vision_CocoName$(2); " "; Vision_CocoName$(79); " ["; Vision_CocoName$(80); "]"
pic = Vision_DrawBoxes(img, det, Vision_CocoNames$, 2)
pic = Vision_DrawText(pic, 10, 330, "QBNex", "0, 0, 1", 2)
PRINT "drawn "; Tensor_Shape$(pic); " changed: "; Tensor_Item#(Tensor_Sum(Tensor_Abs(Tensor_Sub(pic, img)))) > 0
