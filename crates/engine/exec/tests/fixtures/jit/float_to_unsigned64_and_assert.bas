'_ASSERT truncates its condition; a negative float to _UNSIGNED _INTEGER64
$CONSOLE:ONLY
$ASSERTS
DIM d AS DOUBLE, i AS LONG, s AS DOUBLE, k AS LONG, v AS _UNSIGNED _INTEGER64, m AS DOUBLE
d = 0.7: m = -5.5
ON ERROR GOTO h
FOR i = 1 TO 500
    s = s + d * i + i * 2 - d / 3
    k = k + i MOD 7
    _ASSERT d
NEXT
PRINT "fails"; n&
FOR i = 1 TO 500
    v = m
    s = s + d * i + i * 2 - d / 3
    IF v <> 0 THEN EXIT FOR
NEXT
PRINT i; v
END
h: n& = n& + 1: RESUME NEXT
