$CONSOLE:ONLY
' A STRING * n variable, element or field passed to an AS STRING parameter takes what the
' procedure stores there, cut or filled to its length.
TYPE item
    n AS INTEGER
    label AS STRING * 4
END TYPE
DIM SHARED v AS STRING * 5, s(3) AS STRING * 5, t(2) AS item, u AS item
REDIM SHARED d(3) AS STRING * 3
v = "abc": change v, "1234567": PRINT v; "|"
s(1) = "1": s(3) = "3": s(2) = "abc": change s(2), "xy": PRINT s(1); s(2); "|"; s(3)
t(1).label = "ab": t(1).n = 3: change t(1).label, "wxyz1": PRINT t(1).label; "|"; t(1).n
change u.label, "q": PRINT u.label; "|"
x = change2(v, "fun"): PRINT v; "|"; x
' unchanged: what the procedure stored in the variable itself stays
v = "abc": keep v: PRINT v; "|"
' the procedure makes the array larger: the element is stored in the new one
d(2) = "abc": grow d(2): PRINT d(2); "|"; UBOUND(d)
inside
SYSTEM

SUB change (a AS STRING, b AS STRING)
    a = b
END SUB
FUNCTION change2 (a AS STRING, b$)
    a = b$: change2 = LEN(a)
END FUNCTION
SUB keep (a AS STRING)
    v = "other"
END SUB
SUB grow (a AS STRING)
    REDIM _PRESERVE d(9) AS STRING * 3
    a = "new"
END SUB
SUB inside
    DIM w AS STRING * 4, z(2) AS STRING * 4
    change w, "loc": change z(1), "local": PRINT w; "|"; z(1); "|"
    nested z(1), w: PRINT w; "|"; z(1); "|"
END SUB
SUB nested (a AS STRING * 4, b AS STRING * 4)
    change a, "n1": change b, "n2"
END SUB
