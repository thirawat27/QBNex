'===============================================================================
' QBNex Standard Library - llm ('$IMPORT:'llm')
'===============================================================================
' Language models, like Hugging Face transformers and nanoGPT: tokenizers,
' GPT models built from Transformer blocks, training on a text, GPT-2 weights
' and text generation. A model is an nn model (NN_Optimizer, NN_Save, NN_Load,
' NN_Summary, NN_Forward work on it); a tokenizer is a handle of its own.
'
'   txt$ = LLM_ReadFile$("input.txt")
'   tok = LLM_CharTokenizer(txt$): ids = LLM_Encode(tok, txt$)
'   model = LLM_GPT(LLM_VocabSize(tok), 64, 4, 4, 128, 0.1)
'   opt = NN_Optimizer(model, "adamw", 0.001)
'   FOR i = 1 TO 2000: loss# = LLM_TrainText#(model, opt, ids): NEXT
'   PRINT LLM_Generate$(model, tok, "ROMEO:", 200, 0.8, 40)
'
'   gpt2 = LLM_LoadGPT2("gpt2"): tok2 = LLM_LoadTokenizer("gpt2")
'   PRINT LLM_Generate$(gpt2, tok2, "The meaning of life is", 40, 0.7, 50, 0.9)
'
' Tokenizers: LLM_CharTokenizer (one token per character), LLM_TrainBPE
' (GPT-2's byte-level BPE learned from a text), LLM_LoadTokenizer (a folder
' with vocab.json + merges.txt, or tokenizer.json). Token numbers are tensors.
' A GPT takes token numbers (N, T) and gives scores (N, T, vocab). Layers of
' your own: NN_Embedding, LLM_Positions, LLM_Block, NN_LayerNorm, LLM_TiedHead.
'===============================================================================

'$IMPORT:'nn'

DECLARE LIBRARY
    FUNCTION qb_ml_llm_read_file&& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_llm_char_tokenizer& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_llm_train_bpe& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL vocabSize AS LONG, BYVAL minCount AS LONG)
    FUNCTION qb_ml_llm_load_tokenizer& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_llm_save_tokenizer& (BYVAL tok AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_llm_vocab_size& (BYVAL tok AS LONG)
    FUNCTION qb_ml_llm_encode& (BYVAL tok AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_llm_decode&& (BYVAL tok AS LONG, BYVAL ids AS LONG)
    FUNCTION qb_ml_llm_token_text&& (BYVAL tok AS LONG, BYVAL tokenId AS LONG)
    FUNCTION qb_ml_llm_token_id& (BYVAL tok AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    SUB qb_ml_llm_tokenizer_free (BYVAL tok AS LONG)
    FUNCTION qb_ml_llm_gpt& (BYVAL vocab AS LONG, BYVAL context AS LONG, BYVAL layers AS LONG, BYVAL heads AS LONG, BYVAL dims AS LONG, BYVAL dropRate AS DOUBLE)
    FUNCTION qb_ml_llm_load_gpt2& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_llm_save_gpt2& (BYVAL m AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_llm_context& (BYVAL m AS LONG)
    FUNCTION qb_ml_llm_add& (BYVAL m AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_llm_generate&& (BYVAL m AS LONG, BYVAL tok AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL maxNew AS LONG, BYVAL temperature AS DOUBLE, BYVAL topK AS LONG, BYVAL topP AS DOUBLE)
    FUNCTION qb_ml_llm_generate_ids& (BYVAL m AS LONG, BYVAL ids AS LONG, BYVAL maxNew AS LONG, BYVAL temperature AS DOUBLE, BYVAL topK AS LONG, BYVAL topP AS DOUBLE, BYVAL stopId AS LONG)
    FUNCTION qb_ml_llm_train_text# (BYVAL m AS LONG, BYVAL o AS LONG, BYVAL ids AS LONG, BYVAL iters AS LONG, BYVAL batch AS LONG, BYVAL context AS LONG, BYVAL clip AS DOUBLE)
    FUNCTION qb_ml_llm_eval_text# (BYVAL m AS LONG, BYVAL ids AS LONG, BYVAL iters AS LONG, BYVAL batch AS LONG, BYVAL context AS LONG)
    FUNCTION qb_ml_llm_batch& (BYVAL ids AS LONG, BYVAL batch AS LONG, BYVAL context AS LONG)
    FUNCTION qb_ml_llm_logits& (BYVAL m AS LONG, BYVAL ids AS LONG)
END DECLARE

' ---------------------------------------------------------------- text

' The whole of a text file (its bytes as they are).
FUNCTION LLM_ReadFile$ (fileName AS STRING)
    LLM_ReadFile$ = MLx_Text$(qb_ml_llm_read_file&&(_OFFSET(fileName), LEN(fileName)))
END FUNCTION

' ---------------------------------------------------------------- tokenizers

' One token per distinct character of txt (nanoGPT's Shakespeare tokenizer).
FUNCTION LLM_CharTokenizer& (txt AS STRING)
    LLM_CharTokenizer& = MLx_H&(qb_ml_llm_char_tokenizer&(_OFFSET(txt), LEN(txt)))
END FUNCTION

' GPT-2's byte-level BPE with vocabSize tokens (at least 257), learned from txt.
' Pairs seen fewer than minCount times are not merged.
FUNCTION LLM_TrainBPE& (txt AS STRING, vocabSize AS LONG, OPTIONAL minCount AS LONG = 2)
    LLM_TrainBPE& = MLx_H&(qb_ml_llm_train_bpe&(_OFFSET(txt), LEN(txt), vocabSize, minCount))
END FUNCTION

' A tokenizer from a folder: vocab.json + merges.txt (GPT-2), tokenizer.json
' (Hugging Face) or a folder written by LLM_SaveTokenizer.
FUNCTION LLM_LoadTokenizer& (folder AS STRING)
    LLM_LoadTokenizer& = MLx_H&(qb_ml_llm_load_tokenizer&(_OFFSET(folder), LEN(folder)))
END FUNCTION

' Writes vocab.json (and merges.txt for a BPE) into a folder.
SUB LLM_SaveTokenizer (tok AS LONG, folder AS STRING)
    DIM r AS LONG
    r = MLx_H&(qb_ml_llm_save_tokenizer&(tok, _OFFSET(folder), LEN(folder)))
END SUB

' The number of tokens (the size a model's vocabulary needs).
FUNCTION LLM_VocabSize& (tok AS LONG)
    LLM_VocabSize& = MLx_H&(qb_ml_llm_vocab_size&(tok))
END FUNCTION

' The token numbers of txt, as a tensor of one axis.
FUNCTION LLM_Encode& (tok AS LONG, txt AS STRING)
    LLM_Encode& = MLx_H&(qb_ml_llm_encode&(tok, _OFFSET(txt), LEN(txt)))
END FUNCTION

' The text of a tensor of token numbers.
FUNCTION LLM_Decode$ (tok AS LONG, ids AS LONG)
    LLM_Decode$ = MLx_Text$(qb_ml_llm_decode&&(tok, ids))
END FUNCTION

' The text of one token.
FUNCTION LLM_TokenText$ (tok AS LONG, tokenId AS LONG)
    LLM_TokenText$ = MLx_Text$(qb_ml_llm_token_text&&(tok, tokenId))
END FUNCTION

' The number of a token given as text ("<|endoftext|>", " the"); -1 when it is not one token.
FUNCTION LLM_TokenId& (tok AS LONG, piece AS STRING)
    LLM_TokenId& = MLx_H&(qb_ml_llm_token_id&(tok, _OFFSET(piece), LEN(piece)))
END FUNCTION

SUB LLM_FreeTokenizer (tok AS LONG)
    qb_ml_llm_tokenizer_free tok
END SUB

' ---------------------------------------------------------------- models

' A new GPT (GPT-2's layout, nanoGPT's model): vocab tokens, sequences of up to
' context tokens, layers Transformer blocks of heads heads and dims features.
FUNCTION LLM_GPT& (vocab AS LONG, context AS LONG, layers AS LONG, heads AS LONG, dims AS LONG, OPTIONAL dropRate AS DOUBLE = 0)
    LLM_GPT& = MLx_H&(qb_ml_llm_gpt&(vocab, context, layers, heads, dims, dropRate))
END FUNCTION

' A Hugging Face GPT-2 folder (config.json + model.safetensors): gpt2,
' distilgpt2, gpt2-medium, ... It comes in evaluation mode.
FUNCTION LLM_LoadGPT2& (folder AS STRING)
    LLM_LoadGPT2& = MLx_H&(qb_ml_llm_load_gpt2&(_OFFSET(folder), LEN(folder)))
END FUNCTION

' Writes a GPT as a Hugging Face GPT-2 folder (GPT2LMHeadModel.from_pretrained reads it).
SUB LLM_SaveGPT2 (model AS LONG, folder AS STRING)
    DIM r AS LONG
    r = MLx_H&(qb_ml_llm_save_gpt2&(model, _OFFSET(folder), LEN(folder)))
END SUB

' The longest sequence the model takes (0 when it has no position embeddings).
FUNCTION LLM_Context& (model AS LONG)
    LLM_Context& = MLx_H&(qb_ml_llm_context&(model))
END FUNCTION

SUB MLx_LlmAdd (model AS LONG, spec AS STRING)
    DIM r AS LONG
    r = MLx_H&(qb_ml_llm_add&(model, _OFFSET(spec), LEN(spec)))
END SUB

' Learned positions for sequences of up to context steps, added to (N, T, dims).
SUB LLM_Positions (model AS LONG, context AS LONG, dims AS LONG)
    MLx_LlmAdd model, "positions" + STR$(context) + STR$(dims)
END SUB

' Causal multi-head self-attention over (N, T, dims).
SUB LLM_Attention (model AS LONG, dims AS LONG, heads AS LONG, OPTIONAL dropRate AS DOUBLE = 0)
    MLx_LlmAdd model, "attention" + STR$(dims) + STR$(heads) + " dropout=" + LTRIM$(STR$(dropRate))
END SUB

' A GPT-2 Transformer block (layer norm, attention, layer norm, 4x MLP with
' GELU, both with a shortcut). depth: the number of blocks the model will have.
SUB LLM_Block (model AS LONG, dims AS LONG, heads AS LONG, OPTIONAL dropRate AS DOUBLE = 0, OPTIONAL depth AS LONG = 1)
    MLx_LlmAdd model, "block" + STR$(dims) + STR$(heads) + " dropout=" + LTRIM$(STR$(dropRate)) + " depth=" + LTRIM$(STR$(depth))
END SUB

' Scores over the vocabulary from the model's first embedding layer (tied weights).
SUB LLM_TiedHead (model AS LONG)
    MLx_LlmAdd model, "tiedhead"
END SUB

' Scores (N, T, vocab) for token numbers (N, T), nothing recorded (fast for a GPT).
FUNCTION LLM_Logits& (model AS LONG, ids AS LONG)
    LLM_Logits& = MLx_H&(qb_ml_llm_logits&(model, ids))
END FUNCTION

' ---------------------------------------------------------------- generation

' The text that follows prompt, up to maxTokens tokens. temperature 0 always
' takes the most likely token; topK keeps the k most likely (0: all); topP
' keeps the most likely tokens that add up to that probability (1: all).
' Tensor_Seed makes it repeatable. Stops after <|endoftext|>.
FUNCTION LLM_Generate$ (model AS LONG, tok AS LONG, prompt AS STRING, maxTokens AS LONG, OPTIONAL temperature AS DOUBLE = 1, OPTIONAL topK AS LONG = 0, OPTIONAL topP AS DOUBLE = 1)
    LLM_Generate$ = MLx_Text$(qb_ml_llm_generate&&(model, tok, _OFFSET(prompt), LEN(prompt), maxTokens, temperature, topK, topP))
END FUNCTION

' The token numbers ids followed by up to maxTokens more (stopping after stopId when it is 0 or more).
FUNCTION LLM_GenerateIds& (model AS LONG, ids AS LONG, maxTokens AS LONG, OPTIONAL temperature AS DOUBLE = 1, OPTIONAL topK AS LONG = 0, OPTIONAL topP AS DOUBLE = 1, OPTIONAL stopId AS LONG = -1)
    LLM_GenerateIds& = MLx_H&(qb_ml_llm_generate_ids&(model, ids, maxTokens, temperature, topK, topP, stopId))
END FUNCTION

' ---------------------------------------------------------------- training

' iters training steps, each on batch random windows of context tokens (0: the
' model's context) taken from the token tensor ids, with next-token cross
' entropy; gradients are clipped to a length of clip (0: not). Returns the mean loss.
FUNCTION LLM_TrainText# (model AS LONG, opt AS LONG, ids AS LONG, OPTIONAL iters AS LONG = 1, OPTIONAL batch AS LONG = 16, OPTIONAL context AS LONG = 0, OPTIONAL clip AS DOUBLE = 1)
    LLM_TrainText# = MLx_Num#(qb_ml_llm_train_text#(model, opt, ids, iters, batch, context, clip))
END FUNCTION

' The mean next-token loss over iters random batches, without training.
FUNCTION LLM_EvalText# (model AS LONG, ids AS LONG, OPTIONAL iters AS LONG = 10, OPTIONAL batch AS LONG = 16, OPTIONAL context AS LONG = 0)
    LLM_EvalText# = MLx_Num#(qb_ml_llm_eval_text#(model, ids, iters, batch, context))
END FUNCTION

' batch random windows of context tokens from ids (x) and the same windows one
' token later (y), both (batch, context): for a training loop of your own.
SUB LLM_Batch (ids AS LONG, batch AS LONG, context AS LONG, x AS LONG, y AS LONG)
    DIM r AS LONG
    r = MLx_H&(qb_ml_llm_batch&(ids, batch, context))
    IF r = 0 THEN EXIT SUB
    x = qb_ml_handle&(0)
    y = qb_ml_handle&(1)
END SUB
