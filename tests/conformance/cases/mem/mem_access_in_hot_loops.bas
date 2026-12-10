' _MEMPUT and _MEMGET in loops: every size, blocks with errors, blocks freed inside
DIM m AS _MEM, i AS LONG, l AS LONG, q AS _INTEGER64, b AS _UNSIGNED _BYTE, w AS INTEGER, f AS SINGLE, d AS DOUBLE
m = _MEMNEW(800)
FOR r = 1 TO 20
    FOR i = 0 TO 99
        _MEMPUT m, m.OFFSET + i * 8, i * 1234567 + r AS LONG
        _MEMPUT m, m.OFFSET + i * 8 + 4, i AS _UNSIGNED _BYTE
        _MEMPUT m, m.OFFSET + i * 8 + 6, -i AS INTEGER
        _MEMGET m, m.OFFSET + i * 8, l
        _MEMGET m, m.OFFSET + i * 8 + 4, b
        _MEMGET m, m.OFFSET + i * 8 + 6, w
        q = q + l + b * 3 + w
    NEXT
    FOR i = 0 TO 99
        _MEMPUT m, m.OFFSET + i * 8, i / 7 AS DOUBLE: _MEMGET m, m.OFFSET + i * 8, d: t# = t# + d
        _MEMPUT m, m.OFFSET + i * 8, i / 7 AS SINGLE: _MEMGET m, m.OFFSET + i * 8, f: t# = t# + f
    NEXT
NEXT
PRINT q; INT(t# * 1000)
ON ERROR GOTO bad
FOR i = -5 TO 205
    l = 0
    _MEMPUT m, m.OFFSET + i * 4, i AS LONG
    _MEMGET m, m.OFFSET + i * 4, l
    s = s + l
NEXT
PRINT s; n; last
n = 0
FOR i = 0 TO 50
    IF i = 40 THEN _MEMFREE m
    _MEMPUT m, m.OFFSET + i * 4, i AS LONG
NEXT
PRINT n; last
SYSTEM
bad:
n = n + 1: last = ERR
RESUME NEXT