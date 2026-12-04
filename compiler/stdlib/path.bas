'===============================================================================
' QBNex Standard Library - path ('$IMPORT:'path')
'===============================================================================
' File paths, like Python's os.path. "/" and "\" are both accepted; results
' use the separator of the computer (Path_Sep).
'
'   Path_Join("dir", "sub", "f.txt")   "dir/sub/f.txt" (up to 4 parts)
'   Path_Base("a/b/c.txt")             "c.txt"
'   Path_Dir("a/b/c.txt")              "a/b"
'   Path_Ext("a/b/c.txt")              ".txt"
'   Path_Stem("a/b/c.txt")             "c"
'   Path_Exists(p$)                    -1 for a file or a folder
'===============================================================================

' "\" on Windows, "/" elsewhere.
FUNCTION Path_Sep$ ()
    IF INSTR(_OS$, "WIN") THEN Path_Sep$ = "\" ELSE Path_Sep$ = "/"
END FUNCTION

' p with the computer's separator and no doubled separators. A network path keeps
' its leading pair: \\server\share (and //server/share on Windows).
FUNCTION Path_Normalize$ (libP AS STRING)
    DIM libI AS LONG, libC AS STRING, libR AS STRING, libSep AS STRING, libLast AS LONG, libFirst AS LONG
    libSep = Path_Sep$
    libFirst = 1
    IF LEN(libP) >= 2 THEN
        IF (LEFT$(libP, 1) = "\" OR LEFT$(libP, 1) = "/") AND (MID$(libP, 2, 1) = "\" OR MID$(libP, 2, 1) = "/") THEN
            IF libSep = "\" OR LEFT$(libP, 2) = "\\" THEN libR = libSep + libSep: libFirst = 3: libLast = -1
        END IF
    END IF
    FOR libI = libFirst TO LEN(libP)
        libC = MID$(libP, libI, 1)
        IF libC = "\" OR libC = "/" THEN
            IF libLast = 0 THEN libR = libR + libSep
            libLast = -1
        ELSE
            libR = libR + libC
            libLast = 0
        END IF
    NEXT
    Path_Normalize$ = libR
END FUNCTION

' The parts joined with the separator (Python os.path.join).
FUNCTION Path_Join$ (libA AS STRING, libB AS STRING, OPTIONAL libC AS STRING = "", OPTIONAL libD AS STRING = "")
    Path_Join$ = Path_Join2$(Path_Join2$(Path_Join2$(libA, libB), libC), libD)
END FUNCTION

FUNCTION Path_Join2$ (libA AS STRING, libB AS STRING)
    DIM libX AS STRING, libY AS STRING, libSep AS STRING
    libSep = Path_Sep$
    libX = Path_Normalize$(libA)
    libY = Path_Normalize$(libB)
    IF LEN(libX) = 0 THEN Path_Join2$ = libY: EXIT FUNCTION
    IF LEN(libY) = 0 THEN Path_Join2$ = libX: EXIT FUNCTION
    IF LEFT$(libY, 1) = libSep THEN libY = MID$(libY, 2)
    IF RIGHT$(libX, 1) = libSep THEN Path_Join2$ = libX + libY ELSE Path_Join2$ = libX + libSep + libY
END FUNCTION

' Position of the last separator in p (0 when there is none).
FUNCTION Path_LastSep& (libP AS STRING)
    DIM libI AS LONG
    FOR libI = LEN(libP) TO 1 STEP -1
        IF MID$(libP, libI, 1) = "\" OR MID$(libP, libI, 1) = "/" THEN Path_LastSep& = libI: EXIT FUNCTION
    NEXT
END FUNCTION

' The last part of p: the file name (Python basename).
FUNCTION Path_Base$ (libP AS STRING)
    Path_Base$ = MID$(libP, Path_LastSep&(libP) + 1)
END FUNCTION

' p without its last part: the folder (Python dirname).
FUNCTION Path_Dir$ (libP AS STRING)
    DIM libN AS LONG
    libN = Path_LastSep&(libP)
    IF libN = 0 THEN EXIT FUNCTION
    IF libN = 1 THEN Path_Dir$ = Path_Sep$ ELSE Path_Dir$ = Path_Normalize$(LEFT$(libP, libN - 1))
END FUNCTION

' The extension of the file name with its dot (".txt"), "" when there is none.
FUNCTION Path_Ext$ (libP AS STRING)
    DIM libB AS STRING, libI AS LONG
    libB = Path_Base$(libP)
    FOR libI = LEN(libB) TO 2 STEP -1
        IF MID$(libB, libI, 1) = "." THEN Path_Ext$ = MID$(libB, libI): EXIT FUNCTION
    NEXT
END FUNCTION

' The file name without its extension.
FUNCTION Path_Stem$ (libP AS STRING)
    DIM libB AS STRING
    libB = Path_Base$(libP)
    Path_Stem$ = LEFT$(libB, LEN(libB) - LEN(Path_Ext$(libP)))
END FUNCTION

' -1 when p is a file or a folder.
FUNCTION Path_Exists& (libP AS STRING)
    IF _FILEEXISTS(libP) THEN Path_Exists& = -1 ELSE Path_Exists& = _DIREXISTS(libP)
END FUNCTION
