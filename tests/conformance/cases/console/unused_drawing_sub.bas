' No $CONSOLE: a program that cannot reach a statement that draws is a console
' program. The procedures of a module it does not call do not make it one with a
' window, whose PRINT is not standard output ($IMPORT of the package dataframe did).
PRINT "text "; Twice&(21)
SYSTEM

FUNCTION Twice& (n AS LONG)
    Twice& = n * 2
END FUNCTION

SUB DrawChart
    LINE (0, 0)-(10, 10), 4
    IF POINT(5, 5) = 4 THEN DrawFrame
END SUB

SUB DrawFrame
    CLS
    DrawChart
END SUB
