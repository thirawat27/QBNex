$CONSOLE:ONLY
'ASC(s$, i) = and MID$(s$, i, n) = with calls in the value change the string where it is
DIM SHARED g AS STRING
PRINT Fill$("abcdef")
g = "abcdef"
FOR i = 1 TO 6
    ASC(g, i) = Upper&(ASC(g, i))
    IF i = 3 THEN PRINT g
NEXT
PRINT g
'the function changes the string itself: its change is lost, the value read before counts
g = "abcdef"
ASC(g, 2) = Changes&
PRINT g
DIM s AS STRING
s = "abcdef"
MID$(s, 2, 2) = Both$(s)
PRINT s
'the function changes the string it was given, which is not the one that is changed
s = "abc": MID$(s, 1, Second%(s)) = "zz": PRINT s
s = "abc": ASC(s, Second%(s)) = 65: PRINT s
g = "abc": MID$(g, 1, Second%(g)) = "zz": PRINT g
g = "abc": ASC(g, Second%(g)) = 65: PRINT g
Inside g
'an error in the value: RESUME NEXT goes on in the function, which gives 0
ON ERROR GOTO handler
ASC(s, 1) = Fails&
PRINT ASC(s, 1); MID$(s, 2)
PRINT Fill$(SPACE$(200000)) = STRING$(200000, 1)
END
handler:
PRINT "error"; ERR
RESUME NEXT

SUB Inside (p AS STRING)
    DIM l AS STRING
    STATIC v AS STRING
    l = "abc": MID$(l, 1, Second%(l)) = "zz": PRINT l
    l = "abc": ASC(l, Second%(l)) = 65: PRINT l
    v = "abc": MID$(v, 1, Second%(v)) = "zz": PRINT v
    v = "abc": ASC(v, Second%(v)) = 65: PRINT v
    g = "abc": ASC(g, Second%(p)) = 65: PRINT g
    g = "abc": ASC(p, Second%(g)) = 65: PRINT p
END SUB
FUNCTION Second% (a AS STRING)
    a = "12345"
    Second% = 2
END FUNCTION
FUNCTION Fill$ (t AS STRING)
    DIM ob AS STRING, i AS LONG
    ob = t
    FOR i = 1 TO LEN(ob)
        ASC(ob, i) = _SHR(Upper&(ASC(ob, i)), 0) AND 255
        IF LEN(t) > 100 THEN ASC(ob, i) = _SHL(1, 0)
    NEXT
    Fill$ = ob
END FUNCTION
FUNCTION Upper& (c AS LONG)
    Upper& = c AND 223
END FUNCTION
FUNCTION Changes&
    g = "ABCDEF"
    Changes& = 45
END FUNCTION
FUNCTION Both$ (t AS STRING)
    t = "ABCDEF"
    Both$ = "--"
END FUNCTION
FUNCTION Fails&
    DIM a(1) AS LONG, k AS LONG
    k = 5
    Fails& = a(k)
END FUNCTION
