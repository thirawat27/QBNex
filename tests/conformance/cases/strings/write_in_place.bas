' MID$(s$, i) = v$ and ASC(s$, i) = c change the string where it is
DIM SHARED g$
DIM a$(3)
TYPE rec
    name AS STRING
END TYPE
DIM r AS rec
s$ = STRING$(2000, "-")
keep$ = s$
FOR i& = 1 TO 2000
    IF i& MOD 2 THEN MID$(s$, i&, 1) = "x" ELSE ASC(s$, i&) = 121
NEXT
PRINT LEFT$(s$, 6); LEN(s$); LEFT$(keep$, 6)
g$ = "shared text"
Change g$
PRINT g$
a$(2) = "element"
FOR i& = 1 TO 3000: MID$(a$(2), 1 + i& MOD 7, 1) = CHR$(65 + i& MOD 26): NEXT
PRINT a$(2)
r.name = "record"
MID$(r.name, 2, 3) = "***"
PRINT r.name
t$ = "abcdef"
MID$(t$, 3) = t$
PRINT t$
MID$(t$, 5, 10) = "123456"
PRINT t$
MID$(t$, 2, 0) = "zz"
MID$(t$, 1, 1) = ""
PRINT t$
CONST c$ = "fixed"
u$ = c$
ASC(u$) = 70
PRINT u$; " "; c$
ON ERROR GOTO bad
MID$(t$, 0, 1) = "q"
MID$(t$, 7, 1) = "q"
e$ = ""
MID$(e$, 1, 1) = "q"
ASC(t$, 0) = 65
ASC(t$, 7) = 65
PRINT t$; LEN(e$)
SYSTEM
bad:
PRINT "error"; ERR; "line"; _ERRORLINE
RESUME NEXT

SUB Change (p$)
    MID$(p$, 1, 1) = "S"
    ASC(p$, 8) = 84
    MID$(g$, 2, 1) = "H"
END SUB
