$CONSOLE:ONLY
' WHILE( and IF( without a space are the same statements to TRY as with one.
i = 1
WHILE i < 9
    TRY
        WHILE(i < 5)
            i = i + 1: IF i = 3 THEN EXIT WHILE
        WEND
        PRINT "x"; i
        ERROR 5
    CATCH
        PRINT "caught"; ERR: EXIT WHILE
    END TRY
WEND
FOR i = 1 TO 2
    TRY
        IF(i = 1) GOTO out1
        PRINT "body"; i
    CATCH e
        PRINT "caught"; e
    END TRY
    out1:
NEXT
ON ERROR GOTO handler
WHILE(n < 3)
    n = n + 1
    TRY
        EXIT WHILE
    CATCH e
        PRINT "wrong: caught"; e
    END TRY
WEND
ERROR 53
PRINT "end"; n
SYSTEM
handler:
PRINT "main handler"; ERR
RESUME NEXT
