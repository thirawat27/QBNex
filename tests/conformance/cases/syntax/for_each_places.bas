OPTION _EXPLICIT
$CONSOLE:ONLY
DIM a(1 TO 3) AS LONG, v AS LONG, i AS LONG, n AS LONG
FOR i = 1 TO 3: a(i) = i * 10: NEXT
FOR EACH v IN a: PRINT v;: NEXT
PRINT
IF n = 0 THEN FOR EACH v IN a: PRINT v;: NEXT: PRINT "then" ELSE PRINT "no"
10 FOR EACH v IN a
    IF v = 20 THEN FOR i = 1 TO 2: PRINT v; i;: NEXT ELSE PRINT v;
NEXT
PRINT
two
one
SYSTEM
SUB two
    DIM g(1 TO 2, 1 TO 2) AS LONG, v AS LONG
    g(1, 1) = 1: g(1, 2) = 2: g(2, 1) = 3: g(2, 2) = 4
    FOR EACH v IN g: PRINT v;: NEXT
    PRINT
END SUB
SUB one
    DIM g(1 TO 2) AS LONG, v AS LONG
    g(1) = 5: g(2) = 6
    FOR EACH v IN g
        PRINT v;
    NEXT
    PRINT
END SUB
