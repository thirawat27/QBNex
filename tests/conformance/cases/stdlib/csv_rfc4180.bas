$CONSOLE:ONLY
'$IMPORT:'csv'
' RFC 4180: only a quote at the start of a field opens a quoted field; a separator
' may be longer than one character; an empty separator is an error.
DIM row AS List
Csv_Parse row, "5" + CHR$(34) + " screen,x," + CHR$(34) + "a,b" + CHR$(34)
PRINT List_Count&(row); "["; List_Join$(row, "|"); "]"
Csv_Parse row, "a; b; " + CHR$(34) + "c; d" + CHR$(34) + "; ", "; "
PRINT List_Count&(row); "["; List_Join$(row, "|"); "]"
PRINT Csv_Row$(row, "; ")
ON ERROR GOTO bad
Csv_Parse row, "a,b", ""
PRINT "went on"
SYSTEM
bad:
PRINT "error"; ERR
RESUME NEXT