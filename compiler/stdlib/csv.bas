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

' A cell written for CSV: quoted when it has sep, a quote or a line break. sep may
' be more than one character; an empty sep is an Illegal function call (error 5).
FUNCTION Csv_Quote$ (cell AS STRING, OPTIONAL sep AS STRING = ",")
    IF LEN(sep) = 0 THEN ERROR 5: EXIT FUNCTION
    'with a separator of several characters the end of the cell and what follows can make
    'one too: "a;" + ";;" would be read as "a" and ";"
    IF INSTR(cell + LEFT$(sep, LEN(sep) - 1), sep) OR INSTR(cell, CHR$(34)) OR INSTR(cell, CHR$(10)) OR INSTR(cell, CHR$(13)) THEN
        Csv_Quote$ = CHR$(34) + Csv_Doubled$(cell) + CHR$(34)
    ELSE
        Csv_Quote$ = cell
    END IF
END FUNCTION

FUNCTION Csv_Doubled$ (cell AS STRING)
    DIM i AS LONG, c AS STRING, r AS STRING
    FOR i = 1 TO LEN(cell)
        c = MID$(cell, i, 1)
        IF c = CHR$(34) THEN r = r + c
        r = r + c
    NEXT
    Csv_Doubled$ = r
END FUNCTION

' The items of row as one CSV line.
FUNCTION Csv_Row$ (row AS List, OPTIONAL sep AS STRING = ",")
    DIM i AS LONG, r AS STRING
    FOR i = 0 TO List_Count&(row) - 1
        IF i THEN r = r + sep
        r = r + Csv_Quote$(List_Get$(row, i), sep)
    NEXT
    Csv_Row$ = r
END FUNCTION

' Replaces the items of row with the fields of one CSV line. sep may be more than
' one character ("; "); an empty sep is an Illegal function call (error 5). As
' RFC 4180 says, only a quote at the start of a field opens a quoted field: in
' 5" screen,x the quote is part of the first field.
SUB Csv_Parse (row AS List, text AS STRING, OPTIONAL sep AS STRING = ",")
    DIM i AS LONG, c AS STRING, cell AS STRING, quoted AS LONG, atStart AS LONG
    IF LEN(sep) = 0 THEN ERROR 5: EXIT SUB
    List_Clear row
    i = 1
    atStart = -1
    DO WHILE i <= LEN(text)
        c = MID$(text, i, 1)
        IF quoted THEN
            IF c = CHR$(34) THEN
                IF MID$(text, i + 1, 1) = CHR$(34) THEN cell = cell + c: i = i + 1 ELSE quoted = 0
            ELSE
                cell = cell + c
            END IF
            i = i + 1
        ELSEIF MID$(text, i, LEN(sep)) = sep THEN
            List_Add row, cell
            cell = ""
            atStart = -1
            i = i + LEN(sep)
        ELSEIF c = CHR$(34) AND atStart THEN
            quoted = -1
            atStart = 0
            i = i + 1
        ELSE
            cell = cell + c
            atStart = 0
            i = i + 1
        END IF
    LOOP
    List_Add row, cell
END SUB
