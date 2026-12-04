'===============================================================================
' QBNex Standard Library - strings ('$IMPORT:'strings')
'===============================================================================
' Text helpers like Python's str methods. Splitting into parts and joining
' them are List_Split / List_Join ('$IMPORT:'collections').
'
'   Str_Has("hello", "ell")            -1        Python "ell" in s
'   Str_StartsWith(s$, "he")           Str_EndsWith(s$, "lo")
'   Str_Replace("a-b-c", "-", "+")     "a+b+c"   every match
'   Str_Trim(s$)                       spaces, tabs and line breaks off both ends
'   Str_PadLeft("7", 3, "0")           "007"     Str_PadRight fills on the right
'   Str_Repeat("ab", 3)                "ababab"
'===============================================================================

' -1 when text contains part ("" is in every text).
FUNCTION Str_Has& (libText AS STRING, libPart AS STRING)
    Str_Has& = (INSTR(libText, libPart) > 0 OR LEN(libPart) = 0)
END FUNCTION

' -1 when text starts with prefix.
FUNCTION Str_StartsWith& (libText AS STRING, libPrefix AS STRING)
    Str_StartsWith& = (LEFT$(libText, LEN(libPrefix)) = libPrefix)
END FUNCTION

' -1 when text ends with suffix.
FUNCTION Str_EndsWith& (libText AS STRING, libSuffix AS STRING)
    Str_EndsWith& = (RIGHT$(libText, LEN(libSuffix)) = libSuffix)
END FUNCTION

' text with every find replaced by replacement.
FUNCTION Str_Replace$ (libText AS STRING, libFind AS STRING, libReplacement AS STRING)
    DIM libP AS LONG, libQ AS LONG, libR AS STRING
    IF LEN(libFind) = 0 THEN Str_Replace$ = libText: EXIT FUNCTION
    libP = 1
    DO
        libQ = INSTR(libP, libText, libFind)
        IF libQ = 0 THEN EXIT DO
        libR = libR + MID$(libText, libP, libQ - libP) + libReplacement
        libP = libQ + LEN(libFind)
    LOOP
    Str_Replace$ = libR + MID$(libText, libP)
END FUNCTION

' text without spaces, tabs and line breaks at both ends (Python strip).
FUNCTION Str_Trim$ (libText AS STRING)
    DIM libA AS LONG, libB AS LONG
    libA = 1: libB = LEN(libText)
    DO WHILE libA <= libB
        IF INSTR(" " + CHR$(9) + CHR$(10) + CHR$(13), MID$(libText, libA, 1)) = 0 THEN EXIT DO
        libA = libA + 1
    LOOP
    DO WHILE libB >= libA
        IF INSTR(" " + CHR$(9) + CHR$(10) + CHR$(13), MID$(libText, libB, 1)) = 0 THEN EXIT DO
        libB = libB - 1
    LOOP
    Str_Trim$ = MID$(libText, libA, libB - libA + 1)
END FUNCTION

' text repeated count times.
FUNCTION Str_Repeat$ (libText AS STRING, libCount AS LONG)
    DIM libI AS LONG, libR AS STRING
    FOR libI = 1 TO libCount: libR = libR + libText: NEXT
    Str_Repeat$ = libR
END FUNCTION

' text filled on the left with fill up to size bytes (Python rjust).
FUNCTION Str_PadLeft$ (libText AS STRING, libSize AS LONG, OPTIONAL libFill AS STRING = " ")
    DIM libN AS LONG
    libN = libSize - LEN(libText)
    IF libN <= 0 OR LEN(libFill) = 0 THEN Str_PadLeft$ = libText: EXIT FUNCTION
    Str_PadLeft$ = LEFT$(Str_Repeat$(libFill, libN \ LEN(libFill) + 1), libN) + libText
END FUNCTION

' text filled on the right with fill up to size bytes (Python ljust).
FUNCTION Str_PadRight$ (libText AS STRING, libSize AS LONG, OPTIONAL libFill AS STRING = " ")
    DIM libN AS LONG
    libN = libSize - LEN(libText)
    IF libN <= 0 OR LEN(libFill) = 0 THEN Str_PadRight$ = libText: EXIT FUNCTION
    Str_PadRight$ = libText + LEFT$(Str_Repeat$(libFill, libN \ LEN(libFill) + 1), libN)
END FUNCTION
