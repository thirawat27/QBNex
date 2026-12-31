$CONSOLE:ONLY
'$IMPORT:'oop.class'
CLASS N
    s AS STRING
    o AS N
    METHOD Twin () AS N
        Twin = NEW N
        Twin.s = "x"
    END METHOD
END CLASS
TYPE H
    a AS N
    b AS STRING
END TYPE
DIM i AS LONG
FOR i = 1 TO 20000
    work i
NEXT
PRINT "done"
SYSTEM
SUB work (i AS LONG)
    DIM a AS N, b AS N, h AS H, k AS H, w(3) AS N, wh(2) AS H
    a.s = STRING$(50, "a"): b = a.Clone: b.o = a
    h.a = b: h.b = "t": k = h: wh(1) = k: w(2) = b: SWAP w(1), w(2)
    b = b.Twin
    a = NEW N
    IF i MOD 2 THEN EXIT SUB
    a = NOTHING
END SUB
