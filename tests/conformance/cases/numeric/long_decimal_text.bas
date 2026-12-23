$CONSOLE:ONLY
' INPUT #, READ, VAL and a literal give the same DOUBLE for the same text, however many
' digits it has (INPUT # and READ used the first 17)
DIM a AS DOUBLE, b AS DOUBLE, c AS DOUBLE
f$ = "conf_longnum.txt"
OPEN f$ FOR OUTPUT AS #1
DO
    READ t$
    IF t$ = "end" THEN EXIT DO
    PRINT #1, t$
LOOP
CLOSE
OPEN f$ FOR INPUT AS #1
OPEN f$ FOR INPUT AS #2
RESTORE numbers
DO UNTIL EOF(1)
    INPUT #1, a
    LINE INPUT #2, t$
    READ b
    c = VAL(t$)
    PRINT bits$(a); " "; bits$(a) = bits$(b); bits$(a) = bits$(c)
LOOP
CLOSE
KILL f$
' the literals of the first and the last line
a = 4.3646628406711607626768#: PRINT bits$(a)
a = 123456789012345678.901#: PRINT bits$(a)
SYSTEM

DATA 4.3646628406711607626768,-0.30000000000000004441,123456789012345678.901,end
numbers:
DATA 4.3646628406711607626768,-0.30000000000000004441,123456789012345678.901

FUNCTION bits$ (d AS DOUBLE)
    m$ = MKD$(d)
    FOR i = 8 TO 1 STEP -1
        r$ = r$ + RIGHT$("0" + HEX$(ASC(m$, i)), 2)
    NEXT
    bits$ = r$
END FUNCTION
