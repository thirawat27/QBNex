$CONSOLE:ONLY
' DEF FN takes its arguments by value: what it does to a parameter stays inside.
DEFINT I-N
DEF FNa (x)
    x = x + 100
    FNa = x
END DEF
DEF FNs$ (s$, n AS INTEGER, i)
    s$ = s$ + "!": n = n + 1: i = i + 1
    FNs$ = s$ + STR$(n) + STR$(i)
END DEF
DEF FNc (x) = bump(x) + x
y = 1
PRINT FNa(y); y; FNa(y); y
t$ = "t": k = 5: m = 6
PRINT FNs$(t$, k, m); " "; t$; k; m
z = 3
PRINT FNc(z); z
SYSTEM
FUNCTION bump (v AS SINGLE)
    v = v + 1
    bump = v
END FUNCTION
