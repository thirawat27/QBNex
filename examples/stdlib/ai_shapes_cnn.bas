' A convolutional network that tells squares, crosses and diagonals apart.
' The pictures are drawn with the vision module at random places and sizes,
' with noise; the network sees 16 x 16 gray images, like a tiny MNIST.
' The trained weights are saved in safetensors form (PyTorch can read them).
$CONSOLE:ONLY
'$IMPORT:'nn'
'$IMPORT:'vision'
DEFLNG A-Z

CONST IMG_SIZE = 16
Tensor_Seed 1
RANDOMIZE 1
PRINT "Computing on: "; Tensor_DeviceName$

xTrain = MakeSet(600, yTrain)
xTest = MakeSet(150, yTest)
PRINT "training images: "; Tensor_Shape$(xTrain)

cnn = NN_Model
NN_Conv2d cnn, 1, 8, 3, 1, 1
NN_BatchNorm cnn, 8
NN_ReLU cnn
NN_MaxPool cnn, 2
NN_Conv2d cnn, 8, 16, 3, 1, 1
NN_ReLU cnn
NN_MaxPool cnn, 2
NN_Flatten cnn
NN_Dropout cnn, 0.2
NN_Linear cnn, 16 * 4 * 4, 3
PRINT NN_Summary$(cnn)

opt = NN_Optimizer(cnn, "adam", 0.005)
loss# = NN_Fit#(cnn, opt, xTrain, yTrain, "cross_entropy", 12, 32)
PRINT
PRINT USING "test accuracy: ###.#%"; NN_Evaluate#(cnn, xTest, yTest) * 100

pred = NN_Classify(cnn, xTest)
names$ = "square  cross   diagonal"
PRINT "first test images:"
FOR i = 0 TO 5
    PRINT "  true "; MID$(names$, Tensor_At#(yTest, i) * 8 + 1, 8); " predicted "; MID$(names$, Tensor_At#(pred, i) * 8 + 1, 8)
NEXT

NN_Save cnn, "shapes_cnn.safetensors"
PRINT "weights: "; Tensor_FileNames$("shapes_cnn.safetensors")
KILL "shapes_cnn.safetensors"

' one picture of class c (0 square, 1 cross, 2 diagonal) as (1, 16, 16)
FUNCTION Picture& (c AS LONG)
    DIM img AS LONG, nxt AS LONG, pic AS LONG, top AS LONG, lft AS LONG, s AS LONG, m AS _INTEGER64
    m = Tensor_Mark
    s = 6 + INT(RND * 6)
    top = INT(RND * (IMG_SIZE - s))
    lft = INT(RND * (IMG_SIZE - s))
    img = Tensor_Zeros(STR$(IMG_SIZE) + "," + STR$(IMG_SIZE) + ", 1")
    SELECT CASE c
        CASE 0
            img = Vision_DrawRect(img, top, lft, s, s, "1, 1, 1", 1)
        CASE 1
            img = Vision_DrawLine(img, top + s \ 2, lft, top + s \ 2, lft + s - 1, "1, 1, 1")
            img = Vision_DrawLine(img, top, lft + s \ 2, top + s - 1, lft + s \ 2, "1, 1, 1")
        CASE 2
            img = Vision_DrawLine(img, top, lft, top + s - 1, lft + s - 1, "1, 1, 1")
    END SELECT
    nxt = Tensor_Add(img, Tensor_MulS(Tensor_Rand(Tensor_Shape$(img)), 0.3))
    pic = Vision_CHW(nxt)
    Tensor_Keep pic
    Tensor_Release m
    Picture& = pic
END FUNCTION

FUNCTION MakeSet& (count AS LONG, labels AS LONG)
    DIM i AS LONG, list AS STRING, lab(0 TO count - 1) AS SINGLE
    FOR i = 0 TO count - 1
        lab(i) = i MOD 3
        IF i THEN list = list + ","
        list = list + STR$(Picture&(i MOD 3))
    NEXT
    MakeSet& = Tensor_Stack(list)
    labels = Tensor_FromSingles(lab())
END FUNCTION
