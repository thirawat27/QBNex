$CONSOLE:ONLY
' A picture of 0 pixels, or wider than an image may be, does not load: -1 and no error
' (it ended the program in the 256 colour modes and raised error 5 in 32-bit colour)
ON ERROR GOTO h
f$ = "conf_nopixels.bmp"
DIM w AS LONG, v AS LONG
DATA 0,0,0,5,5,0,70000,1,1,70000,2,1
FOR k = 1 TO 6
    READ w, v
    IF _FILEEXISTS(f$) THEN KILL f$
    OPEN f$ FOR BINARY AS #1
    b$ = "BM" + STRING$(8, 0) + MKL$(54) + MKL$(40) + MKL$(w) + MKL$(v) + MKI$(1) + MKI$(24) + STRING$(32, 0)
    PUT #1, , b$
    CLOSE
    FOR m = 1 TO 3
        i& = 0
        i& = _LOADIMAGE(f$, VAL(MID$("032256257", m * 3 - 2, 3)))
        IF i& < -1 THEN PRINT "loaded"; _WIDTH(i&); _HEIGHT(i&);: _FREEIMAGE i& ELSE PRINT i&;
    NEXT
    PRINT
NEXT
KILL f$
SYSTEM
h:
PRINT "error"; ERR;
RESUME NEXT
