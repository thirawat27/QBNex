$CONSOLE:ONLY
' The type symbols %&, ~%&, ` and ~` after the names of variables, arrays, parameters,
' functions, constants and fields.
TYPE rec
    a AS _OFFSET
    b AS _UNSIGNED _OFFSET
END TYPE
CONST c1%& = 9, c2~%& = 10
DIM r AS rec, p%&(3), q~%&(1 TO 2), z AS _OFFSET
REDIM s`(2), t~`3(2)
v%& = 5: w~%& = 6: b` = -1: c~` = 1: d~`3 = 7
show v%&, w~%&, b`, c~`, d~`3
n%& = add%&(v%&, 2): PRINT n%&; ABS(v%&)
b` = flag`(0): PRINT b`; flag`(1); bit~`(1)
p%&(1) = 11: p%&(2) = p%&(1) + v%&: q~%&(2) = 13: s`(1) = -1: t~`3(2) = 7
PRINT p%&(1); p%&(2); q~%&(2); s`(1); t~`3(2); UBOUND(p%&); LEN(p%&(1)) = LEN(z)
r.a = 14: r.b = 15: r.a%& = r.a%& + 1: PRINT r.a; r.b; r.a%&; r.b~%&
FOR i%& = 1 TO 3: k%& = k%& + i%&: NEXT i%&: PRINT k%&; c1%&; c2~%&; c1%& + c2~%&
LET v%& = v%& * 2: SWAP v%&, n%&: PRINT v%&; n%&; -v%&; v%& > n%&
SYSTEM

SUB show (a%&, b~%&, c`, d~`, e~`3)
    PRINT a%&; b~%&; c`; d~`; e~`3
END SUB
FUNCTION add%& (a%&, b)
    add%& = a%& + b
END FUNCTION
FUNCTION flag` (n)
    flag` = n
END FUNCTION
FUNCTION bit~` (n)
    bit~` = n
END FUNCTION
