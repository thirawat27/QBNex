$CONSOLE:ONLY ' no window
$ASSERTS ' checked
$LET A = 1 ' a flag
' A comment after a $ line: a branch after "$ELSE ' ..." was left out without a message.
$IF A = 2 THEN ' never
    PRINT "wrong"
$ELSE ' the other one
    PRINT "else"
$END IF ' A
$IF A = 2 THEN
    PRINT "wrong"
$ELSEIF A = 1 THEN	' this
    PRINT "elseif"
$END  IF
$IF A = 1 THEN
    PRINT "tabs"
$ELSE	IF A = 2 THEN
    PRINT "wrong"
$ENDIF ' x
_ASSERT 1 = 1, "x"
PRINT "end"
SYSTEM
