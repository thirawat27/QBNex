$CONSOLE:ONLY
' An ON TIMER handler that interrupts a FUNCTION called back by library code (bsearch) and
' fails ends that call: the error is raised where the library was called, the procedures
' there keep their BYREF strings, and the timer can fire again.
DECLARE LIBRARY
    SUB bsearch (BYVAL what AS _OFFSET, BYVAL base AS _OFFSET, BYVAL count AS _OFFSET, BYVAL size AS _OFFSET, BYVAL compare AS _OFFSET)
END DECLARE
DIM SHARED ticks AS LONG, fail AS LONG
DIM a AS STRING
ON ERROR GOTO failed
ON TIMER(.02) GOSUB tick
a = "main's string"
FOR i = 1 TO 2
    fail = -1: ticks = 0
    TIMER ON
    search a
    PRINT "after search: "; a
    t# = TIMER(.001)
    DO: LOOP UNTIL ticks > 1 OR TIMER(.001) - t# > 5
    TIMER OFF
    PRINT "fires again:"; ticks > 1
NEXT
SYSTEM
tick:
ticks = ticks + 1
IF fail THEN fail = 0: ERROR 77
RETURN
failed:
PRINT "error"; ERR
RESUME NEXT

' (bsearch only hands the two addresses on to the FUNCTION, which does not use them)
SUB search (text AS STRING)
    text = text + "!"
    bsearch 1, 1, 1, 1, _OFFSET(slow)
    PRINT "in search: "; text
END SUB

FUNCTION slow& (pa AS _OFFSET, pb AS _OFFSET)
    t# = TIMER(.001)
    DO: LOOP UNTIL TIMER(.001) - t# > 5
END FUNCTION
