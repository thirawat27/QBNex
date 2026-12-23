$CONSOLE:ONLY
' CONST values from 2^63 up to 2^64 - 1 keep their value, whatever uses them.
CONST d# = 18446744073709551615, f## = 9223372036854775808, s! = 18446744073709551615
CONST a = 18446744073709551615 \ 2, b = 18446744073709551615 MOD 10, c = 18446744073709551614 \ 18446744073709551615
CONST u~&& = 18446744073709551615
CONST e# = u~&&, g = u~&& \ 10, h = u~&& MOD 4294967296, i = -7 \ 2, j = -7 MOD 3, k = 7 MOD -3
PRINT d#; f##; s!
PRINT a; b; c
PRINT u~&&; e#; g; h; i; j; k
CONST l = &HFFFFFFFFFFFFFFFF~&& \ 2, m = &HFFFFFFFFFFFFFFFF~&& MOD 10, n# = &HFFFFFFFFFFFFFFFF~&& / 2, o = &HFFFFFFFFFFFFFFFF~&& > 5
PRINT l; m; n#; o; 5 \ 2; -5 MOD 3; 2.5 \ 1; 3.5 \ 1
' a type symbol after the name asks for the value as that type
CONST big = 10000000000000000000
PRINT big; big#; big!; big~&&
x~&& = 18446744073709551615: y~&& = 10: z~&& = 2
PRINT x~&& \ z~&&; x~&& MOD y~&&
SYSTEM
