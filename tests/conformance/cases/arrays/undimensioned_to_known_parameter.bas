$CONSOLE:ONLY
'Arrays declared without dimensions, passed to a parameter known from another call
DIM a(1 TO 2) AS STRING, b() AS STRING, m(1, 1) AS LONG, k() AS LONG
Fill a(): Fill b()
PRINT b(1); b(2); UBOUND(b)
Grid m(): Grid k()
PRINT k(2, 3); UBOUND(k, 2)
Local2
SUB Fill (l() AS STRING)
    REDIM l(1 TO 2) AS STRING
    l(1) = "one": l(2) = "two"
END SUB
SUB Grid (g() AS LONG)
    REDIM g(2, 3) AS LONG
    g(2, 3) = 23
END SUB
SUB Local2
    DIM c() AS STRING
    Fill c()
    PRINT c(2)
END SUB
