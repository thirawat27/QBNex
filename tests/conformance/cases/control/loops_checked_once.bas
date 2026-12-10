' Loops whose turns depend on each other: native code checks them once, before the first
' turn, and still has to do every turn in its order.
$CONSOLE:ONLY
DEFLNG A-Z
DIM SHARED errs
ON ERROR GOTO failed
FOR round = 1 TO 3
    sums
    tables
    chains
    sieves 2
    sieves 3
    leaves
    choices
NEXT
SYSTEM

failed:
errs = errs + 1
RESUME NEXT

' floating-point sums depend on the order
SUB sums
    DIM d(1000) AS DOUBLE, t AS DOUBLE, s AS SINGLE, p AS DOUBLE
    FOR i = 0 TO 1000: d(i) = 1 / (i + 1): NEXT
    p = 1
    FOR i = 0 TO 1000: t = t + d(i): s = s + d(i) * .1: p = p * (1 + d(i) / 100): NEXT
    PRINT "sums"; t; s; p
END SUB

SUB tables
    DIM a(40, 60) AS DOUBLE, b(60, 40) AS DOUBLE, c(40, 40) AS DOUBLE, s AS DOUBLE
    FOR i = 0 TO 40: FOR j = 0 TO 60: a(i, j) = i + j / 8: b(j, i) = i - j / 4: NEXT: NEXT
    FOR i = 0 TO 40: FOR j = 0 TO 40
            s = 0
            FOR k = 0 TO 60: s = s + a(i, k) * b(k, j): NEXT
            c(i, j) = s
    NEXT: NEXT
    ' both subscripts move
    s = 0
    FOR i = 0 TO 40: s = s + c(i, i) + c(40 - i, i): NEXT
    PRINT "tables"; c(0, 0); c(17, 33); c(40, 40); s
END SUB

SUB chains
    DIM a(500) AS LONG, h AS _UNSIGNED LONG, f AS DOUBLE, g AS DOUBLE
    a(0) = 1: a(1) = 1
    FOR i = 2 TO 500: a(i) = (a(i - 1) + a(i - 2)) AND 1048575: NEXT
    h = 5381
    FOR i = 0 TO 500: h = h * 33 + a(i): NEXT
    ' what the turn before read
    last = -1
    FOR i = 0 TO 500: d = d + (a(i) XOR last): last = a(i): NEXT
    g = 1
    FOR i = 1 TO 70: f = f + g: SWAP f, g: NEXT
    PRINT "chains"; a(500); h; d; last; f; g
END SUB

' a STEP that is known when the loop runs
SUB sieves (first)
    DIM f(3000) AS _BYTE
    FOR i = first TO 3000
        IF f(i) = 0 THEN
            n = n + 1
            FOR j = i * 2 TO 3000 STEP i: f(j) = 1: NEXT
        END IF
    NEXT
    FOR s = -3 TO 3
        IF s THEN
            FOR j = 1500 TO 1500 + s * 200 STEP s: f(j) = f(j) + s: t = t + j: NEXT
        END IF
    NEXT
    PRINT "sieves"; n; t; f(1500); f(1501); f(2100); f(900)
END SUB

' subscripts that leave the array on the way, and a negative root
SUB leaves
    DIM a(99) AS LONG, t AS DOUBLE, d(200) AS DOUBLE
    errs = 0
    FOR i = 0 TO 70: s = s + a(i * 2) + i: NEXT
    PRINT "leaves"; errs; s;
    FOR i = 0 TO 200: d(i) = 150 - i: NEXT
    errs = 0
    FOR i = 0 TO 200: t = t + SQR(d(i)): NEXT
    PRINT errs; t
END SUB

SUB choices
    DIM d(600) AS DOUBLE, best AS DOUBLE, t AS DOUBLE
    FOR i = 0 TO 600: d(i) = (i * 7919 MOD 1009) / 3: NEXT
    best = -1
    FOR i = 0 TO 600
        IF d(i) > best THEN best = d(i): at = i
        IF d(i) < 100 OR i > 500 THEN t = t + d(i)
    NEXT
    PRINT "choices"; best; at; t
END SUB