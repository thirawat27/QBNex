$CONSOLE:ONLY
' PRINT puts no ; next to _ANDALSO and _ORELSE, as next to AND and OR.
a$ = "x"
PRINT a$ = "x" _ORELSE a$ = "y"
PRINT "x" = a$ _ANDALSO a$ = "y"; "text" "more"
SYSTEM
