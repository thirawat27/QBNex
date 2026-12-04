$CONSOLE:ONLY
' A C varargs function: a last "..." parameter takes any number of extra
' arguments, passed with the C default promotions (INTEGER becomes LONG,
' SINGLE becomes DOUBLE). More doubles than fit in registers go on the stack.
DECLARE LIBRARY
    FUNCTION sprintf& (BYVAL buf AS _OFFSET, fmt AS STRING, ...)
END DECLARE
b$ = SPACE$(200)
DIM i AS INTEGER, l AS LONG, q AS _INTEGER64, s AS SINGLE, d AS DOUBLE
i = -42: l = 123456: q = 1099511627776: s = 1.25: d = 2.5
n& = sprintf(_OFFSET(b$), "%d|%d|%lld|%.2f|%.2f|%s" + CHR$(0), i, l, q, s, d, "abc" + CHR$(0))
PRINT LEFT$(b$, n&); n&
n& = sprintf(_OFFSET(b$), "%.1f %.1f %.1f %.1f %.1f %.1f %.1f %.1f %.1f %.1f|%d" + CHR$(0), 1#, 2#, 3#, 4#, 5#, 6#, 7#, 8#, 9#, 10#, 7)
PRINT LEFT$(b$, n&); n&
n& = sprintf(_OFFSET(b$), "no extras" + CHR$(0))
PRINT LEFT$(b$, n&); n&
n& = sprintf(_OFFSET(b$), "%x %c" + CHR$(0), 255, 65)
PRINT LEFT$(b$, n&)
SYSTEM
