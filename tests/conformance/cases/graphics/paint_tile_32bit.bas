$SCREENHIDE
$CONSOLE
' A tile holds attributes: on a 32-bit page PAINT with a tile is error 5 and draws nothing
SCREEN _NEWIMAGE(64, 48, 32)
c~& = _RGB32(255, 200, 0)
LINE (10, 10)-(50, 40), c~&, B
ON ERROR GOTO h
PAINT (30, 30), CHR$(255), c~&
PAINT (30, 30), CHR$(1) + CHR$(2)
d = 0
FOR y = 0 TO 47: FOR x = 0 TO 63
    IF POINT(x, y) <> _RGBA32(0, 0, 0, 0) THEN d = d + 1
NEXT: NEXT
_DEST _CONSOLE
PRINT d
SYSTEM
h: _ECHO "error" + STR$(ERR): RESUME NEXT
