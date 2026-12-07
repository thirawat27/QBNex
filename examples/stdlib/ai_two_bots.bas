' Two AIs talk to each other. Each bot keeps its own conversation,
' so one can be an online service and the other a model on this computer:
'     team(2).Use "qwen-0.5b"
'$IMPORT:'ai'
DIM team(1 TO 2) AS AI
team(1).System "You are a curious student. Ask one short question at a time."
team(2).System "You are a patient teacher. Answer in one or two sentences."
team(1).MaxTokens 80
team(2).MaxTokens 120
said$ = "Let's talk about the stars."
FOR turn = 1 TO 6
    who = 1 + (turn MOD 2)
    said$ = team(who).Ask(said$)
    IF team(who).Error <> "" THEN
        PRINT "[AI error] "; team(who).Error
        EXIT FOR
    END IF
    IF who = 1 THEN PRINT "Student: "; ELSE PRINT "Teacher: ";
    PRINT said$
    PRINT
NEXT
