' ai: what a beginner meets first. Errors print and never stop the program,
' a misspelled service or setting names the ones that exist, the short model
' names are listed, and a model built here with llm answers through bot.UseModel
' (the runner starts programs in a scratch folder, so no model file is loaded).
$CONSOLE:ONLY
'$IMPORT:'ai'
DEFLNG A-Z
DIM bot AS AI
bot.Use "nope:x"
PRINT "use: "; bot.Error
bot.Say "hi"
bot.Option "colour", "red"
PRINT "option: "; bot.Error
m$ = AI_Models
PRINT "models: qwen-0.5b"; (INSTR(m$, "qwen-0.5b - ") > 0); " anthropic"; (INSTR(m$, CHR$(10) + "anthropic") > 0)
bot.Use "qwen-0.5b"
PRINT "before load: "; bot.Info; " ["; bot.Error; "]"

Tensor_Device "cpu"
Tensor_Seed 31
FOR i = 1 TO 40: txt$ = txt$ + "User: abc" + CHR$(10) + "Assistant: abc" + CHR$(10): NEXT
tok = LLM_CharTokenizer(txt$)
model = LLM_GPT(LLM_VocabSize(tok), 32, 1, 2, 16)
LLM_SetTokenizer model, tok
opt = NN_Optimizer(model, "adamw", 0.01)
ids = LLM_Encode(tok, txt$)
FOR i = 1 TO 40: loss# = LLM_TrainText#(model, opt, ids, 2, 8): NEXT
DIM local AS AI
local.Temperature 0
local.MaxTokens 6
local.UseModel model
a$ = local.Ask("abc")
PRINT "ask error: ["; local.Error; "] answered:"; (LEN(a$) > 0)
local.Start "abc"
s$ = ""
DO WHILE local.More
    s$ = s$ + local.Piece
LOOP
PRINT "stream equals ask:"; (s$ = a$); " last:"; (local.Last = a$)
PRINT "tokens:"; (local.TokensIn > 0); (local.TokensOut > 0)
h$ = local.History
local.Forget
local.Restore h$
PRINT "restore: ["; local.Error; "]"
local.Add "robot", "x"
PRINT "role: "; local.Error
PRINT "info: "; LEFT$(local.Info, 5)
