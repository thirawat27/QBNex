' nn: a small network learns XOR; a CNN; save and load in safetensors form.
' Results that depend on floating point rounding are printed as pass/fail.
$CONSOLE:ONLY
'$IMPORT:'nn'
DEFLNG A-Z
Tensor_Device "cpu"
Tensor_Seed 3
x = Tensor_From("[[0, 0], [0, 1], [1, 0], [1, 1]]")
y = Tensor_From("[0, 1, 1, 0]")
net = NN_Model
NN_Linear net, 2, 16
NN_Tanh net
NN_Linear net, 16, 2
PRINT NN_Summary$(net)
PRINT NN_ParamCount&&(net); Tensor_Shape$(NN_Weight(net, "0.weight"))
opt = NN_Optimizer(net, "adam", 0.05)
l# = NN_Fit#(net, opt, x, y, "cross_entropy", 300, 4, 0)
PRINT "loss small:"; l# < 0.05
Tensor_Print NN_Classify(net, x)
PRINT "accuracy"; NN_Evaluate#(net, x, y)

NN_Save net, "ml_nn.safetensors"
PRINT Tensor_FileNames$("ml_nn.safetensors")
copy = NN_Model
NN_Layer copy, "linear 2 16"
NN_Layer copy, "tanh"
NN_Layer copy, "linear 16 2"
NN_Load copy, "ml_nn.safetensors"
d# = Tensor_Item#(Tensor_Max(Tensor_Abs(Tensor_Sub(NN_Predict(net, x), NN_Predict(copy, x)))))
PRINT "same after load:"; d# = 0
KILL "ml_nn.safetensors"

' a regression with SGD and momentum: y = 2x - 1
xs = Tensor_Reshape(Tensor_Linspace(-1, 1, 32), "32, 1")
ys = Tensor_AddS(Tensor_MulS(xs, 2), -1)
reg = NN_Model
NN_Linear reg, 1, 1
o2 = NN_Optimizer(reg, "momentum", 0.1)
l# = NN_Fit#(reg, o2, xs, ys, "mse", 200, 8, 0)
PRINT USING "w #.## b ##.##"; Tensor_At#(NN_Weight(reg, "0.weight"), 0); Tensor_At#(NN_Weight(reg, "0.bias"), 0)

' a CNN on 6x6 images: is the left half brighter?
imgs = Tensor_Rand("64, 1, 6, 6")
leftMean = Tensor_Mean(Tensor_Reshape(Tensor_Slice(imgs, 3, 0, 3), "64, -1"), 1)
rightMean = Tensor_Mean(Tensor_Reshape(Tensor_Slice(imgs, 3, 3, 6), "64, -1"), 1)
labels = Tensor_Compare(leftMean, ">", rightMean)
cnn = NN_Model
NN_Conv2d cnn, 1, 4, 3, 1, 1
NN_BatchNorm cnn, 4
NN_ReLU cnn
NN_MaxPool cnn, 2
NN_Flatten cnn
NN_Linear cnn, 4 * 3 * 3, 2
o3 = NN_Optimizer(cnn, "adamw", 0.01)
l# = NN_Fit#(cnn, o3, imgs, labels, "cross_entropy", 60, 16, 0)
PRINT "cnn learned:"; NN_Evaluate#(cnn, imgs, labels) >= 0.9
PRINT Tensor_Shape$(NN_Forward(cnn, imgs))

' a manual training step with autograd
w = Tensor_From("[[0.0]]")
Tensor_RequiresGrad w
o4 = NN_OptimizerFor(Tensor_List$(w), "sgd", 0.5)
FOR i = 1 TO 20
    NN_ZeroGrad o4
    loss = Tensor_Loss(Tensor_MatMul(Tensor_From("[[1.0]]"), w), Tensor_From("[[3.0]]"), "mse")
    Tensor_Backward loss
    NN_Step o4
NEXT
PRINT USING "w ->#.###"; Tensor_Item#(w)
