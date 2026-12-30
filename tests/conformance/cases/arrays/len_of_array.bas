$CONSOLE:ONLY
' LEN of a whole array is the bytes of all its elements, LEN of an element those of one.
TYPE pair
    x AS LONG
    y AS INTEGER
END TYPE
DIM a(3) AS LONG, s(3) AS STRING * 5, p(1, 2) AS pair
REDIM d(9) AS DOUBLE
PRINT LEN(a()); LEN(s()); LEN(p()); LEN(d())
PRINT LEN(a(1)); LEN(s(1)); LEN(p(1, 1)); LEN(d(1))
REDIM d(99) AS DOUBLE: PRINT LEN(d())
SYSTEM
