$CONSOLE:ONLY
10 TRY
20 ERROR 5
30 PRINT "no"
40 CATCH e
50 PRINT "caught"; e: GOTO 60
REM a remark: TRY
60 END TRY
FOR i = 1 TO 3
    TRY
        IF i = 2 THEN EXIT FOR ELSE PRINT "pass"; i: ERROR 6: PRINT "no"
    CATCH e
        PRINT "e"; e
    END TRY
NEXT
PRINT "i ="; i
SYSTEM
