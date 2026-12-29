$CONSOLE:ONLY
' A name in a DEF FN is the one the main module has, wherever and however it is declared.
'$INCLUDE:'def_fn_module_names.bi'
TYPE point
    x AS LONG
    y AS LONG
END TYPE
CONST k1 = 2: CONST k2 = 3
ENUM
    Red = 4, Green
END ENUM
x = 1: DIM a AS LONG: DIM AS LONG b, c(3)
IF x THEN DIM q AS STRING
DIM p AS point: DIM AS point r
DIM big AS _INTEGER64, big.x AS INTEGER
a = 5: b = 7: c(2) = 11: q = "abc": p.y = 13: r.x = 17: big = 2 ^ 40: big.x = 19
DEF FNa (y) = y * a + b
DEF FNb (y) = y + c(2) + LEN(q)
DEF FNc (y) = y * k1 + k2
DEF FNd (y) = y * Green
DEF FNe (y) = y * incK + incD + incV
DEF FNf (y) = y + p.y + r.x + big.x
DEF FNg&& (y&) = big + y&
DEF FNh# (y)
    FNh = y / 4
END DEF
DEF FNi (n) = bump&(n) * 10 + n
DEF FNj (y) = FNa(y) + twice(y)
PRINT FNa(2); FNb(2); FNc(2); FNd(2)
PRINT FNe(2); FNf(1); FNg&&(1); FNh#(2)
a = 100
PRINT FNa(2); a
n = 1
PRINT FNi(n); n
PRINT FNj(1)
SYSTEM
FUNCTION twice (v)
    twice = v * 2
END FUNCTION
'$INCLUDE:'def_fn_module_subs.bi'
