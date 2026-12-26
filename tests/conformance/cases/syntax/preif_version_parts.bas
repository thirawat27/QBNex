$CONSOLE:ONLY
' VERSION compares number by number: 3.10 is after 3.9. The first check holds for
' 3.0 to 3.9: give it the number of the next major version when that is released
$IF VERSION < 3.10 THEN
    PRINT "before 3.10"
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
