$CONSOLE
' SCREEN frees the text screen. The next images do not get its handle: -1 means no image.
DIM s AS LONG, a AS LONG, b AS LONG
s = _NEWIMAGE(20, 10, 32)
SCREEN s
a = _NEWIMAGE(20, 10, 32)
b = _COPYIMAGE(a, 32)
IF a < -1 AND b < -1 AND a <> b THEN _ECHO "ok" ELSE _ECHO "wrong:" + STR$(a) + STR$(b)
SYSTEM
