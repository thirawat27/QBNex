$CONSOLE:ONLY
' _RED, _GREEN, _BLUE and _ALPHA of a CONST use the screen mode of their second argument.
CONST r = _RED(_RGB32(200, 10, 20), 32), g = _GREEN(_RGB32(200, 10, 20), 32), b = _BLUE(_RGB32(200, 10, 20), 32)
CONST a = _ALPHA(_RGBA32(200, 10, 20, 77), 32)
CONST r8 = _RED(4, 256), g8 = _GREEN(2, 256), b8 = _BLUE(200, 256), a8 = _ALPHA(200, 256)
CONST m = _RGB32(1, _RED(_RGB32(7, 8, 9), 32), 3) - _RGB32(1, 7, 3)
PRINT r; g; b; a; m
im = _NEWIMAGE(1, 1, 256)
PRINT r8 = _RED(4, im); g8 = _GREEN(2, im); b8 = _BLUE(200, im); a8 = _ALPHA(200, im)
SYSTEM
