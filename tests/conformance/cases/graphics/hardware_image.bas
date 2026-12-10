$CONSOLE
' Hardware images (mode 33): what is drawn on them, put on others and read back.
DEFLNG A-Z
DIM SHARED sum AS _UNSIGNED _INTEGER64
DIM cv AS LONG, scr AS LONG, sp AS LONG, b AS LONG, m AS _MEM
scr = _NEWIMAGE(200, 150, 33): SCREEN scr
_DISPLAY
p = _NEWIMAGE(200, 150, 32): cv = _COPYIMAGE(p, 33)
sp = _NEWIMAGE(20, 14, 32): _DEST sp
FOR y = 0 TO 13: FOR x = 0 TO 19: PSET (x, y), _RGBA32(x * 12, y * 18, 99, 40 + x * 11): NEXT: NEXT
FOR f = 1 TO 5
    _DEST cv
    LINE (0, 0)-(199, 149), _RGB32(20 * f, 40, 60), BF
    LINE (10, 10)-(90, 70), _RGBA32(250, 90, 0, 130), BF
    LINE (5, 140)-(180, 20), _RGB32(255, 255, 255)
    LINE (100, 5)-(150, 45), _RGB32(0, 255, 0), B
    CIRCLE (120, 90), 30, _RGB32(255, 0, 255)
    PSET (3, 3), _RGB32(1, 2, 3)
    _PUTIMAGE (20, 20), sp, cv
    _PUTIMAGE (150, 90)-(110, 130), sp, cv
    _PUTIMAGE (190, 140), sp, cv
    _PUTIMAGE (-5, -4), sp, cv
    Check "drawn", cv
    _DEST cv
    CLS , _RGB32(9, 9, 9)
    LINE (0, 0)-(199, 149), _RGB32(0, 0, 90), BF
    COLOR _RGB32(255, 255, 0), _RGBA32(0, 0, 0, 0)
    _PRINTSTRING (30, 60), "text" + STR$(f), cv
    LINE (30, 80)-(99, 99), _RGB32(200, 0, 0), BF
    PAINT (60, 90), _RGB32(0, 200, 0)
    Check "text", cv
    _DEST cv: LINE (0, 0)-(199, 149), _RGB32(0, 90, 90), BF
    _PUTIMAGE (40, 40)-(160, 120), sp, cv
    b = _COPYIMAGE(cv, 32)
    _DEST cv: LINE (0, 0)-(50, 50), _RGB32(0, 0, 0), BF
    Check "copy", b
    Check "after", cv
    _DEST 0
    _PUTIMAGE (0, 0), cv, 0
    LINE (70, 70)-(80, 80), _RGB32(255, 0, 0), BF
    Check "screen", 0
    _PUTIMAGE (0, 0), b, 0
    _DISPLAY
    Check "shown", 0
    _SETALPHA 90, , b
    _DEST cv: LINE (0, 0)-(199, 149), _RGB32(99, 90, 90), BF
    _PUTIMAGE , b, cv
    Check "faded", cv
    _DEST cv: LINE (0, 0)-(199, 149), _RGB32(9, 90, 90), BF
    _PUTIMAGE (0, 0)-(99, 74), cv, cv
    Check "itself", cv
    _DEST cv: LINE (0, 0)-(199, 149), _RGB32(5, 6, 7), BF
    m = _MEMIMAGE(cv)
    _ECHO "mem " + HEX$(_MEMGET(m, m.OFFSET + 400, _UNSIGNED LONG))
    _MEMFREE m: _FREEIMAGE cv: cv = _COPYIMAGE(b, 33): _FREEIMAGE b
    _DONTBLEND cv
    LINE (0, 0)-(199, 149), _RGBA32(5, 6, 7, 50), BF
    Check "noblend", cv
    _BLEND cv
NEXT
SYSTEM

SUB Check (what$, i AS LONG)
    DIM x, y, was
    sum = 17
    was = _SOURCE: _SOURCE i
    FOR y = 0 TO 149: FOR x = 0 TO 199
        sum = (sum * 31 + POINT(x, y)) MOD 1000000007
    NEXT: NEXT
    _SOURCE was
    _ECHO what$ + STR$(sum)
END SUB
