'===============================================================================
' QBNex Standard Library - url ('$IMPORT:'url')
'===============================================================================
' URLs, like JavaScript's URL object and Python's urllib.parse (RFC 3986).
'
'   DIM u AS Url
'   u.Parse "https://user@Example.com:8080/a/b.txt?q=1&s=a+b#top"
'   PRINT u.hostname, u.port, u.pathname    example.com  8080  /a/b.txt
'   PRINT u.Query("s")                     a b
'   u.SetQuery "q", "two words": PRINT u.Format
'   PRINT Url_Encode("a b/c"), Url_Decode("a%20b")
'   PRINT Url_Resolve("http://a/b/c/d;p?q", "../g")   http://a/b/g
'
' The fields are variable-length strings (port is a LONG). A port that is
' not a number from 0 to 65535 is an error: port stays 0 and LastError
' says why. Query parameters are kept encoded, one "key=value" per line in
' queryData; Url_Query decodes them ("+" is a space).
'===============================================================================

'$IMPORT:'core'

TYPE Url
    href AS STRING
    protocol AS STRING
    username AS STRING
    password AS STRING
    hostname AS STRING
    port AS LONG
    pathname AS STRING
    search AS STRING
    hash AS STRING
    host AS STRING
    origin AS STRING
    queryCount AS INTEGER
    queryData AS STRING
END TYPE
' The port of a URL: digits only, 0 to 65535 (an empty port means none, as in
' "http://h:/"). Returns -1 when portText is not a valid port.
FUNCTION UrlPortValue& (libPortText AS STRING)
    DIM libI&, libC%, libV&
    IF LEN(libPortText) > 5 THEN UrlPortValue& = -1: EXIT FUNCTION
    FOR libI& = 1 TO LEN(libPortText)
        libC% = ASC(libPortText, libI&)
        IF libC% < 48 OR libC% > 57 THEN UrlPortValue& = -1: EXIT FUNCTION
        libV& = libV& * 10 + libC% - 48
    NEXT
    IF libV& > 65535 THEN libV& = -1
    UrlPortValue& = libV&
END FUNCTION

' Fills u from the text of a URL.
SUB Url_Parse (libUrlParseParts AS Url, libUrlParseText AS STRING)
    DIM libRest AS STRING, libAuth AS STRING, libHostPort AS STRING
    DIM libP&, libC&, libPortValue&

    Core_SetError ""
    libUrlParseParts.href = libUrlParseText
    libUrlParseParts.protocol = ""
    libUrlParseParts.username = ""
    libUrlParseParts.password = ""
    libUrlParseParts.hostname = ""
    libUrlParseParts.port = 0
    libUrlParseParts.pathname = ""
    libUrlParseParts.search = ""
    libUrlParseParts.hash = ""
    libUrlParseParts.host = ""
    libUrlParseParts.origin = ""
    libUrlParseParts.queryCount = 0
    libUrlParseParts.queryData = ""

    libRest = libUrlParseText
    libP& = INSTR(libRest, "#")
    IF libP& > 0 THEN
        libUrlParseParts.hash = MID$(libRest, libP&)
        libRest = LEFT$(libRest, libP& - 1)
    END IF
    libP& = INSTR(libRest, "?")
    IF libP& > 0 THEN
        libUrlParseParts.search = MID$(libRest, libP&)
        UrlParseQueryString MID$(libRest, libP& + 1), libUrlParseParts
        libRest = LEFT$(libRest, libP& - 1)
    END IF

    libP& = UrlSchemeEnd&(libRest)
    IF libP& > 0 THEN
        libUrlParseParts.protocol = LCASE$(LEFT$(libRest, libP&))
        libRest = MID$(libRest, libP& + 1)
    END IF

    IF LEFT$(libRest, 2) = "//" THEN
        libRest = MID$(libRest, 3)
        libP& = INSTR(libRest, "/")
        IF libP& > 0 THEN
            libHostPort = LEFT$(libRest, libP& - 1)
            libRest = MID$(libRest, libP&)
        ELSE
            libHostPort = libRest
            libRest = ""
        END IF
        libP& = UrlInstrRev%(libHostPort, "@")
        IF libP& > 0 THEN
            libAuth = LEFT$(libHostPort, libP& - 1)
            libHostPort = MID$(libHostPort, libP& + 1)
            libC& = INSTR(libAuth, ":")
            IF libC& > 0 THEN
                libUrlParseParts.username = LEFT$(libAuth, libC& - 1)
                libUrlParseParts.password = MID$(libAuth, libC& + 1)
            ELSE
                libUrlParseParts.username = libAuth
            END IF
        END IF
        libC& = UrlInstrRev%(libHostPort, ":")
        IF libC& > 0 AND INSTR(MID$(libHostPort, libC& + 1), "]") = 0 THEN
            libUrlParseParts.hostname = LCASE$(LEFT$(libHostPort, libC& - 1))
            libPortValue& = UrlPortValue&(MID$(libHostPort, libC& + 1))
            IF libPortValue& < 0 THEN
                Core_SetError "invalid port: " + MID$(libHostPort, libC& + 1)
            ELSE
                libUrlParseParts.port = libPortValue&
            END IF
        ELSE
            libUrlParseParts.hostname = LCASE$(libHostPort)
        END IF
        IF libRest = "" THEN libRest = "/"
    END IF
    libUrlParseParts.pathname = libRest

    IF libUrlParseParts.port > 0 THEN
        libUrlParseParts.host = libUrlParseParts.hostname + ":" + LTRIM$(STR$(libUrlParseParts.port))
    ELSE
        libUrlParseParts.host = libUrlParseParts.hostname
    END IF
    IF LEN(libUrlParseParts.protocol) > 0 AND LEN(libUrlParseParts.host) > 0 THEN
        libUrlParseParts.origin = libUrlParseParts.protocol + "//" + libUrlParseParts.host
    END IF
END SUB

' Length of "scheme:" at the start of a reference (0 when there is none).
FUNCTION UrlSchemeEnd& (libT AS STRING)
    DIM libI&, libC%
    FOR libI& = 1 TO LEN(libT)
        libC% = ASC(libT, libI&)
        SELECT CASE libC%
            CASE 65 TO 90, 97 TO 122
            CASE 48 TO 57, 43, 45, 46
                IF libI& = 1 THEN EXIT FUNCTION
            CASE 58
                IF libI& > 1 THEN UrlSchemeEnd& = libI&
                EXIT FUNCTION
            CASE ELSE
                EXIT FUNCTION
        END SELECT
    NEXT
END FUNCTION

SUB UrlParseQueryString (libUrlQueryText AS STRING, libUrlQueryParts AS Url)
    DIM libItem AS STRING, libRest AS STRING, libQd AS STRING
    DIM libP&, libN%
    libRest = libUrlQueryText
    DO WHILE LEN(libRest) > 0
        libP& = INSTR(libRest, "&")
        IF libP& > 0 THEN
            libItem = LEFT$(libRest, libP& - 1)
            libRest = MID$(libRest, libP& + 1)
        ELSE
            libItem = libRest
            libRest = ""
        END IF
        IF LEN(libItem) > 0 THEN
            IF libN% > 0 THEN libQd = libQd + CHR$(10)
            libQd = libQd + libItem
            libN% = libN% + 1
        END IF
    LOOP
    libUrlQueryParts.queryData = libQd
    libUrlQueryParts.queryCount = libN%
END SUB

' Percent-encodes everything except the RFC 3986 unreserved characters
' (JS encodeURIComponent, Python quote with safe="").
FUNCTION Url_Encode$ (libUrlEncodeComponentText AS STRING)
    DIM libI&, libC%, libR$
    FOR libI& = 1 TO LEN(libUrlEncodeComponentText)
        libC% = ASC(libUrlEncodeComponentText, libI&)
        SELECT CASE libC%
            CASE 65 TO 90, 97 TO 122, 48 TO 57, 45, 95, 46, 126
                libR$ = libR$ + CHR$(libC%)
            CASE ELSE
                libR$ = libR$ + "%" + RIGHT$("0" + HEX$(libC%), 2)
        END SELECT
    NEXT
    Url_Encode$ = libR$
END FUNCTION

' Decodes %XX escapes; a "%" not followed by two hex digits is kept as is.
FUNCTION Url_Decode$ (libUrlDecodeText AS STRING)
    DIM libI&, libR$, libH$
    libI& = 1
    DO WHILE libI& <= LEN(libUrlDecodeText)
        libH$ = MID$(libUrlDecodeText, libI& + 1, 2)
        IF MID$(libUrlDecodeText, libI&, 1) = "%" AND UrlIsHex2%(libH$) THEN
            libR$ = libR$ + CHR$(VAL("&H" + libH$))
            libI& = libI& + 3
        ELSE
            libR$ = libR$ + MID$(libUrlDecodeText, libI&, 1)
            libI& = libI& + 1
        END IF
    LOOP
    Url_Decode$ = libR$
END FUNCTION

FUNCTION UrlIsHex2% (libH AS STRING)
    DIM libI%, libC%
    IF LEN(libH) <> 2 THEN EXIT FUNCTION
    FOR libI% = 1 TO 2
        libC% = ASC(UCASE$(libH), libI%)
        IF NOT ((libC% >= 48 AND libC% <= 57) OR (libC% >= 65 AND libC% <= 70)) THEN EXIT FUNCTION
    NEXT
    UrlIsHex2% = -1
END FUNCTION

' Query-string value decoding: "+" is a space, then %XX escapes.
FUNCTION UrlDecodeQuery$ (libT AS STRING)
    DIM libI&, libR$
    libR$ = libT
    FOR libI& = 1 TO LEN(libR$)
        IF ASC(libR$, libI&) = 43 THEN MID$(libR$, libI&, 1) = " "
    NEXT
    UrlDecodeQuery$ = Url_Decode$(libR$)
END FUNCTION

' Sets query parameter urlSetKey (replaces it, or adds it at the end).
SUB Url_SetQuery (libUrlSetParts AS Url, libUrlSetKey AS STRING, libUrlSetValue AS STRING)
    DIM libLines$, libItem$, libQd$, libEncoded$
    DIM libP&, libEq&, libFound%, libN%
    libEncoded$ = Url_Encode$(libUrlSetKey) + "=" + Url_Encode$(libUrlSetValue)
    libLines$ = libUrlSetParts.queryData
    DO WHILE LEN(libLines$) > 0
        libP& = INSTR(libLines$, CHR$(10))
        IF libP& > 0 THEN
            libItem$ = LEFT$(libLines$, libP& - 1)
            libLines$ = MID$(libLines$, libP& + 1)
        ELSE
            libItem$ = libLines$
            libLines$ = ""
        END IF
        libEq& = INSTR(libItem$, "=")
        IF libEq& = 0 THEN libEq& = LEN(libItem$) + 1
        IF UrlDecodeQuery$(LEFT$(libItem$, libEq& - 1)) = libUrlSetKey THEN
            IF libFound% THEN libItem$ = "" ELSE libItem$ = libEncoded$
            libFound% = -1
        END IF
        IF LEN(libItem$) THEN
            IF libN% > 0 THEN libQd$ = libQd$ + CHR$(10)
            libQd$ = libQd$ + libItem$
            libN% = libN% + 1
        END IF
    LOOP
    IF NOT libFound% THEN
        IF libN% > 0 THEN libQd$ = libQd$ + CHR$(10)
        libQd$ = libQd$ + libEncoded$
        libN% = libN% + 1
    END IF
    libUrlSetParts.queryData = libQd$
    libUrlSetParts.queryCount = libN%
    libUrlSetParts.search = "?" + UrlLines$(libQd$, "&")
    libUrlSetParts.href = Url_Format$(libUrlSetParts)
END SUB

' The decoded value of query parameter urlGetKey ("" when it is not there).
FUNCTION Url_Query$ (libUrlGetParts AS Url, libUrlGetKey AS STRING)
    DIM libLines$, libItem$
    DIM libP&, libEq&
    libLines$ = libUrlGetParts.queryData
    DO WHILE LEN(libLines$) > 0
        libP& = INSTR(libLines$, CHR$(10))
        IF libP& > 0 THEN
            libItem$ = LEFT$(libLines$, libP& - 1)
            libLines$ = MID$(libLines$, libP& + 1)
        ELSE
            libItem$ = libLines$
            libLines$ = ""
        END IF
        libEq& = INSTR(libItem$, "=")
        IF libEq& = 0 THEN libEq& = LEN(libItem$) + 1
        IF UrlDecodeQuery$(LEFT$(libItem$, libEq& - 1)) = libUrlGetKey THEN
            Url_Query$ = UrlDecodeQuery$(MID$(libItem$, libEq& + 1))
            EXIT FUNCTION
        END IF
    LOOP
END FUNCTION

' The URL text of u's fields.
FUNCTION Url_Format$ (libUrlFormatParts AS Url)
    DIM libR$
    IF LEN(libUrlFormatParts.protocol) > 0 THEN libR$ = libUrlFormatParts.protocol
    IF LEN(libUrlFormatParts.hostname) > 0 THEN
        libR$ = libR$ + "//"
        IF LEN(libUrlFormatParts.username) > 0 THEN
            libR$ = libR$ + libUrlFormatParts.username
            IF LEN(libUrlFormatParts.password) > 0 THEN libR$ = libR$ + ":" + libUrlFormatParts.password
            libR$ = libR$ + "@"
        END IF
        libR$ = libR$ + libUrlFormatParts.hostname
        IF libUrlFormatParts.port > 0 THEN libR$ = libR$ + ":" + LTRIM$(STR$(libUrlFormatParts.port))
    END IF
    Url_Format$ = libR$ + libUrlFormatParts.pathname + libUrlFormatParts.search + libUrlFormatParts.hash
END FUNCTION

' A reference resolved against a base URL (RFC 3986 section 5.2; Python urljoin).
FUNCTION Url_Resolve$ (libUrlResolveBase AS STRING, libUrlResolveRelative AS STRING)
    DIM libB AS Url, libRes AS Url
    DIM libR$, libPath$, libQuery$, libFrag$, libP&, libBasePath$, libAuthority$
    libR$ = libUrlResolveRelative
    IF UrlSchemeEnd&(libR$) > 0 THEN
        Url_Parse libRes, libR$
        libRes.pathname = UrlNormalizePath$(libRes.pathname)
        Url_Resolve$ = Url_Format$(libRes)
        EXIT FUNCTION
    END IF
    Url_Parse libB, libUrlResolveBase
    libP& = INSTR(libR$, "#")
    IF libP& > 0 THEN
        libFrag$ = MID$(libR$, libP&)
        libR$ = LEFT$(libR$, libP& - 1)
    END IF
    libP& = INSTR(libR$, "?")
    IF libP& > 0 THEN
        libQuery$ = MID$(libR$, libP&)
        libR$ = LEFT$(libR$, libP& - 1)
    END IF
    IF LEN(libB.hostname) > 0 THEN
        libAuthority$ = "//"
        IF LEN(libB.username) > 0 THEN
            libAuthority$ = libAuthority$ + libB.username
            IF LEN(libB.password) > 0 THEN libAuthority$ = libAuthority$ + ":" + libB.password
            libAuthority$ = libAuthority$ + "@"
        END IF
        libAuthority$ = libAuthority$ + libB.host
    END IF
    IF LEFT$(libR$, 2) = "//" THEN
        Url_Parse libRes, libB.protocol + libUrlResolveRelative
        libRes.pathname = UrlNormalizePath$(libRes.pathname)
        Url_Resolve$ = Url_Format$(libRes)
        EXIT FUNCTION
    END IF
    libBasePath$ = libB.pathname
    IF libR$ = "" THEN
        libPath$ = libBasePath$
        IF libQuery$ = "" THEN libQuery$ = libB.search
    ELSEIF LEFT$(libR$, 1) = "/" THEN
        libPath$ = UrlNormalizePath$(libR$)
    ELSEIF LEN(libAuthority$) > 0 AND libBasePath$ = "" THEN
        libPath$ = UrlNormalizePath$("/" + libR$)
    ELSE
        libP& = UrlInstrRev%(libBasePath$, "/")
        libPath$ = UrlNormalizePath$(LEFT$(libBasePath$, libP&) + libR$)
    END IF
    Url_Resolve$ = libB.protocol + libAuthority$ + libPath$ + libQuery$ + libFrag$
END FUNCTION

' The file path of a file:/// URL (other text is returned as it is).
FUNCTION Url_ToPath$ (libUrlFileUrl AS STRING)
    DIM libT$
    libT$ = libUrlFileUrl
    IF LEFT$(LCASE$(libT$), 8) = "file:///" THEN
        libT$ = MID$(libT$, 9)
        ' file:///C:/x -> C:/x, file:///usr/x -> /usr/x
        IF NOT (LEN(libT$) >= 2 AND MID$(libT$, 2, 1) = ":") THEN libT$ = "/" + libT$
        Url_ToPath$ = Url_Decode$(libT$)
    ELSE
        Url_ToPath$ = libUrlFileUrl
    END IF
END FUNCTION

' The file:/// URL of a file path.
FUNCTION Url_FromPath$ (libUrlFilePath AS STRING)
    DIM libT$, libI&, libC%, libR$
    libT$ = libUrlFilePath
    FOR libI& = 1 TO LEN(libT$)
        IF ASC(libT$, libI&) = 92 THEN MID$(libT$, libI&, 1) = "/"
    NEXT
    IF LEFT$(libT$, 1) = "/" THEN libT$ = MID$(libT$, 2)
    FOR libI& = 1 TO LEN(libT$)
        libC% = ASC(libT$, libI&)
        SELECT CASE libC%
            CASE 32, 35, 37, 63: libR$ = libR$ + "%" + RIGHT$("0" + HEX$(libC%), 2)
            CASE ELSE: libR$ = libR$ + CHR$(libC%)
        END SELECT
    NEXT
    Url_FromPath$ = "file:///" + libR$
END FUNCTION

FUNCTION UrlInstrRev% (libUrlInstrText AS STRING, libUrlInstrNeedle AS STRING)
    DIM libI&
    IF LEN(libUrlInstrNeedle) = 0 THEN EXIT FUNCTION
    FOR libI& = LEN(libUrlInstrText) - LEN(libUrlInstrNeedle) + 1 TO 1 STEP -1
        IF MID$(libUrlInstrText, libI&, LEN(libUrlInstrNeedle)) = libUrlInstrNeedle THEN
            UrlInstrRev% = libI&
            EXIT FUNCTION
        END IF
    NEXT
END FUNCTION


' RFC 3986 section 5.2.4 (remove_dot_segments).
FUNCTION UrlNormalizePath$ (libUrlNormalizeValue AS STRING)
    DIM inp$, out$, libP&
    inp$ = libUrlNormalizeValue
    DO WHILE LEN(inp$) > 0
        IF LEFT$(inp$, 3) = "../" THEN
            inp$ = MID$(inp$, 4)
        ELSEIF LEFT$(inp$, 2) = "./" THEN
            inp$ = MID$(inp$, 3)
        ELSEIF LEFT$(inp$, 3) = "/./" THEN
            inp$ = MID$(inp$, 3)
        ELSEIF inp$ = "/." THEN
            inp$ = "/"
        ELSEIF LEFT$(inp$, 4) = "/../" OR inp$ = "/.." THEN
            IF inp$ = "/.." THEN inp$ = "/" ELSE inp$ = MID$(inp$, 4)
            libP& = UrlInstrRev%(out$, "/")
            IF libP& > 0 THEN out$ = LEFT$(out$, libP& - 1) ELSE out$ = ""
        ELSEIF inp$ = "." OR inp$ = ".." THEN
            inp$ = ""
        ELSE
            libP& = INSTR(2, inp$, "/")
            IF libP& = 0 THEN libP& = LEN(inp$) + 1
            out$ = out$ + LEFT$(inp$, libP& - 1)
            inp$ = MID$(inp$, libP&)
        END IF
    LOOP
    UrlNormalizePath$ = out$
END FUNCTION

' Lines of text joined with replaceLineReplacement.
FUNCTION UrlLines$ (libReplaceLineText AS STRING, libReplaceLineReplacement AS STRING)
    DIM libR$, libI&, libC$
    FOR libI& = 1 TO LEN(libReplaceLineText)
        libC$ = MID$(libReplaceLineText, libI&, 1)
        IF libC$ = CHR$(10) THEN
            libR$ = libR$ + libReplaceLineReplacement
        ELSEIF libC$ <> CHR$(13) THEN
            libR$ = libR$ + libC$
        END IF
    NEXT
    UrlLines$ = libR$
END FUNCTION
