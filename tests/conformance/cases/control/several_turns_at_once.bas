' Loops over neighbouring elements, whose turns native code does several at a time:
' each has to leave what one turn after the other leaves.
$CONSOLE:ONLY
DEFLNG A-Z
DIM SHARED errs
ON ERROR GOTO failed
FOR round = 1 TO 3
    overlap
    counted
    masks
    ends
    ranges
    floats
    bytes
    pixels
NEXT
SYSTEM

failed:
errs = errs + 1
RESUME NEXT

' what a turn reads may be what the one before wrote
SUB overlap
    DIM a(600) AS LONG, b(600) AS INTEGER
    FOR i = 0 TO 600: a(i) = i: b(i) = i: NEXT
    FOR i = 1 TO 600: a(i) = a(i - 1) + 1: NEXT
    FOR i = 0 TO 590: b(i) = b(i + 10): NEXT
    FOR i = 8 TO 600: b(i) = b(i - 8) + 1: NEXT
    PRINT "overlap"; a(600); b(0); b(300); b(600)
END SUB

' the number of turns around a whole number of groups
SUB counted
    DIM a(100) AS LONG
    FOR n = 0 TO 50
        i = 0
        DO WHILE i < n
            last = a(i)
            a(i) = a(i) + i * n
            i = i + 1
        LOOP
        s = s + i + last
        FOR k = 1 TO n: a(k) = a(k) XOR k: t = k: NEXT
        s = s + k + t
        FOR k = n TO 1 STEP -1: a(k) = a(k) + 1: NEXT
        s = s + k
    NEXT
    PRINT "counted"; s; a(0); a(8); a(49); a(50)
END SUB

SUB masks
    DIM a(1000) AS LONG, b(1000) AS _UNSIGNED _BYTE, c(1000) AS INTEGER, q AS _INTEGER64
    FOR i = 0 TO 1000: a(i) = (i AND 255) * 3: b(i) = i * 7: c(i) = i * 40: NEXT
    FOR i = 0 TO 1000
        IF b(i) > 100 AND a(i) < 600 THEN
            n = n + 1: c(i) = b(i) - a(i)
        ELSE
            IF b(i) = 14 THEN c(i) = -c(i) ELSE a(i) = a(i) \ 4 + a(i) MOD 5
        END IF
        q = q + a(i) * 100000
        x = x XOR a(i)
    NEXT
    PRINT "masks"; n; q; x; a(999); c(2); c(700); c(1000)
END SUB

' a subscript that leaves the array in the last turns, in one that nobody looks at too
SUB ends
    DIM a(99) AS LONG, b(120) AS LONG
    errs = 0
    FOR i = 0 TO 120: b(i) = 5: v = a(i): b(i) = i: NEXT
    PRINT "ends"; errs; v; b(99); b(100); b(120);
    errs = 0
    FOR i = -3 TO 99: t = a(i): NEXT
    PRINT errs; t; i
END SUB

' values that do not fit the counter, a STEP that is not known
SUB ranges
    DIM a(400) AS LONG, w(400) AS INTEGER, u(400) AS _UNSIGNED LONG
    FOR i = 0 TO 400
        w(i) = i * 1000: a(i) = i * 100000000: u(i) = i * 100000000
    NEXT
    FOR s = 1 TO 3
        FOR i = 0 TO 400 STEP s: a(i) = a(i) + s: NEXT
    NEXT
    x = 2147483600
    FOR i = 0 TO 400: a(i) = a(i) XOR x: x = x + 1: NEXT
    PRINT "ranges"; a(6); a(400); w(400); u(400); x
END SUB

SUB floats
    DIM d(500) AS DOUBLE, s(500) AS SINGLE, l(500) AS LONG, t AS DOUBLE
    FOR i = 0 TO 500: d(i) = i / 7: s(i) = i / 3: NEXT
    FOR i = 0 TO 500: d(i) = d(i) * 1.1 + s(i): s(i) = s(i) * .3 - i: l(i) = d(i) * 2.5: NEXT
    FOR i = 0 TO 500: d(i) = SQR(d(i)) + INT(s(i)) + ABS(s(i)): t = t + d(i): NEXT
    PRINT "floats"; d(7); d(500); s(500); l(1); l(500); t
END SUB

SUB bytes
    DIM t AS STRING, b(700) AS _BYTE
    t = STRING$(700, "a")
    FOR i = 1 TO 700 STEP 9: MID$(t, i, 1) = " ": NEXT
    FOR i = 1 TO LEN(t)
        IF ASC(t, i) = 32 THEN n = n + 1
    NEXT
    FOR i = 0 TO 700: b(i) = i * 5: NEXT
    FOR i = 0 TO 700: h = h + b(i): NEXT
    PRINT "bytes"; n; h; b(700)
END SUB

SUB pixels
    DIM g AS _MEM, o AS _OFFSET
    f = _NEWIMAGE(300, 4, 32): _DEST f
    FOR x = 0 TO 299: PSET (x, 1), _RGB32(x AND 255, 2, 3): NEXT
    LINE -(299, 2), _RGB32(9, 9, 9)
    g = _MEMIMAGE(f): o = g.OFFSET
    FOR x = 0 TO 299
        _MEMPUT g, o, &HFF000000 OR x * 7 AS _UNSIGNED LONG
        o = o + 4
    NEXT
    _MEMFREE g
    _SOURCE f: p = POINT(299, 0): q = POINT(258, 1): r = POINT(299, 2)
    _SOURCE _CONSOLE: _DEST _CONSOLE: _FREEIMAGE f
    PRINT "pixels"; p; q; r
END SUB