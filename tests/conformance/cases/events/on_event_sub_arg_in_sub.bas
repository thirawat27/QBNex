$CONSOLE:ONLY
' ON TIMER with a SUB that takes an argument, set up inside a SUB: the argument is
' worked out when ON TIMER runs (a local variable of the SUB is gone by then).
DIM SHARED n AS LONG, got AS LONG
setup 7
t# = TIMER(.001)
DO: _LIMIT 200: LOOP UNTIL n >= 2 OR TIMER(.001) - t# > 3
TIMER OFF
PRINT "ticks"; n >= 2; got
SYSTEM

SUB setup (k AS LONG)
    DIM v AS LONG
    v = k * 6
    ON TIMER(0.02) tick v
    v = 0
    TIMER ON
END SUB

SUB tick (x AS LONG)
    n = n + 1
    got = x
END SUB