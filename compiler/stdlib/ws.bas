'===============================================================================
' QBNex Standard Library - ws ('$IMPORT:'ws')
'===============================================================================
' WebSocket client for ws:// and wss:// (TLS is rustls with the Mozilla root
' certificates, as in http). A connection works in the background: it answers
' pings and joins fragments by itself, and nothing waits unless asked to, so it
' fits a game loop or a window loop. Not available in the web build.
'
'   c& = Ws_Connect&("wss://example.com/socket", "Authorization: Bearer x")
'   IF c& = 0 THEN PRINT "failed: "; LastError: END
'   Ws_Send c&, "hello"
'   DO WHILE Ws_Open&(c&)
'       IF Ws_Wait&(c&, 100) THEN PRINT Ws_Receive$(c&)
'   LOOP
'   PRINT "closed"; Ws_CloseCode&(c&); Ws_CloseReason$(c&)
'   Ws_Close c&
'===============================================================================

'$IMPORT:'ext'

DECLARE LIBRARY
    FUNCTION qb_ext_ws_open& (BYVAL url AS _OFFSET, BYVAL ul AS _INTEGER64, BYVAL headers AS _OFFSET, BYVAL hl AS _INTEGER64, BYVAL timeoutMs AS LONG)
    FUNCTION qb_ext_ws_send& (BYVAL h AS LONG, BYVAL dat AS _OFFSET, BYVAL dl AS _INTEGER64, BYVAL isBinary AS LONG)
    FUNCTION qb_ext_ws_receive&& (BYVAL h AS LONG)
    FUNCTION qb_ext_ws_binary& ()
    FUNCTION qb_ext_ws_wait& (BYVAL h AS LONG, BYVAL ms AS LONG)
    FUNCTION qb_ext_ws_pending& (BYVAL h AS LONG)
    FUNCTION qb_ext_ws_connected& (BYVAL h AS LONG)
    FUNCTION qb_ext_ws_close_info& (BYVAL h AS LONG)
    FUNCTION qb_ext_ws_close& (BYVAL h AS LONG, BYVAL code AS LONG, BYVAL reason AS _OFFSET, BYVAL rl AS _INTEGER64)
END DECLARE

DIM SHARED Ws_LastBinary AS LONG
DIM SHARED Ws_LastGot AS LONG

' Opens a connection to url (ws:// or wss://); returns its handle, or 0 with
' LastError. headers: "Name: value" lines separated by CHR$(10) or CR LF.
' timeoutMs 0 means 30 seconds for connecting.
FUNCTION Ws_Connect& (url AS STRING, OPTIONAL headers AS STRING = "", OPTIONAL timeoutMs AS LONG = 0)
    DIM h AS LONG
    h = qb_ext_ws_open&(_OFFSET(url), LEN(url), _OFFSET(headers), LEN(headers), timeoutMs)
    Ext_Sync
    IF h < 0 THEN h = 0
    Ws_Connect& = h
END FUNCTION

' Sends a text message (UTF-8 text, as a string holds it) in the background. Not sent,
' with LastError set, while over 256 MB wait for a server that reads too slowly.
SUB Ws_Send (c AS LONG, message AS STRING)
    DIM r AS LONG
    r = qb_ext_ws_send&(c, _OFFSET(message), LEN(message), 0)
    Ext_Sync
END SUB

' Sends a binary message (any bytes).
SUB Ws_SendBinary (c AS LONG, bytes AS STRING)
    DIM r AS LONG
    r = qb_ext_ws_send&(c, _OFFSET(bytes), LEN(bytes), 1)
    Ext_Sync
END SUB

' The next message that has come; "" at once when there is none. Ws_Got tells
' an empty message from none, and Ws_Binary which kind it was.
FUNCTION Ws_Receive$ (c AS LONG)
    DIM n AS _INTEGER64
    n = qb_ext_ws_receive&&(c)
    Ws_LastGot = 0: Ws_LastBinary = 0
    IF n >= 0 THEN
        Ws_LastGot = -1
        Ws_LastBinary = (qb_ext_ws_binary& <> 0)
        IF n > 0 THEN Ws_Receive$ = Ext_Result$
    END IF
    Ext_Sync
END FUNCTION

' -1 when the last Ws_Receive took a message (even an empty one), else 0.
FUNCTION Ws_Got& ()
    Ws_Got& = Ws_LastGot
END FUNCTION

' -1 when the message the last Ws_Receive took was binary.
FUNCTION Ws_Binary& ()
    Ws_Binary& = Ws_LastBinary
END FUNCTION

' Waits up to ms milliseconds for a message; -1 when one is there (it is not
' taken), 0 when none came or the connection has ended.
FUNCTION Ws_Wait& (c AS LONG, ms AS LONG)
    Ws_Wait& = (qb_ext_ws_wait&(c, ms) <> 0)
END FUNCTION

' Messages that have come and are not taken yet.
FUNCTION Ws_Pending& (c AS LONG)
    Ws_Pending& = qb_ext_ws_pending&(c)
END FUNCTION

' -1 while the connection is up or messages are still waiting; 0 after that.
FUNCTION Ws_Open& (c AS LONG)
    Ws_Open& = (qb_ext_ws_connected&(c) <> 0) OR (qb_ext_ws_pending&(c) > 0)
END FUNCTION

' -1 while the connection is up (messages may still wait after it ends).
FUNCTION Ws_Connected& (c AS LONG)
    Ws_Connected& = (qb_ext_ws_connected&(c) <> 0)
END FUNCTION

' How the connection ended: 1000 normal, 1001 going away, 1006 broken, a code
' the server chose (4000 and up)...; 0 while it is open.
FUNCTION Ws_CloseCode& (c AS LONG)
    DIM code AS LONG
    code = qb_ext_ws_close_info&(c)
    IF code < 0 THEN code = 0
    Ws_CloseCode& = code
END FUNCTION

' The reason the server gave when it closed, or what broke the connection.
FUNCTION Ws_CloseReason$ (c AS LONG)
    IF qb_ext_ws_close_info&(c) > 0 THEN Ws_CloseReason$ = Ext_Result$
END FUNCTION

' Closes the connection (code 1000 unless given) and frees the handle.
SUB Ws_Close (c AS LONG, OPTIONAL code AS LONG = 1000, OPTIONAL reason AS STRING = "")
    DIM r AS LONG
    r = qb_ext_ws_close&(c, code, _OFFSET(reason), LEN(reason))
    Ext_Sync
END SUB
