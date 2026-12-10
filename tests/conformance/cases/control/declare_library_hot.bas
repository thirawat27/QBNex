$CONSOLE:ONLY
' Library calls in loops that run long enough to become native code: in the
' main program, in a FUNCTION, between GOSUBs, with a callback into BASIC and
' with more arguments than the registers hold.
DECLARE LIBRARY
    FUNCTION labs& (BYVAL x AS LONG)
    FUNCTION strlen&& (s AS STRING)
    FUNCTION sprintf& (BYVAL buf AS _OFFSET, fmt AS STRING, ...)
    SUB qsort (BYVAL base AS _OFFSET, BYVAL count AS _OFFSET, BYVAL size AS _OFFSET, BYVAL compare AS _OFFSET)
END DECLARE
DIM SHARED calls AS LONG
DIM i AS LONG, s AS _INTEGER64, d AS DOUBLE, a(1 TO 4) AS LONG, b AS STRING, n AS LONG
FOR i = -20000 TO 20000
    s = s + labs&(i)
    d = d + i * .5
NEXT
PRINT s; d
s = 0
FOR i = 1 TO 20000
    GOSUB add
    s = s + strlen&&(MID$("abcdef", 1 + (i MOD 5)) + CHR$(0))
NEXT
PRINT s
PRINT distance&(20000)
FOR i = 1 TO 3000
    a(1) = i MOD 7: a(2) = -i: a(3) = 5: a(4) = i MOD 3
    qsort _OFFSET(a()), 4, 4, _OFFSET(cmp)
    IF a(1) > a(2) OR a(2) > a(3) OR a(3) > a(4) THEN PRINT "not sorted"; i: EXIT FOR
NEXT
PRINT a(1); a(4); calls > 9000
b = SPACE$(200)
FOR i = 1 TO 3000
    n = sprintf&(_OFFSET(b), "%d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %.1f" + CHR$(0), i, 2&, 3&, 4&, 5&, 6&, 7&, 8&, 9&, 10&, 11&, 12&, 13&, 14&, 15&, 16&, 17&, 18&, 19&, 20&, 21&, 22&, 23&, 24&, 25&, 26&, i * .5#)
NEXT
PRINT LEFT$(b, n); n
SYSTEM
add:
s = s + labs&(-i) MOD 2
RETURN

FUNCTION distance& (n AS LONG)
    DIM i AS LONG, t AS LONG, x AS LONG
    FOR i = 1 TO n
        x = labs&(5 - i)
        IF x > t THEN t = x
    NEXT
    distance& = t
END FUNCTION

FUNCTION cmp& (pa AS _OFFSET, pb AS _OFFSET)
    DIM m AS _MEM, x AS LONG, y AS LONG
    calls = calls + 1
    m = _MEM(pa, 4): x = _MEMGET(m, pa, LONG): _MEMFREE m
    m = _MEM(pb, 4): y = _MEMGET(m, pb, LONG): _MEMFREE m
    cmp& = SGN(x - y)
END FUNCTION
