$CONSOLE:ONLY
' redim_preserve_bounds.bas with arrays in memory, and arrays of a TYPE
TYPE P
    n AS LONG
    s AS STRING
    f AS STRING * 3
END TYPE
REDIM u(1) AS P, o AS _MEM
u(1).n = 1: u(1).s = "one": u(1).f = "ab"
FOR i& = 2 TO 900: REDIM _PRESERVE u(i&) AS P: t2& = t2& + u(i&).n + LEN(u(i&).s): u(i&).n = i&: u(i&).s = STR$(i&): u(i&).f = "f": NEXT
PRINT t2&; u(1).n; u(1).s; u(1).f; "|"; u(900).n; u(900).s; u(500).s; u(500).f; "|"
REDIM _PRESERVE u(3) AS P: REDIM _PRESERVE u(6) AS P: PRINT u(3).s; u(4).n; "["; u(6).s; "]"; LEN(u(5).f)
DIM x(3) AS LONG: o = _MEM(x()): x(2) = 5: PRINT _MEMGET(o, o.OFFSET + 8, LONG): _MEMFREE o
' REDIM _PRESERVE: what stays, what is new, for every way the bounds can change
DIM SHARED sh(1 TO 2) AS STRING
REDIM n(0) AS LONG, s(3 TO 4) AS STRING, d(2) AS DOUBLE, b(1) AS _BYTE, m(1, 2) AS INTEGER
t& = 0
FOR i& = 1 TO 3000: REDIM _PRESERVE n(i&) AS LONG: t& = t& + n(i&): n(i&) = i&: NEXT
PRINT t&; n(0); n(1); n(1500); n(3000); UBOUND(n)
REDIM _PRESERVE n(5) AS LONG: PRINT n(5); UBOUND(n)
REDIM _PRESERVE n(40) AS LONG: FOR i& = 0 TO 40: PRINT n(i&);: NEXT: PRINT
s(3) = "three": s(4) = "four"
REDIM _PRESERVE s(3 TO 9) AS STRING: s(9) = "nine": PRINT s(3); s(4); "["; s(5); s(8); "]"; s(9)
REDIM _PRESERVE s(3 TO 5) AS STRING: REDIM _PRESERVE s(3 TO 9) AS STRING: PRINT s(3); s(4); "["; s(9); "]"
REDIM _PRESERVE s(4 TO 9) AS STRING: PRINT LBOUND(s); UBOUND(s); s(4); "|"; s(5); "|"; s(9)
REDIM _PRESERVE s(1 TO 9) AS STRING: PRINT LBOUND(s); s(1); "|"; s(2); "|"; s(4); "|"; s(5)
REDIM _PRESERVE s(-2 TO -1) AS STRING: PRINT LBOUND(s); s(-2); "|"; s(-1)
d(2) = 2.5: REDIM _PRESERVE d(100) AS DOUBLE: PRINT d(2); d(3); d(100)
b(1) = -7: FOR i& = 2 TO 300: REDIM _PRESERVE b(i&) AS _BYTE: b(i&) = i& MOD 100: NEXT: PRINT b(1); b(2); b(199); b(300)
m(1, 2) = 12: m(0, 1) = 1: REDIM _PRESERVE m(1, 5) AS INTEGER: PRINT m(1, 2); m(0, 1); m(1, 5)
FOR i& = 3 TO 200: grow sh(), i&: NEXT: PRINT sh(3); sh(200); UBOUND(sh); "["; sh(1); "]"
FOR i& = 199 TO 2 STEP -1: REDIM _PRESERVE sh(1 TO i&) AS STRING: NEXT: PRINT UBOUND(sh); "["; sh(2); "]"
REDIM _PRESERVE sh(1 TO 4) AS STRING: PRINT "["; sh(3); sh(4); "]"
ERASE n: REDIM _PRESERVE n(3) AS LONG: PRINT n(3)
ON ERROR GOTO h
REDIM _PRESERVE n(2) AS LONG: PRINT n(3)
PRINT "end": SYSTEM
h: PRINT "error"; ERR: RESUME NEXT
SUB grow (a() AS STRING, i AS LONG)
    REDIM _PRESERVE a(1 TO i) AS STRING
    a(i) = "g" + LTRIM$(STR$(i))
END SUB
