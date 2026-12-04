'===============================================================================
' QBNex Standard Library - csv ('$IMPORT:'csv')
'===============================================================================
' One CSV row (RFC 4180) to and from a List, like Python's csv module.
'
'   DIM row AS List
'   row.Add "plain": row.Add "a,b"
'   PRINT Csv_Row(row)                 plain,"a,b"
'   Csv_Parse row, text$                the fields of a row back in a List
'===============================================================================

'$IMPORT:'collections'

' A cell written for CSV: quoted when it has sep, a quote or a line break.
FUNCTION Csv_Quote$ (libCell AS STRING, OPTIONAL libSep AS STRING = ",")
    IF INSTR(libCell, libSep) OR INSTR(libCell, CHR$(34)) OR INSTR(libCell, CHR$(10)) OR INSTR(libCell, CHR$(13)) THEN
        Csv_Quote$ = CHR$(34) + Csv_Doubled$(libCell) + CHR$(34)
    ELSE
        Csv_Quote$ = libCell
    END IF
END FUNCTION

FUNCTION Csv_Doubled$ (libCell AS STRING)
    DIM libI AS LONG, libC AS STRING, libR AS STRING
    FOR libI = 1 TO LEN(libCell)
        libC = MID$(libCell, libI, 1)
        IF libC = CHR$(34) THEN libR = libR + libC
        libR = libR + libC
    NEXT
    Csv_Doubled$ = libR
END FUNCTION

' The items of row as one CSV line.
FUNCTION Csv_Row$ (libRow AS List, OPTIONAL libSep AS STRING = ",")
    DIM libI AS LONG, libR AS STRING
    FOR libI = 0 TO List_Count&(libRow) - 1
        IF libI THEN libR = libR + libSep
        libR = libR + Csv_Quote$(List_Get$(libRow, libI), libSep)
    NEXT
    Csv_Row$ = libR
END FUNCTION

' Replaces the items of row with the fields of one CSV line.
SUB Csv_Parse (libRow AS List, libText AS STRING, OPTIONAL libSep AS STRING = ",")
    DIM libI AS LONG, libC AS STRING, libCell AS STRING, libQuoted AS LONG
    List_Clear libRow
    libI = 1
    DO WHILE libI <= LEN(libText)
        libC = MID$(libText, libI, 1)
        IF libQuoted THEN
            IF libC = CHR$(34) THEN
                IF MID$(libText, libI + 1, 1) = CHR$(34) THEN libCell = libCell + libC: libI = libI + 1 ELSE libQuoted = 0
            ELSE
                libCell = libCell + libC
            END IF
        ELSEIF libC = CHR$(34) THEN
            libQuoted = -1
        ELSEIF libC = libSep THEN
            List_Add libRow, libCell
            libCell = ""
        ELSE
            libCell = libCell + libC
        END IF
        libI = libI + 1
    LOOP
    List_Add libRow, libCell
END SUB
