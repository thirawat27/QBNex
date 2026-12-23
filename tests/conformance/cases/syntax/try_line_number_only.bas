$CONSOLE:ONLY
' The only TRY of the program stands behind a line number, and its words are apart by
' tabs and several spaces.
10 TRY
ERROR 5
CATCH	e
PRINT "c"; e
END	TRY
20 TRY
ERROR 6
CATCH   e
PRINT "c"; e
END  TRY
DIM s(1 TO 2) AS STRING
s(1) = "x": s(2) = "y"
FOR	EACH	q$	IN	s()
PRINT q$
NEXT
ENUM	Color
red
green
END	ENUM
PRINT green
SYSTEM
