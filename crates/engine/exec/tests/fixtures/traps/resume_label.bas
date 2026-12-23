$CONSOLE:ONLY
' The handler of each trap interrupts a SUB, fails, and leaves it with RESUME label: the
' trap can fire again.
DIM SHARED kind AS LONG, hits AS LONG
ON ERROR GOTO failed
ON TIMER(.02) GOSUB fired
ON KEY(1) GOSUB fired
ON STRIG(0) GOSUB fired
ON PLAY(1) GOSUB fired
FOR kind = 1 TO 4
    hits = 0
    IF kind = 1 THEN TIMER ON
    IF kind = 2 THEN KEY(1) ON
    IF kind = 3 THEN STRIG(0) ON
    IF kind = 4 THEN PLAY ON
    busy
    PRINT "not reached"
again:
    cause "b"
    t# = TIMER(.001)
    DO: LOOP UNTIL hits > 1 OR TIMER(.001) - t# > 5
    PRINT kind; hits > 1
    TIMER OFF: KEY(1) OFF: STRIG(0) OFF: PLAY OFF
NEXT
SYSTEM
fired:
hits = hits + 1
IF hits = 1 THEN ERROR 77
RETURN
failed:
IF ERR = 77 THEN RESUME again
PRINT "error"; ERR
SYSTEM

SUB busy
    cause "a"
    t# = TIMER(.001)
    DO: LOOP UNTIL TIMER(.001) - t# > 5
END SUB

' the script presses F1 (2) and the first button of the first pad (3) for these files
SUB cause (step$)
    IF kind = 2 OR kind = 3 THEN OPEN "go" + LTRIM$(STR$(kind)) + step$ FOR OUTPUT AS #1: CLOSE #1
    IF kind = 4 THEN PLAY "MB L64 C"
END SUB
