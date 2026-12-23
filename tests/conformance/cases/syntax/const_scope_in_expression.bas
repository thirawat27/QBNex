$CONSOLE:ONLY
' A name in a CONST expression is the CONST of this procedure, then the one of the main
' module. A CONST of another procedure is not visible.
CONST g = 10, text$ = "main"
CONST h = g + 1
one
two
three
PRINT g; h; text$
SYSTEM

SUB one
    CONST n = 5
    CONST m = n * 2, k% = n + g
    PRINT n; m; k%
END SUB

SUB two
    CONST n = 7
    CONST m = n * 2, k% = n + g
    PRINT n; m; k%
END SUB

SUB three
    CONST g = 3, text$ = "three"
    CONST h = g * 2, t2$ = text$ + "!"
    CONST p = h + g
    PRINT g; h; p; t2$
END SUB
