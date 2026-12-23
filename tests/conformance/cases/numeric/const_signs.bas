$CONSOLE:ONLY
' Signs, minus and chained comparisons in CONST expressions give what they give at run time.
CONST a1 = 1 OR 2 - 1, a2 = 5 XOR 0 - 5, a3 = NOT -(0 IMP 5), a4 = -(-(100##)) - 100##, a5 = 12 = 3 = 7
CONST b1 = 5 < 7 AND -7 EQV 5 - 5, b2 = -100 IMP -127 * -127 > -2, b3 = 3 AND -1 - 1, b4 = 2 ^ -1 - 1
CONST b5 = 127 = 11.5 = 7, b6 = 5 - (-3), b7 = -(-5), b8 = 8 MOD -3 - 1
CONST c1 = 1 / 1000000, c2 = 3 / 1000000000
PRINT a1; 1 OR 2 - 1; a2; 5 XOR 0 - 5; a3; NOT -(0 IMP 5); a4; -(-(100##)) - 100##; a5; 12 = 3 = 7
PRINT b1; 5 < 7 AND -7 EQV 5 - 5; b2; -100 IMP -127 * -127 > -2; b3; 3 AND -1 - 1; b4; 2 ^ -1 - 1
PRINT b5; 127 = 11.5 = 7; b6; 5 - (-3); b7; -(-5); b8; 8 MOD -3 - 1
PRINT c1; 1 / 1000000; c2; 3 / 1000000000
SYSTEM
