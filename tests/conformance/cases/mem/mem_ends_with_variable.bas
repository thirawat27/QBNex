$CONSOLE:ONLY
' A _MEM block over a variable is valid as long as the storage of that variable: ERASE and
' REDIM of a dynamic array and the end of the SUB end it (error 308), and it does not
' become a block over the variable that takes the storage next.
TYPE pair
    x AS LONG
    y AS LONG
END TYPE
DIM SHARED m AS _MEM, n AS _MEM, errors AS LONG
DIM fixed(10) AS LONG, v AS LONG, t AS pair
ON ERROR GOTO failed

REDIM a(100) AS LONG, b(100) AS LONG
m = _MEM(a()): n = _MEM(b())
check "a()": ERASE a: check "ERASE"
_MEMPUT n, n.OFFSET, 5 AS LONG
PRINT "b() stays:"; _MEMEXISTS(n); b(0)
m = _MEM(b()): REDIM b(5000) AS LONG: check "REDIM"
m = _MEM(b(7)): REDIM _PRESERVE b(5001) AS LONG: check "REDIM _PRESERVE"
m = _MEM(b(7)): REDIM _PRESERVE b(5002) AS LONG: check "and again"
m = _MEM(b()): check "a new block"
PRINT b(0); b(7)

m = _MEM(fixed()): ERASE fixed: check "ERASE of a static array"
m = _MEM(t.y): check "a field"
PRINT fixed(0); t.y

keepLocal: check "local variable"
useLocal
keepArray: check "local array"
keepParameter v: check "parameter"
PRINT v
keepElement b(3): check "element"
REDIM b(1) AS LONG: check "REDIM"
recurse 3
hot
SYSTEM

failed:
errors = errors + 1
IF errors < 100 THEN PRINT "  error"; ERR
RESUME NEXT

SUB check (what$)
    PRINT what$; ":"; _MEMEXISTS(m)
    _MEMPUT m, m.OFFSET, 99 AS LONG
END SUB

SUB keepLocal
    DIM z AS LONG
    m = _MEM(z)
    check "in the SUB"
    PRINT z
END SUB

' its local variable takes the storage of the one before
SUB useLocal
    DIM q AS LONG
    q = 1
    IF _OFFSET(q) = 0 THEN PRINT "no address"
    _MEMPUT m, m.OFFSET, 999 AS LONG
    PRINT "q ="; q
END SUB

SUB keepArray
    REDIM z(20) AS LONG
    m = _MEM(z())
    check "in the SUB"
    PRINT z(0)
END SUB

SUB keepParameter (p AS LONG)
    m = _MEM(p)
END SUB

SUB keepElement (p AS LONG)
    SHARED b() AS LONG
    REDIM _PRESERVE b(9000) AS LONG
    ' p is still the element of the storage before the REDIM
    m = _MEM(p)
    check "in the SUB"
    PRINT p
END SUB

SUB recurse (depth AS LONG)
    DIM z AS LONG, k AS _MEM
    k = _MEM(z)
    IF depth > 1 THEN recurse depth - 1
    _MEMPUT k, k.OFFSET, depth AS LONG
    PRINT "depth"; z; _MEMEXISTS(k)
END SUB

' the check is there in native code as well
SUB hot
    DIM k AS _MEM, i AS LONG, total AS LONG
    REDIM h(999) AS LONG
    FOR i = 0 TO 999: h(i) = 1: NEXT
    k = _MEM(h())
    errors = 100
    FOR i = 1 TO 20000
        total = total + _MEMGET(k, k.OFFSET + (i MOD 1000) * 4, LONG)
        IF i = 15000 THEN REDIM h(999) AS LONG
    NEXT
    PRINT "hot:"; total; errors - 100
    errors = 100: total = 0
    k = _MEM(h())
    FOR i = 1 TO 20000
        IF i = 15000 THEN ERASE h
        _MEMPUT k, k.OFFSET + (i MOD 1000) * 4, i AS LONG
        total = total + 1
    NEXT
    PRINT "hot:"; total; errors - 100
END SUB
