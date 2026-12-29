$CONSOLE:ONLY
' FOR EACH over arrays declared with the type first.
DIM AS LONG a(1, 1), b(2)
a(0, 1) = 5: a(1, 0) = 7
FOR EACH v IN a()
    PRINT v;
NEXT
PRINT
b(1) = 3
FOR EACH v IN b(): PRINT v;: NEXT
PRINT
DIM SHARED AS STRING * 2 s(1 TO 2, 1 TO 1)
s(1, 1) = "ab": s(2, 1) = "cd"
show
SUB show
    FOR EACH t$ IN s(): PRINT t$; ".";: NEXT
    PRINT
END SUB
