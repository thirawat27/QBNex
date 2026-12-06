' vision: drawing, color, geometry, filters, shapes and image files.
$CONSOLE:ONLY
'$IMPORT:'vision'
DEFLNG A-Z
Tensor_Device "cpu"
img = Tensor_Zeros("20, 30, 3")
img = Vision_DrawRect(img, 2, 3, 6, 8, "1, 1, 1", 2)
img = Vision_DrawRect(img, 12, 15, 5, 10, "0, 0, 1", 1)
img = Vision_DrawLine(img, 0, 29, 19, 29, "1, 0, 0")
PRINT Tensor_Shape$(img); Tensor_Get#(img, "2, 3, 0"); Tensor_Get#(img, "4, 6, 0"); Tensor_Get#(img, "12, 15, 2")
g = Vision_Gray(img)
PRINT Tensor_Shape$(g); " "; Tensor_Shape$(Vision_RGB(g))
PRINT USING "blue as gray #.###"; Tensor_Get#(g, "12, 15, 0")
bin = Vision_Threshold(g, 0.05)
lab = Vision_Components(Tensor_Squeeze(bin, -1), n)
PRINT "shapes"; n
PRINT Tensor_Shape$(Vision_Resize(img, 10, 15)); " "; Tensor_Shape$(Vision_Resize(img, 40, 60, "nearest"))
PRINT Tensor_Shape$(Vision_Crop(img, 2, 3, 6, 8)); " "; Tensor_Shape$(Vision_CenterCrop(img, 10, 10)); " "; Tensor_Shape$(Vision_Pad(img, 1, 1, 2, 2))
PRINT Tensor_Get#(Vision_FlipH(img), "2, 26, 0"); Tensor_Get#(Vision_FlipV(img), "17, 3, 0"); Tensor_Shape$(Vision_Rotate90(img))
PRINT Tensor_Shape$(Vision_CHW(img)); " "; Tensor_Shape$(Vision_HWC(Vision_CHW(img)))
PRINT Tensor_Shape$(Vision_Batch(Tensor_List$(img, img)))

' filters keep the size; a flat image has no edges
flat = Tensor_Full("16, 16, 1", 0.5)
PRINT Tensor_Shape$(Vision_Blur(flat, 1.5)); Tensor_Total#(Vision_Canny(flat)); Tensor_Total#(Vision_Sobel(flat))
PRINT USING "blur keeps the level #.###"; Tensor_Average#(Vision_Blur(flat, 2))
halves = Tensor_Concat(Tensor_List$(Tensor_Zeros("16, 8, 1"), Tensor_Ones("16, 8, 1")), 1)
e = Vision_Canny(halves)
PRINT "edge columns:"; Tensor_Total#(Tensor_Sum(e, 0)) > 0; Tensor_Item#(Tensor_Sum(Tensor_Column(e, 2))) = 0
lvl# = Vision_OtsuLevel#(halves)
PRINT "otsu splits:"; lvl# >= 0 AND lvl# < 1; Tensor_Total#(Vision_Otsu(halves)) = 128
PRINT Tensor_Total#(Vision_Erode(halves, 3)) < Tensor_Total#(halves); Tensor_Total#(Vision_Dilate(halves, 3)) > Tensor_Total#(halves)
h = Vision_Histogram(halves, 4)
Tensor_Print h
k = Tensor_From("[[0, 0, 0], [0, 1, 0], [0, 0, 0]]")
PRINT "identity filter:"; Tensor_Item#(Tensor_Max(Tensor_Abs(Tensor_Sub(Vision_Filter(img, k), img)))) = 0
Tensor_Print Vision_Integral(Tensor_Ones("2, 3"))
hsv = Vision_HSV(Tensor_From("[[[1, 0, 0], [0, 1, 0]]]"))
Tensor_Print hsv
PRINT USING "hsv back #.###"; Tensor_Item#(Tensor_Max(Tensor_Abs(Tensor_Sub(Vision_FromHSV(hsv), Tensor_From("[[[1, 0, 0], [0, 1, 0]]]")))))
PRINT Tensor_Get#(Vision_Invert(img), "0, 0, 0")
nrm = Vision_Normalize(Tensor_Full("2, 2, 3", 0.5), "0.5, 0.25, 0", "1, 0.5, 0.25")
PRINT Tensor_Get#(nrm, "0, 0, 0"); Tensor_Get#(nrm, "0, 0, 1"); Tensor_Get#(nrm, "0, 0, 2")

' image files: PNG and BMP keep 8-bit values exactly
Vision_Save img, "ml_vision.png"
Vision_Save g, "ml_vision.bmp"
p = Vision_Load("ml_vision.png")
PRINT Tensor_Shape$(p); Tensor_Item#(Tensor_Max(Tensor_Abs(Tensor_Sub(p, img))))
bm = Vision_Load("ml_vision.bmp")
PRINT Tensor_Shape$(bm)
KILL "ml_vision.png"
KILL "ml_vision.bmp"
