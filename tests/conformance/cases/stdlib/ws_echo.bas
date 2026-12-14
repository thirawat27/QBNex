$CONSOLE:ONLY
'$IMPORT:'ws'
' The native ws module against the in-process WebSocket echo server (no internet).
DECLARE LIBRARY
    FUNCTION qb_ext_test_ws_server& (BYVAL count AS LONG)
END DECLARE
port& = qb_ext_test_ws_server&(3)
base$ = "ws://127.0.0.1:" + LTRIM$(STR$(port&))

c& = Ws_Connect&(base$ + "/chat?room=1", "X-Token: t1", 5000)
PRINT "connect"; (c& > 0); "["; LastError$; "]"; Ws_Connected&(c&); Ws_CloseCode&(c&)
PRINT "greeting ["; NextMsg$(c&); "]"
Ws_Send c&, "สวัสดี"
PRINT "text ["; NextMsg$(c&); "]"; Ws_Binary&
Ws_SendBinary c&, CHR$(1) + CHR$(2) + CHR$(0)
m$ = NextMsg$(c&)
PRINT "binary"; LEN(m$); ASC(m$, 1); ASC(m$, 3); Ws_Binary&
Ws_Send c&, STRING$(70000, "x")
PRINT "big"; LEN(NextMsg$(c&))
Ws_Send c&, ""
PRINT "empty ["; NextMsg$(c&); "]"
' the server pings; the program's pong comes back as a message
Ws_Send c&, "ping"
PRINT "ping ["; NextMsg$(c&); "] ["; NextMsg$(c&); "]"
' three fragments with a ping between them, joined into one message
Ws_Send c&, "split"
PRINT "fragments ["; NextMsg$(c&); "] ["; NextMsg$(c&); "]"
PRINT "nothing ["; Ws_Receive$(c&); "]"; Ws_Got&; Ws_Pending&(c&)
' the server closes with 4000 bye
Ws_Send c&, "close"
DO WHILE Ws_Connected&(c&)
    IF Ws_Wait&(c&, 50) THEN PRINT "late ["; Ws_Receive$(c&); "]"
LOOP
PRINT "closed"; Ws_CloseCode&(c&); "["; Ws_CloseReason$(c&); "]"; Ws_Open&(c&)
Ws_Send c&, "after"
PRINT "send after close: "; (LEN(LastError$) > 0)
Ws_Close c&

' the program closes
d& = Ws_Connect&(base$, "", 5000)
PRINT "second ["; NextMsg$(d&); "]"
Ws_Close d&, 1000, "done"
PRINT "after close ["; LastError$; "]"; Ws_Connected&(d&)
Ws_Close d&
PRINT "close twice: "; (LEN(LastError$) > 0)

' errors
e& = Ws_Connect&("http//nope", "", 1000)
PRINT "bad url"; e&; (LEN(LastError$) > 0)
e& = Ws_Connect&("ws://127.0.0.1:" + LTRIM$(STR$(port&)), "no colon here", 1000)
PRINT "bad header"; e&; (INSTR(LastError$, "not a header") > 0)
PRINT "done"
SYSTEM

' The next message, waiting up to 5 seconds.
FUNCTION NextMsg$ (c AS LONG)
    IF Ws_Wait&(c, 5000) THEN NextMsg$ = Ws_Receive$(c) ELSE NextMsg$ = "(nothing)"
END FUNCTION
