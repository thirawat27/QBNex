$CONSOLE:ONLY
'a minus after a word operator is applied after the power, as at run time
CONST a = 30 AND -3 ^ 2, b = 1 OR -2 ^ 2, c = NOT -2 ^ 2, d = 5 MOD -2 ^ 2
CONST e = 6 XOR -2 ^ 2, f = 6 EQV -2 ^ 2, g = 6 IMP -2 ^ 2
CONST h = 1E-2 ^ 2, i = 2D-1 ^ 2, j = &HAE-2 ^ 2
PRINT a; 30 AND -3 ^ 2; b; 1 OR -2 ^ 2; c; NOT -2 ^ 2; d; 5 MOD -2 ^ 2
PRINT e; 6 XOR -2 ^ 2; f; 6 EQV -2 ^ 2; g; 6 IMP -2 ^ 2
PRINT ABS(h - .0001) < 1D-9; ABS(i - .04) < 1D-9; j; &HAE - 2 ^ 2
SYSTEM
