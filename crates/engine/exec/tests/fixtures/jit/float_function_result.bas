'a FUNCTION AS _FLOAT called from a hot loop: the result is two registers
$CONSOLE:ONLY
DIM i AS LONG
FOR i = 1 TO 3000
    s# = s# + half##(i)
NEXT
PRINT s#
END
FUNCTION half## (n AS LONG)
    half## = n / 2
END FUNCTION
