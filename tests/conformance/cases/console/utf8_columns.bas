$CONSOLE:ONLY
' TAB, the comma and POS count the cells of UTF-8 text, not its bytes.
PRINT "กกก"; TAB(10); "x"
PRINT "abc"; TAB(10); "x"
PRINT "กกกกก", "x"
PRINT "กี่"; POS(0)
PRINT "一二"; POS(0)
