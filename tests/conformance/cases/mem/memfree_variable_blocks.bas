' _MEMFREE of one _MEM(variable) block ends that block only: the blocks of other
' variables share its lock and stay valid, and a later _MEMNEW does not take it over.
$CONSOLE:ONLY
DIM a AS LONG, b AS LONG, m AS _MEM, n AS _MEM, k AS _MEM, v AS LONG
ON ERROR GOTO h
m = _MEM(a): n = _MEM(b)
_MEMFREE m
_MEMPUT n, n.OFFSET, 5 AS LONG
PRINT "other"; b; _MEMEXISTS(m); _MEMEXISTS(n)
k = _MEMNEW(4)
_MEMFREE n
_MEMPUT k, k.OFFSET, 7 AS LONG
_MEMGET k, k.OFFSET, v
PRINT "memnew"; v; _MEMEXISTS(k)
_MEMFREE k
_MEMPUT m, m.OFFSET, 1 AS LONG
PRINT "done"
END
h: PRINT "error"; ERR: RESUME NEXT
