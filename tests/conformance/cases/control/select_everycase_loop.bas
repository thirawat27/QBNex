$CONSOLE:ONLY
' CASE ELSE of a SELECT EVERYCASE runs when no CASE matched this time, whatever matched the
' last time the statement ran.
FOR i = 1 TO 4
    SELECT EVERYCASE i
        CASE 1: PRINT i; "one"
        CASE 1, 3: PRINT i; "odd"
        CASE ELSE: PRINT i; "other"
    END SELECT
NEXT
SELECT EVERYCASE 1
    CASE ELSE: PRINT "only"
END SELECT
FOR i = 1 TO 2
    SELECT EVERYCASE i
        CASE 1
            SELECT EVERYCASE 5
                CASE 5: PRINT "inner"
                CASE ELSE: PRINT "wrong"
            END SELECT
        CASE ELSE: PRINT "outer else"; i
    END SELECT
NEXT
SYSTEM
