$CONSOLE:ONLY
' Dots at the start of a file name are part of the name, as in Python's splitext.
'$IMPORT:'path'
DATA "..","a/..",".","..foo",".bashrc","...a.b","x.","a.tar.gz"
FOR i = 1 TO 8
    READ p$
    PRINT "["; Path_Stem(p$); "]["; Path_Ext(p$); "] ";
NEXT
PRINT
