$CONSOLE:ONLY
' s$ = s$ + a + b ... changes the string where it is: a variable, a SHARED one, a BYREF
' parameter, an array element and a TYPE field. An error in a part leaves it as it was.
TYPE P
    n AS LONG
    s AS STRING
    t AS STRING
END TYPE
DIM a(5) AS STRING, b(3, 3) AS STRING, q(4) AS P, u AS P
DIM SHARED g AS STRING
FOR i& = 1 TO 6: a(i& MOD 3) = a(i& MOD 3) + CHR$(64 + i&): NEXT
PRINT a(0); "|"; a(1); "|"; a(2)
FOR i& = 1 TO 4: j& = i& \ 2: b(j&, 1) = b(j&, 1) + "x" + LTRIM$(STR$(i&)): NEXT
PRINT b(0, 1); "|"; b(1, 1); "|"; b(2, 1)
FOR i& = 1 TO 3: q(i&).t = q(i&).t + "t" + q(i& - 1).t: q(2).s = q(2).s + "s": NEXT
PRINT q(1).t; "|"; q(2).t; "|"; q(3).t; "|"; q(2).s
k& = 1: a(1) = "": FOR i& = 1 TO 3: a(k&) = a(k&) + "k": k& = k& + 1: NEXT
PRINT a(1); "|"; a(2); "|"; a(3)
FOR i& = 1 TO 5: w$ = w$ + MID$(w$, 1, 1) + "w" + LTRIM$(STR$(i& * 2)): NEXT: PRINT w$
FOR i& = 1 TO 4: addto g, i&: NEXT: PRINT g
FOR i& = 1 TO 3000: u.s = u.s + CHR$(65 + i& MOD 26) + ",": g = g + "g": a(4) = a(4) + "a" + "b" + "c": NEXT
PRINT LEN(u.s); RIGHT$(u.s, 8); LEN(g); LEN(a(4)); RIGHT$(a(4), 4)
ON ERROR GOTO h
a(1) = "ok": a(1) = a(1) + "!" + CHR$(-5): PRINT "a(1)="; a(1)
u.t = "ut": u.t = u.t + "?" + CHR$(300): PRINT "u.t="; u.t
x$ = "x": x$ = x$ + "1" + "2" + CHR$(-1): PRINT "x$="; x$
a(9) = a(9) + "z": PRINT "past a(9)"
END
h: PRINT "error"; ERR: RESUME NEXT
SUB addto (s$, n&)
    s$ = s$ + "<" + LTRIM$(STR$(n&)) + ">"
END SUB
