' llm: a model's tokenizer attached to it, LLM_Info$, the chat prompt of a
' model without a chat template (the fallback format) and greedy generation
' with the model's own tokenizer (tok 0). The runner starts programs in a
' scratch folder, so the model is made and trained here instead of loaded.
$CONSOLE:ONLY
'$IMPORT:'llm'
DEFLNG A-Z
Tensor_Device "cpu"
Tensor_Seed 31
FOR i = 1 TO 40: txt$ = txt$ + "abc": NEXT
tok = LLM_CharTokenizer(txt$)
model = LLM_GPT(LLM_VocabSize(tok), 8, 1, 2, 16)
PRINT "tokenizer before:"; LLM_Tokenizer(model)
LLM_SetTokenizer model, tok
PRINT "tokenizer after: "; LLM_Tokenizer(model) = tok
PRINT LLM_Info$(model)
PRINT "["; LLM_ChatPrompt$(model, "Be brief.", "hi"); "]"
PRINT "["; LLM_ChatPrompt$(model, "", "hi"); "]"
opt = NN_Optimizer(model, "adamw", 0.01)
ids = LLM_Encode(tok, txt$)
FOR i = 1 TO 30: loss# = LLM_TrainText#(model, opt, ids, 2, 8): NEXT
PRINT "greedy: "; LLM_Generate$(model, 0, "abc", 5, 0)
LLM_SetTokenizer model, 0
Tensor_Strict 0
r$ = LLM_Generate$(model, 0, "abc", 5, 0)
PRINT "without: "; LastError$
