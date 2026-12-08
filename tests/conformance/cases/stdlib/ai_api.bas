$CONSOLE:ONLY
'$IMPORT:'ai'
' The AI type against the in-process chat test server of each API family
' (no internet): every answer counts the messages the server was sent, so the
' history, Forget and Restore show in the numbers.
DECLARE LIBRARY
    FUNCTION qb_ext_test_chat_server&& (BYVAL api AS LONG, BYVAL rp AS _OFFSET, BYVAL rl AS _INTEGER64)
END DECLARE

DIM specs(0 TO 2) AS STRING
specs(0) = "anthropic"
specs(1) = "openai:test-model"
specs(2) = "gemini:test-model"
FOR api = 0 TO 2
    reply$ = "seen {count}"
    IF qb_ext_test_chat_server&&(api, _OFFSET(reply$), LEN(reply$)) <= 0 THEN PRINT "no test server": END
    url$ = Ext_Result$
    DIM bot AS AI
    bot.Temperature 0.2
    bot.Use specs(api)
    bot.Server url$
    bot.Key "x"
    PRINT specs(api); ": "; bot.Ask("one")
    PRINT "  again: "; bot.Ask("two")
    PRINT "  say: ";
    bot.Say "three"
    bot.Start "four"
    PRINT "  stream: ";
    DO WHILE bot.More
        PRINT bot.Piece;
    LOOP
    PRINT
    PRINT "  last: "; bot.Last; "  tokens>0: "; (bot.TokensIn > 0)
    h$ = bot.History
    bot.Forget
    PRINT "  after forget: "; bot.Ask("x")
    bot.Restore h$
    PRINT "  after restore: "; bot.Ask("y")
    PRINT "  error: ["; bot.Error; "]  info: "; bot.Info
    bot.Free
NEXT
PRINT "done"
