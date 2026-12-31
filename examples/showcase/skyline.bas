' Skyline duel: two gorillas on the roofs of a city throw bananas at each other, and
' the wind joins in. SCREEN 9 as in 1991: 640 x 350, sixteen colours, page flipping with
' PCOPY, music with PLAY. The computer plays both sides until a key is pressed.
' Keys: digits and Enter = angle and speed, any key = you play the left side, Esc = quit.
DEFSNG A-Z
CONST PI = 3.14159265, G = 9.8, STEPT = 0.06

SCREEN 9, , 1, 0
_TITLE "Skyline duel"
RANDOMIZE USING 11
DIM SHARED roof(20) AS LONG, left0(20) AS LONG, towers AS LONG, gx(1), gy(1), score(1) AS LONG, wind, alone, turn AS LONG, away AS LONG, tick AS LONG
DIM SHARED errx(1), errv(1), sunshock AS LONG, arms(1) AS LONG
alone = -1
NewCity
DO
    IF turn = 0 AND alone = 0 THEN
        a = Number("Angle", 3): IF away = 0 THEN v = Number("Speed", 24)
    ELSE
        Aim a, v
    END IF
    IF away = 0 THEN
        hit = Throw(a, v)
        IF hit >= 0 AND away = 0 THEN
            score(1 - hit) = score(1 - hit) + 1
            Cheer 1 - hit
            IF away = 0 THEN turn = hit: NewCity
        ELSE
            turn = 1 - turn
        END IF
    END IF
LOOP UNTIL away
SYSTEM

' ---- time and keys -----------------------------------------------------------------------
' shows page 1 and waits for the next picture; page 2 keeps the city without gorillas
SUB Flip
    PCOPY 1, 0: _DISPLAY: _LIMIT 60: tick = tick + 1
    IF _EXIT THEN away = -1
END SUB

SUB Hands
    k$ = INKEY$
    IF k$ = CHR$(27) THEN away = -1
    IF k$ <> "" AND alone THEN alone = 0
END SUB

SUB Rest (n)
    FOR i = 1 TO n
        IF away THEN EXIT SUB
        Hands: Scene: Flip
    NEXT
END SUB

FUNCTION Number (t$, c)
    a$ = ""
    DO
        Scene: COLOR 15: LOCATE 3, c: PRINT t$; "? "; a$; CHR$(219 * ((tick \ 20) MOD 2) + 32 * (1 - (tick \ 20) MOD 2));
        Flip
        k$ = INKEY$
        IF k$ = CHR$(27) THEN away = -1
        IF k$ >= "0" AND k$ <= "9" AND LEN(a$) < 3 THEN a$ = a$ + k$
        IF k$ = CHR$(8) AND LEN(a$) THEN a$ = LEFT$(a$, LEN(a$) - 1)
        IF k$ = CHR$(13) AND LEN(a$) THEN EXIT DO
    LOOP UNTIL away
    Number = VAL(a$)
END FUNCTION

' ---- the city ----------------------------------------------------------------------------
SUB NewCity
    SCREEN , , 2, 0: CLS
    FOR i = 1 TO 90: PSET (RND * 640, RND * 230), 7 + 8 * INT(RND * 2): NEXT
    x = 0: towers = 0: h = 90 + RND * 80: slope = INT(RND * 4)
    DO
        w = 48 + INT(RND * 6) * 8: IF x + w > 600 THEN w = 640 - x
        SELECT CASE slope
            CASE 0: h = h + 12
            CASE 1: h = h - 12
            CASE 2: IF x < 320 THEN h = h + 22 ELSE h = h - 22
            CASE 3: IF x < 320 THEN h = h - 18 ELSE h = h + 18
        END SELECT
        IF h < 50 THEN h = 50
        IF h > 200 THEN h = 200
        t = INT(h + RND * 60 - 20): c = VAL(MID$("010304", INT(RND * 3) * 2 + 1, 2)): roof(towers) = 349 - t: left0(towers) = x
        LINE (x, 349 - t)-(x + w - 3, 349), c, BF: LINE (x, 349 - t)-(x + w - 3, 349), 8, B
        FOR wx = x + 6 TO x + w - 11 STEP 10
            FOR wy = 349 - t + 7 TO 342 STEP 14
                c = 14: IF RND < 0.35 THEN c = 8
                LINE (wx, wy)-(wx + 4, wy + 7), c, BF
            NEXT
        NEXT
        towers = towers + 1: x = x + w
    LOOP UNTIL x >= 640
    left0(towers) = 640
    FOR i = 0 TO 1
        k = 1 + INT(RND * 2): IF i THEN k = towers - 1 - k
        gx(i) = (left0(k) + left0(k + 1) - 3) / 2: gy(i) = roof(k) - 28: errx(i) = 0: errv(i) = 0
    NEXT
    wind = INT(RND * 15 - 7)
    SCREEN , , 1, 0
END SUB

SUB Scene
    PCOPY 2, 1
    Sun
    FOR i = 0 TO 1: Gorilla gx(i), gy(i), arms(i): NEXT
    COLOR 15: LOCATE 1, 3: PRINT "Player 1";
    t$ = "Player 2": IF alone THEN t$ = "Computer"
    LOCATE 1, 79 - LEN(t$): PRINT t$;
    t$ = LTRIM$(STR$(score(0))) + " > Score < " + LTRIM$(STR$(score(1))): LOCATE 24, 41 - LEN(t$) \ 2: PRINT t$;
    IF alone THEN COLOR 7: LOCATE 25, 29: PRINT "Press any key to play";
    IF wind <> 0 THEN ' the arrow of the wind
        x = 320 + wind * 9: s = SGN(wind)
        LINE (320, 342 - 330)-(x, 12), 12: LINE (x, 12)-(x - 5 * s, 8), 12: LINE (x, 12)-(x - 5 * s, 16), 12
    END IF
END SUB

SUB Sun
    CIRCLE (320, 48), 17, 14: PAINT (320, 48), 14
    FOR i = 0 TO 15
        a = i * PI / 8: r = 25 + 5 * (i MOD 2): LINE (320 + 20 * COS(a), 48 + 15 * SIN(a))-(320 + r * COS(a), 48 + r * 0.75 * SIN(a)), 14
    NEXT
    CIRCLE (314, 44), 1, 0: CIRCLE (326, 44), 1, 0
    IF sunshock > 0 THEN
        CIRCLE (320, 53), 4, 0: PAINT (320, 53), 0
    ELSE
        CIRCLE (320, 48), 10, 0, PI * 1.15, PI * 1.85
    END IF
END SUB

' pose 0: arms down, 1: left arm up, 2: right arm up, 3: both
SUB Gorilla (x, y, pose AS LONG)
    c = 6
    LINE (x - 5, y - 8)-(x + 5, y), c, BF: LINE (x - 6, y - 6)-(x + 6, y - 3), c, BF ' head
    LINE (x - 4, y - 5)-(x + 4, y - 5), 0: PSET (x - 2, y - 4), 15: PSET (x + 2, y - 4), 15: LINE (x - 2, y - 1)-(x + 2, y - 1), 0
    LINE (x - 9, y + 1)-(x + 9, y + 9), c, BF: LINE (x - 7, y + 10)-(x + 7, y + 16), c, BF ' chest and belly
    LINE (x, y + 2)-(x, y + 7), 0: LINE (x - 6, y + 7)-(x + 6, y + 7), 0
    FOR i = 0 TO 4 ' legs, bent outwards
        CIRCLE (x + 6 - i, y + 22), 10, c, PI * 1.6, PI * 0.45: CIRCLE (x - 6 + i, y + 22), 10, c, PI * 0.55, PI * 1.4
    NEXT
    LINE (x - 7, y + 16)-(x - 2, y + 22), c, BF: LINE (x + 2, y + 16)-(x + 7, y + 22), c, BF
    LINE (x - 11, y + 25)-(x - 4, y + 27), c, BF: LINE (x + 4, y + 25)-(x + 11, y + 27), c, BF
    FOR s = -1 TO 1 STEP 2 ' arms
        up = 0: IF s < 0 AND (pose AND 1) THEN up = -1
        IF s > 0 AND (pose AND 2) THEN up = -1
        FOR i = 0 TO 4
            IF up THEN
                LINE (x + s * (8 + i), y + 5)-(x + s * (14 + i), y - 4), c: LINE -(x + s * (11 + i), y - 14), c
            ELSE
                LINE (x + s * (8 + i), y + 2)-(x + s * (13 + i), y + 8), c: LINE -(x + s * (10 + i), y + 17), c
            END IF
        NEXT
    NEXT
END SUB

' ---- the throw: -1 = nobody hit, else the number of the gorilla that was hit --------------
FUNCTION Throw (angle, speed)
    Throw = -1
    s = 1: IF turn THEN s = -1
    arms(turn) = 1 + turn: Rest 14
    PLAY "MBO3T200L64EFGAB"
    x0 = gx(turn) + s * -12: y0 = gy(turn) - 22: vx = COS(angle * PI / 180) * speed * s: vy = SIN(angle * PI / 180) * speed
    t = 0
    DO
        t = t + STEPT * 1.4
        IF t > 0.5 THEN arms(turn) = 0
        x = x0 + vx * t + 0.5 * wind / 5 * t * t: y = y0 - (vy * t - 0.5 * G * t * t) * 0.73
        IF x < 0 OR x > 639 OR y > 349 THEN EXIT DO
        Hands: IF away THEN EXIT FUNCTION
        IF ABS(x - 320) < 20 AND ABS(y - 48) < 16 THEN sunshock = 60
        sunshock = sunshock - 1
        Scene
        FOR i = 0 TO 1
            IF ABS(x - gx(i)) < 15 AND y > gy(i) - 10 AND y < gy(i) + 28 AND (i <> turn OR t > 1) THEN
                Boom gx(i), gy(i) + 10, 34, 0: Throw = i: arms(0) = 0: arms(1) = 0: EXIT FUNCTION
            END IF
        NEXT
        SCREEN , , 2, 0: c = 0: IF y >= 0 THEN c = POINT(x, y)
        SCREEN , , 1, 0
        IF y > 0 THEN
            FOR i = 0 TO towers - 1
                IF x >= left0(i) AND x < left0(i + 1) - 2 AND y >= roof(i) AND c <> 0 THEN Boom x, y, 13, -1: EXIT DO
            NEXT
        END IF
        Banana x, y, tick * 0.35
        IF y < 0 THEN LINE (x - 3, 4)-(x, 0), 14: LINE -(x + 3, 4), 14
        Flip
    LOOP
    arms(turn) = 0
    errx(turn) = x - gx(1 - turn)
    Rest 20
END FUNCTION

SUB Banana (x, y, a)
    FOR i = -4 TO 4
        b = a + i * 0.28: px = x + 6 * COS(b) - 3 * COS(a): py = y + 5 * SIN(b) - 2.5 * SIN(a)
        LINE (px, py)-(px + 1, py + 1), 14, BF
    NEXT
END SUB

' an explosion; a wall keeps the hole
SUB Boom (x, y, r, keep)
    PLAY "MBO0T220L32EFGEFDC"
    FOR i = 1 TO r + 12
        IF away THEN EXIT SUB
        Hands: Scene
        q = i: IF q > r THEN q = r
        FOR j = q TO 1 STEP -1
            CIRCLE (x, y), j, VAL(MID$("0412141504", ((j + i) \ 3 MOD 5) * 2 + 1, 2)): CIRCLE (x + 1, y), j, VAL(MID$("0412141504", ((j + i) \ 3 MOD 5) * 2 + 1, 2))
        NEXT
        Flip
    NEXT
    IF keep THEN
        SCREEN , , 2, 0
        FOR j = 0 TO r: CIRCLE (x, y), j, 0: CIRCLE (x + 1, y), j, 0: NEXT
        SCREEN , , 1, 0
    ELSE
        gx(0) = gx(0) - 2000 * (ABS(x - gx(0)) < 2) * -1: gx(1) = gx(1) + 2000 * (ABS(x - gx(1)) < 2) * -1
    END IF
END SUB

SUB Cheer (who)
    PLAY "MBO2T120L16EFGL8EL16DEL4C"
    FOR i = 1 TO 8
        arms(who) = 1 + i MOD 2: Rest 14
    NEXT
    arms(who) = 0
END SUB

' the computer: a first guess from the distance, then better with every miss
SUB Aim (a, v)
    d = ABS(gx(1 - turn) - gx(turn)): s = 1: IF turn THEN s = -1
    a = 48 + INT(RND * 14)
    IF errv(turn) = 0 THEN
        v = SQR(d * G / SIN(2 * a * PI / 180)) * (0.90 + RND * 0.22)
        errv(turn) = 1
    ELSE
        ' tries speeds in the head, with the real wind, and is still a little unsure
        best = 1E9
        FOR w = 30 TO 130
            t = 2 * w * SIN(a * PI / 180) / G: h = gy(1 - turn) - gy(turn): t = t + h / (w * SIN(a * PI / 180) * 0.73 + 1)
            x = gx(turn) + s * w * COS(a * PI / 180) * t + 0.5 * wind / 5 * t * t
            IF ABS(x - gx(1 - turn)) < best THEN best = ABS(x - gx(1 - turn)): v = w
        NEXT
        v = v + RND * 5 - 2.5
    END IF
    v = INT(v)
    IF turn = 0 THEN c = 3 ELSE c = 67
    FOR i = 1 TO 40
        IF away THEN EXIT SUB
        Hands: Scene: COLOR 15: LOCATE 3, c: PRINT "Angle:"; a;
        IF i > 20 THEN LOCATE 4, c: PRINT "Speed:"; v;
        Flip
    NEXT
END SUB
