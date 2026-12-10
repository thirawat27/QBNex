' every integer width, signed and not, keeps its range in native code
DIM ub AS _UNSIGNED _BYTE, sb AS _BYTE, ui AS _UNSIGNED INTEGER, si AS INTEGER
DIM ul AS _UNSIGNED LONG, sl AS LONG, uq AS _UNSIGNED _INTEGER64
DIM h AS _UNSIGNED LONG, b(0 TO 999) AS _UNSIGNED _BYTE
FOR i& = 1 TO 5000
    ub = ub + 7
    sb = sb + 7
    ui = ui + 1021
    si = si + 1021
    ul = ul * 1664525 + 1013904223
    sl = sl XOR ul
    uq = uq + ul
    h = h XOR (i& AND 255)
    h = h * 16777619
    b(i& MOD 1000) = b(i& MOD 1000) + i&
NEXT
PRINT ub; sb; ui; si
PRINT ul; sl; uq; h
FOR i& = 0 TO 999: t& = t& + b(i&): NEXT
PRINT t&
n& = 0
FOR i& = 1 TO 4000
    ul = i& * 1000000
    IF ul > 2147483647 THEN n& = n& + 1
    IF ui < si THEN n& = n& + 10000
    uq = ul
    uq = _SHL(uq, 5): uq = _SHR(uq, 9)
    sum&& = sum&& + uq
NEXT
PRINT n&; sum&&
ul = 4294967295
FOR i& = 1 TO 2000: sum&& = sum&& + ul \ 3 + ul MOD 10: NEXT
PRINT sum&&
