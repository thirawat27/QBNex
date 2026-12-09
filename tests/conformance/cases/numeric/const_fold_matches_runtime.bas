$CONSOLE:ONLY
' A CONST folded at compile time is the value the same expression gives at run time.
CONST d2r# = _D2R(1), r2d# = _R2D(1), d2g# = _D2G(1)
CONST g2d# = _G2D(1), r2g# = _R2G(1), g2r# = _G2R(1)
x# = 1
PRINT d2r# = _D2R(x#); r2d# = _R2D(x#); d2g# = _D2G(x#)
PRINT g2d# = _G2D(x#); r2g# = _R2G(x#); g2r# = _G2R(x#)
PRINT r2g# > 63 AND r2g# < 64; g2r# > .0157 AND g2r# < .0158
' \ and MOD round the divisor before the zero test: 0.6 is 1, 1.5 is 2.
CONST q = 5 \ 0.6, m = 7 MOD 0.6, h = 9 \ 1.5
d = 0.6
PRINT q; 5 \ d; m; 7 MOD d; h
SYSTEM
