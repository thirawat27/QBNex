' QB-Calc: a small spreadsheet for the text screen, drawn with the box characters of
' the 80s. Cells hold numbers, text or formulas such as =B4*1.07, =SUM(B4:B9) or
' =IF(F10>5000, "good", "low"); a change is worked out through the whole sheet, and a cell
' that depends on itself says so. The coloured bars are a function too: =BAR(F4,3000).
' Keys: arrows = move, Enter or typing = edit, Del = empty, F2 = edit the content,
' F5 = sort the rows of the table, F9 = save, F10 = load, Esc = quit.
CONST COLS = 8, ROWS = 26, WIDE = 100, HIGH = 36, MAXDEEP = 60

SCREEN _NEWIMAGE(WIDE * 8, HIGH * 16, 32)
_TITLE "QB-Calc"
DIM SHARED cell$(COLS, ROWS), shown$(COLS, ROWS), value#(COLS, ROWS), state(COLS, ROWS) AS LONG
DIM SHARED colwide(COLS) AS LONG, pal(15) AS _UNSIGNED LONG
DIM SHARED cx AS LONG, cy AS LONG, note$, fail$, src$, at AS LONG
DIM c AS LONG, r AS LONG
DIM SHARED isnum AS LONG, txt$ '   type and text of the last expression
CONST FRESH = 0, BUSY = 1, NUMBER = 2, WORDS = 3, WRONG = 4

FOR i = 0 TO 15: READ r, g, b: pal(i) = _RGB32(r, g, b): NEXT
DATA 0,0,0, 0,0,150, 0,140,60, 0,150,160, 170,20,30, 150,0,150, 170,85,0, 184,188,192
DATA 84,88,96, 90,110,255, 90,240,130, 100,240,250, 255,100,100, 255,110,250, 255,240,100, 255,255,255
FOR i = 1 TO COLS: READ colwide(i): NEXT
DATA 16,9,9,9,9,10,8,17
DO
    READ place$, c$
    IF place$ = "" THEN EXIT DO
    IF Where(place$, c, r) THEN cell$(c, r) = c$
LOOP
cx = 2: cy = 4: note$ = "Welcome! Change a number and watch the totals."
Recalc
DO
    PaintSheet
    _DISPLAY
    DO: _LIMIT 60: k$ = INKEY$: LOOP WHILE k$ = ""
    note$ = ""
    SELECT CASE k$
        CASE CHR$(0) + "H": IF cy > 1 THEN cy = cy - 1
        CASE CHR$(0) + "P": IF cy < ROWS THEN cy = cy + 1
        CASE CHR$(0) + "K": IF cx > 1 THEN cx = cx - 1
        CASE CHR$(0) + "M", CHR$(9): IF cx < COLS THEN cx = cx + 1
        CASE CHR$(0) + "S": cell$(cx, cy) = "": Recalc
        CASE CHR$(13), CHR$(0) + "<": Edit cell$(cx, cy)
        CASE CHR$(0) + "?": SortTable
        CASE CHR$(0) + "C": Save
        CASE CHR$(0) + "D": Load
        CASE CHR$(27): EXIT DO
        CASE ELSE: IF LEN(k$) = 1 AND ASC(k$) >= 32 THEN Edit k$
    END SELECT
LOOP
SYSTEM

' the sheet it starts with: place, content
DATA A1,Coffee shop, B1,Jan-Jun
DATA A3,Product, B3,Jan-Feb, C3,Mar-Apr, D3,May-Jun, E3,Price, F3,Income, G3,Share, H3,Chart
DATA A4,Espresso, B4,420, C4,465, D4,512, E4,2.2, F4,"=SUM(B4:D4)*E4", G4,=ROUND(F4/F10*100;1), H4,=BAR(F4;5000)
DATA A5,Cappuccino, B5,388, C5,402, D5,431, E5,3.4, F5,"=SUM(B5:D5)*E5", G5,=ROUND(F5/F10*100;1), H5,=BAR(F5;5000)
DATA A6,Thai iced tea, B6,240, C6,391, D6,560, E6,3.1, F6,"=SUM(B6:D6)*E6", G6,=ROUND(F6/F10*100;1), H6,=BAR(F6;5000)
DATA A7,Mango cake, B7,96, C7,164, D7,212, E7,4.5, F7,"=SUM(B7:D7)*E7", G7,=ROUND(F7/F10*100;1), H7,=BAR(F7;5000)
DATA A8,Croissant, B8,310, C8,295, D8,322, E8,2.6, F8,"=SUM(B8:D8)*E8", G8,=ROUND(F8/F10*100;1), H8,=BAR(F8;5000)
DATA A10,Total, B10,"=SUM(B4:B8)", C10,"=SUM(C4:C8)", D10,"=SUM(D4:D8)", F10,"=SUM(F4:F8)", G10,"=ROUND(SUM(G4:G8))"
DATA A11,Change, C11,=ROUND((C10/B10-1)*100), D11,=ROUND((D10/C10-1)*100), E11,percent
DATA A13,Rent, B13,3900, A14,Wages, B14,7200, A15,Goods, B15,=ROUND(F10*0.28)
DATA A16,Costs, B16,"=SUM(B13:B15)", A17,Profit, B17,=F10-B16, C17,=IF(B17>0;'in the black';'in the red')
DATA A19,Best product, B19,"=MAX(F4:F8)", A20,Average, B20,"=ROUND(AVG(F4:F8))", A21,Tax 7%, B21,=ROUND(B17*0.07)
DATA E13,Loan, F13,12000, E14,Rate %, F14,5.5, E15,Months, F15,24
DATA E16,Monthly, F16,=ROUND(F13*(F14/1200)/(1-(1+F14/1200)^-F15);2)
DATA ,

' ---- working out ----------------------------------------------------------------------

SUB Recalc
    FOR c = 1 TO COLS
        FOR r = 1 TO ROWS: state(c, r) = FRESH: NEXT
    NEXT
    FOR c = 1 TO COLS
        FOR r = 1 TO ROWS: Need c, r, 0: NEXT
    NEXT
END SUB

' Works out one cell, and first the cells that its formula needs.
SUB Need (c AS LONG, r AS LONG, deep AS LONG)
    DIM v AS DOUBLE, keepsrc AS STRING, keepat AS LONG
    IF state(c, r) = BUSY OR deep > MAXDEEP THEN fail$ = "#LOOP": EXIT SUB
    IF state(c, r) <> FRESH THEN EXIT SUB
    t$ = _TRIM$(cell$(c, r))
    value#(c, r) = 0
    IF LEFT$(t$, 1) <> "=" THEN
        shown$(c, r) = t$: state(c, r) = WORDS
        IF IsNumber(t$) THEN value#(c, r) = VAL(t$): state(c, r) = NUMBER
        EXIT SUB
    END IF
    state(c, r) = BUSY
    keepsrc = src$: keepat = at: keepfail$ = fail$
    src$ = MID$(t$, 2): at = 1: fail$ = ""
    v = Compare#(deep)
    IF fail$ = "" AND at <= LEN(src$) THEN fail$ = "#SYNTAX"
    IF fail$ <> "" THEN
        shown$(c, r) = fail$: state(c, r) = WRONG
    ELSEIF isnum THEN
        value#(c, r) = v: shown$(c, r) = LTRIM$(STR$(v)): state(c, r) = NUMBER
    ELSE
        shown$(c, r) = txt$: state(c, r) = WORDS
    END IF
    src$ = keepsrc: at = keepat: fail$ = keepfail$
END SUB

FUNCTION IsNumber (t$)
    IsNumber = 0
    IF t$ = "" THEN EXIT FUNCTION
    FOR i = 1 TO LEN(t$)
        c$ = MID$(t$, i, 1)
        IF INSTR("0123456789", c$) THEN
            digits = digits + 1
        ELSEIF c$ = "." THEN
            points = points + 1
        ELSEIF NOT ((c$ = "-" OR c$ = "+") AND i = 1) THEN
            EXIT FUNCTION
        END IF
    NEXT
    IsNumber = digits > 0 AND points <= 1
END FUNCTION

' "B12" to column and row; false when it is not a place on the sheet.
FUNCTION Where (p$, c AS LONG, r AS LONG)
    c = ASC(UCASE$(p$) + " ") - 64: r = VAL(MID$(p$, 2))
    Where = c >= 1 AND c <= COLS AND r >= 1 AND r <= ROWS
END FUNCTION

FUNCTION NextChar$
    DO WHILE MID$(src$, at, 1) = " ": at = at + 1: LOOP
    NextChar$ = MID$(src$, at, 1)
END FUNCTION

FUNCTION Take (c$)
    Take = 0
    IF NextChar$ = c$ THEN at = at + 1: Take = -1
END FUNCTION

' The grammar, loosest first: comparison, sum, product, power, factor.
FUNCTION Compare# (deep AS LONG)
    DIM a AS DOUBLE, b AS DOUBLE
    a = Sum#(deep)
    o$ = NextChar$
    IF INSTR("<>=", o$) = 0 OR o$ = "" THEN Compare# = a: EXIT FUNCTION
    at = at + 1
    IF INSTR("=>", NextChar$) > 0 AND o$ <> "=" AND NextChar$ <> "" THEN o$ = o$ + NextChar$: at = at + 1
    b = Sum#(deep)
    SELECT CASE o$
        CASE "<": a = a < b
        CASE ">": a = a > b
        CASE "=": a = a = b
        CASE "<=": a = a <= b
        CASE ">=": a = a >= b
        CASE "<>": a = a <> b
    END SELECT
    isnum = -1
    Compare# = -a
END FUNCTION

FUNCTION Sum# (deep AS LONG)
    DIM a AS DOUBLE
    a = Product#(deep)
    DO
        IF Take("+") THEN
            a = a + Product#(deep)
        ELSEIF Take("-") THEN
            a = a - Product#(deep)
        ELSE
            EXIT DO
        END IF
    LOOP
    Sum# = a
END FUNCTION

FUNCTION Product# (deep AS LONG)
    DIM a AS DOUBLE, b AS DOUBLE
    a = Power#(deep)
    DO
        IF Take("*") THEN
            a = a * Power#(deep)
        ELSEIF Take("/") THEN
            b = Power#(deep)
            IF b = 0 THEN fail$ = "#DIV/0" ELSE a = a / b
        ELSE
            EXIT DO
        END IF
    LOOP
    Product# = a
END FUNCTION

FUNCTION Power# (deep AS LONG)
    DIM a AS DOUBLE, b AS DOUBLE
    a = Factor#(deep)
    IF Take("^") THEN
        b = Power#(deep)
        IF a < 0 AND b <> INT(b) THEN
            fail$ = "#NUMBER"
        ELSEIF a = 0 AND b < 0 THEN
            fail$ = "#DIV/0"
        ELSE
            a = a ^ b
        END IF
    END IF
    Power# = a
END FUNCTION

FUNCTION Factor# (deep AS LONG)
    DIM a AS DOUBLE, c AS LONG, r AS LONG
    IF fail$ <> "" THEN EXIT FUNCTION
    isnum = -1
    c$ = UCASE$(NextChar$)
    SELECT CASE c$
        CASE "-": at = at + 1: Factor# = -Power#(deep)
        CASE "("
            at = at + 1: a = Compare#(deep)
            IF Take(")") = 0 THEN fail$ = "#SYNTAX"
            Factor# = a
        CASE "0" TO "9", "."
            p = at
            DO WHILE INSTR("0123456789.", MID$(src$, at, 1)) > 0 AND at <= LEN(src$): at = at + 1: LOOP
            Factor# = VAL(MID$(src$, p, at - p))
        CASE CHR$(34), "'"
            p = INSTR(at + 1, src$, c$)
            IF p = 0 THEN fail$ = "#SYNTAX": EXIT FUNCTION
            txt$ = MID$(src$, at + 1, p - at - 1): at = p + 1: isnum = 0
        CASE "A" TO "Z"
            p = at
            DO WHILE INSTR("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789", UCASE$(MID$(src$, at, 1))) > 0 AND at <= LEN(src$): at = at + 1: LOOP
            w$ = UCASE$(MID$(src$, p, at - p))
            IF NextChar$ = "(" THEN
                at = at + 1: Factor# = Apply#(w$, deep)
            ELSEIF Where(w$, c, r) THEN
                Need c, r, deep + 1
                IF state(c, r) = WRONG THEN fail$ = shown$(c, r)
                IF state(c, r) = WORDS AND shown$(c, r) <> "" THEN isnum = 0: txt$ = shown$(c, r)
                Factor# = value#(c, r)
            ELSE
                fail$ = "#NAME"
            END IF
        CASE ELSE: fail$ = "#SYNTAX"
    END SELECT
END FUNCTION

' The functions of the sheet. ";" and "," both separate the arguments.
FUNCTION Apply# (f$, deep AS LONG)
    DIM a AS DOUBLE, b AS DOUBLE, total AS DOUBLE, low AS DOUBLE, large AS DOUBLE, n AS LONG
    DIM c1 AS LONG, r1 AS LONG, c2 AS LONG, r2 AS LONG, c AS LONG, r AS LONG
    SELECT CASE f$
        CASE "SUM", "AVG", "MIN", "MAX", "COUNT"
            p = INSTR(at, src$, ")"): q = INSTR(at, src$, ":")
            IF p = 0 OR q = 0 OR q > p THEN fail$ = "#RANGE": EXIT FUNCTION
            IF Where(_TRIM$(MID$(src$, at, q - at)), c1, r1) = 0 THEN fail$ = "#RANGE": EXIT FUNCTION
            IF Where(_TRIM$(MID$(src$, q + 1, p - q - 1)), c2, r2) = 0 THEN fail$ = "#RANGE": EXIT FUNCTION
            at = p + 1
            FOR c = c1 TO c2
                FOR r = r1 TO r2
                    Need c, r, deep + 1
                    IF state(c, r) = WRONG THEN fail$ = shown$(c, r)
                    IF state(c, r) = NUMBER THEN
                        n = n + 1: total = total + value#(c, r)
                        IF n = 1 OR value#(c, r) < low THEN low = value#(c, r)
                        IF n = 1 OR value#(c, r) > large THEN large = value#(c, r)
                    END IF
                NEXT
            NEXT
            isnum = -1
            SELECT CASE f$
                CASE "SUM": Apply# = total
                CASE "MIN": Apply# = low
                CASE "MAX": Apply# = large
                CASE "COUNT": Apply# = n
                CASE "AVG": IF n = 0 THEN fail$ = "#DIV/0" ELSE Apply# = total / n
            END SELECT
        CASE "ROUND"
            a = Compare#(deep): b = 0
            IF Separator THEN b = Compare#(deep)
            EndArgs
            Apply# = INT(a * 10 ^ b + 0.5) / 10 ^ b
        CASE "BAR" ' a value and the full length
            a = Compare#(deep): b = 1
            IF Separator THEN b = Compare#(deep)
            EndArgs
            IF b = 0 THEN fail$ = "#DIV/0": EXIT FUNCTION
            a = a / b * 18: IF a < 0 THEN a = 0
            IF a > 18 THEN a = 18
            txt$ = STRING$(INT(a), 219): isnum = 0
            IF a - INT(a) >= 0.5 THEN txt$ = txt$ + CHR$(221)
        CASE "IF"
            a = Compare#(deep)
            IF Separator = 0 THEN fail$ = "#SYNTAX": EXIT FUNCTION
            b = Compare#(deep): t1$ = txt$: n1 = isnum
            IF Separator = 0 THEN fail$ = "#SYNTAX": EXIT FUNCTION
            total = Compare#(deep)
            EndArgs
            IF a <> 0 THEN total = b: txt$ = t1$: isnum = n1
            Apply# = total
        CASE ELSE: fail$ = "#NAME"
    END SELECT
END FUNCTION

FUNCTION Separator
    Separator = Take(";") OR Take(",")
END FUNCTION

SUB EndArgs
    IF Take(")") = 0 THEN fail$ = "#SYNTAX"
END SUB

' ---- editing ------------------------------------------------------------------------------

' Edits the current cell on the line at the top.
SUB Edit (start$)
    t$ = start$
    DO
        PaintSheet
        Text 2, 8, SPACE$(WIDE - 9), 15, 1
        Text 2, 8, RIGHT$(t$, WIDE - 12) + CHR$(219), 14, 1
        _DISPLAY
        DO: _LIMIT 60: k$ = INKEY$: LOOP WHILE k$ = ""
        SELECT CASE k$
            CASE CHR$(27): EXIT SUB
            CASE CHR$(13), CHR$(0) + "P", CHR$(9)
                cell$(cx, cy) = t$: Recalc
                IF k$ = CHR$(9) THEN cx = cx - (cx < COLS) ELSE cy = cy - (cy < ROWS)
                EXIT SUB
            CASE CHR$(8): IF LEN(t$) THEN t$ = LEFT$(t$, LEN(t$) - 1)
            CASE ELSE: IF LEN(k$) = 1 AND ASC(k$) >= 32 AND LEN(t$) < 200 THEN t$ = t$ + k$
        END SELECT
    LOOP
END SUB

' Sorts the rows around the cursor by the current column, the largest first. Only
' plain contents move; formulas belong to their row and stay.
SUB SortTable
    first = cy: last = cy
    DO WHILE first > 1
        IF state(cx, first - 1) <> NUMBER THEN EXIT DO
        first = first - 1
    LOOP
    DO WHILE last < ROWS
        IF state(cx, last + 1) <> NUMBER THEN EXIT DO
        last = last + 1
    LOOP
    FOR i = first TO last - 1
        best = i
        FOR j = i + 1 TO last: IF value#(cx, j) > value#(cx, best) THEN best = j
        NEXT
        IF best <> i THEN
            FOR c = 1 TO COLS
                IF LEFT$(cell$(c, i), 1) <> "=" AND LEFT$(cell$(c, best), 1) <> "=" THEN SWAP cell$(c, i), cell$(c, best)
            NEXT
            Recalc
        END IF
    NEXT
    note$ = "Sorted by column " + CHR$(64 + cx) + "."
END SUB

SUB Save
    OPEN "sheet.txt" FOR OUTPUT AS #1
    FOR r = 1 TO ROWS
        FOR c = 1 TO COLS
            IF cell$(c, r) <> "" THEN PRINT #1, CHR$(64 + c) + LTRIM$(STR$(r)) + " " + cell$(c, r)
        NEXT
    NEXT
    CLOSE #1
    note$ = "Saved as sheet.txt."
END SUB

SUB Load
    DIM c AS LONG, r AS LONG
    IF _FILEEXISTS("sheet.txt") = 0 THEN note$ = "There is no sheet.txt yet; F9 writes one.": EXIT SUB
    ERASE cell$
    OPEN "sheet.txt" FOR INPUT AS #1
    DO UNTIL EOF(1)
        LINE INPUT #1, l$
        p = INSTR(l$, " ")
        IF p THEN IF Where(LEFT$(l$, p - 1), c, r) THEN cell$(c, r) = MID$(l$, p + 1)
    LOOP
    CLOSE #1
    Recalc
    note$ = "Loaded sheet.txt."
END SUB

' ---- the screen -------------------------------------------------------------------------------

SUB Text (row, col, t$, ink, paper)
    COLOR pal(ink), pal(paper)
    _PRINTSTRING ((col - 1) * 8, (row - 1) * 16), t$
END SUB

SUB PaintSheet
    CLS , pal(1)
    Text 1, 1, SPACE$(WIDE), 0, 7
    Text 1, 2, CHR$(4) + " QB-Calc  a spreadsheet in text mode", 0, 7
    Text 2, 1, SPACE$(WIDE), 15, 1
    Text 2, 2, CHR$(64 + cx) + LTRIM$(STR$(cy)), 14, 1: Text 2, 6, ":", 7, 1
    Text 2, 8, LEFT$(cell$(cx, cy), WIDE - 9), 15, 1
    ' the frame with the column letters, then the rows
    top$ = CHR$(201) + STRING$(3, 205): middle$ = CHR$(204) + STRING$(3, 205): low$ = CHR$(200) + STRING$(3, 205)
    FOR c = 1 TO COLS
        top$ = top$ + CHR$(209) + STRING$(colwide(c), 205): middle$ = middle$ + CHR$(216) + STRING$(colwide(c), 205)
        low$ = low$ + CHR$(207) + STRING$(colwide(c), 205)
    NEXT
    Text 3, 1, top$ + CHR$(187), 11, 1: Text 5, 1, middle$ + CHR$(185), 11, 1: Text ROWS + 6, 1, low$ + CHR$(188), 11, 1
    x = 1
    FOR c = 0 TO COLS
        w = 3: IF c > 0 THEN w = colwide(c)
        bar$ = CHR$(179): IF c = 0 THEN bar$ = CHR$(186)
        FOR r = 4 TO ROWS + 5
            IF r <> 5 THEN Text r, x, bar$, 11, 1
        NEXT
        IF c = 0 THEN
            FOR r = 1 TO ROWS: Text r + 5, 2, RIGHT$("  " + LTRIM$(STR$(r)), 3), 11, 1: NEXT
        ELSE
            Text 4, x + 1 + w \ 2, CHR$(64 + c), 14, 1
        END IF
        x = x + w + 1
    NEXT
    FOR r = 4 TO ROWS + 5
        IF r <> 5 THEN Text r, x, CHR$(186), 11, 1
    NEXT
    x = 6
    FOR c = 1 TO COLS
        FOR r = 1 TO ROWS: PaintCell c, r, x, colwide(c): NEXT
        x = x + colwide(c) + 1
    NEXT
    Text ROWS + 8, 3, note$, 14, 1
    Text HIGH, 1, SPACE$(WIDE), 0, 3
    Text HIGH, 2, "Enter=Edit  Del=Empty  F5=Sort  F9=Save  F10=Load  Esc=Quit", 0, 3
    Text HIGH, WIDE - 24, "=SUM AVG MIN MAX IF BAR", 15, 3
END SUB

SUB PaintCell (c, r, x, w)
    ink = 15: paper = 1: t$ = shown$(c, r)
    SELECT CASE state(c, r)
        CASE NUMBER
            t$ = RIGHT$(SPACE$(w) + Tidy$(value#(c, r)), w): ink = 10
            IF LEFT$(cell$(c, r), 1) = "=" THEN ink = 11
            IF value#(c, r) < 0 THEN ink = 12
        CASE WRONG: ink = 12
        CASE ELSE: IF INSTR(cell$(c, r), "BAR(") THEN ink = 9 + r MOD 5
    END SELECT
    ' long text runs on over empty cells to the right
    IF state(c, r) = WORDS AND LEN(t$) > w AND c < COLS THEN IF cell$(c + 1, r) = "" THEN w = w + 1 + colwide(c + 1)
    IF r = 3 THEN ink = 14
    IF state(c, r) = WORDS AND t$ = "" AND NOT (c = cx AND r = cy) THEN EXIT SUB
    IF c = cx AND r = cy THEN ink = 0: paper = 7
    Text r + 5, x, LEFT$(t$ + SPACE$(w), w), ink, paper
END SUB

FUNCTION Tidy$ (v#)
    s$ = LTRIM$(STR$(INT(ABS(v#) * 100 + 0.5) / 100))
    IF LEFT$(s$, 1) = "." THEN s$ = "0" + s$
    p = INSTR(s$, "."): IF p > 0 AND LEN(s$) - p = 1 THEN s$ = s$ + "0"
    IF v# < 0 THEN s$ = "-" + s$
    Tidy$ = s$
END FUNCTION
