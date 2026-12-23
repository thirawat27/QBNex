$CONSOLE:ONLY
' _COTH, _SECH, _CSCH, _ARCSEC and _ARCCSC against their definitions, with the
' arguments they have no value for (error 5)
DIM x AS DOUBLE
ON ERROR GOTO failed
FOR i = 1 TO 7
    READ x
    PRINT x;
    PRINT USING " ##.######## ##.######## ##.########"; _COTH(x); _SECH(x); _CSCH(x)
NEXT
FOR i = 1 TO 5
    READ x
    PRINT x;
    PRINT USING " ##.######## ##.########"; _ARCSEC(x); _ARCCSC(x)
NEXT
PRINT "far out:"; _COTH(50); _COTH(-800); _SECH(800); _CSCH(-800)
PRINT _SECH(100) > 0; _SECH(100) < 1E-43; _CSCH(100) > 0; _CSCH(100) < 1E-43
PRINT "near 0:"; ABS(_CSCH(1E-10) / 1E10 - 1) < 1E-12; ABS(_COTH(1E-10) / 1E10 - 1) < 1E-12
PRINT "no value:"
PRINT "coth 0"; _COTH(0)
PRINT "csch 0"; _CSCH(0)
PRINT "arcsec .5"; _ARCSEC(.5)
PRINT "arcsec 0"; _ARCSEC(0)
PRINT "arccsc -.5"; _ARCCSC(-.5)
PRINT "done"
SYSTEM
failed:
PRINT " error"; ERR
RESUME NEXT
DATA .5,1,2,3,-.5,-2,20
DATA 1,2,10,-1,-2
