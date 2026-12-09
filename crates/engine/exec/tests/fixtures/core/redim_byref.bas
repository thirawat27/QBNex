TYPE T
    s AS STRING
END TYPE
REDIM SHARED a$(10)
DIM SHARED b AS T
a$(8) = "eight"
CALL s(a$(8))
PRINT "after s: b="; b.s
REDIM a$(10)
a$(8) = "eight"
b.s = ""
CALL sp(a$(8))
PRINT "after sp: b="; b.s
REDIM a$(10)
a$(2) = "two"
b.s = ""
CALL sq(a$(2))
PRINT "after sq: b="; b.s; " a2="; a$(2)
REDIM a$(10)
a$(8) = "eight"
b.s = ""
CALL se(a$(8))
PRINT "after se: b="; b.s

SUB s (p$)
    REDIM a$(5)
    b.s = "hello"
    p$ = "zz"
    PRINT "s: b="; b.s; " p="; p$
END SUB

SUB sp (p$)
    REDIM _PRESERVE a$(5)
    b.s = "hello"
    p$ = "zz"
    PRINT "sp: b="; b.s; " p="; p$
END SUB

SUB sq (p$)
    REDIM _PRESERVE a$(5)
    a$(2) = ""
    b.s = "hello"
    p$ = "zz"
    PRINT "sq: b="; b.s; " p="; p$; " a2="; a$(2)
END SUB

SUB se (p$)
    ERASE a$
    b.s = "hello"
    p$ = "zz"
    PRINT "se: b="; b.s; " p="; p$
END SUB
