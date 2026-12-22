' A text page has at most 32766 columns and rows: PRINT past that wrote outside the page
$CONSOLE:ONLY
ON ERROR GOTO failed
DIM t AS LONG
t = _NEWIMAGE(80, 32767, 0)
t = _NEWIMAGE(40000, 25, 0)
t = _NEWIMAGE(80, 32766, 0)
_DEST t
LOCATE 32766, 1
PRINT "x"
PRINT "y";
row = CSRLIN: col = POS(0)
_DEST _CONSOLE
PRINT "row"; row; "column"; col
_FREEIMAGE t
t = _NEWIMAGE(32766, 3, 0)
_DEST t
LOCATE 1, 32766
PRINT "ab";
row = CSRLIN: col = POS(0)
_DEST _CONSOLE
PRINT "row"; row; "column"; col
' 32-bit images may be wider
t = _NEWIMAGE(40000, 2, 32)
PRINT _WIDTH(t)
SCREEN 0
_DEST 0
WIDTH 80, 32767
WIDTH 40000, 25
PRINT "still here";
_DEST _CONSOLE
PRINT _WIDTH(0); _HEIGHT(0)
SYSTEM
failed:
d = _DEST
_DEST _CONSOLE
PRINT "error"; ERR
_DEST d
RESUME NEXT
