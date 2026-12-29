$CONSOLE:ONLY
' Numbers with an exponent in CONST expressions that call a function or use _PI.
CONST a = SQR(1E6), b = SQR(1D+6), c = 2.5E-1 * SQR(4), d = 1E3 * _PI
CONST e = ABS(-12.5E3), f = SGN(3) * 2.5E1, g = 1E2 OR SGN(5), h = 1E3 * 2
CONST size = 4, i = size * 1E2 + INT(1.5E0), j = .5E1 * SQR(4)
PRINT a; b; c; d
PRINT e; f; g; h
PRINT i; j
