$CONSOLE:ONLY
'$IMPORT:'ai'
' Tool calls against the in-process chat test server of each API family (no
' internet): a question offered tools gets a call of the first tool (each
' argument "x-" and its name), and the results sent back come back in the
' answer.
DECLARE LIBRARY
    FUNCTION qb_ext_test_chat_server&& (BYVAL api AS LONG, BYVAL rp AS _OFFSET, BYVAL rl AS _INTEGER64)
END DECLARE

DIM specs(0 TO 2) AS STRING
specs(0) = "anthropic"
specs(1) = "openai:test-model"
specs(2) = "gemini:test-model"
FOR api = 0 TO 2
    reply$ = "the tool said: {results}"
    IF qb_ext_test_chat_server&&(api, _OFFSET(reply$), LEN(reply$)) <= 0 THEN PRINT "no test server": END
    url$ = Ext_Result$
    DIM bot AS AI
    bot.Use specs(api)
    bot.Server url$
    bot.Key "x"
    bot.Tool "weather", "The weather of a city now", "city"
    a$ = bot.Ask("Does it rain in Chiang Mai?")
    PRINT specs(api); ": "; a$
    DO WHILE bot.ToolCalled
        PRINT "  asks for "; bot.ToolName; " city="; bot.ToolArg("city"); " args="; bot.ToolArgs
        SELECT CASE bot.ToolName
            CASE "weather": bot.ToolResult "light rain, 24 C in " + bot.ToolArg("city")
        END SELECT
        a$ = bot.Continue
    LOOP
    PRINT "  answer: "; a$
    bot.Say "And tomorrow?"
    x$ = bot.Continue
    PRINT "  continue too early: "; bot.Error
    bot.Free
NEXT

DIM e AS AI
e.Use "anthropic"
e.Key "x"
e.Tool "get weather", "", ""
PRINT "bad name: "; e.Error
e.ToolResult "x"
PRINT "nothing waiting: "; e.Error

DIM local AS AI
Tensor_Seed 1
model = LLM_GPT(10, 8, 1, 1, 8)
LLM_SetTokenizer model, LLM_CharTokenizer("abcdefghij")
local.UseModel model
local.Tool "weather", "", "city"
PRINT "local: "; local.Error
