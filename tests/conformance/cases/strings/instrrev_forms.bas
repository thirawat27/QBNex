$CONSOLE:ONLY
' _INSTRREV: every form, the edges of the start position, and a long backward scan
DIM SHARED g AS STRING
s$ = "a,bb,,c": g = s$
PRINT _INSTRREV(s$, ","); _INSTRREV(s$, ",,"); _INSTRREV(s$, "x"); _INSTRREV(s$, ""); _INSTRREV("", ","); _INSTRREV("", "")
FOR i& = -2 TO 10: PRINT _INSTRREV(i&, s$, ",");: NEXT: PRINT
FOR i& = -2 TO 10: PRINT _INSTRREV(i&, g, "bb");: NEXT: PRINT
FOR i& = -1 TO 9: PRINT _INSTRREV(i&, s$, "");: NEXT: PRINT
PRINT _INSTRREV(g, g); _INSTRREV(3, g, g); _INSTRREV("abcabc", "abc"); _INSTRREV(3, "abcabc", "abc"); _INSTRREV(2.5, s$, "a")
DIM a(2) AS STRING: a(1) = "x.y.z": PRINT _INSTRREV(a(1), "."); _INSTRREV(3, a(1), ".")
t$ = "": FOR i& = 1 TO 20000: t$ = t$ + "ab,": NEXT
p& = LEN(t$): n& = 0: c&& = 0
DO
    p& = _INSTRREV(p&, t$, ",")
    IF p& <= 1 THEN EXIT DO
    n& = n& + 1: c&& = c&& + p&: p& = p& - 1
LOOP
PRINT n&; c&&; count&(t$)
FUNCTION count& (t$)
    DIM i AS LONG, k AS LONG
    FOR i = 1 TO LEN(t$) STEP 7: k = k + _INSTRREV(i, t$, "b"): NEXT: count& = k
END FUNCTION
