' every element type keeps its range, with the array in a register and in memory
DIM b(9) AS _BYTE, ub(9) AS _UNSIGNED _BYTE, i2(9) AS INTEGER, ui(9) AS _UNSIGNED INTEGER
DIM l(9) AS LONG, ul(9) AS _UNSIGNED LONG, q(9) AS _INTEGER64, s(9) AS SINGLE, d(9) AS DOUBLE
DIM st(9) AS STRING
FOR r = 1 TO 3000
    v&& = (v&& * 31 + 77777 + r) MOD 1000000007
    k = r MOD 10
    b(k) = v&&: ub(k) = v&&: i2(k) = v&&: ui(k) = v&&
    l(k) = v&&: ul(k) = v&&: q(k) = v&&: s(k) = r / 3: d(k) = r / 3
    t# = t# + b(k) + ub(k) + i2(k) + ui(k) + l(k) / 7 + ul(k) / 9 + s(k) + d(k)
    IF ub(k) < 0 OR ui(k) < 0 OR ul(k) < 0 THEN PRINT "negative"
NEXT
FOR k = 0 TO 9 STEP 3
    PRINT b(k); ub(k); i2(k); ui(k); l(k); ul(k); q(k); s(k); d(k)
NEXT
PRINT INT(t#)
' first used in a hot loop, without DIM
FOR r = 1 TO 2000
    x(r MOD 11) = x(r MOD 11) + r
    y&(r MOD 11, r MOD 5) = y&(r MOD 11, r MOD 5) + r
    z$(r MOD 11) = LEFT$(z$(r MOD 11) + CHR$(65 + r MOD 26), 5)
NEXT
PRINT x(0); x(10); y&(3, 4); y&(10, 0); z$(0); " "; z$(10)
Own
SUB Own
    FOR r = 1 TO 2000
        w%(r MOD 11) = w%(r MOD 11) + 1
        n&&(r MOD 11, 2) = n&&(r MOD 11, 2) + r
    NEXT
    PRINT w%(0); w%(10); n&&(4, 2)
END SUB
SYSTEM