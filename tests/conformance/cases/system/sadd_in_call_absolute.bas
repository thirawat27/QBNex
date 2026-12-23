$CONSOLE:ONLY
' SADD, VARPTR and VARPTR$ between the arguments of CALL ABSOLUTE: what they place in the
' data segment stays there after the call, when the argument slots are given back
DIM v AS LONG
code$ = CHR$(&HCB) ' retf
DEF SEG = VARSEG(code$)
x% = 5: v = 123456
s$ = "first string"
CALL ABSOLUTE(x%, SADD(s$), VARPTR(v), SADD(code$))
a& = SADD(s$): p& = VARPTR(v)
t$ = STRING$(40, "t")
b& = SADD(t$)
FOR i = 0 TO LEN(s$) - 1: r$ = r$ + CHR$(PEEK(a& + i)): NEXT
PRINT r$
PRINT PEEK(p&) + 256& * PEEK(p& + 1) + 65536 * PEEK(p& + 2)
FOR i = 0 TO 4: PRINT CHR$(PEEK(b& + i));: NEXT
PRINT
' the slots themselves do not pile up
FOR i = 1 TO 20000: CALL ABSOLUTE(x%, SADD(s$), SADD(code$)): NEXT
PRINT "done"; x%
