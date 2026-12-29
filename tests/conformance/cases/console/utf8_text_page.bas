$CONSOLE
' An item of UTF-8 text stays on the line when its cells fit, and _PRINTWIDTH of a text
' page counts cells.
t$ = "กกกกกกกกกกกกกกกกกกกกกกกกกกกกกก"
PRINT "0123456789"; : PRINT t$;
r = CSRLIN: c = POS(0)
PRINT
PRINT STRING$(60, "x"); : PRINT t$;
r2 = CSRLIN: c2 = POS(0)
w = _PRINTWIDTH(t$)
w2 = _PRINTWIDTH("abc")
w3 = _PRINTWIDTH(STRING$(5, 196))
_DEST _CONSOLE
PRINT r; c
PRINT r2; c2
PRINT w; w2; w3
SYSTEM
