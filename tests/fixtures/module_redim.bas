' a module resizes both arrays of another one, not only the first on the line
$CONSOLE:ONLY
'$IMPORT:'grow'
GrowGrid
IF UBOUND(gridCells) = 9 AND UBOUND(gridNames) = 9 THEN PRINT "ok"
SYSTEM
