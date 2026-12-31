$CONSOLE:ONLY
'$IMPORT:'oop.class'
CLASS Shape
    tag AS STRING
    CONSTRUCTOR
        ME.Init
    END CONSTRUCTOR
    METHOD Init
        ME.tag = "shape"
    END METHOD
    METHOD Area () AS DOUBLE
        Area = 0
    END METHOD
    METHOD Name2$ ()
        Name2$ = "S" + ME.tag
    END METHOD
    PROPERTY GET Kind AS STRING
        Kind = "base"
    END PROPERTY
    PROPERTY SET Kind (k AS STRING)
        ME.tag = "base:" + k
    END PROPERTY
END CLASS
CLASS Sq EXTENDS Shape
    w AS DOUBLE
    METHOD Init
        SUPER.Init
        ME.tag = ME.tag + "/sq"
        ME.w = 2
    END METHOD
    METHOD Area () AS DOUBLE
        Area = ME.w * ME.w
    END METHOD
    METHOD Name2$ ()
        Name2$ = "Q" + SUPER.Name2$
    END METHOD
    PROPERTY SET Kind (k AS STRING)
        ME.tag = "sq:" + k
    END PROPERTY
END CLASS
CLASS Cube EXTENDS Sq
    METHOD Area () AS DOUBLE
        Area = 6 * SUPER.Area
    END METHOD
END CLASS
TYPE Holder
    id AS LONG
    s AS Shape
    label AS STRING
END TYPE
CLASS Tree
    l AS Tree
    r AS Tree
    v AS LONG
    CONSTRUCTOR (depth AS LONG)
        ME.v = depth
        IF depth > 0 THEN
            ME.l = NEW Tree(depth - 1)
            ME.r = NEW Tree(depth - 1)
        END IF
    END CONSTRUCTOR
    METHOD Count () AS LONG
        IF ME.l IS NOTHING THEN Count = 1: EXIT METHOD
        Count = 1 + ME.l.Count + ME.r.Count
    END METHOD
    METHOD Sum& ()
        DIM t AS LONG
        t = ME.v
        IF ME.l IS NOT NOTHING THEN t = t + ME.l.Sum& + ME.r.Sum&
        Sum& = t
    END METHOD
END CLASS
DIM SHARED g AS Shape
DIM s(1 TO 3) AS Shape, i AS LONG, total AS DOUBLE
s(1) = NEW Shape: s(2) = NEW Sq: s(3) = NEW Cube
FOR i = 1 TO 3
    PRINT s(i).Area; s(i).Name2$; " "; s(i).tag
    s(i).Kind = STR$(i)
    PRINT s(i).tag; " "; s(i).Kind
    total = total + s(i).Area
NEXT
PRINT total
DIM h AS Holder, k AS Holder
h.id = 1: h.s = s(2): h.label = "one"
k = h
k.s.tag = "changed": k.label = "two"
PRINT h.s.tag; " "; h.label; " "; h.s IS k.s; h.s.Area
DIM hs(2) AS Holder
hs(1) = h: hs(2).s.tag = "new": PRINT hs(1).s.tag; hs(2).s.tag; hs(0).s.tag; "."
DIM t AS Tree
t = NEW Tree(10)
PRINT t.Count; t.Sum&
g = s(3)
show
show
PRINT total2(s(), 3)
PRINT Pick(s(1), s(2), 1).tag; " "; Pick(s(1), NEW Cube, 2).Area
DIM sq AS Sq
sq = s(3)
PRINT sq.w; sq.Area
s(1) = Nested(3)
PRINT s(1).tag
IF s(1).Area = 0 AND s(1).tag <> "" THEN PRINT "ok"
ON ERROR GOTO oops
sq = s(1)
PRINT "resumed"
s(2) = NOTHING
PRINT s(2).Area
s(2).Kind = "x"
SYSTEM
oops: PRINT "err"; ERR: RESUME NEXT
SUB show
    STATIC n AS Shape, c AS LONG
    c = c + 1
    IF c = 1 THEN n = g
    n.tag = n.tag + "!"
    PRINT g.tag; c
END SUB
FUNCTION total2# (a() AS Shape, n AS LONG)
    DIM i AS LONG, t AS DOUBLE
    FOR i = 1 TO n: t = t + a(i).Area: NEXT
    total2# = t
END FUNCTION
FUNCTION Pick (a AS Shape, b AS Shape, n AS LONG) AS Shape
    IF n = 1 THEN Pick = a: EXIT FUNCTION
    Pick = b
END FUNCTION
FUNCTION Nested (n AS LONG) AS Shape
    IF n = 0 THEN
        Nested = NEW Shape
    ELSE
        Nested = Nested(n - 1)
    END IF
END FUNCTION
