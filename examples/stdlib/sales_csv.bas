$CONSOLE:ONLY
' Sales report: csv, path and math. Writes a CSV file (with quoted cells),
' reads it back line by line and prints totals per region.
'$IMPORT:'csv'
'$IMPORT:'path'
'$IMPORT:'math'
'$IMPORT:'strings'

folder$ = "stdlib-demo"
IF NOT Path_Exists(folder$) THEN MKDIR folder$
file$ = Path_Join(folder$, "sales.csv")

DIM row AS List
OPEN file$ FOR OUTPUT AS #1
row.Split "region,product,units,price"
PRINT #1, Csv_Row(row)
DATA North,"Rice, jasmine",120,42.5
DATA South,Fish sauce,80,35
DATA North,Soap 'Fresh',45,22.75
DATA East,Notebook,200,15
DATA South,"Rice, jasmine",60,42.5
DATA East,Soap 'Fresh',10,22.75
FOR i = 1 TO 6
    READ r$, p$, u, pr#
    row.Clear
    row.Add r$: row.Add Str_Replace(p$, "'", CHR$(34)): row.Add LTRIM$(STR$(u)): row.Add LTRIM$(STR$(pr#))
    PRINT #1, Csv_Row(row)
NEXT
CLOSE #1

PRINT "Wrote "; Path_Base(file$); " in "; Path_Dir(file$); " ("; Path_Ext(file$); ")"
OPEN file$ FOR INPUT AS #1
LINE INPUT #1, header$
PRINT "Header: "; header$
DIM regions AS Dict
best# = 0: grand# = 0
DO UNTIL EOF(1)
    LINE INPUT #1, l$
    Csv_Parse row, l$
    amount# = VAL(row.Get(2)) * VAL(row.Get(3))
    regions.Set row.Get(0), STR$(VAL(regions.Get(row.Get(0), "0")) + amount#)
    IF amount# > best# THEN best# = amount#: bestName$ = row.Get(1) + " in " + row.Get(0)
    grand# = grand# + amount#
    PRINT "  "; Str_PadRight(row.Get(1), 16); Str_PadLeft(row.Get(2), 5); " x "; Str_PadLeft(row.Get(3), 6)
LOOP
CLOSE #1

PRINT
FOR i = 0 TO regions.Count - 1
    v# = VAL(regions.Value(i))
    share# = v# / grand#
    bar = Math_Clamp(INT(Math_Lerp(0, 30, share#) + .5), 1, 30)
    PRINT USING "\     \ ######.## ###% "; regions.Key(i); v#; share# * 100;
    PRINT STRING$(bar, "*")
NEXT
PRINT USING "Total   ######.##"; grand#
PRINT "Best line: "; bestName$
hi# = 0: lo# = grand#
FOR i = 0 TO regions.Count - 1
    hi# = Math_Max(hi#, VAL(regions.Value(i))): lo# = Math_Min(lo#, VAL(regions.Value(i)))
NEXT
PRINT USING "Largest / smallest region: ######.## / ######.##"; hi#; lo#

' Other separators.
Csv_Parse row, "2024-06-01;" + CHR$(34) + "a;b" + CHR$(34) + ";42", ";"
PRINT row.Count; "cells: "; row.Join(" | ")
KILL file$: RMDIR folder$
SYSTEM
