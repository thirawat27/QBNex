$CONSOLE:ONLY
'$IMPORT:'oop.class'
TYPE Pair: x AS LONG: y AS LONG: END TYPE
CLASS Counter
    n AS LONG
    METHOD Inc (OPTIONAL by AS LONG = 1)
        ME.n = ME.n + by
    END METHOD ' of Inc
END CLASS
CLASS Tool 'array parameters, comments, the statement extensions
    v AS LONG
    METHOD Total (a() AS LONG, k AS LONG)
        DIM frame AS Pair, e AS LONG
        FOR EACH e IN a
            frame.x = frame.x + e * k
        NEXT
        ME.v = frame.x
        PRINT $"total {ME.v}"
    END METHOD
    FUNCTION Fact& (n AS LONG)
        IF n < 2 THEN Fact& = 1 ELSE Fact& = n * ME.Fact&(n - 1)
    END FUNCTION
    METHOD Use ()
        DIM c AS Counter
        c.Inc()
        c.Inc(4)
        greet
        TRY
            ERROR 5: PRINT "no"
        CATCH err1
            PRINT "caught"; err1; c.n
        END TRY
    END METHOD
END CLASS ' of Tool
DIM t AS Tool, a(1 TO 3) AS LONG
a(1) = 1: a(2) = 2: a(3) = 3
t.Total(a(), 2)
PRINT t.Fact&(5)
t.Use()
SYSTEM
SUB greet (OPTIONAL n$ = "you")
    PRINT "hi "; n$
END SUB
