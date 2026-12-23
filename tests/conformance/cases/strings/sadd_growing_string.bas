$CONSOLE:ONLY
' SADD copies the characters of a string into the 64 KB data segment: a string that
' grows takes the room it needs there, not a new area for every length it had
ON ERROR GOTO failed
FOR n = 1 TO 2000
    s$ = STRING$(n, 65 + n MOD 26)
    a& = SADD(s$)
    IF PEEK(a&) <> 65 + n MOD 26 OR PEEK(a& + n - 1) <> 65 + n MOD 26 THEN PRINT "wrong character at"; n
NEXT
PRINT "one string"; LEN(s$)
' two that grow in turn, each keeping its own characters
FOR n = 1 TO 3000 STEP 3
    t$ = STRING$(n, 97)
    u$ = STRING$(n, 98)
    a& = SADD(t$): b& = SADD(u$)
    IF PEEK(a&) <> 97 OR PEEK(a& + n - 1) <> 97 THEN PRINT "wrong t$ at"; n: EXIT FOR
    IF PEEK(b&) <> 98 OR PEEK(b& + n - 1) <> 98 THEN PRINT "wrong u$ at"; n: EXIT FOR
NEXT
PRINT "two strings"; LEN(t$); LEN(u$)
IF PEEK(SADD(s$)) = 65 + 2000 MOD 26 THEN PRINT "s$ kept"
' a string longer than what is left is still an error, and the ones that have room are not
big$ = STRING$(65000, "x")
a& = SADD(big$)
PRINT PEEK(SADD(t$)); PEEK(SADD(u$))
SYSTEM
failed:
PRINT "error"; ERR; "at n ="; n
IF n < 3000 THEN SYSTEM
RESUME NEXT
