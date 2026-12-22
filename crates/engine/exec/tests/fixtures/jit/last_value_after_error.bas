'a variable every turn sets holds the value of the last whole turn after an error
$CONSOLE:ONLY
ON ERROR GOTO h
t 2003
o 61
SYSTEM
h: PRINT "err"; ERR; : RESUME NEXT
SUB t (n AS LONG)
    DIM i AS LONG, v AS LONG
    DIM a(0 TO 2000) AS LONG, b(0 TO 3000) AS LONG
    FOR i = 0 TO 2000: a(i) = i: NEXT
    v = -7
    FOR i = 1 TO n
        v = a(i) + 1
        b(i) = v
    NEXT
    PRINT "last v ="; v; "last b ="; b(n); b(2000)
END SUB
SUB o (n AS LONG)
    DIM i AS LONG, v AS LONG
    DIM a(0 TO 64) AS LONG
    FOR i = 0 TO 64: a(i) = i * 3: NEXT
    v = 7
    FOR i = 1 TO n
        v = a(i + 4)
        a(39) = 5
    NEXT
    PRINT v; i
END SUB
