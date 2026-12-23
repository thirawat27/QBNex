$CONSOLE:ONLY
' SQR in a CONST is a function: it comes before ^ and a minus sign.
CONST a = 2 ^ SQR(4), b = 2 ^ -SQR(4), c = SQR(16) ^ 2, d = -SQR(9), e = 3 * SQR(4) ^ 2, f = SQR(SQR(16))
CONST g = 2 ^ SQR(4) ^ 2, h = SQR(9) + SQR(4), i = 1 - SQR(4)
PRINT a; b; c; d; e; f; g; h; i
x = 4
PRINT 2 ^ SQR(x); 2 ^ -SQR(x); SQR(16) ^ 2; -SQR(9); 3 * SQR(x) ^ 2; SQR(SQR(16)); 2 ^ SQR(x) ^ 2; SQR(9) + SQR(x); 1 - SQR(x)
SYSTEM
