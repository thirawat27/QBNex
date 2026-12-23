$CONSOLE:ONLY
' Module code after a SUB calls procedures with OPTIONAL parameters that are declared later:
' as an expression, a statement, with CALL, nested, in a line made by TRY and FOR EACH.
SUB T
END SUB
PRINT F$("a"); F$("b", 2); F$(F$("c"))
Show
Show "x"
CALL Show("y")
Show "z", 9
DIM n(1 TO 2) AS LONG
n(1) = 10: n(2) = 20
FOR EACH v IN n()
    PRINT F$("n");
NEXT
PRINT
TRY
    PRINT F$("t"): Show "t"
    ERROR 5
CATCH e
    PRINT "caught"; e; F$("e")
END TRY
PRINT $"{F$("i")}"
SYSTEM
FUNCTION F$ (a AS STRING, OPTIONAL b AS LONG = 7)
    F$ = "[" + a + LTRIM$(STR$(b)) + "]"
END FUNCTION
SUB Show (OPTIONAL s AS STRING = "def", OPTIONAL k AS LONG = 3)
    PRINT s; k
END SUB
