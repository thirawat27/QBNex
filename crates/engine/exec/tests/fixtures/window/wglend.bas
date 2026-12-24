SCREEN _NEWIMAGE(320, 200, 32)
DIM SHARED frames AS LONG
DO
    _LIMIT 60
    n = n + 1
LOOP UNTIL frames > 40 OR n > 600
SYSTEM 7

SUB _GL
    _glClear _GL_DEPTH_BUFFER_BIT
    frames = frames + 1
END SUB
