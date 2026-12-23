$CONSOLE:ONLY
' The STRING fields of TYPE variables and arrays go when their storage goes: a SUB's own
' variables, ERASE, REDIM. What another variable still holds stays.
TYPE Rec
    b AS _BYTE
    nm AS STRING
    n AS LONG
    t AS STRING
END TYPE
TYPE Outer
    k AS _BYTE
    r AS Rec
    f AS STRING * 3
    z AS STRING
END TYPE
DIM SHARED q(3) AS Rec, dyn(0) AS Outer
REDIM SHARED ar(2) AS Rec, li(1) AS Rec, ls(1) AS STRING
li(1).n = 7: li(1).nm = "seven": li(1).t = "t7": ls(1) = "one"
DIM a AS Rec, b AS Rec
a.nm = "alpha": a.t = "ta": b.nm = "beta": b.t = "tb"
FOR i = 1 TO 200
    Own i
    x$ = Deep$(5, "d")
    Arrays 4
    Swapper a, b
    CopyOut a, q(1)
    REDIM ar(i MOD 5 + 3) AS Rec
    ar(3).nm = "ar" + STR$(i): ar(0).t = "zero"
    REDIM _PRESERVE ar(i MOD 3 + 3) AS Rec
    REDIM _PRESERVE ar(9) AS Rec
    IF ar(3).nm <> "ar" + STR$(i) OR ar(0).t <> "zero" THEN PRINT "preserve"; i
    q(2).nm = "q2": q(3) = q(2)
    ERASE q
    IF q(2).nm <> "" OR q(3).nm <> "" THEN PRINT "erase"; i
    ar(1).nm = "held": Held ar(1).nm
    RawCopy i
    Grow li(1), ls(1), li(1).t
NEXT
PRINT li(1).nm; UBOUND(li); " "; li(201).nm; li(201).n; " "; ls(1); " "; ls(201)
Drop li(2), ls(2)
PRINT li(1).nm; "|"; ls(1); "|"; li(2).nm; "|"; ls(2)
PRINT a.nm; " "; a.t; " "; b.nm; " "; b.t; " "; x$
Swapper a, b
PRINT a.nm; " "; a.t; " "; b.nm; " "; b.t
' new strings must not land in the ones above
DIM s(50) AS STRING
FOR i = 0 TO 50: s(i) = "new" + STR$(i): NEXT
PRINT a.nm; " "; a.t; " "; b.nm; " "; b.t; " "; s(0); s(50)
ERASE s, ar, q, li, ls
a.nm = "": a.t = "": b.nm = "": b.t = "": x$ = ""
SYSTEM

SUB Own (i)
    DIM r AS Rec, o AS Outer, p AS Outer
    r.nm = "name" + STR$(i): r.t = "t"
    o.r = r: o.z = "z" + r.nm: o.f = "abc"
    p = o
    p.r.nm = p.r.nm + "!"
    IF o.r.nm <> r.nm OR p.z <> "zname" + STR$(i) OR p.r.nm <> r.nm + "!" THEN PRINT "own"; i
END SUB

FUNCTION Deep$ (n, t$)
    DIM r AS Rec
    r.nm = t$ + LTRIM$(STR$(n))
    IF n > 0 THEN Deep$ = Deep$(n - 1, r.nm) ELSE Deep$ = r.nm
END FUNCTION

SUB Arrays (n)
    DIM fixed(3) AS Rec
    REDIM r(n) AS Outer
    fixed(3).t = "fixed": r(n).r.t = fixed(3).t: r(0).z = "z"
    REDIM _PRESERVE r(n - 1) AS Outer
    IF r(0).z <> "z" OR fixed(3).t <> "fixed" THEN PRINT "arrays"
END SUB

SUB Swapper (x AS Rec, y AS Rec)
    DIM l AS Rec
    l.nm = "mine": l.t = x.t
    SWAP x, y
    SWAP l, x
    SWAP l, x
    IF l.nm <> "mine" THEN PRINT "swap"
END SUB

SUB CopyOut (from AS Rec, dest AS Rec)
    DIM l AS Rec
    l = from: dest = l
END SUB

SUB Held (p$)
    REDIM ar(1) AS Rec
    ar(1).nm = "other"
    IF p$ <> "held" THEN PRINT "held "; p$
    p$ = "written"
    IF ar(1).nm <> "other" THEN PRINT "held "; ar(1).nm
END SUB

' the parameters are elements of the arrays that grow
SUB Grow (r AS Rec, s AS STRING, f AS STRING)
    n = UBOUND(li) + 1
    REDIM _PRESERVE li(n) AS Rec, ls(n) AS STRING
    li(n) = r: ls(n) = s
    IF r.nm <> "seven" OR r.n <> 7 OR s <> "one" OR f <> "t7" THEN PRINT "grow"; n; r.nm; "|"; s; "|"; f
    ' (written to the element, or to what is left of the storage it had)
    r.nm = "": s = "": r.nm = "seven": s = "one"
END SUB

' arrays gone while elements of them are still named, also by the caller
SUB Drop (r AS Rec, s AS STRING)
    REDIM _PRESERVE li(5000) AS Rec, ls(5000) AS STRING
    Drop2 li(3), ls(3)
    FOR i = 1 TO 2: li(i).nm = "li" + STR$(i): ls(i) = "ls" + STR$(i): NEXT
    IF r.nm <> "seven" OR s <> "one" THEN PRINT "drop "; r.nm; "|"; s
    r.nm = "mine": s = "mine"
END SUB

SUB Drop2 (r AS Rec, s AS STRING)
    ERASE li, ls
    REDIM li(2) AS Rec, ls(2) AS STRING
    li(1).nm = "new": ls(1) = "new"
    IF r.nm <> "seven" OR s <> "one" THEN PRINT "drop2 "; r.nm; "|"; s
END SUB

' bytes copied with _MEM: both variables name the same strings, so they are left alone
SUB RawCopy (i)
    STATIC keep AS Rec
    DIM l AS Rec, m AS _MEM, k AS _MEM
    IF i > 1 THEN EXIT SUB
    l.nm = "raw": m = _MEM(l): k = _MEM(keep)
    _MEMCOPY m, m.OFFSET, m.SIZE TO k, k.OFFSET
    _MEMFREE m: _MEMFREE k
END SUB
