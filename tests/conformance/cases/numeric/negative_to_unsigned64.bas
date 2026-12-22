'A negative value wraps in _UNSIGNED _INTEGER64, whatever number type it comes from
$CONSOLE:ONLY
TYPE T
    u AS _UNSIGNED _INTEGER64
END TYPE
DIM d AS DOUBLE, s AS SINGLE, f AS _FLOAT, i AS LONG, v AS _UNSIGNED _INTEGER64
DIM a(2) AS _UNSIGNED _INTEGER64, t AS T, n AS LONG, bad AS LONG
d = -5.5: s = -6: f = -6: i = -6
v = i: PRINT v
v = d: PRINT v
v = s: PRINT v
v = f: PRINT v
v = -5.5: PRINT v
a(1) = d: PRINT a(1)
t.u = d: PRINT t.u
show d
PRINT half~&&(d)
v = 1.8E19: PRINT v
v = 5.5#: PRINT v
v = 0: d = -1
FOR n = 1 TO 20000
    v = d
    IF v <> 18446744073709551615~&& THEN bad = bad + 1
NEXT
PRINT v; bad
SYSTEM
SUB show (u AS _UNSIGNED _INTEGER64)
    PRINT u
END SUB
FUNCTION half~&& (x AS DOUBLE)
    half~&& = x
END FUNCTION
