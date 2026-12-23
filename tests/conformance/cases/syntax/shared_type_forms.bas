$CONSOLE:ONLY
$NOPREFIX
' SHARED name AS STRING * constant, and BIT * n without its underscore after $NOPREFIX.
CONST size = 4
DIM v AS STRING * size, w(2) AS STRING * size, x AS STRING * 6, k AS UNSIGNED BIT * 5
v = "abcdef": w(1) = "ghijkl": x = "mnopqrst": k = 9
one: two
PRINT v; "|"; w(1); "|"; x; "|"; k; half(k)
SYSTEM

SUB one
    SHARED v AS STRING * size, w() AS STRING * size, x AS STRING * 6, k AS UNSIGNED BIT * 5
    PRINT v; "|"; w(1); "|"; x; "|"; k
    v = "1"
END SUB
SUB two
    SHARED AS STRING * size v, w()
    SHARED AS UNSIGNED BIT * 5 k
    PRINT v; "|"; w(1); "|"; k
    w(1) = "2": k = 31
END SUB
FUNCTION half (n AS UNSIGNED BIT * 5)
    half = n \ 2
END FUNCTION
