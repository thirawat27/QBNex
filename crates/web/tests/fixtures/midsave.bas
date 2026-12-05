$CONSOLE:ONLY
OPEN "early.txt" FOR OUTPUT AS #1: PRINT #1, "written before the end": CLOSE #1
_DELAY 0.2
PRINT "end"
