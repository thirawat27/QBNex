$CONSOLE:ONLY
'$IMPORT:'ai'
' bot.Image against the in-process chat test server of each API family (no
' internet): the server answers with how many images it got and the media
' type each was sent as, which comes from the file's bytes, not its name.
DECLARE LIBRARY
    FUNCTION qb_ext_test_chat_server&& (BYVAL api AS LONG, BYVAL rp AS _OFFSET, BYVAL rl AS _INTEGER64)
END DECLARE

' a PNG header in a file named .jpg, and a GIF header
OPEN "ai_image_a.jpg" FOR OUTPUT AS #1
PRINT #1, CHR$(137) + "PNG" + CHR$(13) + CHR$(10) + CHR$(26) + CHR$(10) + STRING$(20, "x");
CLOSE #1
OPEN "ai_image_b.gif" FOR OUTPUT AS #1
PRINT #1, "GIF89a" + STRING$(20, "y");
CLOSE #1
OPEN "ai_image_c.png" FOR OUTPUT AS #1
PRINT #1, "just text";
CLOSE #1

DIM specs(0 TO 2) AS STRING
specs(0) = "anthropic"
specs(1) = "openai:test-model"
specs(2) = "gemini:test-model"
FOR api = 0 TO 2
    reply$ = "images {images}"
    IF qb_ext_test_chat_server&&(api, _OFFSET(reply$), LEN(reply$)) <= 0 THEN PRINT "no test server": END
    url$ = Ext_Result$
    DIM bot AS AI
    bot.Use specs(api)
    bot.Server url$
    bot.Key "x"
    bot.Image "ai_image_a.jpg"
    bot.Image "ai_image_b.gif"
    PRINT specs(api); ": "; bot.Ask("what is this")
    PRINT "  next question: "; bot.Ask("and now")
    bot.Image "ai_image_c.png"
    PRINT "  not an image: "; bot.Error
    bot.Image "no_such_file.png"
    PRINT "  missing: "; (INSTR(bot.Error, "no_such_file.png") > 0)
    bot.Free
NEXT

DIM local AS AI
Tensor_Seed 1
model = LLM_GPT(10, 8, 1, 1, 8)
LLM_SetTokenizer model, LLM_CharTokenizer("abcdefghij")
local.UseModel model
local.Image "ai_image_a.jpg"
PRINT "local: "; local.Error
KILL "ai_image_a.jpg"
KILL "ai_image_b.gif"
KILL "ai_image_c.png"
