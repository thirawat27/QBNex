$CONSOLE:ONLY
' SEEK() is 64 bits wide, as LOF and LOC are: a file can be larger than a LONG counts.
OPEN "position_test.tmp" FOR BINARY AS #1
SEEK #1, 5000000001
PRINT HEX$(SEEK(1)); _IIF(1, SEEK(1), 0)
CLOSE #1
KILL "position_test.tmp"
SYSTEM
