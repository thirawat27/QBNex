$CONSOLE:ONLY
'$IMPORT:'ws'
' Many messages to a server that answers each before it reads the next: the connection goes
' on reading while the server does not, so neither side waits for the other forever.
DECLARE LIBRARY
    FUNCTION qb_ext_test_ws_server& (BYVAL count AS LONG)
END DECLARE
c& = Ws_Connect&("ws://127.0.0.1:" + LTRIM$(STR$(qb_ext_test_ws_server&(1))), "", 5000)
IF Ws_Wait&(c&, 5000) THEN PRINT Ws_Receive$(c&)
FOR i& = 1 TO 150: Ws_Send c&, STRING$(60000, CHR$(48 + i& MOD 10)): NEXT
PRINT "sent ["; LastError$; "]"
DO WHILE got& < 150
    IF Ws_Wait&(c&, 10000) = 0 THEN EXIT DO
    m$ = Ws_Receive$(c&): got& = got& + 1
    IF m$ <> "echo: " + STRING$(60000, CHR$(48 + got& MOD 10)) THEN PRINT "wrong message"; got&
LOOP
PRINT "got"; got&; Ws_CloseCode&(c&); "["; Ws_CloseReason$(c&); "]"
Ws_Close c&
SYSTEM
