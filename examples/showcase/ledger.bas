' Shop ledger: the program every small business had somebody write in 1991. Money in,
' money out, the balance after every line and a report, in the text screen. The entries
' are records of a TYPE in a RANDOM file, read and written with GET and PUT.
' Keys: arrows, PgUp, PgDn, Home, End = move, F2 = new entry, Enter = change, Del = delete,
' F3 = report, F5 = save, Esc = quit. Command line: the file (else ledger.dat).
DEFLNG A-Z
CONST MOST = 2000, HIGH = 13

TYPE Entry
    day AS STRING * 10
    what AS STRING * 23
    kind AS INTEGER ' 1 to 4 = money in, 5 to 10 = money out
    cents AS _INTEGER64
END TYPE

SCREEN 0: WIDTH 80, 25
_TITLE "Shop ledger"
_CONTROLCHR OFF
DIM SHARED book(MOST + 1) AS Entry, blank AS Entry, n, at, top, dirty, mine, failed, note$, file$, kind$(10), money(2) AS _INTEGER64
FOR i = 1 TO 10: READ kind$(i): NEXT
DATA Sales,Repairs,Lessons,Other in,Goods,Rent,Wages,Power,Phone,Other out
file$ = COMMAND$: IF file$ = "" THEN file$ = "ledger.dat"
note$ = "Welcome! F2 writes a new entry."
IF _FILEEXISTS(file$) THEN
    FromDisk
ELSE
    DO: READ d$, t$, k, a#: IF k = 0 THEN EXIT DO
        n = n + 1: book(n).day = "1991-" + d$: book(n).what = t$: book(n).kind = k: book(n).cents = CLNG(a# * 100)
    LOOP
END IF
DATA 01-02,Opening money,4,2500,01-03,Rent for January,6,480,01-07,40 boxes of diskettes,5,312,01-11,PC 386SX with monitor,1,1849
DATA 01-18,Paper and ribbons,1,64.5,01-25,Telephone,9,41.8,01-31,Wages for January,7,620,02-01,Rent for February,6,480
DATA 02-06,Hard disk 40 MB fitted,2,389,02-14,QBasic evening class,3,450,02-20,Mice and joysticks,5,275.4,02-28,Wages for February,7,620
DATA 03-01,Rent for March,6,480,03-05,Two PC 286 for a school,1,2198,03-12,Electricity,8,96.35,03-19,Monitor repaired,2,85
DATA 03-29,Wages for March,7,620,04-02,Rent for April,6,480,04-09,Sound cards,5,540,04-16,Modem 2400 and cable,1,159.9
DATA 04-23,QBasic evening class,3,525,04-30,Wages for April,7,620,05-02,Rent for May,6,480,05-08,PC 486 with VGA,1,3290
DATA 05-15,Memory chips,5,820,05-22,Virus removed,2,45,05-31,Wages for May,7,680,06-03,Rent for June,6,480
DATA 06-10,Bookkeeping program,4,750,06-17,Games and diskettes,1,318.6,06-24,Telephone,9,52.15,"","",0,0
at = n: Follow
DO
    _LIMIT 60
    k$ = INKEY$
    IF k$ <> "" THEN note$ = ""
    SELECT CASE k$
        CASE CHR$(0) + "H": at = at - 1
        CASE CHR$(0) + "P": at = at + 1
        CASE CHR$(0) + "I": at = at - HIGH
        CASE CHR$(0) + "Q": at = at + HIGH
        CASE CHR$(0) + "G": at = 1
        CASE CHR$(0) + "O": at = n
        CASE CHR$(0) + "<": IF n < MOST THEN Form 0 ELSE note$ = "The book is full."
        CASE CHR$(13): IF n THEN Form at
        CASE CHR$(0) + "S"
            IF n THEN
                IF Sure("Delete this entry?") THEN
                    FOR i = at TO n: book(i) = book(i + 1): NEXT
                    n = n - 1: dirty = -1: note$ = "Deleted."
                END IF
            END IF
        CASE CHR$(0) + "=": Report
        CASE CHR$(0) + "?": ToDisk
    END SELECT
    Follow
    Page
    LOCATE , , 0: _DISPLAY
    IF k$ = CHR$(27) OR _EXIT THEN
        IF dirty = 0 THEN SYSTEM
        IF Sure("Quit without saving?") THEN SYSTEM
    END IF
LOOP

oops:
failed = -1
RESUME NEXT

SUB Say (r, c, t$, fg, bg)
    COLOR fg, bg: LOCATE r, c: PRINT t$;
END SUB

FUNCTION Cash$ (v AS _INTEGER64) ' 1234567 cents = 12,345.67
    t$ = LTRIM$(STR$(ABS(v))): IF LEN(t$) < 3 THEN t$ = RIGHT$("00" + t$, 3)
    a$ = LEFT$(t$, LEN(t$) - 2): i = LEN(a$) - 2
    WHILE i > 1: a$ = LEFT$(a$, i - 1) + "," + MID$(a$, i): i = i - 3: WEND
    a$ = a$ + "." + RIGHT$(t$, 2): IF v < 0 THEN a$ = "-" + a$
    Cash$ = a$
END FUNCTION

FUNCTION Rside$ (t$, w): Rside$ = RIGHT$(SPACE$(w) + t$, w): END FUNCTION
FUNCTION Lside$ (t$, w): Lside$ = LEFT$(t$ + SPACE$(w), w): END FUNCTION

SUB Follow
    IF at > n THEN at = n
    IF at < 1 THEN at = 1
    IF at < top THEN top = at
    IF at > top + HIGH - 1 THEN top = at - HIGH + 1
    IF top < 1 THEN top = 1
END SUB

' ---- the page ----------------------------------------------------------------------------
' a line across the table: the ends, the crossings and what is between them
SUB Rule (r, a, x, b, z)
    t$ = STRING$(80, z): MID$(t$, 1, 1) = CHR$(a): MID$(t$, 80, 1) = CHR$(b)
    FOR i = 1 TO 5: MID$(t$, VAL(MID$("1338495969", i * 2 - 1, 2)), 1) = CHR$(x): NEXT
    Say r, 1, t$, 11, 1
END SUB

SUB Page
    DIM sum AS _INTEGER64
    Say 1, 1, Lside$("  SHOP LEDGER", 58) + Rside$(DATE$ + "  " + TIME$ + "  ", 22), 0, 3
    Rule 2, 201, 209, 187, 205
    COLOR 15, 1: LOCATE 3, 1: PRINT "  Date        Description              Kind             In       Out    Balance ";
    FOR i = 1 TO 5: Say 3, VAL(MID$("1338495969", i * 2 - 1, 2)), CHR$(179), 11, 1: NEXT
    Say 3, 1, CHR$(186), 11, 1: Say 3, 80, CHR$(186), 11, 1
    Rule 4, 199, 197, 182, 196
    money(1) = 0: money(2) = 0
    FOR i = 1 TO n
        IF book(i).kind < 5 THEN sum = sum + book(i).cents: money(1) = money(1) + book(i).cents ELSE sum = sum - book(i).cents: money(2) = money(2) + book(i).cents
        IF i >= top AND i < top + HIGH THEN Row 5 + i - top, i, sum
    NEXT
    FOR i = n - top + 1 TO HIGH - 1: IF i >= 0 THEN Row 5 + i, 0, 0
    NEXT
    Rule 18, 199, 193, 182, 196
    Say 19, 1, CHR$(186) + SPACE$(78) + CHR$(186), 11, 1: Say 20, 1, CHR$(186) + SPACE$(78) + CHR$(186), 11, 1: Say 21, 1, CHR$(186) + SPACE$(78) + CHR$(186), 11, 1
    Meter 19, "Money in ", money(1), 10: Meter 20, "Money out", money(2), 12
    Say 21, 3, "BALANCE", 15, 1: c = 10: IF money(1) < money(2) THEN c = 12
    Say 21, 65, Room$(money(1) - money(2), 14), c, 1
    Say 21, 13, LTRIM$(STR$(n)) + " entries in " + RIGHT$(file$, 30), 7, 1
    Rule 22, 200, 205, 188, 205
    Say 23, 1, Lside$("  " + note$, 80), 14, 0
    Say 24, 1, SPACE$(80), 7, 0
    Say 25, 1, SPACE$(80), 0, 7
    t$ = "F2 New    Enter Change    Del Delete    F3 Report    F5 Save    Esc Quit"
    Say 25, 4, t$, 0, 7
    FOR i = 1 TO 6: j = VAL(MID$("011127415465", i * 2 - 1, 2)): Say 25, 3 + j, MID$(t$, j, INSTR(j, t$, " ") - j), 4, 7: NEXT
END SUB

SUB Row (r, i, sum AS _INTEGER64)
    f = 7: b = 1: IF i = at AND n > 0 THEN f = 0: b = 3
    a$ = SPACE$(11): t$ = SPACE$(24): k$ = SPACE$(10): p$ = SPACE$(9): q$ = p$: z$ = SPACE$(10)
    IF i THEN
        a$ = " " + book(i).day: t$ = " " + book(i).what: k$ = Lside$(" " + kind$(book(i).kind), 10): z$ = Room$(sum, 10)
        IF book(i).kind < 5 THEN p$ = Room$(book(i).cents, 9) ELSE q$ = Room$(book(i).cents, 9)
    END IF
    v$ = CHR$(179): g = f: e = f: h = f: IF b = 1 THEN g = 10: e = 12: h = 15
    Say r, 1, CHR$(186), 11, 1: Say r, 2, a$ + v$ + t$ + v$ + k$ + v$, f, b: Say r, 50, p$, g, b: Say r, 59, v$, f, b
    Say r, 60, q$, e, b: Say r, 69, v$, f, b: IF sum < 0 THEN h = 12: IF b = 3 THEN h = 4
    Say r, 70, z$, h, b: Say r, 80, CHR$(186), 11, 1
END SUB

FUNCTION Room$ (v AS _INTEGER64, w) ' an amount that does not fit is not cut: it shows stars
    t$ = Cash$(v): IF LEN(t$) > w THEN t$ = STRING$(w, "*")
    Room$ = Rside$(t$, w)
END FUNCTION

SUB Meter (r, t$, v AS _INTEGER64, c)
    DIM big AS _INTEGER64
    big = money(1): IF money(2) > big THEN big = money(2)
    IF big = 0 THEN big = 1
    w = v * 50 \ big
    Say r, 3, t$, 15, 1: Say r, 13, STRING$(w, 219) + STRING$(50 - w, 176), c, 1: Say r, 65, Room$(v, 14), c, 1
END SUB

' ---- the boxes ---------------------------------------------------------------------------
' a frame with a shadow: the letters under the shadow stay, only darker
SUB Panel (r, c, h, w, t$)
    FOR i = 1 TO h
        FOR j = 0 TO 1
            IF c + w + j <= 80 THEN Say r + i, c + w + j, CHR$(SCREEN(r + i, c + w + j)), 8, 0
        NEXT
    NEXT
    FOR j = 2 TO w - 1: Say r + h, c + j, CHR$(SCREEN(r + h, c + j)), 8, 0: NEXT
    Say r, c, CHR$(213) + STRING$(w - 2, 205) + CHR$(184), 0, 7
    FOR i = 1 TO h - 2: Say r + i, c, CHR$(179) + SPACE$(w - 2) + CHR$(179), 0, 7: NEXT
    Say r + h - 1, c, CHR$(212) + STRING$(w - 2, 205) + CHR$(190), 0, 7
    Say r, c + (w - LEN(t$) - 2) \ 2, " " + t$ + " ", 4, 7
END SUB

FUNCTION WaitKey$
    DO: _LIMIT 60: _DISPLAY: k$ = INKEY$: LOOP WHILE k$ = "" AND _EXIT = 0
    IF k$ = "" THEN k$ = CHR$(27)
    WaitKey$ = k$
END FUNCTION

FUNCTION Sure (t$)
    Page: Panel 9, 20, 6, 42, "Please confirm"
    Say 11, 24, t$, 0, 7: Say 12, 24, "< Y = Yes >   < N = No >", 1, 7
    Sure = UCASE$(WaitKey$) = "Y"
END FUNCTION

' the form for entry i; 0 = a new one
SUB Form (i)
    DIM f$(4), a AS _INTEGER64
    k = 1: f$(1) = MID$(DATE$, 7) + "-" + LEFT$(DATE$, 5): t$ = "New entry"
    IF i THEN t$ = "Change entry": f$(1) = book(i).day: f$(2) = RTRIM$(book(i).what): k = book(i).kind: f$(4) = LTRIM$(STR$(book(i).cents \ 100)) + "." + RIGHT$("0" + LTRIM$(STR$(book(i).cents MOD 100)), 2)
    p = 1: IF i = 0 THEN p = 2
    DO
        Page: Panel 6, 16, 13, 50, t$
        f$(3) = CHR$(17) + " " + Lside$(kind$(k), 10) + CHR$(16): IF k < 5 THEN f$(3) = f$(3) + "  money in" ELSE f$(3) = f$(3) + "  money out"
        FOR j = 1 TO 4
            Say 6 + j * 2, 19, MID$("Date        Description Kind        Amount      ", j * 12 - 11, 12), 0, 7
            c = 7: b = 1: IF j = p THEN c = 15: b = 3
            Say 6 + j * 2, 32, " " + Lside$(f$(j), 29), c, b
        NEXT
        Say 16, 19, Lside$(e$, 44), 4, 7
        Say 17, 19, "Enter = next    Esc = leave it", 1, 7
        IF p <> 3 THEN LOCATE 6 + p * 2, 33 + LEN(f$(p)), 1 ELSE LOCATE , , 0
        k$ = WaitKey$: e$ = ""
        IF k$ = CHR$(27) THEN note$ = "Nothing changed.": EXIT SUB
        IF k$ = CHR$(0) + "H" AND p > 1 THEN p = p - 1
        IF (k$ = CHR$(0) + "P" OR k$ = CHR$(9)) AND p < 4 THEN p = p + 1
        IF p = 3 THEN
            IF k$ = CHR$(0) + "K" THEN k = (k + 8) MOD 10 + 1
            IF k$ = CHR$(0) + "M" OR k$ = " " THEN k = k MOD 10 + 1
        ELSEIF k$ = CHR$(8) THEN
            IF LEN(f$(p)) THEN f$(p) = LEFT$(f$(p), LEN(f$(p)) - 1)
        ELSEIF LEN(k$) = 1 AND k$ >= " " THEN
            ok = LEN(f$(p)) < VAL(MID$("10230008", p * 2 - 1, 2))
            IF p = 1 THEN ok = ok AND INSTR("0123456789-", k$) > 0
            IF p = 4 THEN ok = ok AND INSTR("0123456789.", k$) > 0
            IF ok THEN f$(p) = f$(p) + k$
        END IF
        IF k$ = CHR$(13) THEN
            IF p < 4 THEN
                p = p + 1
            ELSE
                a = CentsOf(f$(4))
                IF RightDay(f$(1)) = 0 THEN
                    e$ = "The date must be like 1991-06-30.": p = 1
                ELSEIF LTRIM$(f$(2)) = "" THEN
                    e$ = "What was it for?": p = 2
                ELSEIF a < 1 OR a > 9999999 THEN
                    e$ = "The amount: 0.01 to 99999.99": p = 4
                ELSE
                    EXIT DO
                END IF
            END IF
        END IF
    LOOP
    IF i THEN ' out of the book, and in again at its place by date
        FOR j = i TO n: book(j) = book(j + 1): NEXT: n = n - 1
    END IF
    j = n
    WHILE j > 0
        IF book(j).day <= f$(1) THEN EXIT WHILE
        book(j + 1) = book(j): j = j - 1
    WEND
    j = j + 1: n = n + 1: book(j).day = f$(1): book(j).what = f$(2): book(j).kind = k: book(j).cents = a
    at = j: dirty = -1: note$ = "Written. F5 saves the book."
    Follow
END SUB

FUNCTION CentsOf&& (t$) ' without fractions of a number, so no cent gets lost; -1 = wrong
    p = INSTR(t$, "."): a$ = t$: b$ = "00"
    IF p THEN a$ = LEFT$(t$, p - 1): b$ = MID$(t$, p + 1)
    IF INSTR(b$, ".") OR LEN(b$) > 2 OR t$ = "" THEN CentsOf&& = -1: EXIT FUNCTION
    CentsOf&& = VAL(a$) * 100 + VAL(LEFT$(b$ + "00", 2))
END FUNCTION

FUNCTION RightDay (t$)
    IF LEN(t$) <> 10 OR MID$(t$, 5, 1) <> "-" OR MID$(t$, 8, 1) <> "-" THEN EXIT FUNCTION
    y = VAL(LEFT$(t$, 4)): m = VAL(MID$(t$, 6, 2)): d = VAL(MID$(t$, 9, 2))
    IF INSTR(LEFT$(t$, 4) + MID$(t$, 6, 2) + MID$(t$, 9, 2), "-") OR y < 1900 OR m < 1 OR m > 12 THEN EXIT FUNCTION
    last = VAL(MID$("312831303130313130313031", m * 2 - 1, 2))
    IF m = 2 AND (y MOD 4 = 0 AND y MOD 100 <> 0 OR y MOD 400 = 0) THEN last = 29
    RightDay = d >= 1 AND d <= last
END FUNCTION

' ---- the report --------------------------------------------------------------------------
SUB Report
    DIM sums(12, 1) AS _INTEGER64, parts(10) AS _INTEGER64, big AS _INTEGER64, top0 AS _INTEGER64
    y$ = "": IF n THEN y$ = LEFT$(book(at).day, 4)
    FOR i = 1 TO n
        IF LEFT$(book(i).day, 4) = y$ THEN
            m = VAL(MID$(book(i).day, 6, 2)): k = book(i).kind: s = -(k > 4)
            sums(m, s) = sums(m, s) + book(i).cents: parts(k) = parts(k) + book(i).cents
            IF sums(m, s) > big THEN big = sums(m, s)
            IF parts(k) > top0 THEN top0 = parts(k)
        END IF
    NEXT
    IF big = 0 THEN big = 1: top0 = 1
    COLOR 7, 1: CLS
    Say 1, 1, Lside$("  REPORT FOR " + y$, 80), 0, 3
    Say 3, 4, "Every month:", 15, 1: Say 3, 18, CHR$(219) + " money in", 10, 1: Say 3, 31, CHR$(219) + " money out", 12, 1
    FOR i = 0 TO 4
        Say 4 + i * 2, 2, Rside$(LTRIM$(STR$(big * (4 - i) \ 400)), 6) + " " + CHR$(197) + STRING$(70, 250), 8, 1
        IF i < 4 THEN Say 5 + i * 2, 9, CHR$(179), 8, 1
    NEXT
    Say 13, 9, CHR$(192) + STRING$(70, 196), 7, 1
    FOR grow = 1 TO 18 ' the columns grow, half a letter at a time
        FOR m = 1 TO 12: FOR s = 0 TO 1
                h = sums(m, s) * 18 \ big: IF h = 0 AND sums(m, s) > 0 THEN h = 1
                IF h > grow THEN h = grow
                x = 4 + m * 6 + s * 2: c = 10 + s * 2
                FOR j = 1 TO h \ 2: Say 13 - j, x, STRING$(2, 219), c, 1: NEXT
                IF h MOD 2 THEN Say 12 - h \ 2, x, STRING$(2, 220), c, 1
        NEXT: NEXT
        _LIMIT 40: _DISPLAY
    NEXT
    FOR m = 1 TO 12: Say 14, 4 + m * 6, MID$("Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec ", m * 4 - 3, 3), 15, 1: NEXT
    Say 16, 4, "Where it comes from", 15, 1: Say 16, 42, "Where it goes", 15, 1
    FOR k = 1 TO 10
        r = 16 + k: x = 4: c = 10: IF k > 4 THEN r = 12 + k: x = 42: c = 12
        w = parts(k) * 13 \ top0
        Say r, x, Lside$(kind$(k), 10), 7, 1: Say r, x + 10, STRING$(w, 219) + STRING$(13 - w, 176), c, 1: Say r, x + 23, Room$(parts(k), 11), 15, 1
    NEXT
    Say 25, 1, SPACE$(80), 0, 7: Say 25, 4, "Any key = back to the book", 0, 7
    LOCATE , , 0
    k$ = WaitKey$
END SUB

' ---- the file: record 1 holds the number of entries ----------------------------------------
SUB ToDisk
    IF mine = 0 AND _FILEEXISTS(file$) THEN IF Sure("Replace the file that is there?") = 0 THEN EXIT SUB
    failed = 0: ON ERROR GOTO oops
    OPEN file$ FOR RANDOM AS #1 LEN = LEN(blank)
    IF failed = 0 THEN
        blank.day = "LEDGER 1": blank.what = "": blank.kind = 0: blank.cents = n: PUT #1, 1, blank
        FOR i = 1 TO n: PUT #1, i + 1, book(i): NEXT
        CLOSE #1
    END IF
    ON ERROR GOTO 0
    IF failed THEN note$ = "The file cannot be written." ELSE dirty = 0: mine = -1: note$ = "Saved in " + file$ + "."
END SUB

SUB FromDisk
    failed = 0: ON ERROR GOTO oops
    OPEN file$ FOR RANDOM ACCESS READ AS #1 LEN = LEN(blank)
    IF failed = 0 THEN
        GET #1, 1, blank
        IF RTRIM$(blank.day) <> "LEDGER 1" OR blank.cents < 0 OR blank.cents > MOST OR LOF(1) < (blank.cents + 1) * LEN(blank) THEN
            failed = -1
        ELSE
            n = blank.cents
            FOR i = 1 TO n
                GET #1, i + 1, book(i)
                IF book(i).kind < 1 OR book(i).kind > 10 THEN failed = -1: n = 0: EXIT FOR
            NEXT
        END IF
        CLOSE #1
    END IF
    ON ERROR GOTO 0
    ' a file of another kind stays as it is: this book gets a name of its own
    IF failed THEN note$ = file$ + " is not a ledger. A new book was opened.": file$ = "ledger-new.dat" ELSE mine = -1: note$ = "Opened " + file$ + "."
END SUB
