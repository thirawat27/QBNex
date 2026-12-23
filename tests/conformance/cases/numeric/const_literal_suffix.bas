$CONSOLE:ONLY
' A type symbol after a number in a CONST expression belongs to that number only: the
' value is the one the same expression has at run time.
CONST a1 = 5 / 3~&, a2 = 10 / 4&&, a3 = NOT 0~&, a4 = NOT 255~%%, a5 = 7 * 3%% + 1
CONST b1 = 5 XOR 3%, b2 = 5 AND 3%, b3 = 5 MOD 3%, b4 = 5 OR 3&, b5 = 5 MOD 3&, b6 = 5 XOR 3&&
CONST b7 = 5 IMP 3%, b8 = NOT 3%, b9 = 5 XOR 0~&, c1 = 5 EQV 3%%, c2 = 9 \ 2&, c3 = 2 ^ 3%
CONST d1 = 1 + 2% * 3&, d2 = (1% + 2) * 3~%, d3 = -3% + 5&, d4 = 10% - 3% - 2%, d5 = 6 > 5%, d6 = 6 <= 5&
CONST f1 = 5 AND &HFF, f2 = 1 XOR &HF0&, f3 = _RGB32(1%, 2%, 3%) AND 255, f4 = _RGB32(1%, 2%, 3%) = _RGB32(1, 2, 3)
CONST f5# = SIN(1%), f6# = SIN(1)
CONST e1 = 300%% + 1, e2 = 1.5! * 2, e3 = 2.5# / 2#, e4 = ABS(-3%) + 1, e5 = 5 + -3%
x# = 5: y# = 10
PRINT a1; x# / 3~&; a2; y# / 4&&; a3; NOT 0~&; a4; NOT 255~%%; a5
PRINT b1; x# XOR 3%; b2; x# AND 3%; b3; x# MOD 3%; b4; x# OR 3&; b5; x# MOD 3&; b6; x# XOR 3&&
PRINT b7; x# IMP 3%; b8; NOT 3%; b9; x# XOR 0~&; c1; x# EQV 3%%; c2; 9 \ 2&; c3; 2 ^ 3%
PRINT d1; d2; d3; d4; d5; d6
PRINT 1 + 2% * 3&; (1% + 2) * 3~%; -3% + 5&; 10% - 3% - 2%; 6 > 5%; 6 <= 5&
PRINT f1; f2; f3; f4; f5# = f6#
PRINT e1; e2; e3; e4; e5
SYSTEM
