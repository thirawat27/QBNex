$CONSOLE:ONLY
' append_call_parts.bas with variables in memory (a program with a TYPE)
TYPE P
    s AS STRING
END TYPE
DIM u(2) AS P
FOR i& = 1 TO 4: u(1).s = u(1).s + plain$(i&) + HEX$(i& - 2) + u(0).s: u(0).s = u(0).s + OCT$(i&): NEXT: PRINT u(1).s; " "; u(0).s
' s$ = s$ + a + b ... where making a part calls a FUNCTION: the string is the one from
' before the statement, whatever the FUNCTION does to it, and is changed only at the end.
DIM SHARED g AS STRING, n AS LONG, depth AS LONG
DIM a(3) AS STRING
' a FUNCTION that leaves the string alone, reads it, changes it
FOR i& = 1 TO 4: m$ = m$ + plain$(i&) + HEX$(-i&) + OCT$(i&) + UCASE$(plain$(i&)): NEXT: PRINT m$
FOR i& = 1 TO 4: g = g + seen$ + ",": NEXT: PRINT g
g = "start": g = g + writes$ + "|" + g: PRINT g
g = "start": g = g + deep$(3): PRINT g
g = "start": g = g + byref$(g): PRINT g
g = "start": viaparam g: PRINT g
g = "start": addshared: addshared: PRINT g
' a part read from a variable the next part changes
t$ = "T": FOR i& = 1 TO 3: z$ = z$ + t$ + chg$(t$) + t$: NEXT: PRINT z$; " "; t$
p$ = "P": q$ = "": q$ = q$ + p$ + chg$(p$): PRINT q$; " "; p$
' the string is one of its own parts
w$ = "w": FOR i& = 1 TO 3: w$ = w$ + plain$(i&) + w$: NEXT: PRINT w$
' STATIC, recursion, the result variable
FOR i& = 1 TO 3: PRINT keep$(i&); " ";: NEXT: PRINT
PRINT nest$(4); " "; keepdeep$(3)
' array elements: the subscript changes in between, the array too
k& = 0: a(0) = "0": a(1) = "1": a(k&) = a(k&) + bump$(k&) + "x": PRINT a(0); "|"; a(1); "|"; k&
FOR i& = 1 TO 3: a(2) = a(2) + HEX$(i& - 2) + "." + a(2): NEXT: PRINT a(2)
' a part that fails leaves the string as it was
ON ERROR GOTO h
m$ = "ok": m$ = m$ + "1" + plain$(-1) + "2": PRINT m$
a(1) = "ok": a(1) = a(1) + HEX$(1) + CHR$(300): PRINT a(1)
a(7) = a(7) + CHR$(300): PRINT "a(7)"
m$ = "ok": m$ = m$ + "1" + resumed$ + "2": PRINT m$
SYSTEM
h: PRINT "error"; ERR: m$ = m$ + "h": RESUME NEXT
FUNCTION plain$ (x&)
    plain$ = CHR$(96 + x&)
END FUNCTION
FUNCTION seen$
    seen$ = LTRIM$(STR$(LEN(g)))
END FUNCTION
FUNCTION writes$
    g = g + "changed"
    writes$ = "W" + g
END FUNCTION
FUNCTION deep$ (x&)
    IF x& = 0 THEN g = "gone": deep$ = "." ELSE deep$ = LTRIM$(STR$(x&)) + deep$(x& - 1)
END FUNCTION
FUNCTION byref$ (x$)
    x$ = x$ + "B"
    byref$ = "[" + x$ + "]"
END FUNCTION
SUB viaparam (x$)
    g = g + byref$(x$) + seen$
    x$ = x$ + plain$(1) + seen$
END SUB
SUB addshared
    g = g + plain$(2) + seen$ + HEX$(n - 5): n = n + 1
END SUB
FUNCTION chg$ (x$)
    x$ = x$ + "c"
    chg$ = "-"
END FUNCTION
FUNCTION keep$ (x&)
    STATIC s$
    s$ = s$ + plain$(x&) + HEX$(x&)
    keep$ = s$
END FUNCTION
FUNCTION keepdeep$ (x&)
    STATIC s$
    IF x& = 0 THEN s$ = s$ + "z": keepdeep$ = "e": EXIT FUNCTION
    s$ = s$ + LTRIM$(STR$(x&)) + keepdeep$(x& - 1)
    keepdeep$ = s$
END FUNCTION
FUNCTION nest$ (x&)
    DIM r$
    IF x& = 0 THEN nest$ = "0": EXIT FUNCTION
    r$ = "(": r$ = r$ + nest$(x& - 1) + LTRIM$(STR$(x&)) + plain$(x&): r$ = r$ + ")"
    nest$ = r$
END FUNCTION
FUNCTION bump$ (x&)
    x& = x& + 1
    bump$ = "b"
END FUNCTION
FUNCTION resumed$
    m$ = "local": ERROR 5
    resumed$ = "r" + m$
END FUNCTION
