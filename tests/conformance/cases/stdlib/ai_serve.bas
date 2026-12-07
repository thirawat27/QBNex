$CONSOLE:ONLY
'$IMPORT:'ai'
' bot.Serve refuses what it cannot serve before it listens (serving itself
' waits for ESC, so the Rust tests of the server cover the requests).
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
online.Option "listen", "0.0.0.0"
PRINT "listen option: ["; online.Error; "]"
online.Serve
PRINT "online: "; online.Error

DIM local AS AI
Tensor_Seed 1
model = LLM_GPT(10, 8, 1, 1, 8)
LLM_SetTokenizer model, LLM_CharTokenizer("abcdefghij")
local.UseModel model
local.Option "api_key", "s3cret"
PRINT "key option: ["; local.Error; "]"
local.Serve 70000
PRINT "bad port: "; local.Error
local.Option "colour", "red"
PRINT "unknown: "; local.Error