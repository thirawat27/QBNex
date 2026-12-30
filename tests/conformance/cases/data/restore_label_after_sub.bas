$CONSOLE:ONLY
' Labels and DATA after a SUB: RESTORE reads the DATA that follows its label, wherever
' the label stands: alone in its line, before DATA, before other code, as a line number.
READ a, b: PRINT "first"; a; b
First
Second
GOSUB later
RESTORE 100: READ a, b: PRINT "100"; a; b
END

SUB First
    RESTORE two: READ a, b: PRINT "two"; a; b
    RESTORE three: READ a, b, c$: PRINT "three"; a; b; c$
END SUB

one:
DATA 1,2

SUB Second
    DATA 90,91
    RESTORE one: READ a, b, c, d: PRINT "one"; a; b; c; d
    RESTORE later: READ a, b: PRINT "later"; a; b
END SUB

two: ' a comment with DATA 7,8 in it
DATA 3,4
three: DATA 5,6,"a: b"
100 DATA 7,8: DATA 9
later: PRINT "in later": DATA 10,11: PRINT "still in later"
DATA 12
RETURN
