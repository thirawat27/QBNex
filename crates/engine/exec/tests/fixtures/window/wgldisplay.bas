SCREEN _NEWIMAGE(320, 200, 32)
DIM SHARED frames AS LONG
LINE (0, 0)-(319, 199), _RGB32(0, 255, 0), BF
_DISPLAY
' drawn after _DISPLAY: not to be seen before the next one
LINE (0, 0)-(319, 199), _RGB32(255, 255, 0), BF
' ready.txt: frames came after _DISPLAY, or none in 150 passes
DO
    _LIMIT 30
    n = n + 1
    IF ready = 0 AND (frames > 3 OR n > 150) THEN
        ready = 1
        OPEN "ready.txt" FOR OUTPUT AS #1
        CLOSE #1
    END IF
LOOP

SUB _GL
    _glBegin _GL_TRIANGLES
    _glColor3f 1, 0, 0
    _glVertex2f -0.5, -0.5
    _glVertex2f 0.5, -0.5
    _glVertex2f 0, 0.5
    _glEnd
    frames = frames + 1
END SUB
