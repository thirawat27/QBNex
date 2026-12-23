$CONSOLE:ONLY
' A _MEM block over a variable-length STRING is valid until the string is assigned again;
' MID$ and _MEMPUT into it change its characters in place.
DIM SHARED m AS _MEM
DIM s AS STRING, u AS STRING, i AS LONG
ON ERROR GOTO failed
s = "first": u = "other"
m = _MEM(s)
MID$(s, 2, 1) = "I": _MEMPUT m, m.OFFSET, 70 AS _UNSIGNED _BYTE
PRINT s; _MEMEXISTS(m)
u = "changed"
PRINT "another string:"; _MEMEXISTS(m)
s = "again"
PRINT "assigned:"; _MEMEXISTS(m)
_MEMPUT m, m.OFFSET, 88 AS _UNSIGNED _BYTE
m = _MEM(s): s = s + STRING$(5000, "+")
PRINT "appended:"; _MEMEXISTS(m)
_MEMFILL m, m.OFFSET, 4, 88 AS _UNSIGNED _BYTE
m = _MEM(s): s = ""
PRINT "cleared:"; _MEMEXISTS(m)
keep
PRINT "local:"; _MEMEXISTS(m)
_MEMPUT m, m.OFFSET, 88 AS _UNSIGNED _BYTE
FOR i = 1 TO 200
    s = STRING$(20000 + i, "a"): m = _MEM(s): s = ""
    REDIM z(200) AS STRING
    FOR j = 1 TO 200: z(j) = "abc" + STR$(j): NEXT
    IF _MEMEXISTS(m) THEN PRINT "still there": EXIT FOR
NEXT
PRINT i
SYSTEM
failed: PRINT "  error"; ERR: RESUME NEXT

SUB keep
    DIM t AS STRING
    t = "local"
    m = _MEM(t)
    PRINT "in the SUB:"; _MEMEXISTS(m)
END SUB
