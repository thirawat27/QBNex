OPTION _EXPLICIT
$CONSOLE:ONLY

'$IMPORT:'oop.class'
'$INCLUDE:'class_included_helper.bm'
CLASS Cat EXTENDS Pet
    METHOD Purr
        STATIC k AS LONG
        k = k + 1
        PRINT ME.Nm; k; ME.Greet("Yo")
    END METHOD
    METHOD Fill (v() AS LONG, BYREF_total AS LONG)
        DIM i AS LONG
        FOR i = LBOUND(v) TO UBOUND(v): BYREF_total = BYREF_total + v(i): v(i) = 0: NEXT
    END METHOD
END CLASS
DIM SHARED g AS Cat
DIM e AS LONG, p AS Pet, v(1 TO 3) AS LONG, t AS LONG, grid(1, 1) AS Pet, x AS LONG
g = NEW Cat("Tom"): p = g
PRINT p.Greet; "|"; p.Greet("Hey", 2)
g.Purr: g.Purr
v(1) = 4: v(2) = 5: v(3) = 6
g.Fill v(), t: PRINT t; v(2)
grid(1, 0) = NEW Cat("Grid"): grid(0, 1) = p
PRINT grid(1, 0).Nm; grid(0, 1).Nm; (grid(0, 1) = g)
SELECT CASE g.Greet
    CASE "Hi Tom.": PRINT "match"
END SELECT
IF p IS Cat AND NOT (p = NOTHING) THEN PRINT "cat"
DO WHILE LEN(g.Nm) < 6: g.Nm = g.Nm + "!": LOOP
PRINT p.Nm, $"{g.Nm} and {p.Greet}"
Show
TRY
    p = NOTHING
    PRINT p.Nm
CATCH e
    PRINT "caught"; e
END TRY
PRINT Longer(g, NEW Pet("abcdefghi")).Nm
GOSUB s
SYSTEM
s: g = NEW Cat("sub"): PRINT g.Nm: RETURN
SUB Show
    DIM q AS Pet
    q = g: q.Nm = "Changed": PRINT g.Nm
END SUB
FUNCTION Longer (a AS Pet, b AS Pet) AS Pet
    IF LEN(a.Nm) > LEN(b.Nm) THEN Longer = a ELSE Longer = b
END FUNCTION
