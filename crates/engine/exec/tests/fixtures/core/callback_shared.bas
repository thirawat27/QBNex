DECLARE LIBRARY
    FUNCTION bsearch%& (BYVAL key AS _OFFSET, BYVAL base AS _OFFSET, BYVAL n AS _OFFSET, BYVAL size AS _OFFSET, BYVAL cmp AS _OFFSET)
END DECLARE
DIM SHARED msg$, total AS LONG
msg$ = "hi"
total = 10
CALL runit(msg$, total)
PRINT "main: "; msg$; total

SUB runit (m$, t AS LONG)
    DIM r AS _OFFSET
    r = bsearch(16, 32, 1, 4, _OFFSET(cmpf))
    PRINT "run: "; m$; t
    m$ = m$ + "!"
END SUB

FUNCTION cmpf& (a AS _OFFSET, b AS _OFFSET)
    PRINT "cb: "; msg$; total
    total = total + 1
    msg$ = msg$ + "+"
    cmpf = 0
END FUNCTION
