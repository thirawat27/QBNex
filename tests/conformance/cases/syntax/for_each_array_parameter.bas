$CONSOLE:ONLY
'the parameter a() has the dimensions of the array that is passed, not those of the array a
'of the module
DIM a(1, 2) AS INTEGER, b(2) AS INTEGER, c(1, 1) AS INTEGER, d(1, 2) AS LONG
b(1) = 5: c(1, 0) = 7: d(1, 2) = 9
FOR EACH x IN a: n = n + 1: NEXT
PRINT n
Show b()
ShowAll c()
ShowSame d()
SUB Show (a() AS INTEGER)
    FOR EACH x IN a(): PRINT x;: NEXT
    PRINT
END SUB
SUB ShowAll (list() AS INTEGER)
    FOR EACH x IN list(): PRINT x;: NEXT
    PRINT
END SUB
SUB ShowSame (d&())
    FOR EACH x IN d&(): PRINT x;: NEXT
    PRINT
END SUB
