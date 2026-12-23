$CONSOLE:ONLY
' An array element is a value like any other in $"{...}", _TOSTR$, _IIF and the extra
' arguments of a variadic library function.
DECLARE LIBRARY
    FUNCTION snprintf& (buffer AS STRING, BYVAL size AS _OFFSET, format AS STRING, ...)
END DECLARE
TYPE point
    x AS INTEGER
    label AS STRING
END TYPE
DIM a(2, 2) AS LONG, s(2) AS STRING, f(1) AS STRING * 3, p(1) AS point, z(3) AS DOUBLE
a(1, 2) = 42: s(0) = "zero": s(1) = "one": f(1) = "fix": p(1).x = 5: p(1).label = "dot": z(0) = 1.5
i = 1
PRINT $"{a(1, 2)} {s(i)} {s(0)} {f(1)} {p(1).x} {p(i).label} {z(0)}"
PRINT _TOSTR$(a(1, 2)); _TOSTR$(s(0)); _TOSTR$(z(0)); _TOSTR$(p(1).x)
PRINT _IIF(i, a(1, 2), 2); _IIF(0, 1, z(0)); _IIF(a(1, 2) > 5, s(1), s(0)); _IIF(s(0) = "", 1, a(0, 0))
b$ = SPACE$(40)
n = snprintf(b$, 40, "%d-%g-%s" + CHR$(0), a(1, 2), z(0), s(0) + CHR$(0))
PRINT LEFT$(b$, n)
SYSTEM
