$CONSOLE:ONLY
' VERSION compares number by number: 2.10 is after 2.9
$IF VERSION < 2.10 THEN
    PRINT "before 2.10"
$END IF
$IF VERSION > 2.5 THEN
    PRINT "after 2.5"
$END IF
$IF VERSION >= 2.6 THEN
    PRINT "2.6 or later"
$END IF
$IF VERSION < 10 THEN
    PRINT "before 10"
$END IF
$IF VERSION > 100.1 THEN
    PRINT "wrong"
$END IF
$LET N = 2.50
$IF N > 2.10 AND N < 2.6 THEN
    PRINT "number"
$END IF
$IF N = 2.50 THEN
    PRINT "same"
$END IF
SYSTEM
