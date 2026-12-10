' drawing with each alpha mixes the colours the same way
SCREEN _NEWIMAGE(256, 4, 32)
$CONSOLE
_DEST _CONSOLE
_DEST 0
CLS , _RGB32(200, 100, 50)
FOR a& = 0 TO 255: PSET (a&, 1), _RGBA32(10, 220, 130, a&): NEXT
FOR a& = 0 TO 255
    c~& = POINT(a&, 1)
    s~&& = (s~&& * 31 + c~&) MOD 1000000007
    IF a& MOD 51 = 0 THEN t$ = t$ + HEX$(c~&) + " "
NEXT
i& = _NEWIMAGE(2, 2, 32)
_DEST i&
PSET (0, 0), _RGBA32(1, 2, 3, 60)
PSET (0, 0), _RGBA32(200, 2, 3, 99)
t$ = t$ + HEX$(POINT(0, 0))
_SOURCE i&
t$ = t$ + " " + HEX$(POINT(0, 0))
_DEST _CONSOLE
PRINT t$; s~&&
SYSTEM
