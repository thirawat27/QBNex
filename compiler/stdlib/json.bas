'===============================================================================
' QBNex Standard Library - json ('$IMPORT:'json')
'===============================================================================
' RFC 8259 JSON, like Python's json. A value is a handle (a LONG, 0 = none).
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
' Strings are bytes: \uXXXX escapes (with surrogate pairs) become UTF-8, and
' Json_Stringify writes a byte that is not valid UTF-8 as U+FFFD (the
' replacement character). NaN and infinite numbers are written as null.
' Parsed numbers are written back exactly as they were. Objects keep member
' order; setting a key that is there replaces its value. Adding a value that
' already belongs to an array or object adds a copy. Up to 16777215
' values exist at a time (past that LastError is "out of JSON value space" and nothing is
' added); Json_FreeAll gives every value back.
'===============================================================================

'$IMPORT:'core'

CONST JSON_TYPE_NULL = 0
CONST JSON_TYPE_BOOLEAN = 1
CONST JSON_TYPE_NUMBER = 2
CONST JSON_TYPE_STRING = 3
CONST JSON_TYPE_ARRAY = 4
CONST JSON_TYPE_OBJECT = 5

' A handle often lives in a variable without a type (SINGLE), which holds whole numbers
' exactly up to 2^24.
CONST JSON_POOL_MAX = 16777215
CONST JSON_MAX_DEPTH = 500

' Value pool: grown by JsonAllocValue (the arrays are declared without a size,
' so this line does not reset them wherever the module is placed). A free
' value has type JSON_TYPE_FREE; JsonNextSibling& links the free values.
CONST JSON_TYPE_FREE = -1
DIM SHARED JsonValueType%()
DIM SHARED JsonBoolValue%()
DIM SHARED JsonNumValue#()
DIM SHARED JsonStrValue$() ' string value, or the source text of a parsed number
DIM SHARED JsonKey$() ' member name when the parent is an object
DIM SHARED JsonParent&()
DIM SHARED JsonFirstChild&()
DIM SHARED JsonLastChild&()
DIM SHARED JsonNextSibling&()
DIM SHARED JsonPrevSibling&()
DIM SHARED JsonChildCount&()
DIM SHARED JsonParseLog&() ' the values a parse made, freed when it fails
DIM SHARED JsonPoolCapacity&
DIM SHARED JsonPoolLimit& ' 0 = JSON_POOL_MAX
DIM SHARED JsonValuePoolSize&
DIM SHARED JsonFreeValue&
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

' Members of objects are also in a hash table on (object, name), so a member is
' found without walking the members before it: JsonMemberHead& heads the chains,
' JsonMemberNext& links them (per value). The table doubles when it has as many members
' as chains (JsonMemberMask& + 1, a power of 2), so the chains stay short.
CONST JSON_MEMBER_CHAINS = 8192
DIM SHARED JsonMemberMask&
DIM SHARED JsonMemberCount&
DIM SHARED JsonMemberHead&()
DIM SHARED JsonMemberNext&()
DIM SHARED JsonMembersReady AS _BYTE

' The element an index reached last, for each array or object: reading in order (items[0],
' items[1], ...) walks one step from there instead of from the first element, also when two
' arrays are read in turn. 0 = none; taking out another child or replacing one forgets it.
DIM SHARED JsonCursorIndex&()
DIM SHARED JsonCursorChild&()


' Gives every JSON value back (every handle is then invalid).
SUB Json_FreeAll ()
    JsonValuePoolSize& = 0
    JsonFreeValue& = 0
    JsonMembersReady = 0
END SUB

' Chain of the member memberName of object objectIndex.
FUNCTION JsonMemberChain& (objectIndex AS LONG, memberName AS STRING)
    DIM v&, i&
    v& = objectIndex
    FOR i& = 1 TO LEN(memberName)
        v& = (v& * 31 + ASC(memberName, i&)) AND &HFFFFFF
    NEXT
    JsonMemberChain& = v& AND JsonMemberMask&
END FUNCTION

' Enters child c (its key and parent object already set) in the member table.
SUB JsonMemberAdd (c AS LONG)
    IF NOT JsonMembersReady THEN
        JsonMemberMask& = JSON_MEMBER_CHAINS - 1
        REDIM JsonMemberHead&(0 TO JsonMemberMask&)
        JsonMemberCount& = 0
        JsonMembersReady = -1
    ELSEIF JsonMemberCount& > JsonMemberMask& THEN
        JsonMembersGrow
    END IF
    JsonMemberCount& = JsonMemberCount& + 1
    JsonMemberLink c
END SUB

SUB JsonMemberLink (c AS LONG)
    DIM b&
    b& = JsonMemberChain&(JsonParent&(c), JsonKey$(c))
    JsonMemberNext&(c) = JsonMemberHead&(b&)
    JsonMemberHead&(b&) = c
END SUB

' Twice as many chains, with the members that are in the table. (Walking the old chains
' leaves out a value that is not in the table yet.)
SUB JsonMembersGrow
    DIM i&, c&, nx&, chains&
    chains& = JsonMemberMask& + 1
    REDIM old&(0 TO chains& - 1)
    FOR i& = 0 TO chains& - 1: old&(i&) = JsonMemberHead&(i&): NEXT
    JsonMemberMask& = chains& * 2 - 1
    REDIM JsonMemberHead&(0 TO JsonMemberMask&)
    FOR i& = 0 TO chains& - 1
        c& = old&(i&)
        DO WHILE c& > 0
            nx& = JsonMemberNext&(c&)
            JsonMemberLink c&
            c& = nx&
        LOOP
    NEXT
END SUB

' Takes child c of an object out of the member table.
SUB JsonMemberDrop (c AS LONG)
    DIM b&, s&, prev&
    IF NOT JsonMembersReady THEN EXIT SUB
    b& = JsonMemberChain&(JsonParent&(c), JsonKey$(c))
    s& = JsonMemberHead&(b&)
    DO WHILE s& > 0
        IF s& = c THEN
            IF prev& > 0 THEN JsonMemberNext&(prev&) = JsonMemberNext&(s&) ELSE JsonMemberHead&(b&) = JsonMemberNext&(s&)
            JsonMemberCount& = JsonMemberCount& - 1
            EXIT SUB
        END IF
        prev& = s&
        s& = JsonMemberNext&(s&)
    LOOP
END SUB

' True when value c is a member of an object (so it is in the member table).
FUNCTION JsonIsMember% (c AS LONG)
    DIM p&
    p& = JsonParent&(c)
    IF p& >= 1 AND p& <= JsonValuePoolSize& THEN JsonIsMember% = (JsonValueType%(p&) = JSON_TYPE_OBJECT)
END FUNCTION

FUNCTION JsonAllocValue& ()
    DIM n&, c&
    IF JsonFreeValue& > 0 THEN
        n& = JsonFreeValue&
        JsonFreeValue& = JsonNextSibling&(n&)
    ELSE
        IF JsonPoolLimit& = 0 THEN JsonPoolLimit& = JSON_POOL_MAX
        IF JsonValuePoolSize& >= JsonPoolLimit& THEN Core_SetError "out of JSON value space": EXIT FUNCTION
        n& = JsonValuePoolSize& + 1
        IF n& > JsonPoolCapacity& THEN
            c& = JsonPoolCapacity& * 2&
            IF c& < 64 THEN c& = 64
            IF c& > JsonPoolLimit& THEN c& = JsonPoolLimit&
            REDIM _PRESERVE JsonValueType%(1 TO c&)
            REDIM _PRESERVE JsonBoolValue%(1 TO c&)
            REDIM _PRESERVE JsonNumValue#(1 TO c&)
            REDIM _PRESERVE JsonStrValue$(1 TO c&)
            REDIM _PRESERVE JsonKey$(1 TO c&)
            REDIM _PRESERVE JsonParent&(1 TO c&)
            REDIM _PRESERVE JsonFirstChild&(1 TO c&)
            REDIM _PRESERVE JsonLastChild&(1 TO c&)
            REDIM _PRESERVE JsonNextSibling&(1 TO c&)
            REDIM _PRESERVE JsonPrevSibling&(1 TO c&)
            REDIM _PRESERVE JsonCursorIndex&(1 TO c&)
            REDIM _PRESERVE JsonCursorChild&(1 TO c&)
            REDIM _PRESERVE JsonChildCount&(1 TO c&)
            REDIM _PRESERVE JsonMemberNext&(1 TO c&)
            JsonPoolCapacity& = c&
        END IF
        JsonValuePoolSize& = n&
    END IF
    IF JsonParsing THEN
        JsonParseLogged& = JsonParseLogged& + 1
        IF JsonParseLogged& > JsonParseLogCap& THEN
            JsonParseLogCap& = JsonParseLogCap& * 2 + 64
            REDIM _PRESERVE JsonParseLog&(1 TO JsonParseLogCap&)
        END IF
        JsonParseLog&(JsonParseLogged&) = n&
    END IF
    JsonValueType%(n&) = JSON_TYPE_NULL
    JsonBoolValue%(n&) = 0
    JsonNumValue#(n&) = 0
    JsonStrValue$(n&) = ""
    JsonKey$(n&) = ""
    JsonParent&(n&) = 0
    JsonFirstChild&(n&) = 0
    JsonLastChild&(n&) = 0
    JsonNextSibling&(n&) = 0
    JsonPrevSibling&(n&) = 0
    JsonCursorChild&(n&) = 0
    JsonChildCount&(n&) = 0
    JsonMemberNext&(n&) = 0
    JsonAllocValue& = n&
END FUNCTION

FUNCTION JsonValid% (valueIndex AS LONG)
    IF valueIndex >= 1 AND valueIndex <= JsonValuePoolSize& THEN JsonValid% = (JsonValueType%(valueIndex) <> JSON_TYPE_FREE)
END FUNCTION

' Gives back a value and all values in it (a document: free its root); it is first removed from the array
' or object that holds it. Its handle (and those of its children) are then
' invalid and are used again for new values.
SUB Json_Free (valueIndex AS LONG)
    IF NOT JsonValid%(valueIndex) THEN EXIT SUB
    IF JsonValid%(JsonParent&(valueIndex)) THEN JsonUnlink valueIndex
    JsonFreeTree valueIndex
END SUB

' Takes child c out of the children of its parent.
SUB JsonUnlink (c AS LONG)
    DIM p&, prev&, nx&
    p& = JsonParent&(c)
    prev& = JsonPrevSibling&(c)
    nx& = JsonNextSibling&(c)
    IF prev& > 0 THEN JsonNextSibling&(prev&) = nx& ELSE JsonFirstChild&(p&) = nx&
    IF nx& > 0 THEN JsonPrevSibling&(nx&) = prev& ELSE JsonLastChild&(p&) = prev&
    JsonChildCount&(p&) = JsonChildCount&(p&) - 1
    'taking out the element reached last leaves the one before it as the place to go on from
    IF JsonCursorChild&(p&) = c THEN
        JsonCursorChild&(p&) = prev&
        JsonCursorIndex&(p&) = JsonCursorIndex&(p&) - 1
    ELSE
        JsonCursorChild&(p&) = 0
    END IF
END SUB

SUB JsonFreeTree (valueIndex AS LONG)
    DIM c&, nx&
    c& = JsonFirstChild&(valueIndex)
    DO WHILE c& > 0
        nx& = JsonNextSibling&(c&)
        JsonFreeTree c&
        c& = nx&
    LOOP
    JsonFreeOne valueIndex
END SUB

SUB JsonFreeOne (valueIndex AS LONG)
    IF JsonIsMember%(valueIndex) THEN JsonMemberDrop valueIndex
    JsonValueType%(valueIndex) = JSON_TYPE_FREE
    JsonStrValue$(valueIndex) = ""
    JsonKey$(valueIndex) = ""
    JsonParent&(valueIndex) = 0
    JsonFirstChild&(valueIndex) = 0
    JsonLastChild&(valueIndex) = 0
    JsonChildCount&(valueIndex) = 0
    JsonNextSibling&(valueIndex) = JsonFreeValue&
    JsonFreeValue& = valueIndex
END SUB

'------------------------------------------------------------------ creation

FUNCTION JsonCreateNull& ()
    JsonCreateNull& = JsonAllocValue&
END FUNCTION

FUNCTION JsonCreateBoolean& (value AS _BYTE)
    DIM v&
    v& = JsonAllocValue&
    IF v& > 0 THEN
        JsonValueType%(v&) = JSON_TYPE_BOOLEAN
        IF value THEN JsonBoolValue%(v&) = -1
    END IF
    JsonCreateBoolean& = v&
END FUNCTION

FUNCTION JsonCreateNumber& (value AS DOUBLE)
    DIM v&
    v& = JsonAllocValue&
    IF v& > 0 THEN
        JsonValueType%(v&) = JSON_TYPE_NUMBER
        JsonNumValue#(v&) = value
    END IF
    JsonCreateNumber& = v&
END FUNCTION

FUNCTION JsonCreateString& (value AS STRING)
    DIM v&
    v& = JsonAllocValue&
    IF v& > 0 THEN
        JsonValueType%(v&) = JSON_TYPE_STRING
        JsonStrValue$(v&) = value
    END IF
    JsonCreateString& = v&
END FUNCTION

FUNCTION JsonCreateArray& ()
    DIM v&
    v& = JsonAllocValue&
    IF v& > 0 THEN JsonValueType%(v&) = JSON_TYPE_ARRAY
    JsonCreateArray& = v&
END FUNCTION

FUNCTION JsonCreateObject& ()
    DIM v&
    v& = JsonAllocValue&
    IF v& > 0 THEN JsonValueType%(v&) = JSON_TYPE_OBJECT
    JsonCreateObject& = v&
END FUNCTION

' Deep copy of a value (used when a value that already has a parent is added).
FUNCTION JsonClone& (valueIndex AS LONG)
    DIM v&, c&, k&
    IF NOT JsonValid%(valueIndex) THEN EXIT FUNCTION
    v& = JsonAllocValue&
    IF v& = 0 THEN EXIT FUNCTION
    JsonValueType%(v&) = JsonValueType%(valueIndex)
    JsonBoolValue%(v&) = JsonBoolValue%(valueIndex)
    JsonNumValue#(v&) = JsonNumValue#(valueIndex)
    JsonStrValue$(v&) = JsonStrValue$(valueIndex)
    c& = JsonFirstChild&(valueIndex)
    DO WHILE c& > 0
        k& = JsonClone&(c&)
        IF k& = 0 THEN
            ' no room for the rest: no copy rather than a part of one
            JsonFreeTree v&
            EXIT FUNCTION
        END IF
        JsonKey$(k&) = JsonKey$(c&)
        JsonLinkChild v&, k&
        c& = JsonNextSibling&(c&)
    LOOP
    JsonClone& = v&
END FUNCTION

SUB JsonLinkChild (parentIndex AS LONG, childIndex AS LONG)
    JsonParent&(childIndex) = parentIndex
    JsonNextSibling&(childIndex) = 0
    JsonPrevSibling&(childIndex) = JsonLastChild&(parentIndex)
    IF JsonLastChild&(parentIndex) > 0 THEN
        JsonNextSibling&(JsonLastChild&(parentIndex)) = childIndex
    ELSE
        JsonFirstChild&(parentIndex) = childIndex
    END IF
    JsonLastChild&(parentIndex) = childIndex
    JsonChildCount&(parentIndex) = JsonChildCount&(parentIndex) + 1
    IF JsonValueType%(parentIndex) = JSON_TYPE_OBJECT THEN JsonMemberAdd childIndex
END SUB

' True when v is an array or object (kind) that can be added to; LastError says why not.
FUNCTION JsonHolds% (v AS LONG, kind AS INTEGER)
    DIM ok%
    IF JsonValid%(v) THEN ok% = (JsonValueType%(v) = kind)
    IF ok% THEN
        Core_SetError ""
    ELSEIF kind = JSON_TYPE_ARRAY THEN
        Core_SetError "not a JSON array"
    ELSE
        Core_SetError "not a JSON object"
    END IF
    JsonHolds% = ok%
END FUNCTION

' A child that is free to link: the value itself, or a copy when it already
' has a parent (or is the container itself / one of its ancestors).
FUNCTION JsonAdoptable& (containerIndex AS LONG, valueIndex AS LONG)
    DIM a&
    IF NOT JsonValid%(valueIndex) THEN
        JsonAdoptable& = JsonCreateNull&
        EXIT FUNCTION
    END IF
    a& = containerIndex
    DO WHILE a& > 0
        IF a& = valueIndex THEN
            JsonAdoptable& = JsonClone&(valueIndex)
            EXIT FUNCTION
        END IF
        a& = JsonParent&(a&)
    LOOP
    IF JsonParent&(valueIndex) <> 0 THEN
        JsonAdoptable& = JsonClone&(valueIndex)
    ELSE
        JsonAdoptable& = valueIndex
    END IF
END FUNCTION

SUB JsonArrayPush (arrayIndex AS LONG, valueIndex AS LONG)
    DIM c&
    IF NOT JsonHolds%(arrayIndex, JSON_TYPE_ARRAY) THEN EXIT SUB
    c& = JsonAdoptable&(arrayIndex, valueIndex)
    IF c& = 0 THEN EXIT SUB
    JsonKey$(c&) = ""
    JsonLinkChild arrayIndex, c&
END SUB

SUB JsonObjectSet (objectIndex AS LONG, memberName AS STRING, valueIndex AS LONG)
    DIM c&, p&, nx&, old&
    IF NOT JsonHolds%(objectIndex, JSON_TYPE_OBJECT) THEN EXIT SUB
    c& = JsonAdoptable&(objectIndex, valueIndex)
    IF c& = 0 THEN EXIT SUB
    JsonKey$(c&) = memberName
    old& = JsonObjectGet&(objectIndex, memberName)
    IF old& = 0 THEN
        JsonLinkChild objectIndex, c&
        EXIT SUB
    END IF
    ' replace the existing member in place
    p& = JsonPrevSibling&(old&)
    nx& = JsonNextSibling&(old&)
    JsonParent&(c&) = objectIndex
    JsonPrevSibling&(c&) = p&
    JsonNextSibling&(c&) = nx&
    IF p& > 0 THEN JsonNextSibling&(p&) = c& ELSE JsonFirstChild&(objectIndex) = c&
    IF nx& > 0 THEN JsonPrevSibling&(nx&) = c& ELSE JsonLastChild&(objectIndex) = c&
    JsonMemberAdd c&
    JsonCursorChild&(objectIndex) = 0
    ' the object owned the value it replaces: give it back, or every update of
    ' a key would keep one more value until the pool runs out
    JsonFreeTree old&
END SUB

SUB JsonObjectRemove (objectIndex AS LONG, memberName AS STRING)
    DIM c&
    c& = JsonObjectGet&(objectIndex, memberName)
    IF c& = 0 THEN EXIT SUB
    JsonUnlink c&
    ' the removed value (and all in it) is given back, as Json_Free does
    JsonFreeTree c&
END SUB

'------------------------------------------------------------------- queries

FUNCTION JsonGetType% (valueIndex AS LONG)
    IF JsonValid%(valueIndex) THEN JsonGetType% = JsonValueType%(valueIndex) ELSE JsonGetType% = JSON_TYPE_NULL
END FUNCTION

FUNCTION JsonArrayLength& (arrayIndex AS LONG)
    IF JsonValid%(arrayIndex) THEN
        IF JsonValueType%(arrayIndex) = JSON_TYPE_ARRAY OR JsonValueType%(arrayIndex) = JSON_TYPE_OBJECT THEN JsonArrayLength& = JsonChildCount&(arrayIndex)
    END IF
END FUNCTION

' 0-based element of an array (or member of an object, in order); 0 if none.
FUNCTION JsonArrayGet& (arrayIndex AS LONG, index AS LONG)
    DIM c&, i&
    IF NOT JsonValid%(arrayIndex) OR index < 0 THEN EXIT FUNCTION
    IF index >= JsonChildCount&(arrayIndex) THEN EXIT FUNCTION
    c& = JsonFirstChild&(arrayIndex)
    IF JsonCursorChild&(arrayIndex) > 0 THEN
        'on from the element reached last, unless the first one is nearer
        IF index * 2 >= JsonCursorIndex&(arrayIndex) THEN
            c& = JsonCursorChild&(arrayIndex)
            i& = JsonCursorIndex&(arrayIndex)
        END IF
    END IF
    DO WHILE i& < index
        c& = JsonNextSibling&(c&)
        i& = i& + 1
    LOOP
    DO WHILE i& > index
        c& = JsonPrevSibling&(c&)
        i& = i& - 1
    LOOP
    JsonCursorIndex&(arrayIndex) = i&
    JsonCursorChild&(arrayIndex) = c&
    JsonArrayGet& = c&
END FUNCTION

FUNCTION JsonObjectGet& (objectIndex AS LONG, memberName AS STRING)
    DIM c&
    IF NOT JsonValid%(objectIndex) THEN EXIT FUNCTION
    IF JsonValueType%(objectIndex) <> JSON_TYPE_OBJECT THEN EXIT FUNCTION
    IF NOT JsonMembersReady THEN EXIT FUNCTION
    c& = JsonMemberHead&(JsonMemberChain&(objectIndex, memberName))
    DO WHILE c& > 0
        IF JsonParent&(c&) = objectIndex THEN
            IF JsonKey$(c&) = memberName THEN
                JsonObjectGet& = c&
                EXIT FUNCTION
            END IF
        END IF
        c& = JsonMemberNext&(c&)
    LOOP
END FUNCTION

' Name of the 0-based member of an object.
FUNCTION JsonObjectKey$ (objectIndex AS LONG, index AS LONG)
    DIM c&
    IF JsonGetType%(objectIndex) <> JSON_TYPE_OBJECT THEN EXIT FUNCTION
    c& = JsonArrayGet&(objectIndex, index)
    IF c& > 0 THEN JsonObjectKey$ = JsonKey$(c&)
END FUNCTION

' Byte position (1-based) where the last Json_Parse failed.
FUNCTION Json_ErrorPos& ()
    Json_ErrorPos& = JsonErrPos&
END FUNCTION

'---------------------------------------------------------------- serializer

' JSON text of a value; indent > 0 puts members on lines indented that much.
FUNCTION Json_Stringify$ (valueIndex AS LONG, OPTIONAL indent AS INTEGER = 0)
    JsonPrettyPrint = (indent > 0)
    JsonIndentSize% = indent
    Json_Stringify$ = JsonStringifyValue$(valueIndex, 0)
    JsonPrettyPrint = 0
END FUNCTION

' JSON text for a DOUBLE: STR$ digits with a leading 0 and an E exponent; all its digits
' where STR$ rounds to another number (0.1 + 0.2).
FUNCTION JsonNumberText$ (value AS DOUBLE)
    DIM s$, back AS DOUBLE 'VAL is a _FLOAT: comparing that rounds it once more
    IF value <> value OR value - value <> 0 THEN
        JsonNumberText$ = "null" ' NaN and the infinities have no JSON form (inf - inf is NaN)
        EXIT FUNCTION
    END IF
    s$ = LTRIM$(STR$(value))
    back = VAL(s$)
    IF back <> value THEN JsonNumberText$ = JsonExactText$(value, s$): EXIT FUNCTION
    JsonNumberText$ = JsonNumberForm$(s$)
END FUNCTION

' What STR$ wrote as JSON has it: a leading 0 and an E exponent.
FUNCTION JsonNumberForm$ (written AS STRING)
    DIM s$, p%
    s$ = written
    p% = INSTR(s$, "D")
    IF p% > 0 THEN MID$(s$, p%, 1) = "E"
    IF LEFT$(s$, 1) = "." THEN s$ = "0" + s$
    IF LEFT$(s$, 2) = "-." THEN s$ = "-0" + MID$(s$, 2)
    p% = INSTR(s$, ".E")
    IF p% > 0 THEN s$ = LEFT$(s$, p%) + "0" + MID$(s$, p% + 1)
    IF RIGHT$(s$, 1) = "." THEN s$ = s$ + "0"
    JsonNumberForm$ = s$
END FUNCTION

' The 17 digits that tell a DOUBLE from its neighbours; STR$ writes 16 at most (rounded).
FUNCTION JsonExactText$ (value AS DOUBLE, rounded AS STRING)
    DIM e AS LONG, n AS _INTEGER64, s$, back AS DOUBLE
    e = INT(LOG(ABS(value)) / LOG(10#))
    n = ABS(value) / VAL("1E" + LTRIM$(STR$(e - 16)))
    'LOG can be off by one next to a power of ten
    IF n < 10000000000000000 THEN e = e - 1: n = ABS(value) / VAL("1E" + LTRIM$(STR$(e - 16)))
    IF n >= 100000000000000000 THEN e = e + 1: n = ABS(value) / VAL("1E" + LTRIM$(STR$(e - 16)))
    s$ = LTRIM$(STR$(n))
    DO WHILE RIGHT$(s$, 1) = "0": s$ = LEFT$(s$, LEN(s$) - 1): LOOP
    SELECT CASE e
        CASE -5 TO -1: s$ = "0." + STRING$(-e - 1, "0") + s$
        CASE 0 TO 16
            IF LEN(s$) <= e + 1 THEN s$ = s$ + STRING$(e + 1 - LEN(s$), "0") ELSE s$ = LEFT$(s$, e + 1) + "." + MID$(s$, e + 2)
        CASE ELSE
            IF LEN(s$) > 1 THEN s$ = LEFT$(s$, 1) + "." + MID$(s$, 2)
            IF e > 0 THEN s$ = s$ + "E+" + LTRIM$(STR$(e)) ELSE s$ = s$ + "E" + LTRIM$(STR$(e))
    END SELECT
    IF value < 0 THEN s$ = "-" + s$
    back = VAL(s$)
    IF back = value THEN JsonExactText$ = s$ ELSE JsonExactText$ = JsonNumberForm$(rounded)
END FUNCTION

FUNCTION JsonStringifyValue$ (valueIndex AS LONG, indent AS INTEGER)
    DIM r$, c&, nl$, pad$, inner$
    IF NOT JsonValid%(valueIndex) THEN
        JsonStringifyValue$ = "null"
        EXIT FUNCTION
    END IF

    SELECT CASE JsonValueType%(valueIndex)
        CASE JSON_TYPE_BOOLEAN
            IF JsonBoolValue%(valueIndex) THEN r$ = "true" ELSE r$ = "false"
        CASE JSON_TYPE_NUMBER
            IF LEN(JsonStrValue$(valueIndex)) THEN r$ = JsonStrValue$(valueIndex) ELSE r$ = JsonNumberText$(JsonNumValue#(valueIndex))
        CASE JSON_TYPE_STRING
            r$ = CHR$(34) + JsonEscapeString$(JsonStrValue$(valueIndex)) + CHR$(34)
        CASE JSON_TYPE_ARRAY, JSON_TYPE_OBJECT
            nl$ = JsonNewLine$
            pad$ = ""
            inner$ = ""
            IF JsonPrettyPrint THEN
                pad$ = JsonIndent$(indent + 1)
                inner$ = JsonIndent$(indent)
            END IF
            IF JsonValueType%(valueIndex) = JSON_TYPE_ARRAY THEN r$ = "[" ELSE r$ = "{"
            c& = JsonFirstChild&(valueIndex)
            IF c& > 0 THEN r$ = r$ + nl$
            DO WHILE c& > 0
                r$ = r$ + pad$
                IF JsonValueType%(valueIndex) = JSON_TYPE_OBJECT THEN
                    r$ = r$ + CHR$(34) + JsonEscapeString$(JsonKey$(c&)) + CHR$(34) + ":"
                    IF JsonPrettyPrint THEN r$ = r$ + " "
                END IF
                r$ = r$ + JsonStringifyValue$(c&, indent + 1)
                c& = JsonNextSibling&(c&)
                IF c& > 0 THEN r$ = r$ + ","
                r$ = r$ + nl$
            LOOP
            IF JsonFirstChild&(valueIndex) > 0 THEN r$ = r$ + inner$
            IF JsonValueType%(valueIndex) = JSON_TYPE_ARRAY THEN r$ = r$ + "]" ELSE r$ = r$ + "}"
        CASE ELSE
            r$ = "null"
    END SELECT
    JsonStringifyValue$ = r$
END FUNCTION

' A string as the text between the quotes of a JSON string. JSON text is UTF-8:
' a valid UTF-8 sequence is copied, and every byte that is not part of one is
' written as the escape \ufffd (U+FFFD, the replacement character), as Python's
' errors="replace" does, so the output is always valid JSON.
FUNCTION JsonEscapeString$ (s AS STRING)
    DIM i&, c%, r$, n%
    i& = 1
    DO WHILE i& <= LEN(s)
        c% = ASC(s, i&)
        SELECT CASE c%
            CASE 34: r$ = r$ + "\" + CHR$(34)
            CASE 92: r$ = r$ + "\\"
            CASE 8: r$ = r$ + "\b"
            CASE 9: r$ = r$ + "\t"
            CASE 10: r$ = r$ + "\n"
            CASE 12: r$ = r$ + "\f"
            CASE 13: r$ = r$ + "\r"
            CASE IS < 32: r$ = r$ + "\u00" + RIGHT$("0" + LCASE$(HEX$(c%)), 2)
            CASE IS < 128: r$ = r$ + CHR$(c%)
            CASE ELSE
                n% = JsonUtf8Len%(s, i&)
                IF n% THEN
                    r$ = r$ + MID$(s, i&, n%)
                    i& = i& + n% - 1
                ELSE
                    r$ = r$ + "\ufffd"
                END IF
        END SELECT
        i& = i& + 1
    LOOP
    JsonEscapeString$ = r$
END FUNCTION

' Length of the valid UTF-8 sequence that starts at byte i of s (lead byte >= 128);
' 0 when it is not one (a stray continuation byte, an overlong form, a surrogate,
' a code point past U+10FFFF or a sequence cut short).
FUNCTION JsonUtf8Len% (s AS STRING, i AS LONG)
    DIM c%, n%, k%, lo%, hi%, b%
    c% = ASC(s, i)
    lo% = 128: hi% = 191
    SELECT CASE c%
        CASE 194 TO 223: n% = 2
        CASE 224: n% = 3: lo% = 160
        CASE 225 TO 236, 238, 239: n% = 3
        CASE 237: n% = 3: hi% = 159
        CASE 240: n% = 4: lo% = 144
        CASE 241 TO 243: n% = 4
        CASE 244: n% = 4: hi% = 143
        CASE ELSE: EXIT FUNCTION
    END SELECT
    IF i + n% - 1 > LEN(s) THEN EXIT FUNCTION
    FOR k% = 1 TO n% - 1
        b% = ASC(s, i + k%)
        IF k% > 1 THEN lo% = 128: hi% = 191
        IF b% < lo% OR b% > hi% THEN EXIT FUNCTION
    NEXT
    JsonUtf8Len% = n%
END FUNCTION

FUNCTION JsonNewLine$ ()
    IF JsonPrettyPrint THEN JsonNewLine$ = CHR$(10) ELSE JsonNewLine$ = ""
END FUNCTION

FUNCTION JsonIndent$ (level AS INTEGER)
    IF JsonIndentSize% <= 0 THEN JsonIndentSize% = 2
    JsonIndent$ = SPACE$(level * JsonIndentSize%)
END FUNCTION

'-------------------------------------------------------------------- parser

' Parses a complete JSON text. Returns the root value, or 0 on error
' (LastError / Json_ErrorPos describe it).
FUNCTION Json_Parse& (jsonString AS STRING)
    DIM v&, i&
    JsonParsing = -1
    JsonParseLogged& = 0
    v& = JsonParseText&(jsonString)
    JsonParsing = 0
    IF v& = 0 THEN
        FOR i& = JsonParseLogged& TO 1 STEP -1
            IF JsonValueType%(JsonParseLog&(i&)) <> JSON_TYPE_FREE THEN JsonFreeOne JsonParseLog&(i&)
        NEXT
    END IF
    JsonParseLogged& = 0
    JsonSrc$ = "" 'not kept for the rest of the run
    Core_SetError JsonErrMsg$
    Json_Parse& = v&
END FUNCTION

FUNCTION JsonParseText& (jsonString AS STRING)
    DIM v&
    JsonSrc$ = jsonString
    JsonPos& = 1
    JsonErrMsg$ = ""
    JsonErrPos& = 0
    JsonDepth% = 0
    JsonSkipWs
    IF JsonPos& > LEN(JsonSrc$) THEN
        JsonFail "unexpected end of input, expected a value"
        EXIT FUNCTION
    END IF
    v& = JsonParseAny&
    IF LEN(JsonErrMsg$) THEN EXIT FUNCTION
    JsonSkipWs
    IF JsonPos& <= LEN(JsonSrc$) THEN
        JsonFail "unexpected text after the value"
        EXIT FUNCTION
    END IF
    JsonParseText& = v&
END FUNCTION

SUB JsonFail (message AS STRING)
    IF LEN(JsonErrMsg$) = 0 THEN
        JsonErrMsg$ = message
        JsonErrPos& = JsonPos&
    END IF
END SUB

SUB JsonSkipWs
    DIM c%
    DO WHILE JsonPos& <= LEN(JsonSrc$)
        c% = ASC(JsonSrc$, JsonPos&)
        IF c% <> 32 AND c% <> 9 AND c% <> 10 AND c% <> 13 THEN EXIT SUB
        JsonPos& = JsonPos& + 1
    LOOP
END SUB

FUNCTION JsonPeek% ()
    IF JsonPos& <= LEN(JsonSrc$) THEN JsonPeek% = ASC(JsonSrc$, JsonPos&) ELSE JsonPeek% = -1
END FUNCTION

FUNCTION JsonParseAny& ()
    DIM c%, v&
    JsonSkipWs
    c% = JsonPeek%
    SELECT CASE c%
        CASE -1
            JsonFail "unexpected end of input, expected a value"
        CASE 123 ' {
            JsonParseAny& = JsonParseObjectAt&
        CASE 91 ' [
            JsonParseAny& = JsonParseArrayAt&
        CASE 34 ' "
            DIM s$
            s$ = JsonParseStringText$
            IF LEN(JsonErrMsg$) = 0 THEN
                v& = JsonCreateString&(s$)
                IF v& = 0 THEN JsonFail "out of JSON value space"
                JsonParseAny& = v&
            END IF
        CASE 116 ' t
            JsonParseAny& = JsonParseLiteral&("true", JSON_TYPE_BOOLEAN, -1)
        CASE 102 ' f
            JsonParseAny& = JsonParseLiteral&("false", JSON_TYPE_BOOLEAN, 0)
        CASE 110 ' n
            JsonParseAny& = JsonParseLiteral&("null", JSON_TYPE_NULL, 0)
        CASE 45, 48 TO 57
            JsonParseAny& = JsonParseNumberAt&
        CASE ELSE
            JsonFail "unexpected character '" + CHR$(c%) + "'"
    END SELECT
END FUNCTION

FUNCTION JsonParseLiteral& (word AS STRING, kind AS INTEGER, flag AS INTEGER)
    DIM v&
    IF MID$(JsonSrc$, JsonPos&, LEN(word)) <> word THEN
        JsonFail "invalid literal, expected " + word
        EXIT FUNCTION
    END IF
    JsonPos& = JsonPos& + LEN(word)
    v& = JsonAllocValue&
    IF v& = 0 THEN
        JsonFail "out of JSON value space"
        EXIT FUNCTION
    END IF
    JsonValueType%(v&) = kind
    JsonBoolValue%(v&) = flag
    JsonParseLiteral& = v&
END FUNCTION

FUNCTION JsonIsDigit% (c AS INTEGER)
    JsonIsDigit% = (c >= 48 AND c <= 57)
END FUNCTION

' number = [ minus ] int [ frac ] [ exp ]   (RFC 8259 section 6)
FUNCTION JsonParseNumberAt& ()
    DIM start&, v&, t$
    start& = JsonPos&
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
    t$ = MID$(JsonSrc$, start&, JsonPos& - start&)
    v& = JsonAllocValue&
    IF v& = 0 THEN
        JsonFail "out of JSON value space"
        EXIT FUNCTION
    END IF
    JsonValueType%(v&) = JSON_TYPE_NUMBER
    JsonNumValue#(v&) = JsonNumberValue#(t$)
    JsonStrValue$(v&) = t$
    JsonParseNumberAt& = v&
END FUNCTION

' Value of a JSON number lexeme. Magnitudes beyond DOUBLE become the largest
' DOUBLE (with sign) and tiny ones 0, so VAL never sees an out-of-range text.
FUNCTION JsonNumberValue# (t AS STRING)
    DIM p&, e&, m$, i&, c%, intDigits&, seenPoint%, lead&, pos10&, neg%, leadInt%, r#
    p& = INSTR(t, "e")
    IF p& = 0 THEN p& = INSTR(t, "E")
    m$ = t
    IF p& THEN
        m$ = LEFT$(t, p& - 1)
        i& = p& + 1
        IF MID$(t, i&, 1) = "-" OR MID$(t, i&, 1) = "+" THEN i& = i& + 1
        DO WHILE MID$(t, i&, 1) = "0": i& = i& + 1: LOOP ' 1e0000000001 is 1e1
        IF LEN(t) - i& > 8 THEN e& = 999999999 ELSE e& = VAL(MID$(t, i&))
        IF MID$(t, p& + 1, 1) = "-" THEN e& = -e&
    END IF
    neg% = (LEFT$(m$, 1) = "-")
    ' pos10& = decimal exponent of the first significant digit (d.ddd x 10^pos10&)
    lead& = 0
    FOR i& = 1 TO LEN(m$)
        c% = ASC(m$, i&)
        IF c% = 46 THEN
            seenPoint% = -1
        ELSEIF c% >= 48 AND c% <= 57 THEN
            IF NOT seenPoint% THEN intDigits& = intDigits& + 1
            IF lead& = 0 AND c% > 48 THEN
                lead& = intDigits&
                IF seenPoint% THEN lead& = -(i& - INSTR(m$, ".")) ' position after the point
                IF seenPoint% THEN pos10& = lead& ELSE leadInt% = -1
            END IF
        END IF
    NEXT
    IF lead& = 0 THEN EXIT FUNCTION ' the value is zero
    IF leadInt% THEN pos10& = intDigits& - lead& ' first significant digit before the point
    IF pos10& + e& > 308 THEN
        IF neg% THEN JsonNumberValue# = -1.7976931348623157D+308 ELSE JsonNumberValue# = 1.7976931348623157D+308
        EXIT FUNCTION
    END IF
    IF pos10& + e& < -330 THEN EXIT FUNCTION
    r# = VAL(t)
    IF ABS(r#) > 1.7976931348623157D+308 THEN ' a mantissa above 1.797...: VAL overflowed to infinity
        IF neg% THEN r# = -1.7976931348623157D+308 ELSE r# = 1.7976931348623157D+308
    END IF
    JsonNumberValue# = r#
END FUNCTION
FUNCTION JsonHexValue& (h AS STRING)
    DIM i%, c%, v&
    IF LEN(h) <> 4 THEN
        JsonHexValue& = -1
        EXIT FUNCTION
    END IF
    FOR i% = 1 TO 4
        c% = ASC(h, i%)
        SELECT CASE c%
            CASE 48 TO 57: v& = v& * 16 + c% - 48
            CASE 65 TO 70: v& = v& * 16 + c% - 55
            CASE 97 TO 102: v& = v& * 16 + c% - 87
            CASE ELSE
                JsonHexValue& = -1
                EXIT FUNCTION
        END SELECT
    NEXT
    JsonHexValue& = v&
END FUNCTION

FUNCTION JsonUtf8$ (cp AS LONG)
    IF cp < &H80 THEN
        JsonUtf8$ = CHR$(cp)
    ELSEIF cp < &H800 THEN
        JsonUtf8$ = CHR$(&HC0 OR (cp \ 64)) + CHR$(&H80 OR (cp AND 63))
    ELSEIF cp < &H10000 THEN
        JsonUtf8$ = CHR$(&HE0 OR (cp \ 4096)) + CHR$(&H80 OR ((cp \ 64) AND 63)) + CHR$(&H80 OR (cp AND 63))
    ELSE
        JsonUtf8$ = CHR$(&HF0 OR (cp \ 262144)) + CHR$(&H80 OR ((cp \ 4096) AND 63)) + CHR$(&H80 OR ((cp \ 64) AND 63)) + CHR$(&H80 OR (cp AND 63))
    END IF
END FUNCTION

' Reads a string token at JsonPos& (which is on the opening quote).
FUNCTION JsonParseStringText$ ()
    DIM r$, c%, runStart&, cp&, lo&
    JsonPos& = JsonPos& + 1
    runStart& = JsonPos&
    DO
        IF JsonPos& > LEN(JsonSrc$) THEN
            JsonFail "unterminated string"
            EXIT FUNCTION
        END IF
        c% = ASC(JsonSrc$, JsonPos&)
        IF c% = 34 THEN
            r$ = r$ + MID$(JsonSrc$, runStart&, JsonPos& - runStart&)
            JsonPos& = JsonPos& + 1
            JsonParseStringText$ = r$
            EXIT FUNCTION
        ELSEIF c% < 32 THEN
            JsonFail "control character in string"
            EXIT FUNCTION
        ELSEIF c% = 92 THEN
            r$ = r$ + MID$(JsonSrc$, runStart&, JsonPos& - runStart&)
            JsonPos& = JsonPos& + 1
            IF JsonPos& > LEN(JsonSrc$) THEN
                JsonFail "unterminated string"
                EXIT FUNCTION
            END IF
            c% = ASC(JsonSrc$, JsonPos&)
            SELECT CASE c%
                CASE 34: r$ = r$ + CHR$(34)
                CASE 92: r$ = r$ + "\"
                CASE 47: r$ = r$ + "/"
                CASE 98: r$ = r$ + CHR$(8)
                CASE 102: r$ = r$ + CHR$(12)
                CASE 110: r$ = r$ + CHR$(10)
                CASE 114: r$ = r$ + CHR$(13)
                CASE 116: r$ = r$ + CHR$(9)
                CASE 117 ' u
                    cp& = JsonHexValue&(MID$(JsonSrc$, JsonPos& + 1, 4))
                    IF cp& < 0 THEN
                        JsonFail "invalid \u escape"
                        EXIT FUNCTION
                    END IF
                    JsonPos& = JsonPos& + 4
                    IF cp& >= &HD800& AND cp& <= &HDBFF& THEN
                        IF MID$(JsonSrc$, JsonPos& + 1, 2) <> "\u" THEN
                            JsonFail "unpaired surrogate in \u escape"
                            EXIT FUNCTION
                        END IF
                        lo& = JsonHexValue&(MID$(JsonSrc$, JsonPos& + 3, 4))
                        IF lo& < &HDC00& OR lo& > &HDFFF& THEN
                            JsonFail "unpaired surrogate in \u escape"
                            EXIT FUNCTION
                        END IF
                        JsonPos& = JsonPos& + 6
                        cp& = &H10000 + (cp& - &HD800&) * 1024 + (lo& - &HDC00&)
                    ELSEIF cp& >= &HDC00& AND cp& <= &HDFFF& THEN
                        JsonFail "unpaired surrogate in \u escape"
                        EXIT FUNCTION
                    END IF
                    r$ = r$ + JsonUtf8$(cp&)
                CASE ELSE
                    JsonFail "invalid escape \" + CHR$(c%)
                    EXIT FUNCTION
            END SELECT
            JsonPos& = JsonPos& + 1
            runStart& = JsonPos&
        ELSE
            JsonPos& = JsonPos& + 1
        END IF
    LOOP
END FUNCTION

FUNCTION JsonParseArrayAt& ()
    DIM a&, v&
    JsonDepth% = JsonDepth% + 1
    IF JsonDepth% > JSON_MAX_DEPTH THEN
        JsonFail "nesting too deep"
        EXIT FUNCTION
    END IF
    a& = JsonCreateArray&
    IF a& = 0 THEN
        JsonFail "out of JSON value space"
        EXIT FUNCTION
    END IF
    JsonPos& = JsonPos& + 1
    JsonSkipWs
    IF JsonPeek% = 93 THEN
        JsonPos& = JsonPos& + 1
        JsonDepth% = JsonDepth% - 1
        JsonParseArrayAt& = a&
        EXIT FUNCTION
    END IF
    DO
        v& = JsonParseAny&
        IF LEN(JsonErrMsg$) THEN EXIT FUNCTION
        JsonLinkChild a&, v&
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
    JsonParseArrayAt& = a&
END FUNCTION

FUNCTION JsonParseObjectAt& ()
    DIM o&, v&, k$
    JsonDepth% = JsonDepth% + 1
    IF JsonDepth% > JSON_MAX_DEPTH THEN
        JsonFail "nesting too deep"
        EXIT FUNCTION
    END IF
    o& = JsonCreateObject&
    IF o& = 0 THEN
        JsonFail "out of JSON value space"
        EXIT FUNCTION
    END IF
    JsonPos& = JsonPos& + 1
    JsonSkipWs
    IF JsonPeek% = 125 THEN
        JsonPos& = JsonPos& + 1
        JsonDepth% = JsonDepth% - 1
        JsonParseObjectAt& = o&
        EXIT FUNCTION
    END IF
    DO
        JsonSkipWs
        IF JsonPeek% <> 34 THEN
            IF JsonPeek% = -1 THEN JsonFail "unexpected end of input in object" ELSE JsonFail "expected a string key"
            EXIT FUNCTION
        END IF
        k$ = JsonParseStringText$
        IF LEN(JsonErrMsg$) THEN EXIT FUNCTION
        JsonSkipWs
        IF JsonPeek% <> 58 THEN
            JsonFail "expected ':'"
            EXIT FUNCTION
        END IF
        JsonPos& = JsonPos& + 1
        v& = JsonParseAny&
        IF LEN(JsonErrMsg$) THEN EXIT FUNCTION
        ' a duplicate key keeps the last value (JsonObjectSet gives the old one back)
        JsonObjectSet o&, k$, v&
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
    JsonParseObjectAt& = o&
END FUNCTION

'---------------------------------------------------------------- public API

' The value at path inside v ("" = v itself): member names and 0-based
' indexes, "user.tags.0" or "items[2].id". 0 when there is none. A member whose
' own name has a ".", "[" or "]" ("example.com") is found when the path does not
' lead anywhere as steps.
FUNCTION Json_Get& (v AS LONG, OPTIONAL path AS STRING = "")
    IF JsonValid%(v) THEN Json_Get& = JsonFind&(v, path, 1)
END FUNCTION

' The value at the part of path from start on, inside v.
FUNCTION JsonFind& (v AS LONG, path AS STRING, start AS LONG)
    DIM i&, child&, found&
    IF start > LEN(path) THEN JsonFind& = v: EXIT FUNCTION
    IF JsonIsPathMark%(path, start) THEN
        found& = JsonFind&(v, path, start + 1)
        IF found& THEN JsonFind& = found&: EXIT FUNCTION
    END IF
    'the shortest name first: "a.b" is member b of a before it is the member "a.b"
    FOR i& = start + 1 TO LEN(path) + 1
        IF JsonIsPathMark%(path, i&) THEN
            child& = JsonStep&(v, MID$(path, start, i& - start))
            IF child& THEN
                found& = JsonFind&(child&, path, i&)
                IF found& THEN JsonFind& = found&: EXIT FUNCTION
            END IF
        END IF
    NEXT
END FUNCTION

' Is position p of a path a mark between two steps, or behind its end?
FUNCTION JsonIsPathMark% (path AS STRING, p AS LONG)
    IF p > LEN(path) THEN JsonIsPathMark% = -1: EXIT FUNCTION
    SELECT CASE ASC(path, p)
        CASE 46, 91, 93: JsonIsPathMark% = -1 '. [ ]
    END SELECT
END FUNCTION

' The member name of an object, or the index of an array, one step down.
FUNCTION JsonStep& (v AS LONG, part AS STRING)
    DIM i&
    SELECT CASE JsonValueType%(v)
        CASE JSON_TYPE_OBJECT
            JsonStep& = JsonObjectGet&(v, part)
        CASE JSON_TYPE_ARRAY
            FOR i& = 1 TO LEN(part)
                IF INSTR("0123456789", MID$(part, i&, 1)) = 0 THEN EXIT FUNCTION
            NEXT
            'a longer index is past any array and might not fit a LONG
            IF LEN(part) < 10 THEN JsonStep& = JsonArrayGet&(v, VAL(part))
    END SELECT
END FUNCTION

' "object", "array", "string", "number", "boolean" or "null"; "" when missing.
FUNCTION Json_Type$ (v AS LONG, OPTIONAL path AS STRING = "")
    DIM x&
    x& = Json_Get&(v, path)
    IF x& = 0 THEN EXIT FUNCTION
    SELECT CASE JsonValueType%(x&)
        CASE JSON_TYPE_OBJECT: Json_Type$ = "object"
        CASE JSON_TYPE_ARRAY: Json_Type$ = "array"
        CASE JSON_TYPE_STRING: Json_Type$ = "string"
        CASE JSON_TYPE_NUMBER: Json_Type$ = "number"
        CASE JSON_TYPE_BOOLEAN: Json_Type$ = "boolean"
        CASE ELSE: Json_Type$ = "null"
    END SELECT
END FUNCTION

' -1 when there is a value at path.
FUNCTION Json_Has% (v AS LONG, path AS STRING)
    Json_Has% = (Json_Get&(v, path) > 0)
END FUNCTION

' A string as its text; a number, true or false as JSON text; null or missing as "".
FUNCTION Json_Str$ (v AS LONG, OPTIONAL path AS STRING = "")
    DIM x&
    x& = Json_Get&(v, path)
    IF x& = 0 THEN EXIT FUNCTION
    SELECT CASE JsonValueType%(x&)
        CASE JSON_TYPE_STRING: Json_Str$ = JsonStrValue$(x&)
        CASE JSON_TYPE_NULL
        CASE ELSE: Json_Str$ = JsonStringifyValue$(x&, 0)
    END SELECT
END FUNCTION

' A number (a string through VAL, true = -1); 0 when missing.
FUNCTION Json_Num# (v AS LONG, OPTIONAL path AS STRING = "")
    DIM x&
    x& = Json_Get&(v, path)
    IF x& = 0 THEN EXIT FUNCTION
    SELECT CASE JsonValueType%(x&)
        CASE JSON_TYPE_NUMBER: Json_Num# = JsonNumValue#(x&)
        CASE JSON_TYPE_STRING: Json_Num# = VAL(JsonStrValue$(x&))
        CASE JSON_TYPE_BOOLEAN: Json_Num# = JsonBoolValue%(x&)
    END SELECT
END FUNCTION

' -1 for true or a number that is not 0; 0 otherwise.
FUNCTION Json_Bool% (v AS LONG, OPTIONAL path AS STRING = "")
    Json_Bool% = (Json_Num#(v, path) <> 0)
END FUNCTION

' Number of elements of an array or members of an object.
FUNCTION Json_Count& (v AS LONG, OPTIONAL path AS STRING = "")
    Json_Count& = JsonArrayLength&(Json_Get&(v, path))
END FUNCTION

' Name of member index (0-based) of an object.
FUNCTION Json_Key$ (v AS LONG, index AS LONG, OPTIONAL path AS STRING = "")
    Json_Key$ = JsonObjectKey$(Json_Get&(v, path), index)
END FUNCTION

' A new, empty object.
FUNCTION Json_Object& ()
    Core_SetError ""
    Json_Object& = JsonCreateObject&
END FUNCTION

' A new, empty array.
FUNCTION Json_Array& ()
    Core_SetError ""
    Json_Array& = JsonCreateArray&
END FUNCTION

' Sets member keyName of object o to value x (an object, an array, ...).
SUB Json_Set (o AS LONG, keyName AS STRING, x AS LONG)
    JsonObjectSet o, keyName, x
END SUB

' The same with a value just made, or 0 when there was no room for it.
SUB JsonSetNew (o AS LONG, keyName AS STRING, x AS LONG)
    IF x > 0 THEN JsonObjectSet o, keyName, x
END SUB

SUB JsonPushNew (a AS LONG, x AS LONG)
    IF x > 0 THEN JsonArrayPush a, x
END SUB

' Sets member keyName of object o to a string.
SUB Json_SetStr (o AS LONG, keyName AS STRING, text AS STRING)
    IF JsonHolds%(o, JSON_TYPE_OBJECT) THEN JsonSetNew o, keyName, JsonCreateString&(text)
END SUB

' Sets member keyName of object o to a number.
SUB Json_SetNum (o AS LONG, keyName AS STRING, n AS DOUBLE)
    IF JsonHolds%(o, JSON_TYPE_OBJECT) THEN JsonSetNew o, keyName, JsonCreateNumber&(n)
END SUB

' Sets member keyName of object o to true (b <> 0) or false.
SUB Json_SetBool (o AS LONG, keyName AS STRING, b AS INTEGER)
    IF JsonHolds%(o, JSON_TYPE_OBJECT) THEN JsonSetNew o, keyName, JsonCreateBoolean&(b <> 0)
END SUB

' Sets member keyName of object o to null.
SUB Json_SetNull (o AS LONG, keyName AS STRING)
    IF JsonHolds%(o, JSON_TYPE_OBJECT) THEN JsonSetNew o, keyName, JsonCreateNull&
END SUB

' Removes member keyName of object o and gives its value back (its handle is then invalid).
SUB Json_Remove (o AS LONG, keyName AS STRING)
    JsonObjectRemove o, keyName
END SUB

' Adds value x at the end of array a.
SUB Json_Push (a AS LONG, x AS LONG)
    JsonArrayPush a, x
END SUB

' Adds a string at the end of array a.
SUB Json_PushStr (a AS LONG, text AS STRING)
    IF JsonHolds%(a, JSON_TYPE_ARRAY) THEN JsonPushNew a, JsonCreateString&(text)
END SUB

' Adds a number at the end of array a.
SUB Json_PushNum (a AS LONG, n AS DOUBLE)
    IF JsonHolds%(a, JSON_TYPE_ARRAY) THEN JsonPushNew a, JsonCreateNumber&(n)
END SUB

' Adds true (b <> 0) or false at the end of array a.
SUB Json_PushBool (a AS LONG, b AS INTEGER)
    IF JsonHolds%(a, JSON_TYPE_ARRAY) THEN JsonPushNew a, JsonCreateBoolean&(b <> 0)
END SUB