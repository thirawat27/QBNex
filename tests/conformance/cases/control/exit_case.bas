$CONSOLE:ONLY
' EXIT CASE leaves the CASE block: a plain SELECT CASE is over, SELECT EVERYCASE goes on
' with its next CASE. (It did nothing: the rest of the block ran.)
FOR i = 1 TO 2
    SELECT CASE i
        CASE 1
            PRINT "one"
            EXIT CASE
            PRINT "wrong"
        CASE 2
            IF i = 2 THEN PRINT "two": EXIT CASE
            PRINT "wrong"
        CASE ELSE
            PRINT "wrong"
    END SELECT
    PRINT "after"; i
NEXT
SELECT EVERYCASE 1
    CASE 1
        PRINT "a"
        EXIT CASE
        PRINT "wrong"
    CASE 2
        PRINT "wrong"
    CASE 1
        PRINT "b"
        SELECT CASE 5
            CASE 5
                PRINT "inner"
                EXIT CASE
                PRINT "wrong"
        END SELECT
        PRINT "c"
        IF i > 0 THEN EXIT CASE
        PRINT "wrong"
    CASE 1
        PRINT "last"
        EXIT CASE
        PRINT "wrong"
END SELECT
SELECT EVERYCASE 7
    CASE 7
        FOR k = 1 TO 3
            IF k = 2 THEN EXIT CASE
            PRINT "k"; k
        NEXT
        PRINT "wrong"
    CASE ELSE
        PRINT "wrong"
END SELECT
SELECT CASE 9
    CASE 1
    CASE ELSE
        PRINT "else"
        EXIT CASE
        PRINT "wrong"
END SELECT
PRINT "done"
SYSTEM
