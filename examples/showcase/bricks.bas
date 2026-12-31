' Brick wall: bat, ball and a wall to knock down, in SCREEN 13 (320 x 200) with its 256
' colours set by PALETTE. Some bricks drop a letter: W = a wide bat, M = more balls,
' S = slow, L = another life. The computer plays until you move.
' Keys: mouse or Left, Right = the bat, Space or click = serve, Esc = quit.
DEFSNG A-Z
CONST BALLS = 12, BITS = 260, GIFTS = 8, PI = 3.14159265

SCREEN 13
_TITLE "Brick wall"
RANDOMIZE USING 8
DIM SHARED wall(19, 11) AS LONG, bx(BALLS), by(BALLS), bu(BALLS), bv(BALLS), live(BALLS) AS LONG, tx(BALLS, 7), ty(BALLS, 7)
DIM SHARED zx(BITS), zy(BITS), zu(BITS), zv(BITS), zc(BITS) AS LONG, zt(BITS) AS LONG, gx(GIFTS), gy(GIFTS), gk(GIFTS) AS LONG
DIM SHARED bat, wide, wideleft, speed, score AS LONG, best AS LONG, lives AS LONG, level AS LONG, auto AS LONG, left0 AS LONG, tick AS LONG, held AS LONG, nextbit AS LONG
' colours: 16-111 = eight rows of bricks in twelve shades each, 112-143 = the sky, 144-159 = metal
FOR i = 0 TO 7
    a = i / 8 * 2 * PI
    FOR j = 0 TO 11
        k = 0.25 + j * 0.068
        PALETTE 16 + i * 12 + j, Shade&(k * (0.55 + 0.5 * COS(a)), k * (0.5 + 0.5 * COS(a - 2.1)), k * (0.6 + 0.45 * COS(a + 2.1)))
    NEXT
NEXT
FOR i = 0 TO 31: PALETTE 112 + i, Shade&(0.02 + i * 0.007, 0.01 + i * 0.002, 0.10 + i * 0.011): NEXT
FOR i = 0 TO 15: PALETTE 144 + i, Shade&(0.2 + i * 0.053, 0.24 + i * 0.05, 0.32 + i * 0.045): NEXT
auto = -1
DO
    score = 0: lives = 3: level = 1: wide = 40: bat = 160
    NewWall: Serve
    DO
        _LIMIT 60: tick = tick + 1
        k$ = INKEY$
        IF k$ = CHR$(27) OR _EXIT THEN SYSTEM
        Steer k$
        FOR n = 1 TO BALLS: IF live(n) THEN Ball n
        NEXT
        Fall
        Picture
        _DISPLAY
        some = 0: FOR n = 1 TO BALLS: some = some + ABS(live(n)): NEXT
        IF some = 0 THEN
            lives = lives - 1: PLAY "MBO2T200L16GEC": wideleft = 0
            IF lives > 0 THEN Serve
        END IF
        IF left0 = 0 THEN level = level + 1: PLAY "MBO3T200L16CEG>C": NewWall: Serve
    LOOP UNTIL lives = 0
    IF score > best THEN best = score
    COLOR 15: LOCATE 14, 15: PRINT "GAME  OVER"
    FOR i = 1 TO 150: _LIMIT 60: _DISPLAY: k$ = INKEY$: IF k$ = CHR$(27) THEN SYSTEM
    NEXT
LOOP

FUNCTION Shade& (r, g, b) ' PALETTE wants 0 to 63 for each colour
    IF r > 1 THEN r = 1
    IF g > 1 THEN g = 1
    IF b > 1 THEN b = 1
    Shade& = INT(r * 63) + 256 * INT(g * 63) + 65536 * INT(b * 63)
END FUNCTION

SUB NewWall
    left0 = 0
    FOR y = 0 TO 11: FOR x = 0 TO 19
            v = 0
            IF y < 8 THEN
                SELECT CASE (level - 1) MOD 4
                    CASE 0: v = 1
                    CASE 1: v = -((x + y) MOD 4 < 3)
                    CASE 2: v = -(ABS(x - 9.5) + ABS(y - 3.5) * 1.6 < 9)
                    CASE 3: v = -(x MOD 5 <> 2)
                END SELECT
                IF v AND y = 7 AND x MOD 4 = 1 THEN v = 2 ' metal: two hits
            END IF
            wall(x, y) = v: IF v THEN left0 = left0 + 1
    NEXT: NEXT
    FOR i = 1 TO GIFTS: gk(i) = 0: NEXT
END SUB

SUB Serve
    FOR n = 2 TO BALLS: live(n) = 0: NEXT
    live(1) = -1: held = -1: speed = 2.3 + level * 0.2 - auto: bx(1) = bat: by(1) = 180
    FOR i = 0 TO 7: tx(1, i) = -9: NEXT
END SUB

' ---- the bat -----------------------------------------------------------------------------
SUB Steer (k$) STATIC
    WHILE _MOUSEINPUT
        m = _MOUSEX: IF ABS(m - was) > 1 AND was > 0 THEN auto = 0
        IF auto = 0 AND m > 0 THEN bat = m
        was = m: IF _MOUSEBUTTON(1) THEN click = -1
    WEND
    IF _KEYDOWN(19200) THEN bat = bat - 4.5: auto = 0
    IF _KEYDOWN(19712) THEN bat = bat + 4.5: auto = 0
    IF auto THEN ' goes for the lowest ball that comes down, and aims a little
        low = -1: goal = 160
        FOR n = 1 TO BALLS
            IF live(n) AND bv(n) > 0 AND by(n) > low THEN low = by(n): t = (182 - by(n)) / bv(n): goal = bx(n) + bu(n) * t
        NEXT
        WHILE goal < 4 OR goal > 316
            IF goal < 4 THEN goal = 8 - goal
            IF goal > 316 THEN goal = 632 - goal
        WEND
        goal = goal + SIN(tick * 0.013) * wide * 0.38
        IF low < 60 THEN goal = 160 + 60 * SIN(tick * 0.02)
        d = goal - bat: IF ABS(d) > 5 THEN d = 5 * SGN(d)
        bat = bat + d
    END IF
    IF wideleft > 0 THEN wideleft = wideleft - 1: goal2 = 64 ELSE goal2 = 40
    wide = wide + SGN(goal2 - wide)
    IF bat < wide / 2 + 3 THEN bat = wide / 2 + 3
    IF bat > 317 - wide / 2 THEN bat = 317 - wide / 2
    IF held THEN
        bx(1) = bat: by(1) = 180: wait0 = wait0 + 1
        IF k$ = " " OR click OR (auto AND wait0 > 30) THEN
            held = 0: wait0 = 0: a = RND * 0.8 - 0.4: bu(1) = speed * SIN(a): bv(1) = -speed * COS(a)
            IF auto THEN More ' a show needs more balls
        END IF
    END IF
    click = 0
END SUB

' ---- the balls: a step is cut into pieces, so that none jumps through a brick --------------
SUB Ball (n AS LONG)
    FOR i = 7 TO 1 STEP -1: tx(n, i) = tx(n, i - 1): ty(n, i) = ty(n, i - 1): NEXT
    tx(n, 0) = bx(n): ty(n, 0) = by(n)
    IF held THEN EXIT SUB
    FOR s = 1 TO 4
        bx(n) = bx(n) + bu(n) / 4: IF bx(n) < 4 OR bx(n) > 316 THEN bu(n) = -bu(n): bx(n) = bx(n) + bu(n) / 2: SOUND 300, 0.4
        IF Knock&(bx(n) + 2 * SGN(bu(n)), by(n)) THEN bu(n) = -bu(n): bx(n) = bx(n) + bu(n) / 4
        by(n) = by(n) + bv(n) / 4: IF by(n) < 16 THEN bv(n) = ABS(bv(n)): SOUND 300, 0.4
        IF Knock&(bx(n), by(n) + 2 * SGN(bv(n))) THEN bv(n) = -bv(n): by(n) = by(n) + bv(n) / 4
        IF bv(n) > 0 AND by(n) >= 181 AND by(n) < 187 AND ABS(bx(n) - bat) < wide / 2 + 2 THEN
            a = (bx(n) - bat) / (wide / 2 + 2) * 1.05 ' the place on the bat sets the way back
            bu(n) = speed * SIN(a): bv(n) = -speed * COS(a): by(n) = 181: SOUND 440, 0.5
        END IF
        IF by(n) > 204 THEN live(n) = 0: EXIT SUB
    NEXT
END SUB

' is there a brick at this place? then it is hit
FUNCTION Knock& (x, y)
    c& = INT(x / 16): r& = INT((y - 24) / 8)
    IF c& < 0 OR c& > 19 OR r& < 0 OR r& > 11 THEN EXIT FUNCTION
    IF wall(c&, r&) = 0 THEN EXIT FUNCTION
    Knock& = -1: wall(c&, r&) = wall(c&, r&) - 1
    IF wall(c&, r&) THEN SOUND 1400, 0.4: EXIT FUNCTION
    left0 = left0 - 1: score = score + 10 * (8 - r&): SOUND 520 + (8 - r&) * 60, 0.6
    IF speed < 4 THEN speed = speed + 0.006
    FOR i = 1 TO 16
        nextbit = nextbit MOD BITS + 1: a = RND * 6.28: v = RND * 1.6
        zx(nextbit) = c& * 16 + RND * 16: zy(nextbit) = 24 + r& * 8 + RND * 8: zu(nextbit) = v * COS(a): zv(nextbit) = v * SIN(a) - 0.6
        zc(nextbit) = 16 + (r& MOD 8) * 12: zt(nextbit) = 24 + RND * 20
    NEXT
    IF RND < 0.13 THEN
        FOR i = 1 TO GIFTS
            IF gk(i) = 0 THEN gk(i) = VAL(MID$("1122234", INT(RND * 7) + 1, 1)): gx(i) = c& * 16 + 8: gy(i) = 28 + r& * 8: EXIT FOR
        NEXT
    END IF
END FUNCTION

SUB Fall
    FOR i = 1 TO BITS
        IF zt(i) > 0 THEN zt(i) = zt(i) - 1: zx(i) = zx(i) + zu(i): zy(i) = zy(i) + zv(i): zv(i) = zv(i) + 0.06
    NEXT
    FOR i = 1 TO GIFTS
        IF gk(i) THEN
            gy(i) = gy(i) + 0.9
            IF gy(i) > 180 AND gy(i) < 190 AND ABS(gx(i) - bat) < wide / 2 + 6 THEN
                PLAY "MBO4T250L32CEG": score = score + 100
                SELECT CASE gk(i)
                    CASE 1: wideleft = 900
                    CASE 2: More
                    CASE 3: speed = 2.3
                    CASE 4: lives = lives + 1
                END SELECT
                gk(i) = 0
            ELSEIF gy(i) > 206 THEN
                gk(i) = 0
            END IF
        END IF
    NEXT
END SUB

SUB More ' every ball becomes three
    DIM n AS LONG, j AS LONG
    IF held THEN EXIT SUB
    FOR n = 1 TO 4
        IF live(n) THEN
            FOR j = 1 TO 2
                FOR k = 1 TO BALLS
                    IF live(k) = 0 THEN
                        a = 0.5 * (2 * j - 3): live(k) = -1: bx(k) = bx(n): by(k) = by(n)
                        bu(k) = bu(n) * COS(a) - bv(n) * SIN(a): bv(k) = bu(n) * SIN(a) + bv(n) * COS(a): IF ABS(bv(k)) < 0.7 THEN bv(k) = -1
                        FOR i = 0 TO 7: tx(k, i) = bx(n): ty(k, i) = by(n): NEXT
                        EXIT FOR
                    END IF
                NEXT
            NEXT
            EXIT FOR
        END IF
    NEXT
END SUB

' ---- the picture -------------------------------------------------------------------------
SUB Picture
    DIM c AS LONG, x AS LONG, y AS LONG, n AS LONG
    FOR y = 12 TO 199: LINE (0, y)-(319, y), 112 + (y - 12) \ 6: NEXT
    FOR n = 0 TO 69: x = (n * 97.3 + tick * (0.1 + (n MOD 3) * 0.12)) MOD 320: PSET (x, 14 + (n * 53.7) MOD 184), 146 + (n MOD 3) * 4: NEXT
    FOR y = 0 TO 11: FOR x = 0 TO 19
            IF wall(x, y) THEN
                c = 16 + (y MOD 8) * 12: IF wall(x, y) = 2 THEN c = 146
                a% = x * 16: b% = 24 + y * 8
                LINE (a% + 2, b% + 2)-(a% + 17, b% + 9), 112, BF ' a shadow on the sky
            END IF
    NEXT: NEXT
    FOR y = 0 TO 11: FOR x = 0 TO 19
            IF wall(x, y) THEN
                c = 16 + (y MOD 8) * 12: IF wall(x, y) = 2 THEN c = 146
                a% = x * 16: b% = 24 + y * 8
                shine = 2 * SIN(tick * 0.06 - x * 0.5 - y * 0.35): IF shine < 0 THEN shine = 0
                LINE (a%, b%)-(a% + 14, b% + 6), c + 5 + shine, BF
                LINE (a%, b%)-(a% + 14, b%), c + 11: LINE (a%, b%)-(a%, b% + 6), c + 9
                LINE (a% + 1, b% + 6)-(a% + 14, b% + 6), c + 1: LINE (a% + 14, b% + 1)-(a% + 14, b% + 6), c + 2
            END IF
    NEXT: NEXT
    FOR n = 1 TO BITS
        IF zt(n) > 0 THEN c = zc(n) + zt(n) \ 4: IF c > zc(n) + 11 THEN c = zc(n) + 11
        IF zt(n) > 0 THEN LINE (zx(n), zy(n))-(zx(n) + 1, zy(n) + 1), c, BF
    NEXT
    FOR n = 1 TO GIFTS
        IF gk(n) THEN
            c = 16 + (gk(n) * 24 MOD 96)
            LINE (gx(n) - 7, gy(n) - 5)-(gx(n) + 7, gy(n) + 5), c + 4, BF: LINE (gx(n) - 7, gy(n) - 5)-(gx(n) + 7, gy(n) + 5), c + 11, B
            Letter gx(n) - 2, gy(n) - 3, gk(n)
        END IF
    NEXT
    a = bat - wide / 2: b = bat + wide / 2
    LINE (a + 2, 187)-(b + 2, 191), 112, BF
    FOR y = 0 TO 5: c = 158 - ABS(y - 1) * 2.6: e = 0: IF y = 0 OR y = 5 THEN e = 1
        LINE (a + e, 184 + y)-(b - e, 184 + y), c
    NEXT
    LINE (a, 185)-(a + 6, 188), 23, BF: LINE (b - 6, 185)-(b, 188), 23, BF
    FOR n = 1 TO BALLS
        IF live(n) THEN
            FOR i = 7 TO 1 STEP -1: LINE (tx(n, i) - 1, ty(n, i) - 1)-(tx(n, i) + 1, ty(n, i) + 1), 143 - i * 2, BF: NEXT
            CIRCLE (bx(n), by(n)), 3, 156: PAINT (bx(n), by(n)), 158, 156: PSET (bx(n) - 1, by(n) - 1), 15
        END IF
    NEXT
    LINE (0, 0)-(319, 11), 0, BF: LINE (0, 11)-(319, 11), 152
    COLOR 14: LOCATE 1, 1: PRINT "SCORE"; score;
    t$ = "BEST" + STR$(best): COLOR 11: IF auto THEN t$ = "MOVE TO PLAY": IF (tick \ 30) MOD 2 THEN t$ = ""
    LOCATE 1, 21 - LEN(t$) \ 2: PRINT t$;
    COLOR 12: LOCATE 1, 32: PRINT "LIVES"; lives;
END SUB

' W, M, S and L in five dots by seven; the letters of PRINT would paint a black box
SUB Letter (x, y, k AS LONG)
    d$ = MID$("17171721212717172721211717171417161401171416161616161631", (k - 1) * 14 + 1, 14)
    FOR j = 0 TO 6
        v = VAL(MID$(d$, j * 2 + 1, 2))
        FOR i = 0 TO 4
            IF v AND 2 ^ (4 - i) THEN PSET (x + i, y + j), 15
        NEXT
    NEXT
END SUB
