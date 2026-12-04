$CONSOLE:ONLY
' BASIC FUNCTIONs called back from C: _OFFSET(name) of a SUB or FUNCTION is a
' C function pointer. The C runtime's qsort calls cmp and dcmp; they call
' back into the C runtime (memcpy) themselves.
DECLARE LIBRARY
    SUB qsort (BYVAL base AS _OFFSET, BYVAL count AS _OFFSET, BYVAL size AS _OFFSET, BYVAL compare AS _OFFSET)
    SUB memcpy (BYVAL dst AS _OFFSET, BYVAL src AS _OFFSET, BYVAL bytes AS _OFFSET)
END DECLARE
DIM SHARED calls AS LONG
DIM a(1 TO 8) AS LONG
DATA 5,-3,99,0,7,7,-100,42
FOR i = 1 TO 8: READ a(i): NEXT
qsort _OFFSET(a()), 8, 4, _OFFSET(cmp)
FOR i = 1 TO 8: PRINT a(i);: NEXT: PRINT
PRINT calls > 0
DIM f(0 TO 4) AS DOUBLE
f(0) = 2.5: f(1) = -1.25: f(2) = 1E+100: f(3) = 0: f(4) = -7
qsort _OFFSET(f()), 5, 8, _OFFSET(dcmp)
FOR i = 0 TO 4: PRINT f(i);: NEXT: PRINT
PRINT _OFFSET(cmp) = _OFFSET(cmp); _OFFSET(cmp) <> _OFFSET(dcmp); _OFFSET(cmp) <> 0
SYSTEM

FUNCTION cmp& (pa AS _OFFSET, pb AS _OFFSET)
    DIM x AS LONG, y AS LONG
    memcpy _OFFSET(x), pa, 4
    memcpy _OFFSET(y), pb, 4
    calls = calls + 1
    cmp = SGN(x - y)
END FUNCTION

FUNCTION dcmp& (pa AS _OFFSET, pb AS _OFFSET)
    DIM x AS DOUBLE, y AS DOUBLE
    memcpy _OFFSET(x), pa, 8
    memcpy _OFFSET(y), pb, 8
    IF x < y THEN dcmp = -1 ELSE IF x > y THEN dcmp = 1
END FUNCTION
