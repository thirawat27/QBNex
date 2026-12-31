$CONSOLE:ONLY
'$IMPORT:'oop.class'

CLASS Item
    Name AS STRING
    N AS LONG

    CONSTRUCTOR (nm AS STRING, k AS LONG)
        ME.Name = nm
        ME.N = k
    END CONSTRUCTOR

    METHOD Fail
        DIM z AS LONG, t AS Item
        t = NEW Item("temp", 1)
        ME.N = 5 \ z
        PRINT "resumed in "; ME.Name; t.N
    END METHOD
END CLASS

TYPE Box
    Id AS LONG
    It AS Item
END TYPE

DIM a AS Item, b AS Item, i AS LONG
a = NEW Item("a", 1)
b = NEW Item("b", 2)
SWAP a, b
PRINT a.Name; b.Name

REDIM list(1 TO 2) AS Item
list(1) = a: list(2) = b
REDIM _PRESERVE list(1 TO 3) AS Item
list(3) = NEW Item("c", 3)
PRINT Total(list()); list(1) = a
DIM it AS Item: FOR EACH it IN list
    PRINT it.Name;
NEXT
PRINT
SWAP list(1), list(3)
PRINT list(1).Name; list(3).Name
ERASE list
PRINT a.Name; b.Name

DIM x AS Box, y AS Box
x.Id = 1: x.It = a
y = x
y.It.N = 77
PRINT x.It.N; a.N; x.It = y.It

FOR i = 1 TO 3: Counter: NEXT
PRINT Down(3).Name

ON ERROR GOTO trouble
a.Fail
PRINT "after"
b = NOTHING
PRINT b.N
PRINT "end"
SYSTEM

trouble:
PRINT "error"; ERR
RESUME NEXT

FUNCTION Total (v() AS Item) AS LONG
    DIM i AS LONG, s AS LONG
    FOR i = LBOUND(v) TO UBOUND(v): s = s + v(i).N: NEXT: Total = s
END FUNCTION

SUB Counter
    STATIC c AS Item
    c.N = c.N + 1
    PRINT c.N;
    IF c.N = 3 THEN PRINT
END SUB

FUNCTION Down (k AS LONG) AS Item
    IF k = 0 THEN
        Down = NEW Item("bottom", 0)
    ELSE
        Down = Down(k - 1)
        Down.Name = Down.Name + STR$(k)
    END IF
END FUNCTION
