DIM g(1 TO 3, 1 TO 3) AS LONG
first g()
SYSTEM
SUB first (a() AS LONG)
    second a()
END SUB
SUB second (b() AS LONG)
    PRINT b(1)
END SUB
