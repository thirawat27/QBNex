$CONSOLE:ONLY
' SCREEN(row, column) reads text of a 32-bit image, whose background is not 0, also when
' the background color has changed since the text was printed.
i& = _NEWIMAGE(100, 100, 32): _DEST i&: _SOURCE i&
COLOR _RGB32(200, 100, 50): PRINT "Hi"
COLOR _RGB32(255, 255, 255), _RGB32(0, 0, 90): PRINT "Q"; CHR$(219); CHR$(220); CHR$(223); CHR$(179)
_PRINTMODE _KEEPBACKGROUND: PRINT "z"
DIM c(1 TO 9) AS LONG
c(1) = SCREEN(1, 1): c(2) = SCREEN(1, 2): c(3) = SCREEN(3, 1)
FOR k = 1 TO 5: c(3 + k) = SCREEN(2, k): NEXT
c(9) = SCREEN(4, 5)
h~& = SCREEN(1, 1, 1): q~& = SCREEN(2, 1, 1)
_DEST _CONSOLE
FOR k = 1 TO 9: PRINT c(k);: NEXT
PRINT CHR$(c(1)); CHR$(c(2)); CHR$(c(3)); " "; HEX$(h~&); " "; HEX$(q~&)
SYSTEM
