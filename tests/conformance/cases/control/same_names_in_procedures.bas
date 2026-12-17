'procedures that use the same variable names: each has its own, unless SHARED or STATIC
DIM SHARED total AS LONG
DIM i AS INTEGER, n$
i = 7: n$ = "main"
one: two: one: two
three i
PRINT four$(i); i; n$; total
late = 5: CALL five: PRINT late
END
SUB one
    STATIC calls
    DIM n$(2)
    FOR i = 1 TO 2: n$(i) = STR$(i): total = total + i: NEXT
    calls = calls + 1
    PRINT "one"; calls; i; n$(1); n$(2)
END SUB
SUB two
    SHARED n$
    DIM i AS STRING
    i = i + "text"
    n$ = n$ + "+"
    calls = calls + 1
    PRINT "two"; calls; i; n$
END SUB
SUB three (i AS INTEGER)
    SHARED late
    i = i + 1: late = late + 1
    PRINT "three"; i; n$; late; total
END SUB
FUNCTION four$ (n AS INTEGER)
    total = total + n
    i = i + 1
    four$ = "four" + STR$(i) + STR$(n)
END FUNCTION
SUB five
    SHARED i AS INTEGER, n$, late
    PRINT "five"; i; n$; late
    late = late + 1
END SUB
