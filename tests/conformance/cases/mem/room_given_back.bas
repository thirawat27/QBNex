' strings and stacks that were large once, and recursion 300,000 calls deep
ON ERROR GOTO bad
DIM SHARED g$
TYPE rec
    t AS STRING
END TYPE
DIM r AS rec, a$(2)
FOR i& = 1 TO 3
    g$ = STRING$(3000000, "x"): r.t = g$: a$(1) = g$: s$ = g$ + "y"
    PRINT LEN(g$); LEN(r.t); LEN(a$(1)); LEN(s$); RIGHT$(s$, 2)
    g$ = "": r.t = "r": a$(1) = "el": s$ = g$ + "z"
    PRINT LEN(g$); r.t; " "; a$(1); " "; s$
    g$ = g$ + "more": r.t = r.t + g$: a$(1) = a$(1) + r.t
    PRINT g$; " "; r.t; " "; a$(1)
NEXT
PRINT Deep&(300000, "t")
PRINT Deep&(10, "u")
x& = Endless&(1)
PRINT "after"; Deep&(1000, "v")
SYSTEM
bad:
PRINT "error"; ERR
RESUME NEXT

FUNCTION Deep& (n AS LONG, t AS STRING)
    DIM l AS STRING
    l = t
    IF n > 0 THEN Deep& = LEN(l) + Deep&(n - 1, l)
END FUNCTION

FUNCTION Endless& (n AS LONG)
    Endless& = Endless&(n + 1) + 1
END FUNCTION