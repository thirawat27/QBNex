$CONSOLE:ONLY
' The index of an array element in an argument is evaluated once, also when the argument is
' an expression or of another type than the parameter.
TYPE item
    n AS INTEGER
    label AS STRING * 4
END TYPE
DIM a(3) AS INTEGER, s(3) AS STRING * 5, t(3) AS item, b(3) AS INTEGER
a(1) = 4: a(2) = 5: s(1) = "abc": t(1).n = 7: t(1).label = "xy": b(1) = 2
show a(f(1)) + 1
show a(f(1))
show t(f(1)).n * 2
show a(b(f(1))) + a(f(1) + f(1))
length s(f(1))
length t(f(1)).label
PRINT g(a(f(1)) + 1); g(a(f(1))); LEN(s(f(1))); LEN(t(f(1)).label)
word a(f(1)): PRINT a(1)
SYSTEM

FUNCTION f (n)
    PRINT "f";
    f = n
END FUNCTION
FUNCTION g (n AS LONG)
    g = n
END FUNCTION
SUB show (n AS LONG)
    PRINT n
END SUB
SUB length (n AS STRING)
    PRINT LEN(n)
END SUB
SUB word (n AS INTEGER)
    n = n + 1
END SUB
