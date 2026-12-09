$CONSOLE:ONLY
'$IMPORT:'collections'
' A tab after DIM or REDIM (or between the words) still declares the variable for
' method calls on it.
DIM	a AS List
a.Add "x"
DIM  SHARED	b	AS	List
b.Add "y": b.Add "z"
PRINT a.Count; b.Count; b.Join$("+")
SYSTEM
