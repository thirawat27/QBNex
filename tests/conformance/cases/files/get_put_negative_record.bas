$CONSOLE:ONLY
' A computed record or byte position of 0 or less is error 63, for -1 too; only a GET or
' PUT without a position goes on from the current one.
ON ERROR GOTO failed
DIM p AS LONG, r AS STRING * 4, t AS STRING, b(3) AS INTEGER, n AS LONG
OPEN "negrec.dat" FOR OUTPUT AS #1: CLOSE #1
OPEN "negrec.dat" FOR RANDOM AS #1 LEN = 4
r = "AAAA": PUT #1, 1, r
FOR p = 0 TO -2 STEP -1
    PRINT "record"; p;
    PUT #1, p, r
    GET #1, p, r
    PRINT LOF(1)
NEXT
r = "BBBB": PUT #1, , r
PRINT LOF(1); SEEK(1)
CLOSE #1
OPEN "negrec.dat" FOR BINARY AS #1
FOR p = 0 TO -2 STEP -1
    PRINT "byte"; p;
    t = "CC": PUT #1, p, t
    GET #1, p, t
    n = 7: PUT #1, p, n
    PUT #1, p, b()
    GET #1, p, b()
    PRINT LOF(1)
NEXT
GET #1, , n: PRINT n
CLOSE #1
OPEN "negrec.dat" FOR RANDOM AS #1 LEN = 4
FIELD #1, 4 AS f$
FOR p = 0 TO -2 STEP -1
    PRINT "field"; p;
    GET #1, p
    PUT #1, p
    PRINT LOF(1)
NEXT
GET #1: PRINT f$
CLOSE #1
KILL "negrec.dat"
SYSTEM

failed:
PRINT " err"; ERR;
RESUME NEXT
