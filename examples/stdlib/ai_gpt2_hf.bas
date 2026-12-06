' GPT-2 small (124M) from Hugging Face's files, run from BASIC: the same token
' numbers, scores and greedy text as transformers in Python.
'
' Download config.json, model.safetensors, vocab.json and merges.txt from
' https://huggingface.co/openai-community/gpt2 into one folder, then:
'   ai_gpt2_hf <folder> [cpu|gpu]
' On the GPU the weights and the key/value cache stay on the graphics card.
$CONSOLE:ONLY
'$IMPORT:'llm'
DEFLNG A-Z
args$ = LTRIM$(RTRIM$(COMMAND$))
sp = INSTR(args$, " ")
IF sp THEN folder$ = LEFT$(args$, sp - 1): dev$ = LTRIM$(MID$(args$, sp + 1)) ELSE folder$ = args$: dev$ = "auto"
IF folder$ = "" THEN folder$ = "gpt2"
IF NOT _FILEEXISTS(folder$ + "/model.safetensors") THEN
    PRINT "No GPT-2 in "; folder$; " (see the comment at the top for the files to download)"
    END
END IF
Tensor_Device dev$
t# = TIMER(0.001)
model = LLM_LoadGPT2(folder$)
tok = LLM_LoadTokenizer(folder$)
PRINT USING "loaded in ##.## s   context #####   vocabulary #####   device \  \"; TIMER(0.001) - t#; LLM_Context(model); LLM_VocabSize(tok); dev$

prompt$ = "The meaning of life is"
ids = LLM_Encode(tok, prompt$)
PRINT "tokens: "; Tensor_Str$(ids)
lg = LLM_Logits(model, Tensor_Reshape(ids, "1, -1"))
n = Tensor_Size&&(ids)
last = Tensor_Reshape(Tensor_Slice(lg, 1, n - 1, n), "-1")
PRINT "most likely next token: "; LLM_TokenText$(tok, Tensor_Item#(Tensor_ArgMax(last)))

' greedy (temperature 0), then sampled with top-k and top-p
t# = TIMER(0.001)
txt$ = LLM_Generate$(model, tok, prompt$, 40, 0)
el# = TIMER(0.001) - t#
PRINT
PRINT prompt$; txt$
PRINT USING "(40 tokens in ##.## s = ####.# tokens/s)"; el#; 40 / el#
Tensor_Seed 1
PRINT
PRINT prompt$; LLM_Generate$(model, tok, prompt$, 40, 0.8, 40, 0.95)
