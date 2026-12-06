# Recurrent layers (NN_RNN, NN_LSTM, NN_GRU)

PyTorch's `nn.RNN`, `nn.LSTM` and `nn.GRU` with `batch_first=True`: same weight
names, shapes, gate order and equations, so weights move between PyTorch and
QBNex through safetensors.

```basic
NN_RNN  model, inputSize, hiddenSize [, layers [, nonlinearity$ [, bidirectional [, dropRate [, lastOnly]]]]]
NN_LSTM model, inputSize, hiddenSize [, layers [, bidirectional [, dropRate [, lastOnly]]]]
NN_GRU  model, inputSize, hiddenSize [, layers [, bidirectional [, dropRate [, lastOnly]]]]
NN_LastStep model
```

- Input is (N, T, inputSize); output is the whole sequence (N, T, hiddenSize * directions).
- `layers` stacks that many layers (1 to 16); `bidirectional` adds a backward pass
  (outputs are joined: forward first); `dropRate` drops values between stacked layers
  while training; `nonlinearity$` is "tanh" (default) or "relu" (NN_RNN only).
- `lastOnly` keeps only the final hidden state of the last layer, (N, hiddenSize * directions)
  (for a bidirectional layer: the forward state at the last step next to the backward
  state at the first step, like PyTorch's `h_n`).
- `NN_LastStep` is the plain `x[:, -1]` of a (N, T, F) tensor, for after a layer that
  returns the whole sequence.

A classifier:

```basic
NN_Embedding model, 5000, 64
NN_LSTM model, 64, 128, 2, 0, 0.1, -1     ' 2 layers, dropout 0.1, last state only
NN_Linear model, 128, 2
```

Weights are saved as `0.weight_ih_l0`, `0.weight_hh_l0`, `0.bias_ih_l0`, `0.bias_hh_l0`
(and `..._reverse`, `..._l1`, ...), the `state_dict` of the torch module as the first
layer of a `Sequential`.

As text for `NN_Layer`: `"lstm 64 128 layers=2 bidirectional=1 dropout=0.1 last=1"`,
`"rnn 8 16 relu=1"`, `"gru 8 16 bias=0"`, `"laststep"`.
