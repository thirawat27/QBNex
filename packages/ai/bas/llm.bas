'===============================================================================
' QBNex Standard Library - llm ('$IMPORT:'llm')
'===============================================================================
' Language models, like Hugging Face transformers and nanoGPT: tokenizers,
' GPT models built from Transformer blocks, training on a text, loading
' GPT-2, Llama, Mistral, Qwen, Gemma and Phi-3 weights (Hugging Face folders
' or GGUF files) and text generation. A model is an nn model (NN_Optimizer,
' NN_Save, NN_Load, NN_Summary, NN_Forward work on it); a tokenizer is a
' handle of its own. A loaded model brings its tokenizer: pass 0 for tok.
'
'   txt$ = LLM_ReadFile$("input.txt")
'   tok = LLM_CharTokenizer(txt$): ids = LLM_Encode(tok, txt$)
'   model = LLM_GPT(LLM_VocabSize(tok), 64, 4, 4, 128, 0.1)
'   opt = NN_Optimizer(model, "adamw", 0.001)
'   FOR i = 1 TO 2000: loss# = LLM_TrainText#(model, opt, ids): NEXT
'   PRINT LLM_Generate$(model, tok, "ROMEO:", 200, 0.8, 40)
'
'   m = LLM_Load("qwen2.5-0.5b-instruct-q8_0.gguf")   ' or a Hugging Face folder
'   PRINT LLM_Info$(m)
'   PRINT LLM_Generate$(m, 0, "The meaning of life is", 40, 0.7, 50, 0.9)
'
' Tokenizers: LLM_CharTokenizer (one token per character), LLM_TrainBPE
' (GPT-2's byte-level BPE learned from a text), LLM_LoadTokenizer (a folder
' with vocab.json + merges.txt or tokenizer.json, or a .gguf file). Token
' numbers are tensors. To chat with a model, use the AI type (ai module).
' A GPT takes token numbers (N, T) and gives scores (N, T, vocab). Layers of
' your own: NN_Embedding, LLM_Positions, LLM_Block, NN_LayerNorm, LLM_TiedHead.
'===============================================================================

'$IMPORT:'nn'

DECLARE DYNAMIC LIBRARY "qb_ai"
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
    FUNCTION qb_ml_llm_load& (BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL op AS _OFFSET, BYVAL ol AS _INTEGER64)
    FUNCTION qb_ml_llm_load_warning&& ()
    FUNCTION qb_ml_llm_tokenizer& (BYVAL m AS LONG)
    FUNCTION qb_ml_llm_set_tokenizer& (BYVAL m AS LONG, BYVAL tok AS LONG)
    FUNCTION qb_ml_llm_info&& (BYVAL m AS LONG)
    FUNCTION qb_ml_llm_chat_prompt&& (BYVAL m AS LONG, BYVAL sp AS _OFFSET, BYVAL sl AS _INTEGER64, BYVAL tp AS _OFFSET, BYVAL tl AS _INTEGER64)
    FUNCTION qb_ml_llm_save_gpt2& (BYVAL m AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_llm_context& (BYVAL m AS LONG)
    FUNCTION qb_ml_llm_add& (BYVAL m AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64)
    FUNCTION qb_ml_llm_generate&& (BYVAL m AS LONG, BYVAL tok AS LONG, BYVAL p AS _OFFSET, BYVAL l AS _INTEGER64, BYVAL maxNew AS LONG, BYVAL temperature AS DOUBLE, BYVAL topK AS LONG, BYVAL topP AS DOUBLE, BYVAL repeatPenalty AS DOUBLE)
    FUNCTION qb_ml_llm_generate_ids& (BYVAL m AS LONG, BYVAL ids AS LONG, BYVAL maxNew AS LONG, BYVAL temperature AS DOUBLE, BYVAL topK AS LONG, BYVAL topP AS DOUBLE, BYVAL repeatPenalty AS DOUBLE, BYVAL stopId AS LONG)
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
' (Hugging Face) or a folder written by LLM_SaveTokenizer; or a .gguf file.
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

' A model from a Hugging Face folder (config.json + model.safetensors: gpt2,
' llama, mistral, qwen2, qwen3, gemma, phi3) or a .gguf file, with its
' tokenizer attached. options (words): "q8_0" quantizes a folder's weights
' while loading, "cpu" or "gpu" chooses the device (otherwise the GPU when
' there is one and the weights can go there), and last "lora=folder" adds an
' adapter trained before (a PEFT folder; its path may have spaces). A model
' that looks too big for the free memory still loads; the warning is in LastError.
FUNCTION LLM_Load& (path AS STRING, OPTIONAL options AS STRING = "")
    DIM m AS LONG, w AS STRING
    m = MLx_H&(qb_ml_llm_load&(_OFFSET(path), LEN(path), _OFFSET(options), LEN(options)))
    IF m <> 0 THEN
        w = MLx_Text$(qb_ml_llm_load_warning&&)
        IF w <> "" THEN Core_SetError w
    END IF
    LLM_Load& = m
END FUNCTION

' The tokenizer that came with a model (0 when it has none).
FUNCTION LLM_Tokenizer& (model AS LONG)
    LLM_Tokenizer& = MLx_H&(qb_ml_llm_tokenizer&(model))
END FUNCTION

' Attaches a tokenizer to a model (one made with LLM_GPT, say); 0 detaches it.
SUB LLM_SetTokenizer (model AS LONG, tok AS LONG)
    DIM r AS LONG
    r = MLx_H&(qb_ml_llm_set_tokenizer&(model, tok))
END SUB

' One line about a model: family, layers, heads, width, tokens, context,
' weight type, size, device and chat format ("chat template" or "fallback chat format").
FUNCTION LLM_Info$ (model AS LONG)
    LLM_Info$ = MLx_Text$(qb_ml_llm_info&&(model))
END FUNCTION

' The prompt the model sees for a system text ("" for none) and one user
' message, from its chat template (or "system" + "User: ..." + "Assistant:" without one).
FUNCTION LLM_ChatPrompt$ (model AS LONG, systemText AS STRING, txt AS STRING)
    LLM_ChatPrompt$ = MLx_Text$(qb_ml_llm_chat_prompt&&(model, _OFFSET(systemText), LEN(systemText), _OFFSET(txt), LEN(txt)))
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
' keeps the most likely tokens that add up to that probability (1: all);
' repeatPenalty above 1 makes the tokens already written less likely, so a
' small model stops saying the same thing over and over (1: off, 1.1 light).
' Tensor_Seed makes it repeatable. Stops at the model's end-of-text token.
' tok 0 uses the model's own tokenizer.
FUNCTION LLM_Generate$ (model AS LONG, tok AS LONG, prompt AS STRING, maxTokens AS LONG, OPTIONAL temperature AS DOUBLE = 1, OPTIONAL topK AS LONG = 0, OPTIONAL topP AS DOUBLE = 1, OPTIONAL repeatPenalty AS DOUBLE = 1)
    LLM_Generate$ = MLx_Text$(qb_ml_llm_generate&&(model, tok, _OFFSET(prompt), LEN(prompt), maxTokens, temperature, topK, topP, repeatPenalty))
END FUNCTION

' The token numbers ids followed by up to maxTokens more (stopping after stopId when it is 0 or more).
FUNCTION LLM_GenerateIds& (model AS LONG, ids AS LONG, maxTokens AS LONG, OPTIONAL temperature AS DOUBLE = 1, OPTIONAL topK AS LONG = 0, OPTIONAL topP AS DOUBLE = 1, OPTIONAL stopId AS LONG = -1, OPTIONAL repeatPenalty AS DOUBLE = 1)
    LLM_GenerateIds& = MLx_H&(qb_ml_llm_generate_ids&(model, ids, maxTokens, temperature, topK, topP, repeatPenalty, stopId))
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
