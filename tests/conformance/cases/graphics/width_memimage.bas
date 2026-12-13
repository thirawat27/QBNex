' WIDTH gives a graphics page a new pixel buffer: a _MEMIMAGE block of the old
' one no longer exists and using it is error 308, not a write to freed memory.
$CONSOLE
DIM m AS _MEM
ON ERROR GOTO h
SCREEN _NEWIMAGE(640, 480, 32)
m = _MEMIMAGE(0)
_DEST _CONSOLE: PRINT "before"; _MEMEXISTS(m): _DEST 0
WIDTH 40, 10
_DEST _CONSOLE: PRINT "after"; _MEMEXISTS(m): _DEST 0
_MEMFILL m, m.OFFSET, m.SIZE, 255 AS _UNSIGNED _BYTE
m = _MEMIMAGE(0)
_DEST _CONSOLE: PRINT "new"; _MEMEXISTS(m); m.SIZE: _DEST 0
SYSTEM
h: _DEST _CONSOLE: PRINT "error"; ERR: _DEST 0: RESUME NEXT
