' tensor/nn: the same training on the CPU and on the GPU device gives the same
' results. Without a graphics card "gpu" falls back to the CPU, so the output is
' the same on every host; differences are printed as pass/fail.
$CONSOLE:ONLY
'$IMPORT:'nn'
DEFLNG A-Z
DECLARE FUNCTION Train# (dev AS STRING)
c# = Train#("cpu")
g# = Train#("gpu")
' a real GPU adds in another order, and five epochs of Adam carry that rounding
' along, so the losses agree closely rather than exactly
PRINT "same loss: "; ABS(c# - g#) <= 0.05 * ABS(c#) + 0.001
Tensor_Device "gpu"
a = Tensor_Randn("64, 32")
b = Tensor_To(a, "cpu")
PRINT "moved: "; Tensor_DeviceOf$(b); " "; Tensor_Shape$(b)
PRINT "same product: "; Tensor_Item#(Tensor_Max(Tensor_Abs(Tensor_Sub(Tensor_To(Tensor_MatMul(a, Tensor_Transpose(a)), "cpu"), Tensor_MatMul(b, Tensor_Transpose(b)))))) < 0.001
PRINT "memory known: "; Tensor_GPUMemory&& >= 0
Tensor_GPUEmptyCache

FUNCTION Train# (dev AS STRING)
    Tensor_Device dev
    Tensor_Seed 5
    x = Tensor_Randn("256, 20")
    y = Tensor_ArgMax(Tensor_MatMul(x, Tensor_Randn("20, 4")), 1)
    net = NN_Model
    NN_Linear net, 20, 64: NN_ReLU net
    NN_Linear net, 64, 4
    opt = NN_Optimizer(net, "adam", 0.01)
    l# = NN_Fit#(net, opt, x, y, "cross_entropy", 5, 32, 0)
    PRINT dev; " learned: "; NN_Evaluate#(net, x, y) > 0.8
    Train# = l#
END FUNCTION
