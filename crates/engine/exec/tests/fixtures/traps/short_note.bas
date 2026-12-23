$CONSOLE:ONLY
DIM SHARED hits AS LONG
ON PLAY(1) GOSUB fired
PLAY ON
' the second PLAY waits for both notes: the program looks at no event meanwhile
PLAY "MB T255 L64 C"
PLAY "MF P8"
_DELAY .1
PRINT hits
' music in the foreground only: no event
hits = 0
PLAY "MF L64 C"
_DELAY .1
PRINT hits
SYSTEM
fired:
hits = hits + 1
RETURN
