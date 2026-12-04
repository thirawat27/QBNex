'===============================================================================
' QBNex Standard Library - json ('$IMPORT:'json')
'===============================================================================
' RFC 8259 JSON, like Python's json. A value is a handle (an INTEGER, 0 = none).
' Read with a path: names and 0-based indexes, "user.tags.0" or "items[2].id".
'
'   root = Json_Parse(text$)                 0 on error: LastError, Json_ErrorPos
'   PRINT Json_Str(root, "name")            text of a value ("" when missing)
'   PRINT Json_Num(root, "tags[1]")         Json_Bool, Json_Type ("object", ...)
'   FOR i = 0 TO Json_Count(root, "tags") - 1 ...     Json_Has, Json_Key
'   o = Json_Object: Json_SetStr o, "name", "Ann": Json_SetNum o, "age", 42
'   a = Json_Array: Json_PushStr a, "x": Json_Set o, "list", a
'   PRINT Json_Stringify(o)                 Json_Stringify(o, 2) indents
'   Json_Free root                           gives a document back
'
' Strings are bytes: \uXXXX escapes (with surrogate pairs) become UTF-8.
' Parsed numbers are written back exactly as they were. Objects keep member
' order; setting a key that is there replaces its value. Adding a value that
' already belongs to an array or object adds a copy. Up to 32767 values exist
' at a time; Json_FreeAll gives every value back.
'===============================================================================

'$IMPORT:'core'

CONST JSON_TYPE_NULL = 0
CONST JSON_TYPE_BOOLEAN = 1
CONST JSON_TYPE_NUMBER = 2
CONST JSON_TYPE_STRING = 3
CONST JSON_TYPE_ARRAY = 4
CONST JSON_TYPE_OBJECT = 5

CONST JSON_POOL_MAX = 32767
CONST JSON_MAX_DEPTH = 500

' Value pool: grown by JsonAllocValue (the arrays are declared without a size,
' so this line does not reset them wherever the module is placed). A free
' value has type JSON_TYPE_FREE; JsonNextSibling% links the free values.
CONST JSON_TYPE_FREE = -1
DIM SHARED JsonValueType%()
DIM SHARED JsonBoolValue%()
DIM SHARED JsonNumValue#()
DIM SHARED JsonStrValue$() ' string value, or the source text of a parsed number
DIM SHARED JsonKey$() ' member name when the parent is an object
DIM SHARED JsonParent%()
DIM SHARED JsonFirstChild%()
DIM SHARED JsonLastChild%()
DIM SHARED JsonNextSibling%()
DIM SHARED JsonChildCount%()
DIM SHARED JsonParseLog%() ' the values a parse made, freed when it fails
DIM SHARED JsonPoolCapacity%
DIM SHARED JsonValuePoolSize%
DIM SHARED JsonFreeValue%
DIM SHARED JsonParseLogged&
DIM SHARED JsonParseLogCap&
DIM SHARED JsonParsing AS _BYTE
DIM SHARED JsonPrettyPrint AS _BYTE
DIM SHARED JsonIndentSize%
DIM SHARED JsonSrc$
DIM SHARED JsonPos&
DIM SHARED JsonErrMsg$
DIM SHARED JsonErrPos&
DIM SHARED JsonDepth%


' Gives every JSON value back (every handle is then invalid).
SUB Json_FreeAll ()
    JsonValuePoolSize% = 0
    JsonFreeValue% = 0
END SUB

FUNCTION JsonAllocValue% ()
    DIM libN%, libC&
    IF JsonFreeValue% > 0 THEN
        libN% = JsonFreeValue%
        JsonFreeValue% = JsonNextSibling%(libN%)
    ELSE
        IF JsonValuePoolSize% >= JSON_POOL_MAX THEN EXIT FUNCTION
        libN% = JsonValuePoolSize% + 1
        IF libN% > JsonPoolCapacity% THEN
            libC& = JsonPoolCapacity% * 2&
            IF libC& < 64 THEN libC& = 64
            IF libC& > JSON_POOL_MAX THEN libC& = JSON_POOL_MAX
            REDIM _PRESERVE JsonValueType%(1 TO libC&)
            REDIM _PRESERVE JsonBoolValue%(1 TO libC&)
            REDIM _PRESERVE JsonNumValue#(1 TO libC&)
            REDIM _PRESERVE JsonStrValue$(1 TO libC&)
            REDIM _PRESERVE JsonKey$(1 TO libC&)
            REDIM _PRESERVE JsonParent%(1 TO libC&)
            REDIM _PRESERVE JsonFirstChild%(1 TO libC&)
            REDIM _PRESERVE JsonLastChild%(1 TO libC&)
            REDIM _PRESERVE JsonNextSibling%(1 TO libC&)
            REDIM _PRESERVE JsonChildCount%(1 TO libC&)
            JsonPoolCapacity% = libC&
        END IF
        JsonValuePoolSize% = libN%
    END IF
    IF JsonParsing THEN
        JsonParseLogged& = JsonParseLogged& + 1
        IF JsonParseLogged& > JsonParseLogCap& THEN
            JsonParseLogCap& = JsonParseLogCap& * 2 + 64
            REDIM _PRESERVE JsonParseLog%(1 TO JsonParseLogCap&)
        END IF
        JsonParseLog%(JsonParseLogged&) = libN%
    END IF
    JsonValueType%(libN%) = JSON_TYPE_NULL
    JsonBoolValue%(libN%) = 0
    JsonNumValue#(libN%) = 0
    JsonStrValue$(libN%) = ""
    JsonKey$(libN%) = ""
    JsonParent%(libN%) = 0
    JsonFirstChild%(libN%) = 0
    JsonLastChild%(libN%) = 0
    JsonNextSibling%(libN%) = 0
    JsonChildCount%(libN%) = 0
    JsonAllocValue% = libN%
END FUNCTION

FUNCTION JsonValid% (libValueIndex AS INTEGER)
    IF libValueIndex >= 1 AND libValueIndex <= JsonValuePoolSize% THEN JsonValid% = (JsonValueType%(libValueIndex) <> JSON_TYPE_FREE)
END FUNCTION

' Gives back a value and all values in it (a document: free its root); it is first removed from the array
' or object that holds it. Its handle (and those of its children) are then
' invalid and are used again for new values.
SUB Json_Free (libValueIndex AS INTEGER)
    DIM libP%, libC%, libPrev%
    IF NOT JsonValid%(libValueIndex) THEN EXIT SUB
    libP% = JsonParent%(libValueIndex)
    IF JsonValid%(libP%) THEN
        libC% = JsonFirstChild%(libP%)
        DO WHILE libC% > 0
            IF libC% = libValueIndex THEN
                IF libPrev% > 0 THEN JsonNextSibling%(libPrev%) = JsonNextSibling%(libC%) ELSE JsonFirstChild%(libP%) = JsonNextSibling%(libC%)
                IF JsonLastChild%(libP%) = libC% THEN JsonLastChild%(libP%) = libPrev%
                JsonChildCount%(libP%) = JsonChildCount%(libP%) - 1
                EXIT DO
            END IF
            libPrev% = libC%
            libC% = JsonNextSibling%(libC%)
        LOOP
    END IF
    JsonFreeTree libValueIndex
END SUB

SUB JsonFreeTree (libValueIndex AS INTEGER)
    DIM libC%, libNx%
    libC% = JsonFirstChild%(libValueIndex)
    DO WHILE libC% > 0
        libNx% = JsonNextSibling%(libC%)
        JsonFreeTree libC%
        libC% = libNx%
    LOOP
    JsonFreeOne libValueIndex
END SUB

SUB JsonFreeOne (libValueIndex AS INTEGER)
    JsonValueType%(libValueIndex) = JSON_TYPE_FREE
    JsonStrValue$(libValueIndex) = ""
    JsonKey$(libValueIndex) = ""
    JsonParent%(libValueIndex) = 0
    JsonFirstChild%(libValueIndex) = 0
    JsonLastChild%(libValueIndex) = 0
    JsonChildCount%(libValueIndex) = 0
    JsonNextSibling%(libValueIndex) = JsonFreeValue%
    JsonFreeValue% = libValueIndex
END SUB

'------------------------------------------------------------------ creation

FUNCTION JsonCreateNull% ()
    JsonCreateNull% = JsonAllocValue%
END FUNCTION

FUNCTION JsonCreateBoolean% (libValue AS _BYTE)
    DIM libV%
    libV% = JsonAllocValue%
    IF libV% > 0 THEN
        JsonValueType%(libV%) = JSON_TYPE_BOOLEAN
        IF libValue THEN JsonBoolValue%(libV%) = -1
    END IF
    JsonCreateBoolean% = libV%
END FUNCTION

FUNCTION JsonCreateNumber% (libValue AS DOUBLE)
    DIM libV%
    libV% = JsonAllocValue%
    IF libV% > 0 THEN
        JsonValueType%(libV%) = JSON_TYPE_NUMBER
        JsonNumValue#(libV%) = libValue
    END IF
    JsonCreateNumber% = libV%
END FUNCTION

FUNCTION JsonCreateString% (libValue AS STRING)
    DIM libV%
    libV% = JsonAllocValue%
    IF libV% > 0 THEN
        JsonValueType%(libV%) = JSON_TYPE_STRING
        JsonStrValue$(libV%) = libValue
    END IF
    JsonCreateString% = libV%
END FUNCTION

FUNCTION JsonCreateArray% ()
    DIM libV%
    libV% = JsonAllocValue%
    IF libV% > 0 THEN JsonValueType%(libV%) = JSON_TYPE_ARRAY
    JsonCreateArray% = libV%
END FUNCTION

FUNCTION JsonCreateObject% ()
    DIM libV%
    libV% = JsonAllocValue%
    IF libV% > 0 THEN JsonValueType%(libV%) = JSON_TYPE_OBJECT
    JsonCreateObject% = libV%
END FUNCTION

' Deep copy of a value (used when a value that already has a parent is added).
FUNCTION JsonClone% (libValueIndex AS INTEGER)
    DIM libV%, libC%, libK%
    IF NOT JsonValid%(libValueIndex) THEN EXIT FUNCTION
    libV% = JsonAllocValue%
    IF libV% = 0 THEN EXIT FUNCTION
    JsonValueType%(libV%) = JsonValueType%(libValueIndex)
    JsonBoolValue%(libV%) = JsonBoolValue%(libValueIndex)
    JsonNumValue#(libV%) = JsonNumValue#(libValueIndex)
    JsonStrValue$(libV%) = JsonStrValue$(libValueIndex)
    libC% = JsonFirstChild%(libValueIndex)
    DO WHILE libC% > 0
        libK% = JsonClone%(libC%)
        IF libK% = 0 THEN EXIT DO
        JsonKey$(libK%) = JsonKey$(libC%)
        JsonLinkChild libV%, libK%
        libC% = JsonNextSibling%(libC%)
    LOOP
    JsonClone% = libV%
END FUNCTION

SUB JsonLinkChild (libParentIndex AS INTEGER, libChildIndex AS INTEGER)
    JsonParent%(libChildIndex) = libParentIndex
    JsonNextSibling%(libChildIndex) = 0
    IF JsonLastChild%(libParentIndex) > 0 THEN
        JsonNextSibling%(JsonLastChild%(libParentIndex)) = libChildIndex
    ELSE
        JsonFirstChild%(libParentIndex) = libChildIndex
    END IF
    JsonLastChild%(libParentIndex) = libChildIndex
    JsonChildCount%(libParentIndex) = JsonChildCount%(libParentIndex) + 1
END SUB

' A child that is free to link: the value itself, or a copy when it already
' has a parent (or is the container itself / one of its ancestors).
FUNCTION JsonAdoptable% (libContainerIndex AS INTEGER, libValueIndex AS INTEGER)
    DIM libA%
    IF NOT JsonValid%(libValueIndex) THEN
        JsonAdoptable% = JsonCreateNull%
        EXIT FUNCTION
    END IF
    libA% = libContainerIndex
    DO WHILE libA% > 0
        IF libA% = libValueIndex THEN
            JsonAdoptable% = JsonClone%(libValueIndex)
            EXIT FUNCTION
        END IF
        libA% = JsonParent%(libA%)
    LOOP
    IF JsonParent%(libValueIndex) <> 0 THEN
        JsonAdoptable% = JsonClone%(libValueIndex)
    ELSE
        JsonAdoptable% = libValueIndex
    END IF
END FUNCTION

SUB JsonArrayPush (libArrayIndex AS INTEGER, libValueIndex AS INTEGER)
    DIM libC%
    IF NOT JsonValid%(libArrayIndex) THEN EXIT SUB
    IF JsonValueType%(libArrayIndex) <> JSON_TYPE_ARRAY THEN EXIT SUB
    libC% = JsonAdoptable%(libArrayIndex, libValueIndex)
    IF libC% = 0 THEN EXIT SUB
    JsonKey$(libC%) = ""
    JsonLinkChild libArrayIndex, libC%
END SUB

SUB JsonObjectSet (libObjectIndex AS INTEGER, libMemberName AS STRING, libValueIndex AS INTEGER)
    DIM libC%, libP%, libOld%
    IF NOT JsonValid%(libObjectIndex) THEN EXIT SUB
    IF JsonValueType%(libObjectIndex) <> JSON_TYPE_OBJECT THEN EXIT SUB
    libC% = JsonAdoptable%(libObjectIndex, libValueIndex)
    IF libC% = 0 THEN EXIT SUB
    JsonKey$(libC%) = libMemberName
    ' replace an existing member in place
    libP% = 0
    libOld% = JsonFirstChild%(libObjectIndex)
    DO WHILE libOld% > 0
        IF JsonKey$(libOld%) = libMemberName THEN
            JsonParent%(libC%) = libObjectIndex
            JsonNextSibling%(libC%) = JsonNextSibling%(libOld%)
            IF libP% > 0 THEN JsonNextSibling%(libP%) = libC% ELSE JsonFirstChild%(libObjectIndex) = libC%
            IF JsonLastChild%(libObjectIndex) = libOld% THEN JsonLastChild%(libObjectIndex) = libC%
            JsonParent%(libOld%) = 0
            JsonNextSibling%(libOld%) = 0
            EXIT SUB
        END IF
        libP% = libOld%
        libOld% = JsonNextSibling%(libOld%)
    LOOP
    JsonLinkChild libObjectIndex, libC%
END SUB

SUB JsonObjectRemove (libObjectIndex AS INTEGER, libMemberName AS STRING)
    DIM libP%, libC%
    IF NOT JsonValid%(libObjectIndex) THEN EXIT SUB
    IF JsonValueType%(libObjectIndex) <> JSON_TYPE_OBJECT THEN EXIT SUB
    libC% = JsonFirstChild%(libObjectIndex)
    DO WHILE libC% > 0
        IF JsonKey$(libC%) = libMemberName THEN
            IF libP% > 0 THEN JsonNextSibling%(libP%) = JsonNextSibling%(libC%) ELSE JsonFirstChild%(libObjectIndex) = JsonNextSibling%(libC%)
            IF JsonLastChild%(libObjectIndex) = libC% THEN JsonLastChild%(libObjectIndex) = libP%
            JsonChildCount%(libObjectIndex) = JsonChildCount%(libObjectIndex) - 1
            JsonParent%(libC%) = 0
            JsonNextSibling%(libC%) = 0
            EXIT SUB
        END IF
        libP% = libC%
        libC% = JsonNextSibling%(libC%)
    LOOP
END SUB

'------------------------------------------------------------------- queries

FUNCTION JsonGetType% (libValueIndex AS INTEGER)
    IF JsonValid%(libValueIndex) THEN JsonGetType% = JsonValueType%(libValueIndex) ELSE JsonGetType% = JSON_TYPE_NULL
END FUNCTION

FUNCTION JsonGetBoolean% (libValueIndex AS INTEGER)
    IF JsonValid%(libValueIndex) THEN JsonGetBoolean% = JsonBoolValue%(libValueIndex)
END FUNCTION

FUNCTION JsonGetNumber# (libValueIndex AS INTEGER)
    IF JsonValid%(libValueIndex) THEN JsonGetNumber# = JsonNumValue#(libValueIndex)
END FUNCTION

FUNCTION JsonGetString$ (libValueIndex AS INTEGER)
    IF JsonValid%(libValueIndex) THEN
        IF JsonValueType%(libValueIndex) = JSON_TYPE_STRING THEN JsonGetString$ = JsonStrValue$(libValueIndex)
    END IF
END FUNCTION

FUNCTION JsonArrayLength% (libArrayIndex AS INTEGER)
    IF JsonValid%(libArrayIndex) THEN
        IF JsonValueType%(libArrayIndex) = JSON_TYPE_ARRAY OR JsonValueType%(libArrayIndex) = JSON_TYPE_OBJECT THEN JsonArrayLength% = JsonChildCount%(libArrayIndex)
    END IF
END FUNCTION

FUNCTION JsonObjectCount% (libObjectIndex AS INTEGER)
    JsonObjectCount% = JsonArrayLength%(libObjectIndex)
END FUNCTION

' 0-based element of an array (or member of an object, in order); 0 if none.
FUNCTION JsonArrayGet% (libArrayIndex AS INTEGER, libIndex AS INTEGER)
    DIM libC%, libI%
    IF NOT JsonValid%(libArrayIndex) OR libIndex < 0 THEN EXIT FUNCTION
    libC% = JsonFirstChild%(libArrayIndex)
    DO WHILE libC% > 0 AND libI% < libIndex
        libC% = JsonNextSibling%(libC%)
        libI% = libI% + 1
    LOOP
    JsonArrayGet% = libC%
END FUNCTION

FUNCTION JsonObjectGet% (libObjectIndex AS INTEGER, libMemberName AS STRING)
    DIM libC%
    IF NOT JsonValid%(libObjectIndex) THEN EXIT FUNCTION
    IF JsonValueType%(libObjectIndex) <> JSON_TYPE_OBJECT THEN EXIT FUNCTION
    libC% = JsonFirstChild%(libObjectIndex)
    DO WHILE libC% > 0
        IF JsonKey$(libC%) = libMemberName THEN
            JsonObjectGet% = libC%
            EXIT FUNCTION
        END IF
        libC% = JsonNextSibling%(libC%)
    LOOP
END FUNCTION

FUNCTION JsonObjectHas% (libObjectIndex AS INTEGER, libMemberName AS STRING)
    JsonObjectHas% = (JsonObjectGet%(libObjectIndex, libMemberName) > 0)
END FUNCTION

' Name of the 0-based member of an object.
FUNCTION JsonObjectKey$ (libObjectIndex AS INTEGER, libIndex AS INTEGER)
    DIM libC%
    IF JsonGetType%(libObjectIndex) <> JSON_TYPE_OBJECT THEN EXIT FUNCTION
    libC% = JsonArrayGet%(libObjectIndex, libIndex)
    IF libC% > 0 THEN JsonObjectKey$ = JsonKey$(libC%)
END FUNCTION

' Byte position (1-based) where the last Json_Parse failed.
FUNCTION Json_ErrorPos& ()
    Json_ErrorPos& = JsonErrPos&
END FUNCTION

'---------------------------------------------------------------- serializer

' JSON text of a value; indent > 0 puts members on lines indented that much.
FUNCTION Json_Stringify$ (libValueIndex AS INTEGER, OPTIONAL libIndent AS INTEGER = 0)
    JsonPrettyPrint = (libIndent > 0)
    JsonIndentSize% = libIndent
    Json_Stringify$ = JsonStringifyValue$(libValueIndex, 0)
    JsonPrettyPrint = 0
END FUNCTION

' JSON text for a DOUBLE: STR$ digits with a leading 0 and an E exponent.
FUNCTION JsonNumberText$ (libValue AS DOUBLE)
    DIM libS$, libP%
    IF libValue <> libValue THEN
        JsonNumberText$ = "null" ' NaN has no JSON form
        EXIT FUNCTION
    END IF
    libS$ = LTRIM$(STR$(libValue))
    libP% = INSTR(libS$, "D")
    IF libP% > 0 THEN MID$(libS$, libP%, 1) = "E"
    IF LEFT$(libS$, 1) = "." THEN libS$ = "0" + libS$
    IF LEFT$(libS$, 2) = "-." THEN libS$ = "-0" + MID$(libS$, 2)
    libP% = INSTR(libS$, ".E")
    IF libP% > 0 THEN libS$ = LEFT$(libS$, libP%) + "0" + MID$(libS$, libP% + 1)
    IF RIGHT$(libS$, 1) = "." THEN libS$ = libS$ + "0"
    JsonNumberText$ = libS$
END FUNCTION

FUNCTION JsonStringifyValue$ (libValueIndex AS INTEGER, libIndent AS INTEGER)
    DIM libR$, libC%, libNl$, libPad$, libInner$
    IF NOT JsonValid%(libValueIndex) THEN
        JsonStringifyValue$ = "null"
        EXIT FUNCTION
    END IF

    SELECT CASE JsonValueType%(libValueIndex)
        CASE JSON_TYPE_BOOLEAN
            IF JsonBoolValue%(libValueIndex) THEN libR$ = "true" ELSE libR$ = "false"
        CASE JSON_TYPE_NUMBER
            IF LEN(JsonStrValue$(libValueIndex)) THEN libR$ = JsonStrValue$(libValueIndex) ELSE libR$ = JsonNumberText$(JsonNumValue#(libValueIndex))
        CASE JSON_TYPE_STRING
            libR$ = CHR$(34) + JsonEscapeString$(JsonStrValue$(libValueIndex)) + CHR$(34)
        CASE JSON_TYPE_ARRAY, JSON_TYPE_OBJECT
            libNl$ = JsonNewLine$
            libPad$ = ""
            libInner$ = ""
            IF JsonPrettyPrint THEN
                libPad$ = JsonIndent$(libIndent + 1)
                libInner$ = JsonIndent$(libIndent)
            END IF
            IF JsonValueType%(libValueIndex) = JSON_TYPE_ARRAY THEN libR$ = "[" ELSE libR$ = "{"
            libC% = JsonFirstChild%(libValueIndex)
            IF libC% > 0 THEN libR$ = libR$ + libNl$
            DO WHILE libC% > 0
                libR$ = libR$ + libPad$
                IF JsonValueType%(libValueIndex) = JSON_TYPE_OBJECT THEN
                    libR$ = libR$ + CHR$(34) + JsonEscapeString$(JsonKey$(libC%)) + CHR$(34) + ":"
                    IF JsonPrettyPrint THEN libR$ = libR$ + " "
                END IF
                libR$ = libR$ + JsonStringifyValue$(libC%, libIndent + 1)
                libC% = JsonNextSibling%(libC%)
                IF libC% > 0 THEN libR$ = libR$ + ","
                libR$ = libR$ + libNl$
            LOOP
            IF JsonFirstChild%(libValueIndex) > 0 THEN libR$ = libR$ + libInner$
            IF JsonValueType%(libValueIndex) = JSON_TYPE_ARRAY THEN libR$ = libR$ + "]" ELSE libR$ = libR$ + "}"
        CASE ELSE
            libR$ = "null"
    END SELECT
    JsonStringifyValue$ = libR$
END FUNCTION

FUNCTION JsonEscapeString$ (libS AS STRING)
    DIM libI&, libC%, libR$
    FOR libI& = 1 TO LEN(libS)
        libC% = ASC(libS, libI&)
        SELECT CASE libC%
            CASE 34: libR$ = libR$ + "\" + CHR$(34)
            CASE 92: libR$ = libR$ + "\\"
            CASE 8: libR$ = libR$ + "\b"
            CASE 9: libR$ = libR$ + "\t"
            CASE 10: libR$ = libR$ + "\n"
            CASE 12: libR$ = libR$ + "\f"
            CASE 13: libR$ = libR$ + "\r"
            CASE IS < 32: libR$ = libR$ + "\u00" + RIGHT$("0" + LCASE$(HEX$(libC%)), 2)
            CASE ELSE: libR$ = libR$ + CHR$(libC%)
        END SELECT
    NEXT
    JsonEscapeString$ = libR$
END FUNCTION

FUNCTION JsonNewLine$ ()
    IF JsonPrettyPrint THEN JsonNewLine$ = CHR$(10) ELSE JsonNewLine$ = ""
END FUNCTION

FUNCTION JsonIndent$ (libLevel AS INTEGER)
    IF JsonIndentSize% <= 0 THEN JsonIndentSize% = 2
    JsonIndent$ = SPACE$(libLevel * JsonIndentSize%)
END FUNCTION

'-------------------------------------------------------------------- parser

' Parses a complete JSON text. Returns the root value, or 0 on error
' (LastError / Json_ErrorPos describe it).
FUNCTION Json_Parse% (libJsonString AS STRING)
    DIM libV%, libI&
    JsonParsing = -1
    JsonParseLogged& = 0
    libV% = JsonParseText%(libJsonString)
    JsonParsing = 0
    IF libV% = 0 THEN
        FOR libI& = JsonParseLogged& TO 1 STEP -1
            IF JsonValueType%(JsonParseLog%(libI&)) <> JSON_TYPE_FREE THEN JsonFreeOne JsonParseLog%(libI&)
        NEXT
    END IF
    JsonParseLogged& = 0
    Core_SetError JsonErrMsg$
    Json_Parse% = libV%
END FUNCTION

FUNCTION JsonParseText% (libJsonString AS STRING)
    DIM libV%
    JsonSrc$ = libJsonString
    JsonPos& = 1
    JsonErrMsg$ = ""
    JsonErrPos& = 0
    JsonDepth% = 0
    JsonSkipWs
    IF JsonPos& > LEN(JsonSrc$) THEN
        JsonFail "unexpected end of input, expected a value"
        EXIT FUNCTION
    END IF
    libV% = JsonParseAny%
    IF LEN(JsonErrMsg$) THEN EXIT FUNCTION
    JsonSkipWs
    IF JsonPos& <= LEN(JsonSrc$) THEN
        JsonFail "unexpected text after the value"
        EXIT FUNCTION
    END IF
    JsonParseText% = libV%
END FUNCTION

SUB JsonFail (libMessage AS STRING)
    IF LEN(JsonErrMsg$) = 0 THEN
        JsonErrMsg$ = libMessage
        JsonErrPos& = JsonPos&
    END IF
END SUB

SUB JsonSkipWs
    DIM libC%
    DO WHILE JsonPos& <= LEN(JsonSrc$)
        libC% = ASC(JsonSrc$, JsonPos&)
        IF libC% <> 32 AND libC% <> 9 AND libC% <> 10 AND libC% <> 13 THEN EXIT SUB
        JsonPos& = JsonPos& + 1
    LOOP
END SUB

FUNCTION JsonPeek% ()
    IF JsonPos& <= LEN(JsonSrc$) THEN JsonPeek% = ASC(JsonSrc$, JsonPos&) ELSE JsonPeek% = -1
END FUNCTION

FUNCTION JsonParseAny% ()
    DIM libC%, libV%
    JsonSkipWs
    libC% = JsonPeek%
    SELECT CASE libC%
        CASE -1
            JsonFail "unexpected end of input, expected a value"
        CASE 123 ' {
            JsonParseAny% = JsonParseObjectAt%
        CASE 91 ' [
            JsonParseAny% = JsonParseArrayAt%
        CASE 34 ' "
            DIM libS$
            libS$ = JsonParseStringText$
            IF LEN(JsonErrMsg$) = 0 THEN
                libV% = JsonCreateString%(libS$)
                IF libV% = 0 THEN JsonFail "out of JSON value space"
                JsonParseAny% = libV%
            END IF
        CASE 116 ' t
            JsonParseAny% = JsonParseLiteral%("true", JSON_TYPE_BOOLEAN, -1)
        CASE 102 ' f
            JsonParseAny% = JsonParseLiteral%("false", JSON_TYPE_BOOLEAN, 0)
        CASE 110 ' n
            JsonParseAny% = JsonParseLiteral%("null", JSON_TYPE_NULL, 0)
        CASE 45, 48 TO 57
            JsonParseAny% = JsonParseNumberAt%
        CASE ELSE
            JsonFail "unexpected character '" + CHR$(libC%) + "'"
    END SELECT
END FUNCTION

FUNCTION JsonParseLiteral% (libWord AS STRING, libKind AS INTEGER, libFlag AS INTEGER)
    DIM libV%
    IF MID$(JsonSrc$, JsonPos&, LEN(libWord)) <> libWord THEN
        JsonFail "invalid literal, expected " + libWord
        EXIT FUNCTION
    END IF
    JsonPos& = JsonPos& + LEN(libWord)
    libV% = JsonAllocValue%
    IF libV% = 0 THEN
        JsonFail "out of JSON value space"
        EXIT FUNCTION
    END IF
    JsonValueType%(libV%) = libKind
    JsonBoolValue%(libV%) = libFlag
    JsonParseLiteral% = libV%
END FUNCTION

FUNCTION JsonIsDigit% (libC AS INTEGER)
    JsonIsDigit% = (libC >= 48 AND libC <= 57)
END FUNCTION

' number = [ minus ] int [ frac ] [ exp ]   (RFC 8259 section 6)
FUNCTION JsonParseNumberAt% ()
    DIM libStart&, libV%, libT$
    libStart& = JsonPos&
    IF JsonPeek% = 45 THEN JsonPos& = JsonPos& + 1
    IF JsonPeek% = 48 THEN
        JsonPos& = JsonPos& + 1
        IF JsonIsDigit%(JsonPeek%) THEN
            JsonFail "leading zeros are not allowed"
            EXIT FUNCTION
        END IF
    ELSEIF JsonIsDigit%(JsonPeek%) THEN
        DO WHILE JsonIsDigit%(JsonPeek%): JsonPos& = JsonPos& + 1: LOOP
    ELSE
        JsonFail "expected a digit"
        EXIT FUNCTION
    END IF
    IF JsonPeek% = 46 THEN
        JsonPos& = JsonPos& + 1
        IF NOT JsonIsDigit%(JsonPeek%) THEN
            JsonFail "expected a digit after the decimal point"
            EXIT FUNCTION
        END IF
        DO WHILE JsonIsDigit%(JsonPeek%): JsonPos& = JsonPos& + 1: LOOP
    END IF
    IF JsonPeek% = 101 OR JsonPeek% = 69 THEN
        JsonPos& = JsonPos& + 1
        IF JsonPeek% = 43 OR JsonPeek% = 45 THEN JsonPos& = JsonPos& + 1
        IF NOT JsonIsDigit%(JsonPeek%) THEN
            JsonFail "expected a digit in the exponent"
            EXIT FUNCTION
        END IF
        DO WHILE JsonIsDigit%(JsonPeek%): JsonPos& = JsonPos& + 1: LOOP
    END IF
    libT$ = MID$(JsonSrc$, libStart&, JsonPos& - libStart&)
    libV% = JsonAllocValue%
    IF libV% = 0 THEN
        JsonFail "out of JSON value space"
        EXIT FUNCTION
    END IF
    JsonValueType%(libV%) = JSON_TYPE_NUMBER
    JsonNumValue#(libV%) = JsonNumberValue#(libT$)
    JsonStrValue$(libV%) = libT$
    JsonParseNumberAt% = libV%
END FUNCTION

' ' Value of a JSON number lexeme. Magnitudes beyond DOUBLE become the largest
' DOUBLE (with sign) and tiny ones 0, so VAL never sees an out-of-range text.
FUNCTION JsonNumberValue# (libT AS STRING)
    DIM libP&, libE&, libM$, libI&, libC%, libIntDigits&, libSeenPoint%, libLead&, libPos10&, libNeg%, libLeadInt%, libR#
    libP& = INSTR(libT, "e")
    IF libP& = 0 THEN libP& = INSTR(libT, "E")
    libM$ = libT
    IF libP& THEN
        libM$ = LEFT$(libT, libP& - 1)
        IF LEN(libT) - libP& > 9 THEN
            IF MID$(libT, libP& + 1, 1) = "-" THEN libE& = -999999999 ELSE libE& = 999999999
        ELSE
            libE& = VAL(MID$(libT, libP& + 1))
        END IF
    END IF
    libNeg% = (LEFT$(libM$, 1) = "-")
    ' pos10& = decimal exponent of the first significant digit (d.ddd x 10^pos10&)
    libLead& = 0
    FOR libI& = 1 TO LEN(libM$)
        libC% = ASC(libM$, libI&)
        IF libC% = 46 THEN
            libSeenPoint% = -1
        ELSEIF libC% >= 48 AND libC% <= 57 THEN
            IF NOT libSeenPoint% THEN libIntDigits& = libIntDigits& + 1
            IF libLead& = 0 AND libC% > 48 THEN
                libLead& = libIntDigits&
                IF libSeenPoint% THEN libLead& = -(libI& - INSTR(libM$, ".")) ' position after the point
                IF libSeenPoint% THEN libPos10& = libLead& ELSE libLeadInt% = -1
            END IF
        END IF
    NEXT
    IF libLead& = 0 THEN EXIT FUNCTION ' the value is zero
    IF libLeadInt% THEN libPos10& = libIntDigits& - libLead& ' first significant digit before the point
    IF libPos10& + libE& > 308 THEN
        IF libNeg% THEN JsonNumberValue# = -1.7976931348623157D+308 ELSE JsonNumberValue# = 1.7976931348623157D+308
        EXIT FUNCTION
    END IF
    IF libPos10& + libE& < -330 THEN EXIT FUNCTION
    libR# = VAL(libT)
    IF ABS(libR#) > 1.7976931348623157D+308 THEN ' a mantissa above 1.797...: VAL overflowed to infinity
        IF libNeg% THEN libR# = -1.7976931348623157D+308 ELSE libR# = 1.7976931348623157D+308
    END IF
    JsonNumberValue# = libR#
END FUNCTION
FUNCTION JsonHexValue& (libH AS STRING)
    DIM libI%, libC%, libV&
    IF LEN(libH) <> 4 THEN
        JsonHexValue& = -1
        EXIT FUNCTION
    END IF
    FOR libI% = 1 TO 4
        libC% = ASC(libH, libI%)
        SELECT CASE libC%
            CASE 48 TO 57: libV& = libV& * 16 + libC% - 48
            CASE 65 TO 70: libV& = libV& * 16 + libC% - 55
            CASE 97 TO 102: libV& = libV& * 16 + libC% - 87
            CASE ELSE
                JsonHexValue& = -1
                EXIT FUNCTION
        END SELECT
    NEXT
    JsonHexValue& = libV&
END FUNCTION

FUNCTION JsonUtf8$ (libCp AS LONG)
    IF libCp < &H80 THEN
        JsonUtf8$ = CHR$(libCp)
    ELSEIF libCp < &H800 THEN
        JsonUtf8$ = CHR$(&HC0 OR (libCp \ 64)) + CHR$(&H80 OR (libCp AND 63))
    ELSEIF libCp < &H10000 THEN
        JsonUtf8$ = CHR$(&HE0 OR (libCp \ 4096)) + CHR$(&H80 OR ((libCp \ 64) AND 63)) + CHR$(&H80 OR (libCp AND 63))
    ELSE
        JsonUtf8$ = CHR$(&HF0 OR (libCp \ 262144)) + CHR$(&H80 OR ((libCp \ 4096) AND 63)) + CHR$(&H80 OR ((libCp \ 64) AND 63)) + CHR$(&H80 OR (libCp AND 63))
    END IF
END FUNCTION

' Reads a string token at JsonPos& (which is on the opening quote).
FUNCTION JsonParseStringText$ ()
    DIM libR$, libC%, libRunStart&, libCp&, libLo&
    JsonPos& = JsonPos& + 1
    libRunStart& = JsonPos&
    DO
        IF JsonPos& > LEN(JsonSrc$) THEN
            JsonFail "unterminated string"
            EXIT FUNCTION
        END IF
        libC% = ASC(JsonSrc$, JsonPos&)
        IF libC% = 34 THEN
            libR$ = libR$ + MID$(JsonSrc$, libRunStart&, JsonPos& - libRunStart&)
            JsonPos& = JsonPos& + 1
            JsonParseStringText$ = libR$
            EXIT FUNCTION
        ELSEIF libC% < 32 THEN
            JsonFail "control character in string"
            EXIT FUNCTION
        ELSEIF libC% = 92 THEN
            libR$ = libR$ + MID$(JsonSrc$, libRunStart&, JsonPos& - libRunStart&)
            JsonPos& = JsonPos& + 1
            IF JsonPos& > LEN(JsonSrc$) THEN
                JsonFail "unterminated string"
                EXIT FUNCTION
            END IF
            libC% = ASC(JsonSrc$, JsonPos&)
            SELECT CASE libC%
                CASE 34: libR$ = libR$ + CHR$(34)
                CASE 92: libR$ = libR$ + "\"
                CASE 47: libR$ = libR$ + "/"
                CASE 98: libR$ = libR$ + CHR$(8)
                CASE 102: libR$ = libR$ + CHR$(12)
                CASE 110: libR$ = libR$ + CHR$(10)
                CASE 114: libR$ = libR$ + CHR$(13)
                CASE 116: libR$ = libR$ + CHR$(9)
                CASE 117 ' u
                    libCp& = JsonHexValue&(MID$(JsonSrc$, JsonPos& + 1, 4))
                    IF libCp& < 0 THEN
                        JsonFail "invalid \u escape"
                        EXIT FUNCTION
                    END IF
                    JsonPos& = JsonPos& + 4
                    IF libCp& >= &HD800& AND libCp& <= &HDBFF& THEN
                        IF MID$(JsonSrc$, JsonPos& + 1, 2) <> "\u" THEN
                            JsonFail "unpaired surrogate in \u escape"
                            EXIT FUNCTION
                        END IF
                        libLo& = JsonHexValue&(MID$(JsonSrc$, JsonPos& + 3, 4))
                        IF libLo& < &HDC00& OR libLo& > &HDFFF& THEN
                            JsonFail "unpaired surrogate in \u escape"
                            EXIT FUNCTION
                        END IF
                        JsonPos& = JsonPos& + 6
                        libCp& = &H10000 + (libCp& - &HD800&) * 1024 + (libLo& - &HDC00&)
                    ELSEIF libCp& >= &HDC00& AND libCp& <= &HDFFF& THEN
                        JsonFail "unpaired surrogate in \u escape"
                        EXIT FUNCTION
                    END IF
                    libR$ = libR$ + JsonUtf8$(libCp&)
                CASE ELSE
                    JsonFail "invalid escape \" + CHR$(libC%)
                    EXIT FUNCTION
            END SELECT
            JsonPos& = JsonPos& + 1
            libRunStart& = JsonPos&
        ELSE
            JsonPos& = JsonPos& + 1
        END IF
    LOOP
END FUNCTION

FUNCTION JsonParseArrayAt% ()
    DIM libA%, libV%
    JsonDepth% = JsonDepth% + 1
    IF JsonDepth% > JSON_MAX_DEPTH THEN
        JsonFail "nesting too deep"
        EXIT FUNCTION
    END IF
    libA% = JsonCreateArray%
    IF libA% = 0 THEN
        JsonFail "out of JSON value space"
        EXIT FUNCTION
    END IF
    JsonPos& = JsonPos& + 1
    JsonSkipWs
    IF JsonPeek% = 93 THEN
        JsonPos& = JsonPos& + 1
        JsonDepth% = JsonDepth% - 1
        JsonParseArrayAt% = libA%
        EXIT FUNCTION
    END IF
    DO
        libV% = JsonParseAny%
        IF LEN(JsonErrMsg$) THEN EXIT FUNCTION
        JsonLinkChild libA%, libV%
        JsonSkipWs
        SELECT CASE JsonPeek%
            CASE 44
                JsonPos& = JsonPos& + 1
            CASE 93
                JsonPos& = JsonPos& + 1
                EXIT DO
            CASE -1
                JsonFail "unexpected end of input in array"
                EXIT FUNCTION
            CASE ELSE
                JsonFail "expected ',' or ']'"
                EXIT FUNCTION
        END SELECT
    LOOP
    JsonDepth% = JsonDepth% - 1
    JsonParseArrayAt% = libA%
END FUNCTION

FUNCTION JsonParseObjectAt% ()
    DIM libO%, libV%, libK$, libOld%
    JsonDepth% = JsonDepth% + 1
    IF JsonDepth% > JSON_MAX_DEPTH THEN
        JsonFail "nesting too deep"
        EXIT FUNCTION
    END IF
    libO% = JsonCreateObject%
    IF libO% = 0 THEN
        JsonFail "out of JSON value space"
        EXIT FUNCTION
    END IF
    JsonPos& = JsonPos& + 1
    JsonSkipWs
    IF JsonPeek% = 125 THEN
        JsonPos& = JsonPos& + 1
        JsonDepth% = JsonDepth% - 1
        JsonParseObjectAt% = libO%
        EXIT FUNCTION
    END IF
    DO
        JsonSkipWs
        IF JsonPeek% <> 34 THEN
            IF JsonPeek% = -1 THEN JsonFail "unexpected end of input in object" ELSE JsonFail "expected a string key"
            EXIT FUNCTION
        END IF
        libK$ = JsonParseStringText$
        IF LEN(JsonErrMsg$) THEN EXIT FUNCTION
        JsonSkipWs
        IF JsonPeek% <> 58 THEN
            JsonFail "expected ':'"
            EXIT FUNCTION
        END IF
        JsonPos& = JsonPos& + 1
        libV% = JsonParseAny%
        IF LEN(JsonErrMsg$) THEN EXIT FUNCTION
        ' a duplicate key keeps the last value: the one it replaces is given back
        libOld% = JsonObjectGet%(libO%, libK$)
        JsonObjectSet libO%, libK$, libV%
        IF libOld% > 0 THEN
            IF JsonParent%(libOld%) = 0 THEN JsonFreeTree libOld%
        END IF
        JsonSkipWs
        SELECT CASE JsonPeek%
            CASE 44
                JsonPos& = JsonPos& + 1
            CASE 125
                JsonPos& = JsonPos& + 1
                EXIT DO
            CASE -1
                JsonFail "unexpected end of input in object"
                EXIT FUNCTION
            CASE ELSE
                JsonFail "expected ',' or '}'"
                EXIT FUNCTION
        END SELECT
    LOOP
    JsonDepth% = JsonDepth% - 1
    JsonParseObjectAt% = libO%
END FUNCTION

'-------------------------------------------

'---------------------------------------------------------------- public API

' The value at path inside v ("" = v itself): member names and 0-based
' indexes, "user.tags.0" or "items[2].id". 0 when there is none.
FUNCTION Json_Get% (libV AS INTEGER, OPTIONAL libPath AS STRING = "")
    DIM libCur%, libI&, libC$, libPart$, libP$
    libCur% = libV
    IF NOT JsonValid%(libCur%) THEN EXIT FUNCTION
    libP$ = libPath + "."
    FOR libI& = 1 TO LEN(libP$)
        libC$ = MID$(libP$, libI&, 1)
        IF libC$ = "." OR libC$ = "[" OR libC$ = "]" THEN
            IF LEN(libPart$) THEN
                libCur% = JsonStep%(libCur%, libPart$)
                IF libCur% = 0 THEN EXIT FUNCTION
                libPart$ = ""
            END IF
        ELSE
            libPart$ = libPart$ + libC$
        END IF
    NEXT
    Json_Get% = libCur%
END FUNCTION

' The member name of an object, or the index of an array, one step down.
FUNCTION JsonStep% (libV AS INTEGER, libPart AS STRING)
    DIM libI&
    SELECT CASE JsonValueType%(libV)
        CASE JSON_TYPE_OBJECT
            JsonStep% = JsonObjectGet%(libV, libPart)
        CASE JSON_TYPE_ARRAY
            FOR libI& = 1 TO LEN(libPart)
                IF INSTR("0123456789", MID$(libPart, libI&, 1)) = 0 THEN EXIT FUNCTION
            NEXT
            IF LEN(libPart) < 6 THEN JsonStep% = JsonArrayGet%(libV, VAL(libPart))
    END SELECT
END FUNCTION

' "object", "array", "string", "number", "boolean" or "null"; "" when missing.
FUNCTION Json_Type$ (libV AS INTEGER, OPTIONAL libPath AS STRING = "")
    DIM libX%
    libX% = Json_Get%(libV, libPath)
    IF libX% = 0 THEN EXIT FUNCTION
    SELECT CASE JsonValueType%(libX%)
        CASE JSON_TYPE_OBJECT: Json_Type$ = "object"
        CASE JSON_TYPE_ARRAY: Json_Type$ = "array"
        CASE JSON_TYPE_STRING: Json_Type$ = "string"
        CASE JSON_TYPE_NUMBER: Json_Type$ = "number"
        CASE JSON_TYPE_BOOLEAN: Json_Type$ = "boolean"
        CASE ELSE: Json_Type$ = "null"
    END SELECT
END FUNCTION

' -1 when there is a value at path.
FUNCTION Json_Has% (libV AS INTEGER, libPath AS STRING)
    Json_Has% = (Json_Get%(libV, libPath) > 0)
END FUNCTION

' A string as its text; a number, true or false as JSON text; null or missing as "".
FUNCTION Json_Str$ (libV AS INTEGER, OPTIONAL libPath AS STRING = "")
    DIM libX%
    libX% = Json_Get%(libV, libPath)
    IF libX% = 0 THEN EXIT FUNCTION
    SELECT CASE JsonValueType%(libX%)
        CASE JSON_TYPE_STRING: Json_Str$ = JsonStrValue$(libX%)
        CASE JSON_TYPE_NULL
        CASE ELSE: Json_Str$ = JsonStringifyValue$(libX%, 0)
    END SELECT
END FUNCTION

' A number (a string through VAL, true = -1); 0 when missing.
FUNCTION Json_Num# (libV AS INTEGER, OPTIONAL libPath AS STRING = "")
    DIM libX%
    libX% = Json_Get%(libV, libPath)
    IF libX% = 0 THEN EXIT FUNCTION
    SELECT CASE JsonValueType%(libX%)
        CASE JSON_TYPE_NUMBER: Json_Num# = JsonNumValue#(libX%)
        CASE JSON_TYPE_STRING: Json_Num# = VAL(JsonStrValue$(libX%))
        CASE JSON_TYPE_BOOLEAN: Json_Num# = JsonBoolValue%(libX%)
    END SELECT
END FUNCTION

' -1 for true or a number that is not 0; 0 otherwise.
FUNCTION Json_Bool% (libV AS INTEGER, OPTIONAL libPath AS STRING = "")
    Json_Bool% = (Json_Num#(libV, libPath) <> 0)
END FUNCTION

' Number of elements of an array or members of an object.
FUNCTION Json_Count% (libV AS INTEGER, OPTIONAL libPath AS STRING = "")
    Json_Count% = JsonArrayLength%(Json_Get%(libV, libPath))
END FUNCTION

' Name of member index (0-based) of an object.
FUNCTION Json_Key$ (libV AS INTEGER, libIndex AS INTEGER, OPTIONAL libPath AS STRING = "")
    Json_Key$ = JsonObjectKey$(Json_Get%(libV, libPath), libIndex)
END FUNCTION

' A new, empty object.
FUNCTION Json_Object% ()
    Json_Object% = JsonCreateObject%
END FUNCTION

' A new, empty array.
FUNCTION Json_Array% ()
    Json_Array% = JsonCreateArray%
END FUNCTION

' Sets member keyName of object o to value x (an object, an array, ...).
SUB Json_Set (libO AS INTEGER, libKeyName AS STRING, libX AS INTEGER)
    JsonObjectSet libO, libKeyName, libX
END SUB

' Sets member keyName of object o to a string.
SUB Json_SetStr (libO AS INTEGER, libKeyName AS STRING, libText AS STRING)
    JsonObjectSet libO, libKeyName, JsonCreateString%(libText)
END SUB

' Sets member keyName of object o to a number.
SUB Json_SetNum (libO AS INTEGER, libKeyName AS STRING, libN AS DOUBLE)
    JsonObjectSet libO, libKeyName, JsonCreateNumber%(libN)
END SUB

' Sets member keyName of object o to true (b <> 0) or false.
SUB Json_SetBool (libO AS INTEGER, libKeyName AS STRING, libB AS INTEGER)
    JsonObjectSet libO, libKeyName, JsonCreateBoolean%(libB <> 0)
END SUB

' Sets member keyName of object o to null.
SUB Json_SetNull (libO AS INTEGER, libKeyName AS STRING)
    JsonObjectSet libO, libKeyName, JsonCreateNull%
END SUB

' Removes member keyName of object o.
SUB Json_Remove (libO AS INTEGER, libKeyName AS STRING)
    JsonObjectRemove libO, libKeyName
END SUB

' Adds value x at the end of array a.
SUB Json_Push (libA AS INTEGER, libX AS INTEGER)
    JsonArrayPush libA, libX
END SUB

' Adds a string at the end of array a.
SUB Json_PushStr (libA AS INTEGER, libText AS STRING)
    JsonArrayPush libA, JsonCreateString%(libText)
END SUB

' Adds a number at the end of array a.
SUB Json_PushNum (libA AS INTEGER, libN AS DOUBLE)
    JsonArrayPush libA, JsonCreateNumber%(libN)
END SUB

' Adds true (b <> 0) or false at the end of array a.
SUB Json_PushBool (libA AS INTEGER, libB AS INTEGER)
    JsonArrayPush libA, JsonCreateBoolean%(libB <> 0)
END SUB