$CONSOLE:ONLY
' Tabs are blanks like any other: in front of a line, after THEN, in a DEF FN
'$IMPORT:'oop.class'
$LET MODE = 2
CLASS Counter
	n AS LONG
	METHOD Add (k AS LONG)
		ME.n = ME.n + k
	END METHOD
	METHOD Twice (k AS LONG)
		IF k > 0 THEN	ME.Add(k): ME.Add(k)
	END METHOD
END CLASS
DIM d AS Counter
	d.Add(1)
IF 1 THEN	d.Twice(2)
PRINT d.n
	$IF MODE = 2 THEN
	PRINT "two"
	$ELSE
	PRINT "not two"
	$END IF
DEF FNsum(x	AS LONG, y)	=	x + y
PRINT FNsum(2, 3)
READ a, b: PRINT a; b
SYSTEM
SUB after
END SUB
	DATA 7, 8
