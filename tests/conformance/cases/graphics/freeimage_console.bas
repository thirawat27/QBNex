$SCREENHIDE
$CONSOLE
' The console is not an image of the program: _FREEIMAGE refuses it, by its handle
' and as the destination, and it still prints
ON ERROR GOTO h
_DEST _CONSOLE
PRINT "one"
_FREEIMAGE _CONSOLE
PRINT "two"
_FREEIMAGE
PRINT "three"; _DEST = _CONSOLE
i& = _NEWIMAGE(8, 8, 32)
PRINT "image"; i& < -1; i& <> _CONSOLE
_FREEIMAGE i&
PRINT "end"
SYSTEM
h: PRINT "error"; ERR: RESUME NEXT
