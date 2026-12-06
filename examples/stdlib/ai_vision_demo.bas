' Computer vision on screen: a generated scene goes through blur, Canny
' edges, an Otsu threshold and connected components, and each shape found
' gets a box. Pass an image file to use it instead: ai_vision_demo photo.jpg
'$IMPORT:'vision'
DEFLNG A-Z

SCREEN _NEWIMAGE(960, 560, 32)
_TITLE "QBNex vision"
COLOR _RGB32(230, 230, 230), _RGB32(24, 24, 32)
CLS

IF LEN(COMMAND$) THEN
    img = Vision_Resize(Vision_RGB(Vision_Load(COMMAND$)), 240, 300)
ELSE
    ' a dark scene with a few bright shapes and noise
    img = Tensor_Full("240, 300, 3", 0.1)
    img = Vision_DrawRect(img, 30, 30, 70, 90, "0.9, 0.8, 0.2", 8)
    img = Vision_DrawRect(img, 140, 60, 60, 60, "0.2, 0.7, 0.9", 30)
    img = Vision_DrawRect(img, 50, 180, 140, 40, "0.9, 0.3, 0.3", 20)
    FOR i = 0 TO 4
        img = Vision_DrawLine(img, 210 + i, 150, 230 + i, 290, "0.8, 0.8, 0.8")
    NEXT
    img = Tensor_Clip(Tensor_Add(img, Tensor_MulS(Tensor_Randn("240, 300, 3"), 0.04)), 0, 1)
END IF

gray = Vision_Gray(img)
smooth = Vision_Blur(gray, 1.5)
edges = Vision_Canny(smooth, 0.1, 0.3)
shapesMask = Vision_Opening(Vision_Otsu(smooth), 3)
labels = Vision_Components(Tensor_Squeeze(shapesMask, -1), count)

Vision_Show img, 10, 30
Vision_Show smooth, 330, 30
Vision_Show edges, 650, 30
Vision_Show shapesMask, 10, 300
_PRINTSTRING (10, 10), "input"
_PRINTSTRING (330, 10), "gaussian blur"
_PRINTSTRING (650, 10), "canny edges"
_PRINTSTRING (10, 280), "otsu threshold + opening"

' a box around every component, found from its pixel rows and columns
boxed = img
FOR k = 1 TO count
    m = Tensor_Mark
    mask = Tensor_CompareS(labels, "=", k)
    IF Tensor_Total#(mask) >= 30 THEN
        rowsHit = Tensor_CompareS(Tensor_Max(mask, 1), ">", 0)
        colsHit = Tensor_CompareS(Tensor_Max(mask, 0), ">", 0)
        top = Tensor_Item#(Tensor_ArgMax(rowsHit))
        lft = Tensor_Item#(Tensor_ArgMax(colsHit))
        bottom = Tensor_Dim&&(mask, 0) - 1 - Tensor_Item#(Tensor_ArgMax(Vision_FlipH(Tensor_Unsqueeze(rowsHit, 0))))
        rgt = Tensor_Dim&&(mask, 1) - 1 - Tensor_Item#(Tensor_ArgMax(Vision_FlipH(Tensor_Unsqueeze(colsHit, 0))))
        nxt = Vision_DrawRect(boxed, top, lft, bottom - top + 1, rgt - lft + 1, "0, 1, 0", 2)
        Tensor_Keep nxt
        boxed = nxt
        found = found + 1
    END IF
    Tensor_Release m
NEXT
Vision_Show boxed, 330, 300
_PRINTSTRING (330, 280), STR$(found) + " objects"
_PRINTSTRING (650, 300), "computing on:"
dev$ = Tensor_DeviceName$
FOR i = 0 TO 3
    _PRINTSTRING (650, 320 + i * 20), MID$(dev$, i * 36 + 1, 36)
NEXT
_PRINTSTRING (650, 520), "press any key"
SLEEP
SYSTEM
