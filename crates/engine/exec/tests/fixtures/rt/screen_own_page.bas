$CONSOLE
ON ERROR GOTO eh
SCREEN 7, , 1, 0
h& = _DEST
SCREEN h&
n& = _NEWIMAGE(10, 10, 32)
_DEST _CONSOLE
PRINT "err"; e; "same"; (n& = h&)
SYSTEM
eh:
e = ERR
RESUME NEXT
