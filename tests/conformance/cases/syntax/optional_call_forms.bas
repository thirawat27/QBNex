$CONSOLE:ONLY
TYPE Rec: greet AS LONG: n AS LONG: END TYPE
DIM r(1) AS Rec
greet "Ann"
CALL greet
CALL greet("Bob")
greet ("Cid")
a$ = "D"
greet (a$) + "x", "yo"
10 greet "Eve"
r(1).greet = 7: r(1).n = 8
PRINT r(1).greet; r(1).n
READ t$: PRINT t$
p (1)
p (2), 3
DATA greet Ann
SUB greet (OPTIONAL n$ = "you", w$ = "hi")
    PRINT w$; " "; n$
END SUB
SUB	p (OPTIONAL a AS LONG = 5, b AS LONG = 6)
    PRINT a; b
END  SUB
define_count = 3
PRINT define_count
