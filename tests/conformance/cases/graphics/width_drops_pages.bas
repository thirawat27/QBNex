$SCREENHIDE
$CONSOLE
' WIDTH frees the other pages of the screen: a page made after it has the VIEW and
' the WINDOW of the page that was in use, not those of a freed page
SCREEN 9, , 1, 1
VIEW (10, 10)-(20, 20)
WIDTH 80, 43
SCREEN 9, , 2, 2
LINE (0, 0)-(100, 100), 5, BF
a = POINT(50, 50): b = POINT(100, 100): c = POINT(101, 101)
_DEST _CONSOLE
PRINT a; b; c
SYSTEM
