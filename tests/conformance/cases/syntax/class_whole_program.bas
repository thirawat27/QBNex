$CONSOLE:ONLY
'$IMPORT:'oop.class'

CLASS Shape
    Label AS STRING
    STATIC Made AS LONG = 0

    CONSTRUCTOR (n AS STRING)
        ME.Label = n
        Shape.Made = Shape.Made + 1
    END CONSTRUCTOR

    METHOD Area () AS DOUBLE
        Area = 0
    END METHOD

    METHOD Info () AS STRING
        Info = ME.Label + ":" + LTRIM$(STR$(ME.Area))
    END METHOD

    METHOD Rename (n AS STRING) AS Shape
        ME.Label = n
        Rename = ME
    END METHOD
END CLASS

CLASS Rect EXTENDS Shape
    W AS DOUBLE
    H AS DOUBLE

    CONSTRUCTOR (n AS STRING, w AS DOUBLE, h AS DOUBLE)
        SUPER(n)
        ME.W = w: ME.H = h
    END CONSTRUCTOR

    METHOD Area () AS DOUBLE
        Area = ME.W * ME.H
    END METHOD

    PROPERTY GET Size AS DOUBLE
        Size = ME.W
    END PROPERTY

    PROPERTY SET Size (v AS DOUBLE)
        ME.W = v: ME.H = v
    END PROPERTY
END CLASS

CLASS Square EXTENDS Rect
    CONSTRUCTOR (s AS DOUBLE)
        SUPER("sq", s, s)
    END CONSTRUCTOR

    METHOD Info () AS STRING
        Info = "[" + SUPER.Info + "]"
    END METHOD

    STATIC FUNCTION Unit () AS Square
        Unit = NEW Square(1)
    END FUNCTION
END CLASS

CLASS Node
    Value AS LONG
    Lft AS Node
    Rgt AS Node

    CONSTRUCTOR (v AS LONG)
        ME.Value = v
    END CONSTRUCTOR

    METHOD Insert (v AS LONG)
        IF v < ME.Value THEN
            IF ME.Lft = NOTHING THEN ME.Lft = NEW Node(v) ELSE ME.Lft.Insert v
        ELSE
            IF ME.Rgt = NOTHING THEN ME.Rgt = NEW Node(v) ELSE ME.Rgt.Insert v
        END IF
    END METHOD

    METHOD Walk () AS STRING
        DIM s AS STRING
        IF ME.Lft <> NOTHING THEN s = ME.Lft.Walk
        s = s + STR$(ME.Value)
        IF ME.Rgt <> NOTHING THEN s = s + ME.Rgt.Walk
        Walk = s
    END METHOD

    METHOD Depth () AS LONG
        DIM a AS LONG, b AS LONG
        IF ME.Lft IS NOT NOTHING THEN a = ME.Lft.Depth
        IF ME.Rgt IS NOT NOTHING THEN b = ME.Rgt.Depth
        IF b > a THEN a = b
        Depth = a + 1
    END METHOD
END CLASS

CLASS Stack
    Top AS Node
    Count AS LONG

    METHOD Push (v AS LONG) AS Stack
        DIM n AS Node
        n = NEW Node(v)
        n.Rgt = ME.Top
        ME.Top = n
        ME.Count = ME.Count + 1
        Push = ME
    END METHOD

    METHOD Pop () AS LONG
        Pop = ME.Top.Value
        ME.Top = ME.Top.Rgt
        ME.Count = ME.Count - 1
    END METHOD
END CLASS

DIM s(1 TO 4) AS Shape, i AS LONG, j AS LONG, total AS DOUBLE
s(1) = NEW Shape("base")
s(2) = NEW Rect("rect", 2, 3.5)
s(3) = NEW Square(4)
s(4) = Square.Unit
FOR i = 1 TO 4
    PRINT s(i).Info; s(i) IS Rect; s(i) IS Square; s(i) IS Shape
    total = total + s(i).Area
NEXT
PRINT total; Shape.Made

DIM r AS Rect, r2 AS Rect, r3 AS Rect
r = s(2): r2 = r: r3 = r.Clone
r2.Size = 5
PRINT r.Area; r3.Area; r.Size; r = r2; r = r3
PRINT s(2).Rename("x").Rename("renamed").Info
PRINT r.Label; " "; r3.Label
Grow r
PRINT r.Area
Swapped r
PRINT r.Label

DIM tree AS Node, k AS LONG
tree = NEW Node(50)
k = 7
FOR i = 1 TO 20: k = (k * 37 + 11) MOD 101: tree.Insert k: NEXT
PRINT tree.Walk
PRINT tree.Depth

DIM st AS Stack
st = NEW Stack
st.Top = NOTHING
st.Push(1).Push(2).Push(3)
PRINT st.Count; st.Pop; st.Pop; st.Count; st.Pop; st.Top IS NOTHING

SYSTEM

SUB Grow (q AS Rect)
    q.Size = q.Size + 1
END SUB

SUB Swapped (q AS Rect)
    q = NEW Square(9)
    q.Label = "local"
END SUB
