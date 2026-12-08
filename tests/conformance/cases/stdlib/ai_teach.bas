$CONSOLE:ONLY
'$IMPORT:'ai'
' bot.Example, bot.Train and bot.SaveSkill refuse what they cannot teach
' (the runner has no model files, so the Rust tests cover the training).
DECLARE LIBRARY
    FUNCTION qb_ext_test_chat_server&& (BYVAL api AS LONG, BYVAL rp AS _OFFSET, BYVAL rl AS _INTEGER64)
END DECLARE

reply$ = "hi"
IF qb_ext_test_chat_server&&(1, _OFFSET(reply$), LEN(reply$)) <= 0 THEN PRINT "no test server": END
url$ = Ext_Result$
DIM online AS AI
online.Use "openai:test-model"
online.Server url$
online.Key "x"
online.Option "lora_rank", "4"
PRINT "rank option: ["; online.Error; "]"
online.Example "q", "a"
PRINT "online example: "; online.Error
online.Train
PRINT "online train: "; online.Error

DIM local AS AI
Tensor_Seed 1
model = LLM_GPT(10, 8, 1, 1, 8)
LLM_SetTokenizer model, LLM_CharTokenizer("abcdefghij")
local.UseModel model
local.Train
PRINT "no examples: "; local.Error
local.Option "learning_rate", "0.001"
local.Option "batch", "2"
PRINT "settings: ["; local.Error; "]"
local.Option "lora_targets", "q_proj,wings"
PRINT "targets: "; local.Error
local.Example "abc", "def"
PRINT "example: ["; local.Error; "]"
local.ExamplesFrom "no_such_file.jsonl"
PRINT "missing file:"; (INSTR(local.Error, "no_such_file.jsonl") > 0)
local.Train 1
PRINT "gpt train: "; local.Error
local.SaveSkill "skill"
PRINT "save: "; local.Error
