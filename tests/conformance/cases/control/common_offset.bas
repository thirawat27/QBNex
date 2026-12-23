$CONSOLE:ONLY
' COMMON of _OFFSET and _BIT variables
COMMON v AS _OFFSET, w AS _UNSIGNED _OFFSET
COMMON SHARED x AS _OFFSET, y AS _BIT * 4
v = 5: w = 6: x = 7: y = -8
show
PRINT v; w; x; y
SYSTEM

SUB show
    PRINT x; y
END SUB
