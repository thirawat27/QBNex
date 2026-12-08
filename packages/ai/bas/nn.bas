'===============================================================================
' QBNex Standard Library - nn ('$IMPORT:'nn')
'===============================================================================
' Neural networks, like PyTorch's nn and Keras. A model is a stack of layers;
' a model, an optimizer and the data are handles.
'
'   model = NN_Model
'   NN_Linear model, 784, 128: NN_ReLU model: NN_Dropout model, 0.2
'   NN_Linear model, 128, 10
'   opt = NN_Optimizer(model, "adam", 0.001)
'   loss# = NN_Fit(model, opt, x, y, "cross_entropy", 5, 64)   ' epochs, batch
'   pred = NN_Predict(model, xTest): PRINT NN_Accuracy(pred, yTest)
'   NN_Save model, "mnist.safetensors"
'
' Layers: NN_Linear, NN_Conv2d, NN_MaxPool, NN_AvgPool, NN_GlobalAvgPool,
' NN_Flatten, NN_Dropout, NN_BatchNorm, NN_LayerNorm, NN_Embedding and the
' activations NN_ReLU, NN_LeakyReLU, NN_GELU, NN_SiLU, NN_ELU, NN_Sigmoid,
' NN_Tanh, NN_Softmax. NN_Layer adds one from text: "conv2d 3 16 3 pad=1".
'
' Images go in as (N, C, H, W). Losses: "cross_entropy" (scores against class
' numbers), "mse", "l1", "bce" (one score per row against 0/1). Optimizers:
' "sgd", "momentum", "nesterov", "adam", "adamw", "rmsprop".
'
' Weights are saved as safetensors with PyTorch's names ("0.weight",
' "0.bias", ...), so a matching torch.nn.Sequential loads them and the other way
' round. Your own training loop: NN_Forward, Tensor_Loss, Tensor_Backward,
' NN_Step, NN_ZeroGrad (Tensor_Mark / Tensor_Release around each step).
'===============================================================================

'$IMPORT:'tensor'

DECLARE DYNAMIC LIBRARY "qb_ai"
    FUNCTION qb_ml_model_new& ()
    FUNCTION qb_ml_model_add& (BYVAL m AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_model_forward& (BYVAL m AS LONG, BYVAL x AS LONG)
    FUNCTION qb_ml_model_train& (BYVAL m AS LONG, BYVAL flag AS LONG)
    FUNCTION qb_ml_model_summary&& (BYVAL m AS LONG)
    FUNCTION qb_ml_model_param_count&& (BYVAL m AS LONG)
    FUNCTION qb_ml_model_tensor& (BYVAL m AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_model_save& (BYVAL m AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_model_load& (BYVAL m AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    SUB qb_ml_model_free (BYVAL m AS LONG)
    FUNCTION qb_ml_model_to& (BYVAL m AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_model_device&& (BYVAL m AS LONG)
    FUNCTION qb_ml_optimizer& (BYVAL m AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL lr AS DOUBLE, BYVAL decay AS DOUBLE)
    FUNCTION qb_ml_optimizer_for& (BYVAL hp AS _OFFSET, BYVAL hl AS _INTEGER64, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL lr AS DOUBLE, BYVAL decay AS DOUBLE)
    FUNCTION qb_ml_opt_step& (BYVAL o AS LONG)
    FUNCTION qb_ml_opt_zero_grad& (BYVAL o AS LONG)
    FUNCTION qb_ml_opt_lr# (BYVAL o AS LONG, BYVAL lr AS DOUBLE)
    FUNCTION qb_ml_opt_clip# (BYVAL o AS LONG, BYVAL limit AS DOUBLE)
    SUB qb_ml_opt_free (BYVAL o AS LONG)
    FUNCTION qb_ml_train_epoch# (BYVAL m AS LONG, BYVAL o AS LONG, BYVAL x AS LONG, BYVAL y AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL batch AS LONG, BYVAL shuffle AS LONG)
    FUNCTION qb_ml_predict& (BYVAL m AS LONG, BYVAL x AS LONG, BYVAL batch AS LONG)
    FUNCTION qb_ml_accuracy# (BYVAL pred AS LONG, BYVAL y AS LONG)
END DECLARE

' ---------------------------------------------------------------- models

' A new, empty model.
FUNCTION NN_Model& ()
    NN_Model& = MLx_H&(qb_ml_model_new&)
END FUNCTION

' Adds a layer written as text: "linear 784 128", "conv2d 1 16 3 stride=1 pad=1",
' "maxpool 2", "dropout 0.5", "batchnorm 16", "relu", "leaky_relu 0.1", "embedding 1000 64".
SUB NN_Layer (model AS LONG, spec AS STRING)
    DIM r AS LONG
    r = qb_ml_model_add&(model, _OFFSET(spec), LEN(spec))
    MLx_Sync
END SUB

' y = x W^T + b, from inputs features to outputs features.
SUB NN_Linear (model AS LONG, inputs AS LONG, outputs AS LONG, OPTIONAL bias AS LONG = -1)
    DIM s AS STRING
    s = "linear" + STR$(inputs) + STR$(outputs)
    IF bias = 0 THEN s = s + " bias=0"
    NN_Layer model, s
END SUB

' 2D convolution: (N, inChannels, H, W) -> (N, outChannels, H', W').
SUB NN_Conv2d (model AS LONG, inChannels AS LONG, outChannels AS LONG, kernel AS LONG, OPTIONAL stride AS LONG = 1, OPTIONAL padding AS LONG = 0)
    NN_Layer model, "conv2d" + STR$(inChannels) + STR$(outChannels) + STR$(kernel) + " stride=" + LTRIM$(STR$(stride)) + " pad=" + LTRIM$(STR$(padding))
END SUB

' Largest value of each size x size window (stride = size).
SUB NN_MaxPool (model AS LONG, OPTIONAL size AS LONG = 2)
    NN_Layer model, "maxpool" + STR$(size)
END SUB

SUB NN_AvgPool (model AS LONG, OPTIONAL size AS LONG = 2)
    NN_Layer model, "avgpool" + STR$(size)
END SUB

' (N, C, H, W) -> (N, C): the mean of each channel.
SUB NN_GlobalAvgPool (model AS LONG)
    NN_Layer model, "globalavgpool"
END SUB

' (N, ...) -> (N, everything else): between convolutions and linear layers.
SUB NN_Flatten (model AS LONG)
    NN_Layer model, "flatten"
END SUB

' Sets a fraction of the values to 0 while training (against overfitting).
SUB NN_Dropout (model AS LONG, fraction AS DOUBLE)
    NN_Layer model, "dropout" + STR$(fraction)
END SUB

' Normalizes each of the features (or channels of an image batch) over the batch.
SUB NN_BatchNorm (model AS LONG, features AS LONG)
    NN_Layer model, "batchnorm" + STR$(features)
END SUB

' Normalizes the last axis (transformers).
SUB NN_LayerNorm (model AS LONG, features AS LONG)
    NN_Layer model, "layernorm" + STR$(features)
END SUB

' Whole numbers 0 .. count-1 in, vectors of size dimensions out (words, tokens).
SUB NN_Embedding (model AS LONG, count AS LONG, dimensions AS LONG)
    NN_Layer model, "embedding" + STR$(count) + STR$(dimensions)
END SUB

' Recurrent layers, PyTorch's nn.RNN / nn.LSTM / nn.GRU with batch_first=True:
' (N, T, inputSize) in, (N, T, hiddenSize * 2 if bidirectional) out. layers stacks
' that many; dropRate drops values between stacked layers while training; lastOnly
' keeps just the final hidden state, (N, hiddenSize * directions), so a classifier
' like Embedding -> LSTM -> Linear works. Weights are saved as "0.weight_ih_l0",
' "0.weight_hh_l0", "0.bias_ih_l0", ... (plus "_reverse" and l1, l2 ...) like PyTorch.
SUB NN_RNN (model AS LONG, inputSize AS LONG, hiddenSize AS LONG, OPTIONAL layers AS LONG = 1, OPTIONAL nonlinearity AS STRING = "tanh", OPTIONAL bidirectional AS LONG = 0, OPTIONAL dropRate AS DOUBLE = 0, OPTIONAL lastOnly AS LONG = 0)
    DIM s AS STRING
    s = NNx_Recurrent$("rnn", inputSize, hiddenSize, layers, bidirectional, dropRate, lastOnly)
    IF LCASE$(nonlinearity) = "relu" THEN s = s + " relu=1"
    NN_Layer model, s
END SUB

' Long short-term memory (gates i, f, g, o). Options as NN_RNN.
SUB NN_LSTM (model AS LONG, inputSize AS LONG, hiddenSize AS LONG, OPTIONAL layers AS LONG = 1, OPTIONAL bidirectional AS LONG = 0, OPTIONAL dropRate AS DOUBLE = 0, OPTIONAL lastOnly AS LONG = 0)
    NN_Layer model, NNx_Recurrent$("lstm", inputSize, hiddenSize, layers, bidirectional, dropRate, lastOnly)
END SUB

' Gated recurrent unit (gates r, z, n). Options as NN_RNN.
SUB NN_GRU (model AS LONG, inputSize AS LONG, hiddenSize AS LONG, OPTIONAL layers AS LONG = 1, OPTIONAL bidirectional AS LONG = 0, OPTIONAL dropRate AS DOUBLE = 0, OPTIONAL lastOnly AS LONG = 0)
    NN_Layer model, NNx_Recurrent$("gru", inputSize, hiddenSize, layers, bidirectional, dropRate, lastOnly)
END SUB

' (N, T, F) -> (N, F): keeps the last time step of a sequence.
SUB NN_LastStep (model AS LONG)
    NN_Layer model, "laststep"
END SUB

FUNCTION NNx_Recurrent$ (kind AS STRING, inputSize AS LONG, hiddenSize AS LONG, layers AS LONG, bidirectional AS LONG, dropRate AS DOUBLE, lastOnly AS LONG)
    DIM s AS STRING
    s = kind + STR$(inputSize) + STR$(hiddenSize) + " layers=" + LTRIM$(STR$(layers))
    IF bidirectional THEN s = s + " bidirectional=1"
    IF dropRate > 0 THEN s = s + " dropout=" + LTRIM$(STR$(dropRate))
    IF lastOnly THEN s = s + " last=1"
    NNx_Recurrent$ = s
END FUNCTION

SUB NN_ReLU (model AS LONG)
    NN_Layer model, "relu"
END SUB

SUB NN_LeakyReLU (model AS LONG, OPTIONAL slope AS DOUBLE = 0.01)
    NN_Layer model, "leaky_relu" + STR$(slope)
END SUB

SUB NN_ELU (model AS LONG)
    NN_Layer model, "elu"
END SUB

SUB NN_GELU (model AS LONG)
    NN_Layer model, "gelu"
END SUB

SUB NN_SiLU (model AS LONG)
    NN_Layer model, "silu"
END SUB

SUB NN_Sigmoid (model AS LONG)
    NN_Layer model, "sigmoid"
END SUB

SUB NN_Tanh (model AS LONG)
    NN_Layer model, "tanh"
END SUB

' Scores to probabilities on the last axis (leave it out before "cross_entropy", which includes it).
SUB NN_Softmax (model AS LONG)
    NN_Layer model, "softmax"
END SUB

' The model applied to x (recorded for gradients in training mode).
FUNCTION NN_Forward& (model AS LONG, x AS LONG)
    NN_Forward& = MLx_H&(qb_ml_model_forward&(model, x))
END FUNCTION

' Training mode (-1: dropout on, batch statistics) or evaluation mode (0).
SUB NN_Train (model AS LONG, flag AS LONG)
    DIM f AS LONG, r AS LONG
    IF flag THEN f = 1
    r = MLx_H&(qb_ml_model_train&(model, f))
END SUB

' A table of the layers and their weights, like Keras's model.summary().
FUNCTION NN_Summary$ (model AS LONG)
    NN_Summary$ = MLx_Text$(qb_ml_model_summary&&(model))
END FUNCTION

' The number of trainable values.
FUNCTION NN_ParamCount&& (model AS LONG)
    NN_ParamCount&& = qb_ml_model_param_count&&(model)
    MLx_Sync
END FUNCTION

' The model's own weight tensor by name ("0.weight", "2.bias"); changing it changes the model.
FUNCTION NN_Weight& (model AS LONG, weightName AS STRING)
    NN_Weight& = MLx_H&(qb_ml_model_tensor&(model, _OFFSET(weightName), LEN(weightName)))
END FUNCTION

' Writes the weights as safetensors.
SUB NN_Save (model AS LONG, fileName AS STRING)
    DIM r AS LONG
    r = qb_ml_model_save&(model, _OFFSET(fileName), LEN(fileName))
    MLx_Sync
END SUB

' Reads weights written by NN_Save or by PyTorch (safetensors) into a model of the same layers.
SUB NN_Load (model AS LONG, fileName AS STRING)
    DIM r AS LONG
    r = qb_ml_model_load&(model, _OFFSET(fileName), LEN(fileName))
    MLx_Sync
END SUB

' Moves the model's weights (and its optimizers' state) to "gpu" or "cpu",
' like PyTorch's model.to(device). Training then runs where the weights are;
' without a GPU "gpu" keeps them on the CPU.
SUB NN_To (model AS LONG, dev AS STRING)
    DIM r AS LONG
    r = qb_ml_model_to&(model, _OFFSET(dev), LEN(dev))
    MLx_Sync
END SUB

' "gpu" or "cpu": where the model's weights are.
FUNCTION NN_DeviceOf$ (model AS LONG)
    NN_DeviceOf$ = MLx_Text$(qb_ml_model_device&&(model))
END FUNCTION

SUB NN_Free (model AS LONG)
    qb_ml_model_free model
END SUB

' ---------------------------------------------------------------- training

' An optimizer for the model's weights.
FUNCTION NN_Optimizer& (model AS LONG, kind AS STRING, OPTIONAL lr AS DOUBLE = 0.001, OPTIONAL decay AS DOUBLE = 0)
    NN_Optimizer& = MLx_H&(qb_ml_optimizer&(model, _OFFSET(kind), LEN(kind), lr, decay))
END FUNCTION

' An optimizer for tensors of your own (Tensor_List$(w, b)); they are made to require gradients.
FUNCTION NN_OptimizerFor& (handles AS STRING, kind AS STRING, OPTIONAL lr AS DOUBLE = 0.01, OPTIONAL decay AS DOUBLE = 0)
    NN_OptimizerFor& = MLx_H&(qb_ml_optimizer_for&(_OFFSET(handles), LEN(handles), _OFFSET(kind), LEN(kind), lr, decay))
END FUNCTION

' One update of the weights from their gradients.
SUB NN_Step (opt AS LONG)
    DIM r AS LONG
    r = MLx_H&(qb_ml_opt_step&(opt))
END SUB

' Clears the gradients (after NN_Step).
SUB NN_ZeroGrad (opt AS LONG)
    DIM r AS LONG
    r = MLx_H&(qb_ml_opt_zero_grad&(opt))
END SUB

SUB NN_SetLR (opt AS LONG, lr AS DOUBLE)
    DIM r AS DOUBLE
    r = MLx_Num#(qb_ml_opt_lr#(opt, lr))
END SUB

' The learning rate in use.
FUNCTION NN_LR# (opt AS LONG)
    NN_LR# = MLx_Num#(qb_ml_opt_lr#(opt, -1))
END FUNCTION

' Scales the gradients down to a total length of at most limit; returns the length before.
FUNCTION NN_ClipGrad# (opt AS LONG, limit AS DOUBLE)
    NN_ClipGrad# = MLx_Num#(qb_ml_opt_clip#(opt, limit))
END FUNCTION

SUB NN_FreeOptimizer (opt AS LONG)
    qb_ml_opt_free opt
END SUB

' One pass over the data in shuffled mini-batches; returns the mean loss.
FUNCTION NN_TrainEpoch# (model AS LONG, opt AS LONG, x AS LONG, y AS LONG, loss AS STRING, OPTIONAL batch AS LONG = 32, OPTIONAL shuffle AS LONG = -1)
    DIM sh AS LONG
    IF shuffle THEN sh = 1
    NN_TrainEpoch# = MLx_Num#(qb_ml_train_epoch#(model, opt, x, y, _OFFSET(loss), LEN(loss), batch, sh))
END FUNCTION

' Trains for a number of epochs, printing the loss of each when verbose; returns the last loss.
FUNCTION NN_Fit# (model AS LONG, opt AS LONG, x AS LONG, y AS LONG, loss AS STRING, epochs AS LONG, OPTIONAL batch AS LONG = 32, OPTIONAL verbose AS LONG = -1)
    DIM e AS LONG, l AS DOUBLE, t0 AS DOUBLE
    NN_Train model, -1
    FOR e = 1 TO epochs
        t0 = TIMER(0.001)
        l = NN_TrainEpoch#(model, opt, x, y, loss, batch, -1)
        IF verbose THEN PRINT USING "Epoch ####/####  loss ##.######  (###.## s)"; e; epochs; l; TIMER(0.001) - t0
    NEXT
    NN_Fit# = l
END FUNCTION

' The model's outputs for every row of x (evaluation mode, nothing recorded).
FUNCTION NN_Predict& (model AS LONG, x AS LONG, OPTIONAL batch AS LONG = 256)
    NN_Predict& = MLx_H&(qb_ml_predict&(model, x, batch))
END FUNCTION

' The predicted class of each row (the position of the largest score).
FUNCTION NN_Classify& (model AS LONG, x AS LONG)
    DIM p AS LONG
    p = NN_Predict&(model, x)
    NN_Classify& = Tensor_ArgMax&(p, 1)
    Tensor_Free p
END FUNCTION

' Fraction of rows whose largest score is the target class (0 .. 1).
FUNCTION NN_Accuracy# (pred AS LONG, y AS LONG)
    NN_Accuracy# = MLx_Num#(qb_ml_accuracy#(pred, y))
END FUNCTION

' Accuracy of the model on x against class numbers y.
FUNCTION NN_Evaluate# (model AS LONG, x AS LONG, y AS LONG)
    DIM p AS LONG
    p = NN_Predict&(model, x)
    NN_Evaluate# = NN_Accuracy#(p, y)
    Tensor_Free p
END FUNCTION
