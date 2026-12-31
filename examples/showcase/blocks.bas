' Falling blocks: the puzzle that emptied offices in 1990, in SCREEN 12 (640 x 480,
' sixteen colours) with nothing but LINE, PAINT and PRINT. The computer plays, and it
' waits for four rows at once, until a key is pressed.
' Keys: Left, Right = move, Up = turn, Down = faster, Space = drop, P = pause, Esc = quit.
DEFLNG A-Z
CONST COLS = 10, ROWS = 20, SZ = 22, X0 = 210, Y0 = 20

SCREEN 12
_TITLE "Falling blocks"
RANDOMIZE USING 3
DIM SHARED cell(COLS + 1, ROWS + 1), shape$(7, 3), now, spin, px, py, coming, score, rowsdone, level, best, auto, quit, over, goalx, goals, tick, taken, bag$
FOR k = 1 TO 7: READ a$ ' a piece in a 4 x 4 square; the turns are worked out
    shape$(k, 0) = a$: n = 4: IF k > 2 THEN n = 3
    FOR s = 1 TO 3
        b$ = STRING$(16, ".")
        FOR y = 0 TO n - 1: FOR x = 0 TO n - 1
                MID$(b$, x * 4 + n - y, 1) = MID$(shape$(k, s - 1), y * 4 + x + 1, 1)
        NEXT: NEXT
        shape$(k, s) = b$
    NEXT
NEXT
DATA ....####........, .....##..##....., .#..###........., .##.##.........., ##...##........., #...###........., ..#.###.........
auto = -1
DO
    FOR y = 0 TO ROWS + 1: FOR x = 0 TO COLS + 1: cell(x, y) = 0: IF x = 0 OR x > COLS OR y > ROWS THEN cell(x, y) = 99
    NEXT: NEXT
    score = 0: rowsdone = 0: level = 1: over = 0: taken = 0: bag$ = ""
    IF auto THEN Start ' the show begins in the middle of a game
    Backdrop
    coming = Draw: NextPiece
    DO
        _LIMIT 60: tick = tick + 1
        Keys
        IF auto AND tick MOD 4 = 0 THEN
            IF spin <> goals AND Fits(now, goals, px, py) THEN
                spin = goals
            ELSEIF px <> goalx AND Fits(now, spin, px + SGN(goalx - px), py) THEN
                px = px + SGN(goalx - px)
            ELSEIF Fits(now, spin, px, py + 1) THEN
                py = py + 1: score = score + 1
            ELSE
                Settle
            END IF
        END IF
        pace = 48 - level * 4: IF pace < 4 THEN pace = 4
        IF tick MOD pace = 0 THEN
            IF Fits(now, spin, px, py + 1) THEN py = py + 1 ELSE Settle
        END IF
        Well: _DISPLAY
        IF _EXIT THEN quit = -1
    LOOP UNTIL over OR quit
    IF score > best THEN best = score
    IF quit = 0 AND taken = 0 THEN
        Box 236, 200, 404, 262, 4: COLOR 15: LOCATE 14, 36: PRINT "GAME  OVER";: COLOR 14: LOCATE 16, 33: PRINT "Press any key";
        FOR i = 1 TO 400
            _LIMIT 60: _DISPLAY: k$ = INKEY$: IF k$ = CHR$(27) THEN quit = -1
            IF k$ <> "" THEN auto = 0: EXIT FOR
        NEXT
        IF i > 400 THEN auto = -1
    END IF
LOOP UNTIL quit
SYSTEM

' ---- the pieces --------------------------------------------------------------------------
FUNCTION Fits (k, s, x, y)
    FOR j = 0 TO 3: FOR i = 0 TO 3
            IF MID$(shape$(k, s), j * 4 + i + 1, 1) = "#" THEN
                IF x + i < 1 OR x + i > COLS OR y + j > ROWS THEN EXIT FUNCTION
                IF y + j > 0 THEN IF cell(x + i, y + j) THEN EXIT FUNCTION
            END IF
    NEXT: NEXT
    Fits = -1
END FUNCTION

SUB Lay (k, s, x, y, c)
    FOR j = 0 TO 3: FOR i = 0 TO 3
            IF MID$(shape$(k, s), j * 4 + i + 1, 1) = "#" AND y + j > 0 THEN cell(x + i, y + j) = c
    NEXT: NEXT
END SUB

FUNCTION Draw ' all seven pieces come once before any comes again
    IF bag$ = "" THEN bag$ = "1234567"
    i = 1 + INT(RND * LEN(bag$)): Draw = VAL(MID$(bag$, i, 1)): bag$ = LEFT$(bag$, i - 1) + MID$(bag$, i + 1)
END FUNCTION

SUB NextPiece
    now = coming: coming = Draw: spin = 0: px = 4: py = 0
    IF Fits(now, spin, px, py) = 0 THEN over = -1: EXIT SUB
    IF auto THEN Think
    Box 456, 60, 592, 156, 0: COLOR 15: LOCATE 5, 64: PRINT "NEXT";
    FOR j = 0 TO 3: FOR i = 0 TO 3
            IF MID$(shape$(coming, 0), j * 4 + i + 1, 1) = "#" THEN Tile 480 + i * SZ, 90 + j * SZ, coming
    NEXT: NEXT
    Counts
END SUB

SUB Settle
    Lay now, spin, px, py, now
    n = 0
    FOR y = 1 TO ROWS
        full = -1: FOR x = 1 TO COLS: full = full AND cell(x, y) <> 0: NEXT
        IF full THEN n = n + 1: cell(0, y) = 1
    NEXT
    now = 0
    IF n THEN
        PLAY "MBO" + LTRIM$(STR$(2 + n)) + "T220L32CEG>C"
        FOR f = 1 TO 18 ' the full rows flash and open from the middle
            Well
            FOR y = 1 TO ROWS
                IF cell(0, y) = 1 THEN
                    c = 15: IF f MOD 6 < 3 THEN c = 14
                    LINE (X0, Y0 + (y - 1) * SZ)-(X0 + COLS * SZ - 1, Y0 + y * SZ - 1), c, BF
                    LINE (X0 + 110 - f * 6, Y0 + (y - 1) * SZ)-(X0 + 110 + f * 6, Y0 + y * SZ - 1), 0, BF
                END IF
            NEXT
            _LIMIT 60: _DISPLAY
        NEXT
        FOR y = 1 TO ROWS
            IF cell(0, y) = 1 THEN
                FOR j = y TO 2 STEP -1: FOR x = 1 TO COLS: cell(x, j) = cell(x, j - 1): NEXT: NEXT
                FOR x = 1 TO COLS: cell(x, 1) = 0: NEXT
                cell(0, y) = 99
            END IF
        NEXT
        rowsdone = rowsdone + n: score = score + VAL(MID$("0040010003001200", n * 4 - 3, 4)) * level: level = 1 + rowsdone \ 10
    END IF
    NextPiece
END SUB

SUB Keys
    DO
        k$ = INKEY$: IF k$ = "" THEN EXIT DO
        IF k$ = CHR$(27) THEN quit = -1: EXIT SUB
        IF auto THEN auto = 0: over = -1: taken = -1: EXIT SUB ' a new game for the player
        SELECT CASE UCASE$(k$)
            CASE CHR$(0) + "K": IF Fits(now, spin, px - 1, py) THEN px = px - 1
            CASE CHR$(0) + "M": IF Fits(now, spin, px + 1, py) THEN px = px + 1
            CASE CHR$(0) + "P": IF Fits(now, spin, px, py + 1) THEN py = py + 1: score = score + 1
            CASE CHR$(0) + "H" ' next to a wall the piece may step aside
                s = (spin + 1) MOD 4
                FOR i = 0 TO 4
                    d = VAL(MID$("00-101-202", i * 2 + 1, 2))
                    IF Fits(now, s, px + d, py) THEN spin = s: px = px + d: EXIT FOR
                NEXT
            CASE " ": WHILE Fits(now, spin, px, py + 1): py = py + 1: score = score + 2: WEND: Settle: EXIT SUB
            CASE "P"
                COLOR 14: LOCATE 14, 38: PRINT "PAUSE";
                DO: _LIMIT 60: _DISPLAY: LOOP WHILE INKEY$ = "" AND _EXIT = 0
        END SELECT
    LOOP
END SUB

' ---- the computer: every place and every turn gets a mark ----------------------------------
SUB Think
    top = 0
    FOR y = ROWS TO 1 STEP -1: FOR x = 1 TO COLS: IF cell(x, y) THEN top = ROWS + 1 - y
    NEXT: NEXT
    most = -1000000
    FOR s = 0 TO 3: FOR x = -2 TO COLS
            IF Fits(now, s, x, 0) THEN
                y = 0: WHILE Fits(now, s, x, y + 1): y = y + 1: WEND
                Lay now, s, x, y, now
                full = 0
                FOR j = 1 TO ROWS: a = 0: FOR i = 1 TO COLS: a = a - (cell(i, j) <> 0): NEXT: full = full - (a = COLS): NEXT
                mark = 0: was = -1
                FOR i = 1 TO COLS
                    j = 1: WHILE cell(i, j) = 0: j = j + 1: WEND
                    h = ROWS + 1 - j: mark = mark - 2 * h * h
                    FOR j = j TO ROWS: IF cell(i, j) = 0 THEN mark = mark - 90
                    NEXT
                    IF was >= 0 AND i < COLS THEN mark = mark - ABS(h - was) * 10
                    was = h
                NEXT
                ' the last column stays open for the long piece, as long as there is room
                IF top < 9 THEN
                    IF h > 0 AND full < 4 THEN mark = mark - 300
                    IF full = 4 THEN mark = mark + 3000
                ELSE
                    mark = mark + full * 80
                END IF
                Lay now, s, x, y, 0
                IF mark > most THEN most = mark: goalx = x: goals = s
            END IF
    NEXT: NEXT
END SUB

SUB Start
    FOR y = 14 TO ROWS: FOR x = 1 TO COLS - 1
            IF y > 14 + (x * 7 MOD 3) THEN cell(x, y) = 1 + (x * 3 + y * 5 + x * y) MOD 7
    NEXT: NEXT
    score = 48200: rowsdone = 36: level = 4
END SUB

' ---- the picture -------------------------------------------------------------------------
SUB Tile (x, y, k)
    a = VAL(MID$("03060501020404", k * 2 - 1, 2)): b = VAL(MID$("11141310120912", k * 2 - 1, 2))
    IF k = 6 THEN a = 1: b = 9
    IF k = 4 THEN a = 2: b = 10
    IF k = 5 THEN a = 4: b = 12
    IF k = 7 THEN a = 8: b = 7
    LINE (x, y)-(x + SZ - 1, y + SZ - 1), 0, BF
    LINE (x + 1, y + 1)-(x + SZ - 2, y + SZ - 2), a, BF
    FOR i = 1 TO 3: LINE (x + i, y + SZ - 1 - i)-(x + i, y + i), b: LINE -(x + SZ - 1 - i, y + i), b: NEXT
    LINE (x + 6, y + 6)-(x + SZ - 7, y + SZ - 7), b, BF: LINE (x + 6, y + 6)-(x + 9, y + 7), 15, BF
END SUB

SUB Box (x1, y1, x2, y2, c)
    LINE (x1, y1)-(x2, y2), c, BF
    LINE (x1 - 5, y1 - 5)-(x2 + 5, y2 + 5), 7, B: LINE (x1 - 4, y1 - 4)-(x2 + 4, y2 + 4), 15, B: LINE (x1 - 3, y1 - 3)-(x2 + 3, y2 + 3), 7, B
    LINE (x1 - 2, y1 - 2)-(x2 + 2, y2 + 2), 8, B: LINE (x1 - 1, y1 - 1)-(x2 + 1, y2 + 1), 0, B
END SUB

SUB Backdrop
    FOR y = 0 TO 479 STEP 24: FOR x = 0 TO 639 STEP 48 ' a wall of bricks
            z = x - 24 * ((y \ 24) MOD 2)
            LINE (z, y)-(z + 47, y + 23), 1, BF: LINE (z, y)-(z + 47, y + 23), 0, B
            LINE (z + 1, y + 22)-(z + 1, y + 1), 9: LINE -(z + 46, y + 1), 9
    NEXT: NEXT
    LINE (616, 0)-(639, 479), 1, BF
    FOR y = 0 TO 479 STEP 24: LINE (616, y)-(639, y), 0: LINE (616, y + 1)-(639, y + 1), 9: NEXT
    Box X0, Y0, X0 + COLS * SZ - 1, Y0 + ROWS * SZ - 1, 0
    Box 40, 60, 176, 268, 0: Box 456, 204, 592, 404, 0: Box 40, 316, 176, 404, 0
    COLOR 11: LOCATE 14, 60: PRINT "Left Right move";: LOCATE 16, 60: PRINT "Up         turn";
    LOCATE 18, 60: PRINT "Down     faster";: LOCATE 20, 60: PRINT "Space      drop";: LOCATE 22, 60: PRINT "P         pause";: LOCATE 24, 60: PRINT "Esc        quit";
END SUB

SUB Counts
    FOR i = 0 TO 3
        COLOR 7: LOCATE 5 + i * 3, 7: PRINT MID$("SCORE BEST  ROWS  LEVEL ", i * 6 + 1, 6);
        v = score: IF i = 1 THEN v = best: IF score > best THEN v = score
        IF i = 2 THEN v = rowsdone
        IF i = 3 THEN v = level
        COLOR 14: LOCATE 6 + i * 3, 7: PRINT RIGHT$(SPACE$(14) + STR$(v), 14);
    NEXT
    t$ = "You are playing ": IF auto THEN t$ = "The computer    "
    COLOR 13: LOCATE 22, 7: PRINT t$;
    t$ = "Good luck!      ": IF auto THEN t$ = "Press any key   "
    COLOR 15: LOCATE 24, 7: PRINT t$;
END SUB

SUB Well
    LINE (X0, Y0)-(X0 + COLS * SZ - 1, Y0 + ROWS * SZ - 1), 0, BF
    FOR y = 1 TO ROWS: FOR x = 1 TO COLS
            IF cell(x, y) THEN Tile X0 + (x - 1) * SZ, Y0 + (y - 1) * SZ, cell(x, y) ELSE PSET (X0 + x * SZ - SZ \ 2, Y0 + y * SZ - SZ \ 2), 8
    NEXT: NEXT
    IF now = 0 THEN EXIT SUB
    g = py: WHILE Fits(now, spin, px, g + 1): g = g + 1: WEND
    FOR j = 0 TO 3: FOR i = 0 TO 3
            IF MID$(shape$(now, spin), j * 4 + i + 1, 1) = "#" THEN
                x = X0 + (px + i - 1) * SZ
                IF g + j > 0 THEN LINE (x + 2, Y0 + (g + j - 1) * SZ + 2)-(x + SZ - 3, Y0 + (g + j) * SZ - 3), 8, B ' where it will land
                IF py + j > 0 THEN Tile x, Y0 + (py + j - 1) * SZ, now
            END IF
    NEXT: NEXT
END SUB
