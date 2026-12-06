' The same MLP, CNN and LSTM trained on the CPU and then on the GPU, like
' PyTorch's model.to("cuda"): Tensor_Device picks where new tensors and models
' live. Losses and accuracies agree; only the time changes. Without a graphics
' card the "gpu" run falls back to the CPU. The first GPU run also pays for
' starting the graphics card (a few tenths of a second).
$CONSOLE:ONLY
'$IMPORT:'nn'
DEFLNG A-Z
DECLARE SUB Run1 (dev AS STRING)
PRINT "GPU: ";
IF Tensor_HasGPU THEN PRINT Tensor_DeviceName$ ELSE PRINT "none (both runs use the CPU)"
Run1 "cpu"
Run1 "gpu"

SUB Run1 (dev AS STRING)
    Tensor_Device dev
    Tensor_Seed 5
    PRINT
    ' 4096 samples of 784 numbers (the size of an MNIST picture), 10 classes
    x = Tensor_Randn("4096, 784")
    y = Tensor_ArgMax(Tensor_MatMul(x, Tensor_Randn("784, 10")), 1)
    net = NN_Model
    NN_Linear net, 784, 1024: NN_ReLU net
    NN_Linear net, 1024, 1024: NN_ReLU net
    NN_Linear net, 1024, 10
    opt = NN_Optimizer(net, "adam", 0.001)
    t# = TIMER(0.001)
    l# = NN_Fit#(net, opt, x, y, "cross_entropy", 3, 256, 0)
    PRINT USING "\  \ MLP  3 epochs ##.### s   loss #.####   accuracy #.###"; dev; TIMER(0.001) - t#; l#; NN_Evaluate#(net, x, y)

    img = Tensor_Randn("1024, 1, 28, 28")
    lab = Tensor_Randint(0, 10, "1024")
    cnn = NN_Model
    NN_Conv2D cnn, 1, 32, 3, 1, 1: NN_ReLU cnn
    NN_Conv2D cnn, 32, 64, 3, 1, 1: NN_ReLU cnn: NN_MaxPool cnn, 2
    NN_Flatten cnn: NN_Linear cnn, 64 * 14 * 14, 128: NN_ReLU cnn: NN_Linear cnn, 128, 10
    o2 = NN_Optimizer(cnn, "adam", 0.001)
    t# = TIMER(0.001)
    l# = NN_Fit#(cnn, o2, img, lab, "cross_entropy", 2, 128, 0)
    PRINT USING "\  \ CNN  2 epochs ##.### s   loss #.####"; dev; TIMER(0.001) - t#; l#

    ' sequences of 16 steps; the label says whether they sum above zero
    s = Tensor_Randn("2048, 16, 8")
    sl = Tensor_CompareS(Tensor_Sum(Tensor_Sum(s, 2), 1), ">", 0)
    rn = NN_Model
    NN_LSTM rn, 8, 128, 2, 0, 0, -1
    NN_Linear rn, 128, 2
    o3 = NN_Optimizer(rn, "adam", 0.003)
    t# = TIMER(0.001)
    l# = NN_Fit#(rn, o3, s, sl, "cross_entropy", 5, 128, 0)
    PRINT USING "\  \ LSTM 5 epochs ##.### s   accuracy #.###"; dev; TIMER(0.001) - t#; NN_Evaluate#(rn, s, sl)
    IF dev = "gpu" AND Tensor_HasGPU THEN PRINT "GPU memory in use:"; Tensor_GPUMemory&& \ 1048576; "MB"
END SUB
