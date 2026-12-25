$CONSOLE:ONLY
'Calls of procedures whose arguments are all OPTIONAL, without them
DIM a AS LONG, e2 AS LONG, elsewhere AS LONG
a = 1: elsewhere = 7: e2 = 3
IF a = 1 THEN Show ELSE PRINT "no"
IF a = 2 THEN Show ELSE Show 2
IF a = 1 THEN Show elsewhere ELSE PRINT "no"
IF a = 1 THEN Show e2 ELSE Show
IF a = 2 THEN Show: Show 5 ELSE Show: Show 9
IF a = 1 THEN Text "x" ELSE Text
IF a = 1 THEN Text ELSE Text "y"
Show
Show 4: Show : Show 6
CALL Show
PRINT F = 5; F = 3; F(5) = 5; 3 = F
IF F = 3 THEN PRINT "three"
IF 1 = 1 AND F = 3 THEN PRINT "three again"
DO: a = a + 1: LOOP UNTIL F = 3
a = F: PRINT a
LET a = F: PRINT a
PRINT G$ = "g"; G$("h") = "g"
PRINT Fact(5)
SUB Show (OPTIONAL n AS LONG = -1)
PRINT "show"; n
END SUB
SUB Text (OPTIONAL s AS STRING = "none")
PRINT "text "; s
END SUB
FUNCTION F& (OPTIONAL a AS LONG = 3)
F& = a
IF a = 100 THEN LET F& = 1
END FUNCTION
FUNCTION G$ (OPTIONAL s AS STRING = "g")
G$ = s
END FUNCTION
FUNCTION Fact& (OPTIONAL n AS LONG = 1)
IF n < 2 THEN Fact& = 1 ELSE Fact& = n * Fact&(n - 1)
END FUNCTION
