$CONSOLE:ONLY
' Bounds made of constants and operators are constant bounds: the array is static,
' so it exists before its DIM statement runs, ERASE only clears it and REDIM still
' changes it. A bound with a variable in it makes a dynamic array.
CONST N = 5
GOSUB early
DIM a(N + 1)
DIM b$(1 TO N * 2)
DIM c%(-N TO N - 1, 2 ^ 2)
a(6) = 5: b$(10) = "x": c%(-5, 4) = 9
ERASE a, b$, c%
PRINT a(6); "["; b$(10); "]"; c%(-5, 4)
PRINT UBOUND(a); LBOUND(b$); UBOUND(b$); LBOUND(c%); UBOUND(c%); UBOUND(c%, 2)
REDIM a(N * 4)
a(20) = 1: PRINT UBOUND(a); a(20)
v = 5
DIM d(v + 1)
d(1) = 1
ERASE d
ON ERROR GOTO bad
d(1) = 2
PRINT "no error"
END
early:
a(6) = 3: PRINT a(6): RETURN
bad:
PRINT "error"; ERR
RESUME NEXT
