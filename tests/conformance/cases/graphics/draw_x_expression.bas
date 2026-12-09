$SCREENHIDE
$CONSOLE
' DRAW "X" + VARPTR$(expression): the value of a string expression is put in a
' temporary STRING, whose commands DRAW runs (as QBasic does)
SCREEN 13
a$ = "R10"
DRAW "C4 BM10,10 X" + VARPTR$(a$ + " D5")
_DEST _CONSOLE
PRINT POINT(15, 10); POINT(20, 13); POINT(30, 10)
SYSTEM
