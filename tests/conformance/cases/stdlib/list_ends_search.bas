'$IMPORT:'collections'
$CONSOLE:ONLY
' A List against a plain array that does the same the slow way: adding, inserting and
' removing anywhere, searching often (the List then gets its hash index), equal items.
DIM SHARED sd AS LONG, l AS List, n AS LONG, bad AS LONG
DIM SHARED a(3000) AS STRING
FOR round& = 1 TO 4
    sd = round& * 977: n = 0: l.Clear
    kinds& = VAL(MID$("0004003009002", round& * 3 - 1, 3))
    IF round& = 3 THEN l.Free
    FOR i& = 1 TO 4000
        it$ = "i" + LTRIM$(STR$(rnds&(kinds&)))
        SELECT CASE rnds&(11)
            CASE 0, 1: l.Add it$: ins n, it$
            CASE 2, 3: l.Insert 0, it$: ins 0, it$
            CASE 4: p& = rnds&(n + 1): l.Insert p&, it$: ins p&, it$
            CASE 5: IF i& MOD 2 THEN same l.Pop(0), del$(0)
            CASE 6: same l.Pop, del$(n - 1)
            CASE 7: IF n THEN p& = rnds&(n): same l.Pop(p&), del$(p&)
            CASE 8, 9: same STR$(l.IndexOf(it$)), STR$(pos1&(it$))
            CASE 10: p& = pos1&(it$): l.Remove it$: IF p& >= 0 THEN it$ = del$(p&)
        END SELECT
    NEXT
    same STR$(l.Count), STR$(n)
    FOR i& = 0 TO n - 1: same l.Get(i&), a(i&): NEXT
    PRINT round&; n; bad; l.Get(0); " "; l.Get(-1)
NEXT
' a queue, both ways
l.Clear: FOR i& = 1 TO 5000: l.Add STR$(i&): l.Add "x": s$ = l.Pop(0): NEXT: PRINT l.Count; s$; l.Get(0); l.IndexOf("x")
FOR i& = 1 TO 5000: l.Insert 0, STR$(i&): s$ = l.Pop: NEXT: PRINT l.Count; l.Get(0); s$
' sorting: runs that interleave, equal items, both directions
l.Clear: FOR i& = 1 TO 3000: l.Add CHR$(97 + (i& AND 1)) + RIGHT$("000" + LTRIM$(STR$(i& \ 4)), 4): NEXT
l.Sort: ok& = -1: FOR i& = 1 TO l.Count - 1: IF l.Get(i& - 1) > l.Get(i&) THEN ok& = 0
NEXT: PRINT ok&; l.Get(0); l.Get(-1); l.IndexOf("b0700")
l.Sort -1: ok& = -1: FOR i& = 1 TO l.Count - 1: IF l.Get(i& - 1) < l.Get(i&) THEN ok& = 0
NEXT: PRINT ok&; l.Get(0); l.Get(-1); l.IndexOf("b0700")
DIM d AS Dict: FOR i& = 1 TO 2000: d.Set "k" + STR$(i&), STR$(i& * 2): NEXT
FOR i& = 1 TO 1990: d.Remove "k" + STR$(i&): NEXT: PRINT d.Count; d.Key(0); d.Value(0); d.Get("k 2000"); d.Has("k 5")
SYSTEM
FUNCTION rnds& (m AS LONG)
    sd = (sd * 1103 + 12345) AND 1048575
    rnds& = (sd \ 16) MOD m
END FUNCTION
SUB same (x AS STRING, y AS STRING)
    IF x <> y THEN bad = bad + 1: IF bad < 5 THEN PRINT "differs: "; x; " / "; y
END SUB
SUB ins (p AS LONG, it AS STRING)
    DIM i AS LONG
    FOR i = n TO p + 1 STEP -1: a(i) = a(i - 1): NEXT
    a(p) = it: n = n + 1
END SUB
FUNCTION del$ (p AS LONG)
    DIM i AS LONG
    IF p < 0 OR p >= n THEN EXIT FUNCTION
    del$ = a(p)
    FOR i = p TO n - 2: a(i) = a(i + 1): NEXT
    n = n - 1
END FUNCTION
FUNCTION pos1& (it AS STRING)
    DIM i AS LONG
    pos1& = -1
    FOR i = 0 TO n - 1: IF a(i) = it THEN pos1& = i: EXIT FUNCTION
    NEXT
END FUNCTION
