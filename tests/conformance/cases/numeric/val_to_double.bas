$CONSOLE:ONLY
' A DOUBLE that gets VAL(text) is rounded once. This number is just above the middle of 1 and
' the next DOUBLE; by way of the _FLOAT value of VAL it became 1.
s$ = "1.000000000000000111022302462515654043"
DIM d AS DOUBLE, a(2) AS DOUBLE, f AS _FLOAT, z AS SINGLE
d = VAL(s$): a(1) = VAL(s$): f = VAL(s$)
PRINT d = 1; a(1) = 1; d - 1; a(1) - 1; f - 1
CALL show(VAL(s$))
d = VAL("12") + VAL("0.5"): z = VAL(" -2.25x"): PRINT d; z; VAL("&HFF"); VAL("")
d = VAL(LEFT$("123", 2)) * 2: PRINT d
d = VAL("&HFFFF"): PRINT d
SYSTEM

SUB show (x AS DOUBLE)
    PRINT x = 1
END SUB
