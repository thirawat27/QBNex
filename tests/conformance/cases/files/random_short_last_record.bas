$CONSOLE:ONLY
' A GET of a last record that the end of the file cuts short goes on to the next record, as
' of a whole one: the PUT after it writes a record of its own.
DIM r AS STRING * 10, i AS LONG
FOR i = 1 TO 2
    OPEN "short.dat" FOR OUTPUT AS #1: PRINT #1, "ABCDEFGHIJabcde";: CLOSE #1
    OPEN "short.dat" FOR RANDOM AS #1 LEN = 10
    GET #1, 1, r: PRINT r; LOC(1); SEEK(1); EOF(1)
    IF i = 1 THEN GET #1, , r ELSE GET #1, 2, r
    PRINT LEFT$(r, 5); LOC(1); SEEK(1); EOF(1)
    r = "0123456789": PUT #1, , r
    PRINT LOF(1); SEEK(1)
    GET #1, 3, r: PRINT r
    CLOSE #1
NEXT
KILL "short.dat"
SYSTEM
