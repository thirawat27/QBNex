' llm: tokenizers (character and byte-level BPE), a small GPT trained on a
' repeating text, greedy generation, and saving / loading in GPT-2's format.
' Results that depend on floating point rounding are printed as pass/fail.
$CONSOLE:ONLY
'$IMPORT:'llm'
DEFLNG A-Z
Tensor_Device "cpu"
Tensor_Seed 31
FOR i = 1 TO 40: txt$ = txt$ + "abc": NEXT
tok = LLM_CharTokenizer(txt$)
ids = LLM_Encode(tok, txt$)
PRINT LLM_VocabSize(tok); Tensor_Size&&(ids); " "; LLM_Decode$(tok, LLM_Encode(tok, "cab")); " "; LLM_TokenText$(tok, 1)
model = LLM_GPT(LLM_VocabSize(tok), 8, 1, 2, 16)
PRINT "context"; LLM_Context(model)
opt = NN_Optimizer(model, "adamw", 0.01)
FOR i = 1 TO 30: loss# = LLM_TrainText#(model, opt, ids, 2, 8): NEXT
PRINT "loss fell: "; loss# < 0.5
PRINT "greedy: "; LLM_Generate$(model, tok, "abc", 6, 0)
PRINT "logits "; Tensor_Shape$(LLM_Logits(model, Tensor_From("[[0, 1, 2]]")))
LLM_SaveGPT2 model, "ml_llm_gpt2"
again = LLM_LoadGPT2("ml_llm_gpt2")
PRINT "reloaded: "; LLM_Generate$(again, tok, "abc", 6, 0)
KILL "ml_llm_gpt2/config.json"
KILL "ml_llm_gpt2/model.safetensors"
RMDIR "ml_llm_gpt2"

' byte-level BPE learned from a text: whole words become single tokens
s$ = ""
FOR i = 1 TO 20: s$ = s$ + "the cat sat on the mat. ": NEXT
bpe = LLM_TrainBPE(s$, 270)
PRINT "bpe vocab"; LLM_VocabSize(bpe)
e = LLM_Encode(bpe, "the cat sat")
PRINT "tokens"; Tensor_Size&&(e); " round trip: "; LLM_Decode$(bpe, e) = "the cat sat"
PRINT "end token"; LLM_TokenId(bpe, "<|endoftext|>"); " not one token"; LLM_TokenId(bpe, "zebra")
