$CONSOLE:ONLY
' A CONST is evaluated with more digits than a DOUBLE has: it is the nearest DOUBLE to the
' value of its expression.
CONST a = 1D-3, b# = 1# / 300, c# = 1# / 3000, d# = 1# / 30000, e# = 0.05# * 3, f# = .1# + .2#
CONST g# = 1D-7 / 3, h# = 1D-9 + 1D-10, i# = 1D+16 / 7, j# = 1D+17 / 7, k# = 1D+300 / 7, l# = 1D-300 / 7
CONST m# = 1## / 300, n# = 2# / 3, o# = 123456.789# * 10, p# = -1# / 700, q# = 1D+20 / 3, r! = 1 / 300
one# = 1
PRINT a
PRINT b# = one# / 300; c# = one# / 3000; d# = one# / 30000; e# = .15#; f# = .3#
PRINT g# = one# * 1D-7 / 3; h# = 1.1D-9; i# = one# * 1D+16 / 7; j# = one# * 1D+17 / 7
PRINT k# = one# * 1D+300 / 7; l# = one# * 1D-300 / 7; n# = one# * 2 / 3; o# = 1234567.89#
PRINT p# = -one# / 700; q# = one# * 1D+20 / 3; r! = CSNG(one# / 300)
PRINT ABS(m# - one# / 300) < 1D-18
' and written into an expression again
CONST s# = b# * 3, t# = f# - .3#, u# = g# + g#, v = 1 / 1000000, w# = 1.2345678901234567#
PRINT s# = one# / 300 * 3; t#; u# = 2 * (one# * 1D-7 / 3); v; w# = 1.2345678901234567#
SYSTEM
