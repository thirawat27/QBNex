$CONSOLE:ONLY
' What a library function writes into a STRING argument reaches the variable, wherever it is.
DECLARE LIBRARY
    SUB memset (text AS STRING, BYVAL char AS LONG, BYVAL bytes AS _OFFSET)
END DECLARE
TYPE item
    label AS STRING
    code AS STRING * 6
END TYPE
DIM a(2) AS STRING, f AS STRING * 6, fa(2) AS STRING * 6, t AS item, ta(2) AS item
DIM SHARED g AS STRING
v$ = "------": memset v$, 65, 3: PRINT v$; " ";
a(1) = "------": memset a(1), 65, 3: PRINT a(1); " ";
f = "------": memset f, 65, 3: PRINT f; " ";
fa(1) = "------": memset fa(1), 65, 3: PRINT fa(1); " ";
g = "------": memset g, 65, 3: PRINT g
t.label = "------": memset t.label, 65, 3: PRINT t.label; " ";
t.code = "------": memset t.code, 65, 3: PRINT t.code; " ";
ta(1).label = "------": memset ta(1).label, 65, 3: PRINT ta(1).label; " ";
ta(1).code = "------": memset ta(1).code, 65, 3: PRINT ta(1).code
b$ = "------": w$ = b$
fill b$, a(2), g
PRINT b$; " "; w$; " "; a(2); " "; g
' an expression has no variable to write to
memset v$ + "", 66, 3: PRINT v$
SYSTEM

SUB fill (p$, q$, r$)
    STATIC s$
    memset p$, 66, 2
    q$ = "------": memset q$, 66, 2
    s$ = "------": memset s$, 66, 2
    l$ = "------": memset l$, 66, 2
    memset g, 66, 2
    PRINT p$; " "; q$; " "; s$; " "; l$; " "; r$
END SUB
