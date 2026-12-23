$CONSOLE:ONLY
DIM SHARED hits AS LONG
ON PLAY(1) GOSUB fired
PLAY ON
PLAY "MB T255 L64 C"
t# = TIMER(.001)
DO: _LIMIT 100: LOOP UNTIL hits = 4 OR ABS(TIMER(.001) - t#) > 10
PRINT hits
' PLAY OFF in the handler: what happens until it returns is no event either
hits = 10
PLAY "L64 C"
_DELAY .5
PLAY ON
_DELAY .1
PRINT hits
SYSTEM
fired:
hits = hits + 1
' the notes end before the handler does
IF hits < 4 THEN PLAY "L64 C": _DELAY .1
IF hits = 11 THEN PLAY "L64 C": _DELAY .1: PLAY OFF
RETURN
