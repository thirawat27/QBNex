$CONSOLE:ONLY
$ASSERTS:CONSOLE
' A failed _ASSERT has an error number of its own: 315 with a message, 314 without. ERROR n does not.
ON ERROR GOTO handler
_ASSERT 1 = 2, "one is not two"
_ASSERT 1 = 2
ERROR 314
PRINT "end"
SYSTEM
handler:
PRINT ERR; _ERRORLINE; _ERRORMESSAGE$
RESUME NEXT
