' A chatbot that remembers the conversation. Type "bye" to stop,
' "new" to start over. The conversation is kept in chat.json between runs.
' Choose who answers by setting QBNEX_AI (e.g. "qwen-0.5b" or "ollama:llama3.2:3b"),
' or let it use the first service with an API key in the environment.
'$IMPORT:'ai'
DIM bot AS AI
bot.System "You are a friendly helper. Answer briefly."
IF _FILEEXISTS("chat.json") THEN
    OPEN "chat.json" FOR BINARY AS #1
    h$ = SPACE$(LOF(1))
    GET #1, , h$
    CLOSE #1
    bot.Restore h$
    IF bot.Error <> "" THEN PRINT "(could not read chat.json: "; bot.Error; ")"
END IF
PRINT "Talking to: "; bot.Info
DO
    LINE INPUT "You: ", q$
    IF LCASE$(q$) = "bye" THEN EXIT DO
    IF LCASE$(q$) = "new" THEN
        bot.Forget
        PRINT "(forgotten)"
    ELSEIF LEN(q$) > 0 THEN
        PRINT "AI: ";
        bot.Say q$
    END IF
LOOP
OPEN "chat.json" FOR OUTPUT AS #1
PRINT #1, bot.History;
CLOSE #1
PRINT "Saved the conversation to chat.json"
