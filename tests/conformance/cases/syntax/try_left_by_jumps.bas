$CONSOLE:ONLY
' THEN 100, ELSE 110, ON n GOTO, IF x GOTO and RETURN leave a TRY body as GOTO does: the
' handler set before the TRY is in force again. (It was left set, and it swallowed every
' later error.)
ON ERROR GOTO outer
TRY
    IF 1 THEN 100
CATCH e
    PRINT "wrong"
END TRY
100 ERROR 11
TRY
    IF 0 THEN PRINT "wrong" ELSE 110
CATCH e
    PRINT "wrong"
END TRY
110 ERROR 12
x = 2
TRY
    ON x GOTO one, two
CATCH e
    PRINT "wrong"
END TRY
one: PRINT "wrong"
two: ERROR 13
x = 3
TRY
    ON x GOTO one, two
    PRINT "not taken"
    ERROR 5
CATCH e
    PRINT "caught"; e
END TRY
ERROR 14
x = 1
TRY
    IF x GOTO three
CATCH e
    PRINT "wrong"
END TRY
three: ERROR 15
GOSUB work
ERROR 16
TRY
    TRY
        IF x THEN 120
    CATCH e
        PRINT "wrong"
    END TRY
CATCH e
    PRINT "wrong"
END TRY
120 ERROR 17
' jumps that stay inside
TRY
    IF x THEN 130
    PRINT "wrong"
130 ON x GOTO four
    PRINT "wrong"
four:
    GOSUB five
    GOTO six
five:
    PRINT "five"
    RETURN
six:
    ERROR 6
    PRINT "wrong"
CATCH e
    PRINT "inside"; e
END TRY
ERROR 18
PRINT "end"
SYSTEM
work:
TRY
    IF x THEN RETURN
CATCH e
    PRINT "wrong"
END TRY
RETURN
outer:
PRINT "outer"; ERR
RESUME NEXT
