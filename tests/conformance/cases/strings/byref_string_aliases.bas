'string arguments passed by reference: the same variable twice, a SHARED one the
'procedure also uses, recursion, an error handler that reads the caller's variable
DIM SHARED g AS STRING
DIM SHARED lg AS STRING
DIM m AS STRING
g = "global text": lg = "another global"
CALL readg(g): PRINT "1 "; g
CALL two(g, g): PRINT "2 "; g
m = "main var"
CALL two(m, m): PRINT "3 "; m
CALL nest(lg, 3): PRINT "4 "; lg
ON ERROR GOTO h
m = "seen by handler"
CALL fails(m): PRINT "5 "; m
ON ERROR GOTO 0
PRINT "6 "; both$(g, g) + both$(m, m)
CALL leave(m): PRINT "7 "; m
CALL byval((g)): PRINT "8 "; g
CALL fromsub
m = "gosub": GOSUB sr
DIM u AS STRING * 5: u = "fixed": CALL readg(u): PRINT u; "|"
END
sr: CALL two(m, g): PRINT m; g: RETURN
h: PRINT "handler m="; m; " lg="; lg: RESUME NEXT
SUB readg (a$)
    PRINT "in a="; a$; " g="; g
    a$ = a$ + "!"
    PRINT "in a="; a$; " g="; g
    g = g + "?"
    PRINT "in a="; a$; " g="; g
END SUB
SUB two (a$, b$)
    PRINT "two "; a$; ","; b$
    a$ = a$ + "A": b$ = b$ + "B"
    PRINT "two "; a$; ","; b$
END SUB
SUB nest (a$, n)
    IF n = 0 THEN PRINT "deep "; a$; ","; lg: EXIT SUB
    a$ = a$ + STR$(n)
    CALL nest(lg, n - 1)
    PRINT "nest "; a$; ","; lg
END SUB
SUB fails (a$)
    a$ = a$ + "+"
    ERROR 5
    PRINT "after "; a$
END SUB
FUNCTION both$ (a$, b$)
    both$ = a$ + b$
END FUNCTION
SUB leave (a$)
    a$ = "": EXIT SUB
END SUB
SUB byval (a$)
    a$ = "changed": PRINT g
END SUB
SUB fromsub
    STATIC st AS STRING
    DIM l AS STRING
    l = "local": st = st + "static"
    CALL two(l, st): CALL two(st, st): CALL two(l, l)
    PRINT l; st
END SUB
