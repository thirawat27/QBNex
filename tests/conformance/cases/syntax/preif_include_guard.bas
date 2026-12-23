$CONSOLE:ONLY
' An included file sets a flag that guards its DEF FN: read again, it adds nothing.
'$INCLUDE:'preif_include_guard.bi'
'$INCLUDE:'preif_include_guard.bi'
$IF GUARDED THEN
    DEF FNb (x) = x + 1
$ELSE
    DEF FNb (x) = 0
$END IF
PRINT FNa(4); FNb(4)
SYSTEM
