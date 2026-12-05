$CONSOLE:ONLY
n = 0
IF _FILEEXISTS("count.txt") THEN OPEN "count.txt" FOR INPUT AS #1: INPUT #1, n: CLOSE #1
n = n + 1
OPEN "count.txt" FOR OUTPUT AS #1: PRINT #1, n: CLOSE #1
IF _FILEEXISTS("data\seed.txt") THEN PRINT "seed here" ELSE PRINT "seed gone"
IF n = 2 THEN KILL "data\seed.txt"
PRINT "count"; n
