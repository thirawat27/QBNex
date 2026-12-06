' A check of the AI library on this computer: every part runs on the CPU and on
' the GPU and the results are compared. Paste the report at the end into an
' issue when something fails or looks slow.
$CONSOLE:ONLY
'$IMPORT:'nn'
'$IMPORT:'llm'
'$IMPORT:'vision'
DEFLNG A-Z
DECLARE SUB Check (what AS STRING, ok AS LONG, note AS STRING)
DECLARE FUNCTION MaxDiff# (a AS LONG, b AS LONG)
DECLARE FUNCTION FitLoss# (dev AS STRING, kind AS STRING, ms AS DOUBLE)
DIM SHARED passed AS LONG, failed AS LONG, report AS STRING

gpu = Tensor_HasGPU
PRINT "QBNex AI self-check"
PRINT "GPU: ";
IF gpu THEN PRINT Tensor_DeviceName$ ELSE PRINT "none found (the GPU checks run on the CPU)"
report = "gpu=" + Tensor_DeviceName$ + CHR$(10)
PRINT

' 1. matrix product
Tensor_Seed 1
a = Tensor_Randn("512, 384"): b = Tensor_Randn("384, 256")
c1 = Tensor_MatMul(Tensor_To(a, "cpu"), Tensor_To(b, "cpu"))
c2 = Tensor_MatMul(Tensor_To(a, "gpu"), Tensor_To(b, "gpu"))
d# = MaxDiff#(c1, c2)
Check "matrix product", d# < 0.01, "max difference" + STR$(d#)

' 2. softmax with very negative scores (masked attention uses them)
s = Tensor_From("[[1, 2, 3, -1e30], [0, 0, -1e30, -1e30]]")
p1 = Tensor_Softmax(Tensor_To(s, "cpu"), -1)
p2 = Tensor_Softmax(Tensor_To(s, "gpu"), -1)
d# = MaxDiff#(p1, p2)
Check "softmax with masked scores", d# < 0.0001, "max difference" + STR$(d#)

' 3. convolution
img = Tensor_Randn("4, 3, 32, 32")
cv = NN_Model: NN_Conv2D cv, 3, 8, 3, 1, 1
y1 = NN_Forward(cv, Tensor_To(img, "cpu"))
NN_To cv, "gpu"
y2 = NN_Forward(cv, Tensor_To(img, "gpu"))
d# = MaxDiff#(y1, y2)
Check "convolution", d# < 0.001, "max difference" + STR$(d#)

' 4. LSTM
seq = Tensor_Randn("16, 12, 4")
rn = NN_Model: NN_LSTM rn, 4, 32, 2
r1 = NN_Forward(rn, Tensor_To(seq, "cpu"))
NN_To rn, "gpu"
r2 = NN_Forward(rn, Tensor_To(seq, "gpu"))
d# = MaxDiff#(r1, r2)
Check "LSTM", d# < 0.001, "max difference" + STR$(d#)

' 5. a small GPT (causal attention, layer norm, GELU)
gp = LLM_GPT(50, 32, 2, 4, 16)
ids = Tensor_From("[[1, 5, 9, 13, 2, 7]]")
g1 = LLM_Logits(gp, ids)
NN_To gp, "gpu"
g2 = LLM_Logits(gp, ids)
d# = MaxDiff#(g1, g2)
Check "GPT forward", d# < 0.001, "max difference" + STR$(d#)

' 6. training: the same MLP and CNN on both devices
c# = FitLoss#("cpu", "mlp", tc#): g# = FitLoss#("gpu", "mlp", tg#)
Check "MLP training", ABS(c# - g#) <= 0.05 * ABS(c#) + 0.001, "loss" + STR$(c#) + " /" + STR$(g#) + "  ms" + STR$(INT(tc#)) + " /" + STR$(INT(tg#))
c# = FitLoss#("cpu", "cnn", tc#): g# = FitLoss#("gpu", "cnn", tg#)
Check "CNN training", ABS(c# - g#) <= 0.05 * ABS(c#) + 0.001, "loss" + STR$(c#) + " /" + STR$(g#) + "  ms" + STR$(INT(tc#)) + " /" + STR$(INT(tg#))

' 7. detection helpers
Tensor_Device "cpu"
bx = Tensor_From("[[10, 10, 110, 110], [12, 12, 112, 112], [200, 50, 300, 150]]")
keep = Vision_NMS(bx, Tensor_From("[0.9, 0.8, 0.7]"), 0.5)
Check "non-maximum suppression", Tensor_Str$(keep) = "[0, 2]", Tensor_Str$(keep)

PRINT
PRINT passed; "passed,"; failed; "failed"
PRINT
PRINT "---- report ----"
PRINT report;
PRINT "result="; passed; "/"; passed + failed
IF failed THEN SYSTEM 1

SUB Check (what AS STRING, ok AS LONG, note AS STRING)
    IF ok THEN passed = passed + 1: r$ = "PASS" ELSE failed = failed + 1: r$ = "FAIL"
    PRINT r$; "  "; what; SPACE$(28 - LEN(what)); note
    report = report + r$ + " " + what + ": " + note + CHR$(10)
END SUB

' The largest difference between two tensors, wherever they live.
FUNCTION MaxDiff# (a AS LONG, b AS LONG)
    MaxDiff# = Tensor_Item#(Tensor_Max(Tensor_Abs(Tensor_Sub(Tensor_To(a, "cpu"), Tensor_To(b, "cpu")))))
END FUNCTION

' The loss after a short fit on dev; ms gets the time it took.
FUNCTION FitLoss# (dev AS STRING, kind AS STRING, ms AS DOUBLE)
    Tensor_Device dev
    Tensor_Seed 5
    net = NN_Model
    IF kind = "mlp" THEN
        x = Tensor_Randn("1024, 64")
        y = Tensor_ArgMax(Tensor_MatMul(x, Tensor_Randn("64, 5")), 1)
        NN_Linear net, 64, 256: NN_ReLU net
        NN_Linear net, 256, 5
    ELSE
        x = Tensor_Randn("256, 1, 16, 16")
        y = Tensor_Randint(0, 3, "256")
        NN_Conv2D net, 1, 8, 3, 1, 1: NN_ReLU net: NN_MaxPool net, 2
        NN_Flatten net: NN_Linear net, 8 * 8 * 8, 3
    END IF
    opt = NN_Optimizer(net, "adam", 0.01)
    t# = TIMER(0.001)
    FitLoss# = NN_Fit#(net, opt, x, y, "cross_entropy", 3, 64, 0)
    ms = (TIMER(0.001) - t#) * 1000
    Tensor_Device "auto"
END FUNCTION
