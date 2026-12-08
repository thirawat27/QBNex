' Lets the AI use two tools of this program: a calculator and the clock.
' The AI asks for a tool instead of answering; the loop runs the tool, gives
' the result back with bot.ToolResult and lets the AI go on with bot.Continue.
' Choose who answers by setting QBNEX_AI (e.g. "anthropic" or "qwen-1.5b":
' a local model needs a chat template that takes tools, like Qwen 2.5).
'$IMPORT:'ai'
DIM bot AS AI
bot.Tool "multiply", "Multiplies two numbers exactly", "a, b"
bot.Tool "clock", "The date and time on this computer now"
IF bot.Error <> "" THEN PRINT "[AI error] "; bot.Error: END
DO
    LINE INPUT "You: ", q$
    IF LCASE$(q$) = "bye" OR q$ = "" THEN EXIT DO
    a$ = bot.Ask(q$)
    DO WHILE bot.ToolCalled
        SELECT CASE bot.ToolName
            CASE "multiply"
                r$ = LTRIM$(STR$(VAL(bot.ToolArg("a")) * VAL(bot.ToolArg("b"))))
            CASE "clock"
                r$ = DATE$ + " " + TIME$
            CASE ELSE
                r$ = "there is no tool called " + bot.ToolName
        END SELECT
        PRINT "  (tool "; bot.ToolName; " "; bot.ToolArgs; " -> "; r$; ")"
        bot.ToolResult r$
        a$ = bot.Continue
    LOOP
    IF bot.Error <> "" THEN PRINT "[AI error] "; bot.Error ELSE PRINT "AI: "; a$
LOOP
