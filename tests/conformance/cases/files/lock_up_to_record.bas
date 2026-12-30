$CONSOLE:ONLY
' LOCK and UNLOCK take every form, also one that starts at the first record: LOCK #1, TO 3
OPEN "lock_test.tmp" FOR RANDOM AS #1 LEN = 4
LOCK #1, TO 3: UNLOCK #1, TO 3
LOCK #1, 2: UNLOCK #1, 2
LOCK #1, 2 TO 3: UNLOCK #1, 2 TO 3
LOCK #1: UNLOCK #1
CLOSE #1
KILL "lock_test.tmp"
PRINT "ok"
SYSTEM
