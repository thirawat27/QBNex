$CONSOLE:ONLY
' An error in the condition of a one-line IF in a TRY body leaves the body: the THEN part
' does not run.
DIM a(3)
i = 9: z = 0
TRY
    IF a(i) = 0 THEN PRINT "wrong"
CATCH e
    PRINT "c"; e
END TRY
TRY
    IF 1 \ z = 0 THEN PRINT "wrong" ELSE PRINT "wrong too"
CATCH e
    PRINT "c"; e
END TRY
TRY
    IF bad(1) THEN PRINT "wrong": PRINT "wrong"
CATCH e
    PRINT "c"; e
END TRY
TRY
    IF i = 9 THEN IF 1 \ z THEN PRINT "wrong" ELSE PRINT "wrong"
CATCH e
    PRINT "c"; e
END TRY
TRY
    IF 1 \ z GOTO there
CATCH e
    PRINT "c"; e
END TRY
TRY
    IF 1 \ z THEN 200
    PRINT "wrong"
CATCH e
    PRINT "c"; e
END TRY
TRY
    IF i = 9 THEN PRINT "then" ELSE PRINT "wrong"
    IF i = 8 THEN PRINT "wrong" ELSE PRINT "else"
    IF 1 \ z THEN
        PRINT "wrong"
    ELSEIF i = 9 THEN
        PRINT "wrong"
    END IF
CATCH e
    PRINT "c"; e
END TRY
PRINT "end"
SYSTEM
there: PRINT "wrong": SYSTEM
200 PRINT "wrong": SYSTEM
FUNCTION bad (n)
    ERROR 7
    bad = 1
END FUNCTION
