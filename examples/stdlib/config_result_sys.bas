$CONSOLE:ONLY
' Settings loader: result, sys, path and collections. Reads an INI file into
' a Dict, reports errors with a Result instead of ERROR, and lets
' environment variables and command-line arguments override settings.
'   config_result_sys            uses the built-in example file
'   config_result_sys width=1024 overrides one setting
'$IMPORT:'result'
'$IMPORT:'sys'
'$IMPORT:'path'
'$IMPORT:'collections'
'$IMPORT:'strings'

ini$ = Path_Join("stdlib-config", "app.ini")
IF NOT Path_Exists("stdlib-config") THEN MKDIR "stdlib-config"
OPEN ini$ FOR OUTPUT AS #1
PRINT #1, "; example settings"
PRINT #1, "[window]"
PRINT #1, "width = 800"
PRINT #1, "height = 600"
PRINT #1, "title = My QBNex App"
PRINT #1, "[user]"
PRINT #1, "name = guest"
PRINT #1, "broken line without equals"
CLOSE #1

bits$ = " (32-bit)": IF Sys_Is64Bit THEN bits$ = " (64-bit)"
PRINT "Platform: "; Sys_Platform; bits$
PRINT "Home:     "; Sys_Home
PRINT "Program:  "; Path_Base(Sys_Arg(0))
PRINT

DIM settings AS Dict
DIM r AS Result
LoadIni settings, Path_Join("stdlib-config", "missing.ini"), r
IF r.Failed THEN PRINT "Error"; r.Code; ": "; r.Message
LoadIni settings, ini$, r
IF r.Failed THEN PRINT "Error"; r.Code; ": "; r.Message ELSE PRINT r.Value

' Overrides: QBNEX_DEMO_<KEY> environment variables, then key=value arguments.
FOR i = 0 TO settings.Count - 1
    k$ = settings.Key(i)
    envName$ = "QBNEX_DEMO_" + UCASE$(Str_Replace(k$, ".", "_"))
    IF Sys_HasEnv(envName$) THEN settings.Set k$, Sys_Env(envName$)
NEXT
FOR i = 1 TO Sys_ArgCount
    a$ = Sys_Arg(i)
    p = INSTR(a$, "=")
    IF p THEN settings.Set "window." + LEFT$(a$, p - 1), MID$(a$, p + 1)
NEXT

PRINT
FOR i = 0 TO settings.Count - 1
    PRINT "  "; Str_PadRight(settings.Key(i), 15); "= "; settings.Value(i)
NEXT
PRINT "Area:"; VAL(settings.Get("window.width")) * VAL(settings.Get("window.height")); "pixels"
PRINT "Editor: "; Sys_Env("EDITOR", "(not set, using notepad)")

KILL ini$: RMDIR "stdlib-config"
SYSTEM

SUB LoadIni (dest AS Dict, file AS STRING, r AS Result)
    IF NOT Path_Exists(file) THEN r.Fail Path_Base(file) + " was not found", 53: r.Context "loading settings": EXIT SUB
    dest.Clear
    section$ = "": n = 0: lineNo = 0
    f = FREEFILE
    OPEN file FOR INPUT AS #f
    DO UNTIL EOF(f)
        LINE INPUT #f, l$
        lineNo = lineNo + 1
        l$ = Str_Trim(l$)
        IF l$ = "" OR Str_StartsWith(l$, ";") THEN _CONTINUE
        IF Str_StartsWith(l$, "[") AND Str_EndsWith(l$, "]") THEN section$ = MID$(l$, 2, LEN(l$) - 2): _CONTINUE
        p = INSTR(l$, "=")
        IF p = 0 THEN
            PRINT "  (line"; lineNo; "skipped: no '=')"
            _CONTINUE
        END IF
        dest.Set section$ + "." + Str_Trim(LEFT$(l$, p - 1)), Str_Trim(MID$(l$, p + 1))
        n = n + 1
    LOOP
    CLOSE #f
    r.Ok "Loaded" + STR$(n) + " settings from " + Path_Base(file)
END SUB
