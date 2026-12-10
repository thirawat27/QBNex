$CONSOLE:ONLY
' PSET in loops: points outside, transparency, STEP, VIEW and WINDOW, another destination
img& = _NEWIMAGE(64, 48, 32): two& = _NEWIMAGE(64, 48, 32): pal& = _NEWIMAGE(64, 48, 256)
_DEST img&: _SOURCE img&
FOR r = 1 TO 4
    FOR y = -4 TO 51: FOR x = -4 TO 67
        PSET (x, y), _RGB32(x * 3 + 20, y * 4 + 20, r)
    NEXT x, y
NEXT
x = POINT(0): y = POINT(1)
ToConsole: PRINT HEX$(POINT(0, 0)); " "; HEX$(POINT(63, 47)); " "; x; y
_DEST img&
FOR r = 1 TO 3000: PSET (r MOD 64, r MOD 48), _RGBA32(255, 0, 0, 40): NEXT
ToConsole: PRINT HEX$(POINT(5, 5)); " "; HEX$(POINT(17, 33))
_DEST img&: _DONTBLEND
FOR r = 1 TO 3000: PSET (r MOD 64, r MOD 48), _RGBA32(0, 9, 0, 40): NEXT
ToConsole: PRINT HEX$(POINT(5, 5)); " "; HEX$(POINT(17, 33))
_DEST img&: _BLEND
PSET (0, 0)
FOR r = 1 TO 60: PSET STEP(1, 0), _RGB32(r, 1, 2): NEXT
c& = POINT(60, 0): x = POINT(0): y = POINT(1)
ToConsole: PRINT HEX$(c&); x; y
_DEST img&
FOR r = 1 TO 2000
    IF r = 700 THEN VIEW (10, 10)-(40, 40)
    IF r = 1000 THEN WINDOW (0, 0)-(100, 100)
    IF r = 1300 THEN WINDOW: VIEW
    IF r = 1500 THEN _DEST two&
    PSET (r MOD 70 + .5, r MOD 50 + .49), _RGB32(r MOD 256, 200, 100)
NEXT
ToConsole: PRINT Sum&(img&); Sum&(two&)
_DEST pal&
FOR r = 1 TO 3000: PSET (r MOD 64, r MOD 48), r: PRESET (r MOD 60, 3): NEXT
ToConsole: PRINT Sum&(pal&)
SYSTEM
SUB ToConsole
    _DEST _CONSOLE
END SUB
FUNCTION Sum& (h AS LONG)
    _SOURCE h
    DIM x AS LONG, y AS LONG, t AS _INTEGER64
    FOR y = 0 TO 47: FOR x = 0 TO 63
        t = (t * 31 + POINT(x, y)) MOD 1000003
    NEXT x, y
    Sum& = t
END FUNCTION