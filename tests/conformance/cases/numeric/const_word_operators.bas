$CONSOLE:ONLY
' Names of CONSTs next to operators that are words, and as arguments of a function
CONST a = 6, b = 3
CONST c = ABS(a AND b), d = (a OR 8) XOR b, e = ABS(NOT a), f = (a MOD b) + (7 MOD b)
CONST g = _RGB32(a, b, a), h~& = _RGB32(a, b, a, a), k = _ROUND(a / b EQV b)
PRINT c; d; e; f; k
PRINT HEX$(g); " "; HEX$(h~&)
SYSTEM
