$CONSOLE:ONLY
' &H, &O and &B numbers in CONST expressions, also in brackets, in functions and before AND.
CONST a1 = SQR(ABS(&H1000&)), a2 = ABS(&HFFFF&), a3 = (&HFFFF) + 1, a4 = ABS(&HFFFF), a5 = (&HFFFF~%) + 0
CONST b1 = &HF AND 3, b2 = (&HFA AND &HF0) \ 2, b3 = NOT &HF, b4 = INT(&H10 / 5), b5 = 1 + (&HA OR &H5) * 2
CONST c1 = (&B101) + (&B11), c2 = ABS(&O17) * 2, c3 = ABS(&B1111&&), c4 = (&HFFFFFFFFFFFFFFFF~&&) / 1
CONST d1 = _RED32(&HFF102030), d2 = _BLUE32(&HFF102030~&), d3 = ABS(&H7FFFFFFF&), d4 = (&H80000000~&) + 1
PRINT a1; SQR(ABS(&H1000&)); a2; ABS(&HFFFF&); a3; (&HFFFF) + 1; a4; ABS(&HFFFF); a5; (&HFFFF~%) + 0
PRINT b1; &HF AND 3; b2; (&HFA AND &HF0) \ 2; b3; NOT &HF; b4; INT(&H10 / 5); b5; 1 + (&HA OR &H5) * 2
PRINT c1; (&B101) + (&B11); c2; ABS(&O17) * 2; c3; ABS(&B1111&&); c4; (&HFFFFFFFFFFFFFFFF~&&) / 1
PRINT d1; _RED32(&HFF102030); d2; _BLUE32(&HFF102030~&); d3; ABS(&H7FFFFFFF&); d4; (&H80000000~&) + 1
CONST e1 = 5 - &HFFFF, e2 = -&HFFFF, e3 = (&HF0%%) + 1, e4 = (&HF`4) * 2, e5 = &O177777 + 0, e6 = (&HFFFFFFFFFFFFFFFF) \ 1
PRINT e1; 5 - &HFFFF; e2; -&HFFFF; e3; (&HF0%%) + 1; e4; (&HF`4) * 2; e5; &O177777 + 0; e6
CONST f1 = 5`4 + 0, f2 = 3`4 * 2, f3 = 5~`4 + 1, f4 = &HF~`4 + 1, f5 = &HF`4 + 1, f6 = 5`4
PRINT f1; 5`4 + 0; f2; 3`4 * 2; f3; 5~`4 + 1; f4; &HF~`4 + 1; f5; &HF`4 + 1; f6; 5`4
SYSTEM
