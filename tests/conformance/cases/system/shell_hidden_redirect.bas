$CONSOLE:ONLY
' SHELL _HIDE of a program with > or | : cmd does it (the program got "> file" as its
' arguments, no file was made and no error raised)
f$ = "conf_hidden.txt"
SHELL _HIDE "hostname > " + f$
PRINT _FILEEXISTS(f$)
IF _FILEEXISTS(f$) THEN KILL f$
SHELL _HIDE "hostname | findstr /r . > " + CHR$(34) + f$ + CHR$(34)
PRINT _FILEEXISTS(f$)
IF _FILEEXISTS(f$) THEN KILL f$
SHELL _DONTWAIT _HIDE "hostname > " + f$
t# = TIMER
DO UNTIL _FILEEXISTS(f$) OR ABS(TIMER - t#) > 10: _DELAY .05: LOOP
PRINT _FILEEXISTS(f$)
' the program may still have the file open
ON ERROR GOTO wait4it
IF _FILEEXISTS(f$) THEN KILL f$
SYSTEM
wait4it:
IF ABS(TIMER - t#) > 20 THEN SYSTEM
_DELAY .1
RESUME
