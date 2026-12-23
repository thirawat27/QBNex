SCREEN _NEWIMAGE(320, 200, 32)
DIM SHARED frames AS LONG
' ready.txt: a frame is shown, or none came in 150 passes (no OpenGL here)
DO
    _LIMIT 30
    n = n + 1
    IF ready = 0 AND (frames > 0 OR n > 150) THEN
        ready = 1
        OPEN "ready.txt" FOR OUTPUT AS #1
        CLOSE #1
    END IF
LOOP

SUB _GL
    _glClearColor 0, 0, 1, 1
    _glClear _GL_COLOR_BUFFER_BIT
    _glBegin _GL_TRIANGLES
    _glColor3f 1, 0, 0
    _glVertex2f -0.5, -0.5
    _glVertex2f 0.5, -0.5
    _glVertex2f 0, 0.5
    _glEnd
    frames = frames + 1
END SUB
