' arrays passed on by procedures that call themselves and each other many times
DIM a(50) AS LONG, g(5, 7) AS INTEGER, d(-3 TO 9) AS DOUBLE
REDIM e(5) AS LONG
FOR r = 1 TO 300
    s = r
    FOR i = 0 TO 50: s = (s * 37 + 11) MOD 1009: a(i) = s: NEXT
    Qs a(), 0, 50
    FOR i = 1 TO 50: IF a(i) < a(i - 1) THEN bad = bad + 1
    NEXT
NEXT
PRINT "unsorted"; bad; a(0); a(50)
FOR i = 1 TO 2000: t& = t& + Span&(a()) + Span&(e()): NEXT
PRINT "span"; t&
FOR i = 1 TO 500: Fill2 g(), 0, 0, i: NEXT
FOR i = 0 TO 5: PRINT g(i, 0); g(i, 7);: NEXT: PRINT
FOR i = 1 TO 500: u# = u# + SumD#(d(), LBOUND(d)): d(i MOD 13 - 3) = i / 4: NEXT
PRINT u#
' errors inside, at different depths
ON ERROR GOTO bad
FOR i = 1 TO 400
    e(i MOD 6) = Deep&(a(), i MOD 60)
NEXT
PRINT "errors"; n; e(0); e(1); e(5)
ERASE e
n = 0
FOR i = 1 TO 300: z& = z& + Deep&(e(), 3): NEXT
PRINT "erased"; n; z&
PRINT "dimensions";
FOR i = 1 TO 300: z& = z& + Wrong&(g()): NEXT
PRINT n
SYSTEM
bad:
n = n + 1
last = ERR
RESUME NEXT

SUB Qs (a() AS LONG, lo AS LONG, hi AS LONG)
    DIM i AS LONG, j AS LONG, p AS LONG
    i = lo: j = hi: p = a((lo + hi) \ 2)
    DO
        DO WHILE a(i) < p: i = i + 1: LOOP
        DO WHILE a(j) > p: j = j - 1: LOOP
        IF i <= j THEN SWAP a(i), a(j): i = i + 1: j = j - 1
    LOOP WHILE i <= j
    IF lo < j THEN Qs a(), lo, j
    IF i < hi THEN Qs a(), i, hi
END SUB

FUNCTION Span& (a() AS LONG)
    Span& = UBOUND(a) - LBOUND(a) + 1
END FUNCTION

SUB Fill2 (g() AS INTEGER, x AS LONG, y AS LONG, v AS LONG)
    IF x > UBOUND(g, 1) THEN EXIT SUB
    g(x, y) = g(x, y) + v * (x + 1) - y
    IF y < UBOUND(g, 2) THEN Fill2 g(), x, y + 1, v ELSE Fill2 g(), x + 1, 0, v
END SUB

FUNCTION SumD# (d() AS DOUBLE, i AS LONG)
    IF i > UBOUND(d) THEN SumD# = 0 ELSE SumD# = d(i) + SumD#(d(), i + 1)
END FUNCTION

FUNCTION Deep& (a() AS LONG, i AS LONG)
    IF i < 1 THEN
        Deep& = a(0)
    ELSE
        Deep& = a(i) + Deep&(a(), i - 1)
    END IF
END FUNCTION

FUNCTION Wrong& (g() AS INTEGER)
    Wrong& = g(1, 99)
END FUNCTION