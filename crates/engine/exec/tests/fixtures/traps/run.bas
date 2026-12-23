$CONSOLE:ONLY
' RUN starts the program over without the traps the first run had switched on.
IF NOT _FILEEXISTS("second") THEN
    OPEN "second" FOR OUTPUT AS #1: CLOSE #1
    ON TIMER(.02) GOSUB ticked
    ON KEY(1) GOSUB pressed
    ON STRIG(0) GOSUB fired
    ON PLAY(1) GOSUB played
    TIMER ON: KEY(1) ON: STRIG(0) ON: PLAY ON
    RUN
END IF
' (the script presses F1 and the button of the first pad when this file is there)
OPEN "go" FOR OUTPUT AS #1: CLOSE #1
PLAY "MB L64 C"
t# = TIMER(.001)
DO
    n = n + 1
LOOP UNTIL TIMER(.001) - t# > 1.5
PRINT "timer"; ticks > 0; "key"; keys; "strig"; buttons; "play"; plays
SYSTEM
ticked: ticks = ticks + 1: RETURN
pressed: keys = keys + 1: RETURN
fired: buttons = buttons + 1: RETURN
played: plays = plays + 1: RETURN
