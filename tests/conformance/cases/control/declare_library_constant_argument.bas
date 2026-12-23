$CONSOLE:ONLY
' A library function that writes into a literal or CONST argument writes into a copy: the
' same text elsewhere in the program stays what it is. A variable takes what was written.
DECLARE LIBRARY
    SUB memset (text AS STRING, BYVAL char AS LONG, BYVAL bytes AS _OFFSET)
END DECLARE
CONST dots = "........"
FOR i = 1 TO 3
    memset "--------", 65 + i, 4
    memset dots, 65 + i, 4
    v$ = "--------"
    memset v$, 65 + i, 4
    PRINT "--------"; " "; dots; " "; v$
NEXT
hot
SYSTEM

SUB hot
    FOR i& = 1 TO 20000
        memset "--------", 42, 8
        IF "--------" <> STRING$(8, 45) THEN PRINT "changed at"; i&: EXIT SUB
    NEXT
    PRINT "hot ok"
END SUB
