$CONSOLE:ONLY
' LSET and RSET of a TYPE variable (QBasic: record = record) copy the bytes of
' the source TYPE, aligned left or right and padded with spaces; a longer source
' is cut to the size of the target.
TYPE Big
    a AS STRING * 4
    n AS INTEGER
    b AS STRING * 2
END TYPE
TYPE Small
    s AS STRING * 3
END TYPE
DIM big AS Big, small AS Small, other AS Small
DIM arr(2) AS Big
small.s = "xyz"
big.a = "ABCD": big.n = 7: big.b = "QR"
LSET big = small
PRINT "["; big.a; "]"; big.n; "["; big.b; "]"
big.a = "ABCD": big.n = 7: big.b = "QR"
RSET big = small
PRINT "["; big.a; "]"; big.n; "["; big.b; "]"
arr(1).a = "HIJK": arr(1).n = 0: arr(1).b = "LM"
LSET other = arr(1)
PRINT "["; other.s; "]"
RSET other = arr(1)
PRINT "["; other.s; "]"
LSET arr(2) = small
PRINT "["; arr(2).a; "]"; arr(2).n = 8224; "["; arr(2).b; "]"
SYSTEM
