DIM g(1 TO 3, 1 TO 3) AS LONG
first g()
SYSTEM
SUB first (a() AS LONG)
    PRINT UBOUND(a, 2)
    PRINT a(1)
END SUB
