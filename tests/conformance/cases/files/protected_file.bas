$CONSOLE:ONLY
' KILL leaves a read-only file alone (error 75, as in QB64), and NAME of a file that is
' open is error 75, not "File not found"
ON ERROR GOTO h
f$ = "conf_protected.txt"
OPEN f$ FOR OUTPUT AS #1: CLOSE
SHELL _HIDE "attrib +r " + f$
KILL f$
PRINT _FILEEXISTS(f$)
SHELL _HIDE "attrib -r " + f$
OPEN f$ FOR BINARY LOCK READ WRITE AS #1
NAME f$ AS "conf_protected2.txt"
CLOSE
KILL f$
PRINT _FILEEXISTS(f$)
SYSTEM
h:
PRINT "error"; ERR
RESUME NEXT
