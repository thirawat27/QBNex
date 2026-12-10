' ASC past the end stays error 5 when the loop around it is native code
DIM s AS STRING, n AS LONG, sum AS LONG
s = "0123456789"
ON ERROR GOTO bad
FOR i& = 1 TO 5000
    sum = sum + ASC(s, i& MOD 10 + 1)
NEXT
PRINT sum
FOR i& = 4990 TO 5003
    k& = i& - 4990
    n = n + 1
    IF i& > 5000 THEN k& = 11
    sum = ASC(s, k& + 1)
NEXT
PRINT n; sum; LEN(s)
SYSTEM
bad:
PRINT "error"; ERR; i&
RESUME NEXT
