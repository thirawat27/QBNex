$CONSOLE:ONLY
' _FLOAT arguments and results of C library functions are C long double:
' x87 extended on x86-64 Linux and macOS, IEEE quad on AArch64 Linux, double
' on Windows and Apple AArch64, where long double is double (sqrtl is sqrt).
$IF WIN THEN
    DECLARE LIBRARY
        FUNCTION sqrtl## ALIAS "sqrt" (BYVAL x AS _FLOAT)
    END DECLARE
$ELSE
    DECLARE LIBRARY
        FUNCTION sqrtl## (BYVAL x AS _FLOAT)
    END DECLARE
$END IF
DECLARE LIBRARY
    FUNCTION sprintf& (BYVAL buf AS _OFFSET, fmt AS STRING, ...)
END DECLARE
DIM x AS _FLOAT
x = 2.25
PRINT sqrtl(16), sqrtl(x), sqrtl(0)
r## = sqrtl(2)
PRINT ABS(r## * r## - 2) < 1E-15
b$ = SPACE$(64)
n& = sprintf(_OFFSET(b$), "%.3Lf %.2f" + CHR$(0), x / 18, 0.5)
PRINT LEFT$(b$, n&)
SYSTEM
