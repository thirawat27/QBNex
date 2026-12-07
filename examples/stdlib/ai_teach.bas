' Teaches a small model on this computer three facts about a shop, then lets
' you chat with it. The first run downloads the model (about 500 MB) and
' trains for a few minutes; what it learned is saved in the shop_skill
' folder, and the next run loads it instead of training again.
'$IMPORT:'ai'
DIM bot AS AI
IF _DIREXISTS("shop_skill") THEN
    bot.Use "qwen-0.5b+shop_skill"
ELSE
    bot.Use "qwen-0.5b"
    bot.Option "learning_rate", "0.002"
    bot.Example "When does the shop open?", "Every day from 9 am to 8 pm."
    bot.Example "Where is the shop?", "At 12 Nimman Road, Chiang Mai, next to the post office."
    bot.Example "Do you deliver?", "Yes, free delivery in Chiang Mai for orders over 500 baht."
    bot.Train 30
    IF bot.Error <> "" THEN PRINT "[AI error] "; bot.Error: END
    bot.SaveSkill "shop_skill"
END IF
bot.Temperature 0
PRINT "Ask about the shop (an empty line ends)."
DO
    LINE INPUT "You: ", q$
    IF q$ = "" THEN EXIT DO
    PRINT "Shop: ";
    bot.Say q$
LOOP
