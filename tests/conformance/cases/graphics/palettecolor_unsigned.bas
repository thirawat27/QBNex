$CONSOLE:ONLY
' _PALETTECOLOR gives a color as _RGB32 does: in a LONG it is a negative number.
i& = _NEWIMAGE(10, 10, 256)
DIM l AS LONG
l = _PALETTECOLOR(15, i&)
PRINT _PALETTECOLOR(15, i&) = _RGB32(255, 255, 255); l < 0; _PALETTECOLOR(15, i&)
SYSTEM
