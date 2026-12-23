$CONSOLE:ONLY
' An included file is read as the main one is: with a UTF-8 BOM, a Ctrl-Z at its end (DOS),
' lines ended by CR alone (old Macs), or empty.
'$INCLUDE:'inc_encodings/bom.bi'
'$INCLUDE:'inc_encodings/ctrlz.bi'
'$INCLUDE:'inc_encodings/cr.bi'
'$INCLUDE:'inc_encodings/empty.bi'
'$INCLUDE:'inc_encodings/all.bi'
PRINT "end"
SYSTEM
