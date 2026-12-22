'A _FLOAT rounds to the nearest whole number in _UNSIGNED _INTEGER64, as a DOUBLE does
$CONSOLE:ONLY
TYPE T
    u AS _UNSIGNED _INTEGER64
END TYPE
DIM f AS _FLOAT, d AS DOUBLE, v AS _UNSIGNED _INTEGER64, w AS _UNSIGNED _INTEGER64
DIM a(2) AS _UNSIGNED _INTEGER64, t AS T, n AS LONG, bad AS LONG, k AS LONG
FOR k = -14 TO 14
    f = k / 4: d = k / 4
    v = f: w = d
    IF v <> w THEN PRINT "differs"; k; v; w
NEXT
f = 5.5: v = f: PRINT v
f = 4.5: v = f: PRINT v
f = 5.4: v = f: PRINT v
f = -5.5: v = f: PRINT v
f = .5: v = f: PRINT v
f = 9223372036854775807: f = f + .5: v = f: PRINT v
f = 9223372036854775807: f = f + 2: v = f: PRINT v
f = 5.5
a(1) = f: PRINT a(1)
t.u = f: PRINT t.u
show f
PRINT half~&&(f)
PRINT FIX(f); INT(f)
v = 0
FOR n = 1 TO 20000
    v = f
    IF v <> 6 THEN bad = bad + 1
NEXT
PRINT v; bad
SYSTEM
SUB show (u AS _UNSIGNED _INTEGER64)
    PRINT u
END SUB
FUNCTION half~&& (x AS _FLOAT)
    half~&& = x
END FUNCTION
