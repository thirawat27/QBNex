$CONSOLE:ONLY
ON ERROR GOTO eh
x$ = ENVIRON$(0)
PRINT "err"; e; "["; x$; "]"
SYSTEM
eh:
e = ERR
RESUME NEXT
