'===============================================================================
' QBNex Standard Library - regex ('$IMPORT:'regex')
'===============================================================================
' Regular expressions, like Python's re. Rust regex syntax
' (https://docs.rs/regex): \d \w \s, classes, (groups), (?<name>...), (?i) for
' case-insensitive. No backreferences or look-around. Positions are 1-based
' bytes like INSTR. A bad pattern gives 0 / "" and LastError says why.
'
'   Regex_Test("^\d+$", s$)                -1 when s$ matches
'   m$ = Regex_Find("(\w+)@(\w+)", s$)     the first match ("" if none);
'        Regex_Group(1), Regex_Pos of that match
'   Regex_Replace("\s+", s$, " ")          every match ($1, ${name}, $$)
'   Regex_Replace("\s+", s$, " ", -1)      the first match only
'   Regex_Split ",\s*", s$, parts           parts (a List) between matches
'   Regex_FindAll "\d+", s$, found          every match in a List
'===============================================================================

'$IMPORT:'ext'
'$IMPORT:'collections'

DECLARE LIBRARY
    FUNCTION qb_ext_regex_match& (BYVAL p AS _OFFSET, BYVAL pl AS _INTEGER64, BYVAL t AS _OFFSET, BYVAL tl AS _INTEGER64)
    FUNCTION qb_ext_regex_find&& (BYVAL p AS _OFFSET, BYVAL pl AS _INTEGER64, BYVAL t AS _OFFSET, BYVAL tl AS _INTEGER64, BYVAL start AS _INTEGER64)
    FUNCTION qb_ext_regex_replace&& (BYVAL p AS _OFFSET, BYVAL pl AS _INTEGER64, BYVAL t AS _OFFSET, BYVAL tl AS _INTEGER64, BYVAL r AS _OFFSET, BYVAL rl AS _INTEGER64, BYVAL all AS LONG)
    FUNCTION qb_ext_regex_split& (BYVAL p AS _OFFSET, BYVAL pl AS _INTEGER64, BYVAL t AS _OFFSET, BYVAL tl AS _INTEGER64)
END DECLARE

DIM SHARED Regex_LastPos AS LONG
DIM SHARED Regex_Groups AS List

' -1 when text has a match of pattern.
FUNCTION Regex_Test& (libPattern AS STRING, libText AS STRING)
    DIM libR AS LONG
    libR = qb_ext_regex_match&(_OFFSET(libPattern), LEN(libPattern), _OFFSET(libText), LEN(libText))
    Ext_Sync
    Regex_Test& = (libR = 1)
END FUNCTION

' The first match of pattern in text at or after byte start; "" when none.
' Regex_Pos and Regex_Group then describe it.
FUNCTION Regex_Find$ (libPattern AS STRING, libText AS STRING, OPTIONAL libStart AS LONG = 1)
    DIM libR AS _INTEGER64, libI AS LONG, libM AS STRING
    libR = qb_ext_regex_find&&(_OFFSET(libPattern), LEN(libPattern), _OFFSET(libText), LEN(libText), libStart)
    Ext_Sync
    List_Clear Regex_Groups
    Regex_LastPos = 0
    IF libR <= 0 THEN EXIT FUNCTION
    libM = Ext_Result$
    Regex_LastPos = libR
    FOR libI = 0 TO Ext_PartCount& - 1
        List_Add Regex_Groups, Ext_Part$(libI)
    NEXT
    Regex_Find$ = libM
END FUNCTION

' Byte position of the last Regex_Find match (0 = no match).
FUNCTION Regex_Pos& ()
    Regex_Pos& = Regex_LastPos
END FUNCTION

' Group index of the last Regex_Find match (0 = the whole match).
FUNCTION Regex_Group$ (libIndex AS LONG)
    Regex_Group$ = List_Get$(Regex_Groups, libIndex)
END FUNCTION

' text with the matches of pattern replaced (only the first when firstOnly).
FUNCTION Regex_Replace$ (libPattern AS STRING, libText AS STRING, libReplacement AS STRING, OPTIONAL libFirstOnly AS LONG = 0)
    DIM libR AS _INTEGER64, libAll AS LONG
    IF libFirstOnly = 0 THEN libAll = 1
    libR = qb_ext_regex_replace&&(_OFFSET(libPattern), LEN(libPattern), _OFFSET(libText), LEN(libText), _OFFSET(libReplacement), LEN(libReplacement), libAll)
    Ext_Sync
    IF libR >= 0 THEN Regex_Replace$ = Ext_Result$
END FUNCTION

' Replaces the items of parts with the pieces of text between matches.
SUB Regex_Split (libPattern AS STRING, libText AS STRING, libParts AS List)
    DIM libN AS LONG, libI AS LONG
    libN = qb_ext_regex_split&(_OFFSET(libPattern), LEN(libPattern), _OFFSET(libText), LEN(libText))
    Ext_Sync
    List_Clear libParts
    FOR libI = 0 TO libN - 1
        List_Add libParts, Ext_Part$(libI)
    NEXT
END SUB

' Replaces the items of found with every match of pattern in text.
SUB Regex_FindAll (libPattern AS STRING, libText AS STRING, libFound AS List)
    DIM libP AS LONG, libM AS STRING
    List_Clear libFound
    libP = 1
    DO WHILE libP <= LEN(libText) + 1
        libM = Regex_Find$(libPattern, libText, libP)
        IF Regex_LastPos = 0 THEN EXIT DO
        List_Add libFound, libM
        IF LEN(libM) THEN libP = Regex_LastPos + LEN(libM) ELSE libP = Regex_LastPos + 1
    LOOP
END SUB
