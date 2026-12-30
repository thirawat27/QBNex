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
' fields after a tab are copied around an inherited method
CLASS Base2
	x AS LONG
	METHOD SetIt ()
		ME.x = 7
	END METHOD
END CLASS
CLASS Child2 EXTENDS Base2
	y AS LONG
END CLASS
DIM c AS Child2
c.SetIt
PRINT c.x
' loops, arrays, SELECT and jumps inside a TRY
FOR j = 1 TO 2
	TRY
		FOR i = 1 TO 3
			IF i = 2 THEN EXIT FOR
		NEXT	i
		ERROR 5
	CATCH e
		PRINT "caught"; j
	END TRY
NEXT
	DIM g(1 TO 2, 1 TO 2) AS LONG
	g(2, 2) = 4
	FOR EACH v IN g
		PRINT v;
	NEXT
	PRINT
n = 2: i = 1: z = 3
TRY
	SELECT CASE 1
		CASE 1: PRINT "one"
	END SELECT
	ON n GOTO first, second
	first: PRINT "first"
	second: PRINT "second"
	IF(i = 1) GOTO past
	PRINT "not here"
	past: IF 5 \ z GOTO done
	PRINT "not here"
	done: PRINT "done"
CATCH e
	PRINT "error"; e
END TRY
READ a, b: PRINT a; b
SYSTEM
SUB after
END SUB
	DATA 7, 8
