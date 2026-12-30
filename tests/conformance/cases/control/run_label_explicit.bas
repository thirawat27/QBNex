$CONSOLE:ONLY
OPTION _EXPLICIT
DIM n AS LONG
IF _FILEEXISTS("run_label_explicit.tmp") THEN KILL "run_label_explicit.tmp" ELSE OPEN "run_label_explicit.tmp" FOR OUTPUT AS #1: CLOSE: n = 5: PRINT "first"; n: RUN again
PRINT "not reached"
END
again:
PRINT "again"; n
KILL "run_label_explicit.tmp"
ON ERROR GOTO failed
CONST missing = "no such program"
RUN missing
SYSTEM
failed: PRINT ERR: RESUME NEXT
