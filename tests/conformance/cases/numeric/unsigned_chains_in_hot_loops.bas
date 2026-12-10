' chains of 32-bit arithmetic, and divisions of values that may be negative or not
DIM s AS _UNSIGNED LONG, t AS _UNSIGNED LONG, h AS _UNSIGNED LONG, l AS LONG, m AS LONG
DIM i AS LONG, n AS _INTEGER64, w AS _UNSIGNED INTEGER
s = 4294967295: h = 2166136261: l = -2147483647
FOR i = 1 TO 5000
    s = s * 1664525 + 1013904223
    t = s - h * 3 + i
    h = (h XOR (t AND 255)) * 16777619
    l = (l + 12345) - (i * 7)
    m = -l \ 3 + l MOD 1000
    n = n + s \ 7 + t MOD 13 + h \ 65536 + m \ -5 + (m MOD 17)
    w = w + s: n = n + w \ 3
    IF s > 2147483647 THEN hi = hi + 1
    IF (s AND 1) = 0 THEN ev = ev + 1
NEXT
PRINT s; t; h; l; m; n; w; hi; ev
DIM a AS LONG, b AS LONG
FOR i = -50 TO 50
    a = i * 40000000: IF i = 0 THEN b = 7 ELSE b = i
    n = n + a \ b + a MOD b + (a \ 16) + (a MOD 16) + (a AND 15) \ 4
NEXT
PRINT n
s = 10
FOR i = 1 TO 20: s = s - 1: t = s \ 2: n = n + t: NEXT
PRINT s; t; n