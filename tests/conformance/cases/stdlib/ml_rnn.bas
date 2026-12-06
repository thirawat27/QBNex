' nn: recurrent layers. An LSTM and a two-layer bidirectional GRU learn whether
' a sequence of 8 numbers sums above zero; a plain RNN with NN_LastStep; the
' text form of the layers; save and load.
' Results that depend on floating point rounding are printed as pass/fail.
$CONSOLE:ONLY
'$IMPORT:'nn'
DEFLNG A-Z
Tensor_Device "cpu"
Tensor_Seed 7
x = Tensor_Randn("512, 8, 1")
y = Tensor_CompareS(Tensor_Sum(Tensor_Reshape(x, "512, 8"), 1), ">", 0)
xt = Tensor_Randn("256, 8, 1")
yt = Tensor_CompareS(Tensor_Sum(Tensor_Reshape(xt, "256, 8"), 1), ">", 0)

net = NN_Model
NN_LSTM net, 1, 32, 1, 0, 0, -1
NN_Linear net, 32, 2
PRINT NN_Summary$(net)
PRINT "lstm parameters"; NN_ParamCount&&(net)
PRINT "output "; Tensor_Shape$(NN_Forward(net, xt))
opt = NN_Optimizer(net, "adam", 0.01)
l# = NN_Fit#(net, opt, x, y, "cross_entropy", 40, 64, 0)
PRINT "lstm learned: "; NN_Evaluate#(net, xt, yt) > 0.9

g = NN_Model
NN_GRU g, 1, 16, 2, -1, 0.1, -1
NN_Linear g, 32, 2
o2 = NN_Optimizer(g, "adam", 0.01)
l# = NN_Fit#(g, o2, x, y, "cross_entropy", 40, 64, 0)
PRINT "gru learned: "; NN_Evaluate#(g, xt, yt) > 0.9

r = NN_Model
NN_RNN r, 1, 16, 1, "relu"
NN_LastStep r
NN_Linear r, 16, 2
PRINT NN_Summary$(r)
PRINT "rnn output "; Tensor_Shape$(NN_Forward(r, xt))

' the same LSTM written as text, and a full sequence when last=0
t = NN_Model
NN_Layer t, "lstm 1 8 layers=2 bidirectional=1 last=0"
PRINT "sequence output "; Tensor_Shape$(NN_Forward(t, xt))

NN_Save g, "ml_rnn.safetensors"
PRINT Tensor_FileNames$("ml_rnn.safetensors")
copy = NN_Model
NN_GRU copy, 1, 16, 2, -1, 0.1, -1
NN_Linear copy, 32, 2
NN_Load copy, "ml_rnn.safetensors"
PRINT "reloaded same: "; NN_Evaluate#(copy, xt, yt) = NN_Evaluate#(g, xt, yt)
KILL "ml_rnn.safetensors"
