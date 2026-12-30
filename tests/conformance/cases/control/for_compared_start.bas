$CONSOLE:ONLY
' Only the first = of a FOR gives the start; the others compare.
a = 6: b = 3
FOR i = (a = b) TO 1: PRINT i;: NEXT: PRINT
FOR i = 1 TO (a = 6) * -3 STEP -(a <> b): PRINT i;: NEXT: PRINT
FOR i = 3 TO 1 STEP (a = 6): PRINT i;: NEXT: PRINT
SYSTEM
