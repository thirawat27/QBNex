$CONSOLE:ONLY
'a negative &H, &O or &B number is one value: its sign comes before a power
CONST a = &HFFFE ^ 2, b = -&HFFFE ^ 2, c = 5 - &HFFFE ^ 2, d = 3 * &HFFFFFFFE& ^ 3, e = 2 ^ &HFFFE
DIM v(8) AS LONG
x = &HFFFE
PRINT &HFFFE ^ 2; x ^ 2; a; -&HFFFE ^ 2; -x ^ 2; b
PRINT 5 - &HFFFE ^ 2; 5 - x ^ 2; c; 3 * &HFFFFFFFE&  ^ 3; 3 * x ^ 3; d
PRINT 2 ^ &HFFFE; 2 ^ x; e; &O177775 ^ 2; &HFFFE ^ &HFFFF; (&HFFFE) ^ 2; &HFFFE + 2 ^ 2
v(&HFFFE ^ 2) = 7: PRINT v(4); 10 MOD &HFFFD ^ 1; NOT &HFFFE ^ 2
SYSTEM
