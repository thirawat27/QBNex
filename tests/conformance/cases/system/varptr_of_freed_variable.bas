$CONSOLE:ONLY
' PEEK at the VARPTR of a variable that is gone (its SUB returned, its array was erased)
' reads the last value it had; it read the freed storage.
DEFLNG A-Z
TYPE pt
    x AS INTEGER
    y AS LONG
END TYPE
DIM SHARED p, k
DIM t AS pt
DEF SEG = VARSEG(p)
large
PRINT "after the SUB:"; PEEK(p)
small: q = p
PRINT "after the SUB:"; PEEK(p)
other
PRINT "after another:"; PEEK(q); PEEK(p)
REDIM a(5000000) AS LONG
a(4000000) = 77
element a(4000000)
a(4000000) = 78
PRINT "element:"; PEEK(p)
ERASE a
PRINT "erased:"; PEEK(p)
REDIM a(100) AS LONG
a(3) = 5: p = VARPTR(a(3)): a(3) = 6
REDIM a(3000000) AS LONG
PRINT "REDIM:"; PEEK(p)
POKE p, 9
PRINT a(3); PEEK(p)
inside
' the same variable again and again takes no more room
FOR k = 1 TO 30000: small: NEXT
PRINT "calls:"; PEEK(p)
' a TYPE variable starts where its first field does
t.x = 5: t.y = 9
p = VARPTR(t.x): p = VARPTR(t)
PRINT PEEK(p); PEEK(p + 2)
SYSTEM

SUB large
    DIM b AS STRING * 60000000, x AS LONG
    x = 7
    p = VARPTR(x)
    x = 8
END SUB

SUB small
    DIM x AS LONG
    p = VARPTR(x)
    x = 55
END SUB

SUB other
    DIM y AS INTEGER, z AS INTEGER
    y = 11
    p = VARPTR(y)
END SUB

SUB element (x AS LONG)
    p = VARPTR(x)
END SUB

SUB inside
    REDIM b(4000000) AS LONG
    b(3000000) = 21
    element b(3000000)
    PRINT "local array:"; PEEK(p)
    b(3000000) = 22
    grow b(), b(3000000)
    PRINT "after REDIM:"; PEEK(p)
END SUB

SUB grow (b() AS LONG, x AS LONG)
    REDIM b(10) AS LONG
    x = 23
    p = VARPTR(x)
    PRINT "in grow:"; PEEK(p)
END SUB
