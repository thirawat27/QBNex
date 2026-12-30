$CONSOLE:ONLY
$NOPREFIX
CONST a = ARCSEC(2), b = ARCCSC(2), c = ARCCOT(2), d = SEC(1), e = CSC(1), f = COT(1)
PRINT USING "##.######"; a; b; c; d; e; f
CONST g = ROUND(2.6) + ARCSEC(2) * 0, h = SEC(0) + ARCSEC(1)
PRINT g; h
SYSTEM
