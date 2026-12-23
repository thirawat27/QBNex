$CONSOLE:ONLY
' NOT in a CONST with _ANDALSO or _ORELSE leaves the types of what follows alone.
CONST a% = NOT (32767 _ANDALSO 0)
CONST b& = (NOT 3~&& AND 2.5F0)
CONST c% = NOT (0 _ORELSE 2.5)
CONST d&& = NOT 2.5 _ORELSE 0
s = a% + 1.5
w# = 2.25
PRINT a%; b&; c%; d&&; s; w#; s * w#
END
