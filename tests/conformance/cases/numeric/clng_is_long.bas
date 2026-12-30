$CONSOLE:ONLY
' CLNG gives a LONG: its result does not depend on what stands around it.
PRINT HEX$(CLNG(70000)); " "; HEX$(CLNG(-1)); " "; OCT$(CLNG(70000)); " "; _BIN$(CLNG(65536))
PRINT SQR(CLNG(16777217)); EXP(CLNG(100))
PRINT _IIF(1, CLNG(70000), 0)
SYSTEM
