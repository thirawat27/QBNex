' _MEMPUT whose offset falls from turn to turn: every turn outside the block is
' error 300, also when native code checks the whole loop once before it starts.
$CONSOLE:ONLY
DEFLNG A-Z
DIM m AS _MEM
ON ERROR GOTO bad
m = _MEMNEW(40)
_MEMPUT m, m.OFFSET, 0 AS LONG
FOR r = 1 TO 3
    FOR i = 0 TO 999
        _MEMPUT m, m.OFFSET + 3996 - i * 4, i AS LONG
    NEXT
NEXT
PRINT n; last
FOR r = 1 TO 3
    FOR i = 0 TO 9
        _MEMPUT m, m.OFFSET + 36 - i * 4, i * r AS LONG
    NEXT
NEXT
FOR i = 0 TO 9: _MEMGET m, m.OFFSET + i * 4, v: s = s + v * (i + 1): NEXT
PRINT n; s
SYSTEM
bad:
n = n + 1: last = ERR
RESUME NEXT
