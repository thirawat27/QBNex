$CONSOLE:ONLY
' The "_" that joins two lines, next to words, literals, DATA and comments
x = 1 + _
 2 + _
 3: PRINT x
REM_
PRINT "part of the comment"
PRINT "a"; _
 "b_"; _
 "c" 'not joined _
PRINT "next"
DATA_
 1,2
READ a, b: PRINT a; b
SYSTEM
