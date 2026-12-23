$CONSOLE:ONLY
' DIM in a procedure of an array that is shared with it and exists already: error 10
' (Duplicate definition). The shared array keeps its size and its values.
ON ERROR GOTO failed
DIM SHARED a(3) AS LONG
REDIM SHARED b(3) AS LONG
DIM c(3) AS LONG
a(2) = 9: b(2) = 8: c(2) = 7
one: two: three
PRINT a(2); UBOUND(a); b(2); UBOUND(b); c(2); UBOUND(c)
own: own
resize: PRINT a(2); UBOUND(a)
SYSTEM
failed:
PRINT "error"; ERR
RESUME NEXT

SUB one
    DIM a(5) AS LONG
    PRINT a(2); UBOUND(a)
END SUB
SUB two
    DIM b(5) AS LONG
    PRINT b(2); UBOUND(b)
END SUB
SUB three
    SHARED c() AS LONG
    DIM c(5) AS LONG
    PRINT c(2); UBOUND(c)
END SUB
SUB own
    DIM c(4) AS LONG
    STATIC d(2) AS LONG
    c(1) = c(1) + 1: d(1) = d(1) + 1
    PRINT c(1); UBOUND(c); d(1)
END SUB
SUB resize
    REDIM a(5) AS LONG 'resizes the shared array
    PRINT a(2); UBOUND(a)
END SUB
