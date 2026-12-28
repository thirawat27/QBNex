' No $CONSOLE and no other statement that draws: SUB _GL alone needs the window.
' The program was built as a console program, which never called it.
DIM SHARED frames AS LONG
t! = TIMER
DO: _LIMIT 60: LOOP UNTIL frames >= 3 OR TIMER - t! > 5
LPRINT "frames>=3:"; frames >= 3
SYSTEM

SUB _GL
    _glClear _GL_COLOR_BUFFER_BIT
    frames = frames + 1
END SUB
