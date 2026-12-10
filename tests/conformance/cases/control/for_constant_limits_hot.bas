' loops whose limits and step are constants: both directions, the ends of the types,
' a counter changed inside, and a body entered from outside
DIM b AS _BYTE, u AS _UNSIGNED _BYTE, i AS INTEGER, l AS LONG, q AS _INTEGER64, r AS LONG
FOR r = 1 TO 200
    FOR b = -5 TO 5: c = c + b * b: NEXT
    FOR b = 5 TO -5 STEP -2: c = c + b: NEXT
    FOR u = 250 TO 254: c = c + 1: NEXT
    FOR i = 32760 TO 32766 STEP 3: c = c + 1: NEXT
    FOR i = 10 TO 1: c = c + 1000: NEXT
    FOR i = 1 TO 10 STEP -1: c = c + 1000: NEXT
    FOR l = 2147483640 TO 2147483646 STEP 2: c = c + 1: NEXT
    FOR l = -2147483640 TO -2147483647 STEP -3: c = c + 1: NEXT
    FOR q = 9007199254740000 TO 9007199254740006 STEP 4: c = c + 1: NEXT
    FOR i = 1 TO 20: IF i = 7 THEN i = 15
        c = c + 1
    NEXT
    FOR i = 1 TO 5: FOR l = i TO 5: c = c + 1: NEXT l, i
NEXT
PRINT c; b; u; i; l; q
Enter
SUB Enter
    DIM k AS LONG, n AS LONG, t AS LONG
    FOR t = 1 TO 100
        k = 3: GOSUB inner
    NEXT
    PRINT k; n
    EXIT SUB
    inner:
    FOR k = 1 TO 9 STEP 2
        IF k = 5 THEN GOTO skip
        n = n + k
        skip:
    NEXT
    RETURN
END SUB
SYSTEM