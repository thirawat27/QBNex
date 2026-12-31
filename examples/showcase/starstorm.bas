' Star storm: a space shooter in the "bullet storm" style. Every sprite is painted
' by the program itself; a boss with three moods fires up to 1,500 shots at once.
' It plays by itself until a key is pressed.
' Keys: arrows = fly, Space = bomb, Esc = quit.
DEFSNG A-Z
CONST SW = 1600, SH = 900, PI = 3.14159265
CONST MAXB = 1500, MAXP = 900, MAXS = 160

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex star storm"
RANDOMIZE USING 7
DIM SHARED qx(12), qy(12), hx(12), hy(12)
DIM SHARED bx(MAXB), by(MAXB), bu(MAXB), bv(MAXB), bk(MAXB) AS LONG, bullets AS LONG
DIM SHARED sx(MAXS), sy(MAXS), su(MAXS), sv(MAXS), shots AS LONG
DIM SHARED ex(MAXP), ey(MAXP), eu(MAXP), ev(MAXP), life(MAXP), full(MAXP), ek(MAXP) AS LONG, sparks AS LONG
DIM SHARED orb&(6), glow&(6), spark&(6), ship&, boss&, space&, grid(63, 63)
DIM SHARED px, py, bossx, bossy, tick AS LONG, score AS _INTEGER64, health, graze AS LONG, bombs AS LONG, shake, auto AS LONG, flash
DIM starx(300), stary(300), starz(300)

FOR y = 0 TO 63: FOR x = 0 TO 63: grid(x, y) = RND: NEXT: NEXT
Paintall
big& = Letters&(44): mid& = Letters&(24): small& = Letters&(17)
FOR i = 0 TO 300: starx(i) = RND * SW: stary(i) = RND * SH: starz(i) = 0.3 + RND * RND * 3: NEXT
px = SW / 2: py = 760: bossx = SW / 2: bossy = 215: health = 1: bombs = 3: auto = -1
_DEST 0
DO
    _LIMIT 60
    tick = tick + 1
    Fly
    Attack
    Move

    ' space rolls by
    s = (tick * 0.6) MOD 900
    _PUTIMAGE (0, s)-(SW - 1, s + 899), space&, 0
    _PUTIMAGE (0, s - 900)-(SW - 1, s - 1), space&, 0
    FOR i = 0 TO 300
        stary(i) = stary(i) + starz(i) * 2.4: IF stary(i) > SH THEN stary(i) = -20: starx(i) = RND * SW
        LINE (starx(i), stary(i))-(starx(i), stary(i) + starz(i) * 5), _RGBA32(190, 215, 255, 40 + starz(i) * 45)
    NEXT
    ' the boss: rings of light turn behind it
    a = tick * 0.012
    Halo bossx, bossy, 430, 2: Halo bossx, bossy, 300, 1
    FOR k = 0 TO 2
        r = 205 + k * 34: n = 18 + k * 9
        FOR i = 0 TO n - 1
            b = a * (1 - 2 * (k AND 1)) * (1 + k * 0.4) + i * 2 * PI / n
            _PUTIMAGE (bossx + COS(b) * r - 13, bossy + SIN(b) * r * 0.92 - 13)-(bossx + COS(b) * r + 12, bossy + SIN(b) * r * 0.92 + 12), orb&(1 + ((k * 2) MOD 5))
        NEXT
    NEXT
    _PUTIMAGE (bossx - 320, bossy - 170)-(bossx + 319, bossy + 169), boss&
    p = 74 + 8 * SIN(tick * 0.13)
    Halo bossx, bossy + 8, p * 1.6, 1
    Halo bossx, bossy + 8, p * 0.9, 0

    FOR i = 1 TO shots
        _PUTIMAGE (sx(i) - 9, sy(i) - 34)-(sx(i) + 8, sy(i) + 34), glow&(3)
        LINE (sx(i) - 1, sy(i) - 24)-(sx(i) + 1, sy(i) + 14), _RGB32(235, 255, 255), BF
    NEXT
    FOR i = 1 TO sparks
        t = life(i) / full(i): r = (3 + 15 * t) * (1 + ek(i) * 0.05)
        _PUTIMAGE (ex(i) - r, ey(i) - r)-(ex(i) + r, ey(i) + r), spark&(ek(i))
    NEXT
    ' the ship with its flame
    f = 46 + 16 * SIN(tick * 1.1) + 10 * RND
    _PUTIMAGE (px - 24, py + 20)-(px - 2, py + 20 + f), glow&(3): _PUTIMAGE (px + 2, py + 20)-(px + 24, py + 20 + f), glow&(3)
    _PUTIMAGE (px - 19, py + 18)-(px - 7, py + 10 + f), glow&(0): _PUTIMAGE (px + 7, py + 18)-(px + 19, py + 10 + f), glow&(0)
    Halo px, py, 95, 3
    _PUTIMAGE (px - 52, py - 52)-(px + 51, py + 51), ship&
    FOR i = 1 TO bullets
        r = 21: IF bk(i) = 2 THEN r = 27
        IF bk(i) = 5 THEN r = 17
        _PUTIMAGE (bx(i) - r, by(i) - r)-(bx(i) + r, by(i) + r), orb&(bk(i))
    NEXT
    _PUTIMAGE (px - 7, py - 3)-(px + 7, py + 11), orb&(1)
    IF flash > 0 THEN LINE (0, 0)-(SW - 1, SH - 1), _RGBA32(210, 235, 255, flash * 200), BF: flash = flash - 0.04

    ' the numbers
    LINE (360, 26)-(1240, 40), _RGBA32(10, 10, 30, 170), BF
    FOR x = 0 TO 875 * health: LINE (362 + x, 28)-(362 + x, 38), _RGB32(255, 40 + x * 0.16, 110 - x * 0.05): NEXT
    LINE (360, 26)-(1240, 40), _RGBA32(255, 190, 220, 200), B
    Say 360, 46, small&, "SERAPH ENGINE", _RGB32(255, 190, 215)
    Say 32, 22, small&, "SCORE", _RGB32(130, 170, 230): Say 32, 40, big&, RIGHT$("000000000" + LTRIM$(STR$(score)), 9), _RGB32(240, 248, 255)
    Say 1360, 22, small&, "GRAZE", _RGB32(130, 170, 230): Say 1360, 40, big&, LTRIM$(STR$(graze)), _RGB32(255, 214, 120)
    Say 32, 846, small&, "BOMBS", _RGB32(130, 170, 230)
    FOR i = 1 TO bombs: _PUTIMAGE (80 + i * 30, 840)-(110 + i * 30, 870), orb&(3): NEXT
    LINE (0, 836)-(SW - 1, 836), _RGBA32(120, 160, 230, 50)
    t$ = LTRIM$(STR$(bullets)) + " SHOTS IN THE AIR": Say 1360, 848, small&, t$, _RGB32(130, 170, 230)
    IF auto THEN Say 700, 852, small&, "PRESS AN ARROW KEY TO FLY", _RGBA32(255, 255, 255, 120 + 100 * SIN(tick * 0.08))
    _DISPLAY
LOOP UNTIL INKEY$ = CHR$(27)
SYSTEM

SUB Halo (x, y, r, k AS LONG)
    _PUTIMAGE (x - r, y - r)-(x + r, y + r), glow&(k)
END SUB

' ---- the game -------------------------------------------------------------------------

SUB Fly
    IF _KEYDOWN(19200) OR _KEYDOWN(19712) OR _KEYDOWN(18432) OR _KEYDOWN(20480) THEN auto = 0
    IF auto THEN
        ' look at nine places near the ship and take the one with the fewest shots
        best = 1E9
        FOR j = -1 TO 1: FOR i = -1 TO 1
                x = px + i * 5: y = py + j * 5: d = ABS(x - bossx) * 0.0022 + ABS(y - 745) * 0.004
                IF x < 300 OR x > 1300 OR y < 560 OR y > 830 THEN d = d + 50
                FOR k = 1 TO bullets
                    u = bx(k) + bu(k) * 7 - x: v = by(k) + bv(k) * 7 - y: q = u * u + v * v
                    IF q < 12000 THEN d = d + 700 / (q + 40)
                NEXT
                IF d < best THEN best = d: gx = x: gy = y
        NEXT: NEXT
        px = gx: py = gy
    ELSE
        IF _KEYDOWN(19200) AND px > 40 THEN px = px - 6
        IF _KEYDOWN(19712) AND px < SW - 40 THEN px = px + 6
        IF _KEYDOWN(18432) AND py > 60 THEN py = py - 6
        IF _KEYDOWN(20480) AND py < SH - 50 THEN py = py + 6
        IF _KEYDOWN(32) AND bombs > 0 AND flash <= 0 THEN Bomb
    END IF
    IF tick MOD 4 = 0 AND shots < MAXS - 6 THEN
        FOR i = -2 TO 2
            shots = shots + 1: sx(shots) = px + i * 13: sy(shots) = py - 44 + ABS(i) * 12: su(shots) = i * 0.55: sv(shots) = -19
        NEXT
    END IF
END SUB

SUB Bomb
    bombs = bombs - 1: flash = 1
    FOR i = 1 TO bullets
        IF i MOD 2 = 0 THEN Burst bx(i), by(i), 1, 3
    NEXT
    score = score + bullets * 50: bullets = 0
END SUB

SUB Attack
    bossx = SW / 2 + 190 * SIN(tick * 0.006): bossy = 215 + 24 * SIN(tick * 0.015)
    mood = (tick \ 420) MOD 3
    SELECT CASE mood
        CASE 0
            IF tick MOD 3 = 0 THEN
                FOR i = 0 TO 5
                    a = tick * 0.031 + i * PI / 3: Shoot a, 3.1, 1: Shoot -a * 1.13, 2.6, 4
                NEXT
            END IF
        CASE 1
            IF tick MOD 26 = 0 THEN
                FOR i = 0 TO 53: Shoot i * PI / 27 + tick, 2.3 + 1.0 * ABS(SIN(i * PI / 9)), 2 + (tick \ 26) MOD 2 * 2: NEXT
            END IF
            IF tick MOD 7 = 0 THEN a = _ATAN2(py - bossy, px - bossx): FOR i = -2 TO 2: Shoot a + i * 0.16, 5, 5: NEXT
        CASE 2
            IF tick MOD 2 = 0 THEN
                FOR i = 0 TO 4: Shoot SIN(tick * 0.02) * 2.4 + i * 2 * PI / 5 + tick * 0.004, 3.3, 1 + i: NEXT
            END IF
    END SELECT
END SUB

SUB Shoot (a, v, k AS LONG)
    IF bullets >= MAXB THEN EXIT SUB
    bullets = bullets + 1: bx(bullets) = bossx + COS(a) * 60: by(bullets) = bossy + 8 + SIN(a) * 60
    bu(bullets) = COS(a) * v: bv(bullets) = SIN(a) * v: bk(bullets) = k
END SUB

SUB Burst (x, y, n, k AS LONG)
    FOR i = 1 TO n
        IF sparks < MAXP THEN
            sparks = sparks + 1: a = RND * 2 * PI: v = 0.6 + RND * RND * 7
            ex(sparks) = x: ey(sparks) = y: eu(sparks) = COS(a) * v: ev(sparks) = SIN(a) * v
            life(sparks) = 14 + RND * 26: full(sparks) = life(sparks): ek(sparks) = k
        END IF
    NEXT
END SUB

SUB Move
    i = 1
    DO WHILE i <= bullets
        bx(i) = bx(i) + bu(i): by(i) = by(i) + bv(i): u = bx(i) - px: v = by(i) - py: q = u * u + v * v
        IF q < 1500 AND q > 1380 THEN graze = graze + 1: score = score + 120: Burst bx(i), by(i), 1, 0
        IF q < 60 THEN
            Burst px, py, 60, 5: flash = 0.6: bullets = 0
        ELSEIF bx(i) < -30 OR bx(i) > SW + 30 OR by(i) < -30 OR by(i) > SH + 30 THEN
            bx(i) = bx(bullets): by(i) = by(bullets): bu(i) = bu(bullets): bv(i) = bv(bullets): bk(i) = bk(bullets): bullets = bullets - 1
        ELSE
            i = i + 1
        END IF
    LOOP
    i = 1
    DO WHILE i <= shots
        sx(i) = sx(i) + su(i): sy(i) = sy(i) + sv(i): gone = 0
        IF ABS(sx(i) - bossx) < 235 AND sy(i) < bossy + 105 - ABS(sx(i) - bossx) * 0.28 THEN
            gone = -1: score = score + 35: health = health - 0.00006: IF health < 0.02 THEN health = 1
            Burst sx(i), sy(i), 3, 3 + INT(RND * 3)
        END IF
        IF gone OR sy(i) < -40 THEN
            sx(i) = sx(shots): sy(i) = sy(shots): su(i) = su(shots): sv(i) = sv(shots): shots = shots - 1
        ELSE
            i = i + 1
        END IF
    LOOP
    i = 1
    DO WHILE i <= sparks
        ex(i) = ex(i) + eu(i): ey(i) = ey(i) + ev(i): eu(i) = eu(i) * 0.95: ev(i) = ev(i) * 0.95 + 0.05: life(i) = life(i) - 1
        IF life(i) <= 0 THEN
            ex(i) = ex(sparks): ey(i) = ey(sparks): eu(i) = eu(sparks): ev(i) = ev(sparks): life(i) = life(sparks): full(i) = full(sparks): ek(i) = ek(sparks): sparks = sparks - 1
        ELSE
            i = i + 1
        END IF
    LOOP
END SUB

' ---- the pictures ----------------------------------------------------------------------

FUNCTION Cloud (x, y)
    s = 0: a = 0.5: p = x: q = y
    FOR k = 1 TO 5
        i = INT(p): j = INT(q): f = p - i: g = q - j: f = f * f * (3 - 2 * f): g = g * g * (3 - 2 * g)
        ' wraps after 8 cells and all their halves
        w& = 8 * 2 ^ (k - 1): i& = ((i MOD w&) + w&) MOD w& AND 63: j& = ((j MOD w&) + w&) MOD w& AND 63: i1& = ((i& + 1) MOD w&) AND 63: j1& = ((j& + 1) MOD w&) AND 63
        s = s + a * ((grid(i&, j&) * (1 - f) + grid(i1&, j&) * f) * (1 - g) + (grid(i&, j1&) * (1 - f) + grid(i1&, j1&) * f) * g)
        p = p * 2: q = q * 2: a = a / 2
    NEXT
    Cloud = s
END FUNCTION

SUB Paintall
    ' colours: 0 white, 1 rose, 2 violet, 3 cyan, 4 gold, 5 green
    DIM r(6), g(6), b(6)
    RESTORE colours
    FOR k = 0 TO 5: READ r(k), g(k), b(k): NEXT
    colours:
    DATA 235,245,255, 255,50,120, 165,80,255, 40,190,255, 255,165,40, 70,255,150
    FOR k = 0 TO 5
        orb&(k) = _NEWIMAGE(48, 48, 32): _DEST orb&(k)
        FOR y = 0 TO 47: FOR x = 0 TO 47
                d = SQR((x - 23.5) ^ 2 + (y - 23.5) ^ 2) / 23.5
                IF d < 0.26 THEN
                    w = 1: IF d > 0.18 THEN w = (0.26 - d) / 0.08
                    PSET (x, y), _RGBA32(r(k) + (255 - r(k)) * w, g(k) + (255 - g(k)) * w, b(k) + (255 - b(k)) * w, 255)
                ELSEIF d < 0.42 THEN
                    PSET (x, y), _RGBA32(r(k), g(k), b(k), 255)
                ELSEIF d < 1 THEN
                    PSET (x, y), _RGBA32(r(k), g(k), b(k), 200 * ((1 - d) / 0.58) ^ 2)
                END IF
        NEXT: NEXT
        glow&(k) = _NEWIMAGE(128, 128, 32): _DEST glow&(k)
        FOR y = 0 TO 127: FOR x = 0 TO 127
                d = SQR((x - 63.5) ^ 2 + (y - 63.5) ^ 2) / 63.5
                IF d < 1 THEN w = (1 - d) ^ 1.7: PSET (x, y), _RGBA32(r(k) + (255 - r(k)) * w * w, g(k) + (255 - g(k)) * w * w, b(k) + (255 - b(k)) * w * w, 255 * w)
        NEXT: NEXT
        spark&(k) = _NEWIMAGE(32, 32, 32): _DEST spark&(k)
        FOR y = 0 TO 31: FOR x = 0 TO 31
                d = SQR((x - 15.5) ^ 2 + (y - 15.5) ^ 2) / 15.5
                IF d < 1 THEN w = (1 - d) ^ 1.6: PSET (x, y), _RGBA32(r(k) + (255 - r(k)) * w, g(k) + (255 - g(k)) * w, b(k) + (255 - b(k)) * w, 255 * w)
        NEXT: NEXT
    NEXT
    ' space: two layers of cloud and dust, at half size
    t& = _NEWIMAGE(800, 450, 32): _DEST t&
    FOR y = 0 TO 449: FOR x = 0 TO 799
            u = x / 100: v = y / 56.25
            c = Cloud(u + 1.2 * Cloud(u, v), v): d = Cloud(u + 3, v + 2 * Cloud(u + 5, v + 1))
            c = (c - 0.38) * 2.6: IF c < 0 THEN c = 0
            d = (d - 0.42) * 2.8: IF d < 0 THEN d = 0
            PSET (x, y), _RGB32(6 + 60 * c * c + 18 * d, 7 + 14 * c + 42 * d * d, 18 + 56 * c + 78 * d)
    NEXT: NEXT
    space& = _NEWIMAGE(SW, 900, 32): _PUTIMAGE , t&, space&, , _SMOOTH: _FREEIMAGE t&
    ship& = Sprite&(416, 416, 104, 104, 2): boss& = Sprite&(2560, 1360, 640, 340, 1)
END SUB

' a sprite from half shapes in DATA: drawn four times too large on both sides, then made smaller
FUNCTION Sprite& (w AS LONG, h AS LONG, ow AS LONG, oh AS LONG, which AS LONG)
    t& = _NEWIMAGE(w, h, 32): _DEST t&
    IF which = 1 THEN RESTORE boss ELSE RESTORE ship
    DO
        READ n&: IF n& = 0 THEN EXIT DO
        READ r1, g1, b1, r2, g2, b2
        FOR i = 0 TO n& - 1: READ hx(i), hy(i): NEXT
        FOR side = -1 TO 1 STEP 2
            shade = 1: IF side = 1 THEN shade = 0.78
            FOR i = 0 TO n& - 1: qx(i) = w / 2 + side * hx(i) * 4: qy(i) = hy(i) * 4: NEXT
            Poly n&, _RGB32(r1 * shade, g1 * shade, b1 * shade), _RGB32(r2 * shade, g2 * shade, b2 * shade)
            FOR i = 0 TO n& - 1
                j = (i + 1) MOD n&
                FOR k = 0 TO 3: LINE (qx(i) + (k AND 1), qy(i) + k \ 2)-(qx(j) + (k AND 1), qy(j) + k \ 2), _RGBA32(225, 235, 255, 95): NEXT
            NEXT
        NEXT
    LOOP
    o& = _NEWIMAGE(ow, oh, 32): _DEST o&
    ' the mean of 4 x 4 points
    _SOURCE t&
    f = w / ow
    FOR y = 0 TO oh - 1: FOR x = 0 TO ow - 1
            r = 0: g = 0: b = 0: a = 0
            FOR j = 0 TO f - 1: FOR i = 0 TO f - 1
                    c~& = POINT(x * f + i, y * f + j)
                    IF _ALPHA32(c~&) > 0 THEN a = a + 1: r = r + _RED32(c~&): g = g + _GREEN32(c~&): b = b + _BLUE32(c~&)
            NEXT: NEXT
            IF a > 0 THEN PSET (x, y), _RGBA32(r / a, g / a, b / a, 255 * a / (f * f))
    NEXT: NEXT
    _SOURCE 0: _FREEIMAGE t&
    Sprite& = o&
    EXIT FUNCTION
    ' corners, colour above, colour below, then x (from the middle) and y of each corner
    ship:
    DATA 4,70,85,130,24,30,60,10,56,50,82,50,92,10,80
    DATA 4,40,190,255,20,80,190,30,72,50,82,50,87,30,79
    DATA 4,200,215,240,90,110,160,8,40,24,70,20,92,6,86
    DATA 4,255,90,130,170,20,80,14,58,19,70,17,84,12,80
    DATA 5,245,250,255,120,140,190,0,4,5,20,11,60,9,88,0,92
    DATA 4,60,220,255,20,60,150,0,30,5,46,4,60,0,64
    DATA 0
    boss:
    DATA 5,60,30,95,24,12,48,60,120,210,40,310,20,250,110,120,190
    DATA 5,115,60,160,50,22,88,70,130,190,72,280,60,215,128,110,180
    DATA 4,255,120,170,190,30,100,120,132,250,74,262,78,130,150
    DATA 5,80,40,120,30,14,58,50,170,150,190,232,262,140,248,60,215
    DATA 4,150,80,190,70,30,110,60,180,140,202,200,246,80,212
    DATA 4,255,190,110,220,90,50,90,196,150,212,180,234,100,206
    DATA 5,95,55,140,36,18,66,20,60,70,20,96,90,80,150,30,130
    DATA 4,190,130,230,90,45,140,30,70,62,40,78,92,40,120
    DATA 5,120,70,170,40,20,76,0,210,48,225,40,300,16,335,0,320
    DATA 4,255,120,170,170,30,90,0,240,20,250,14,300,0,306
    DATA 8,215,200,240,90,60,140,0,92,40,100,72,130,84,178,72,222,40,250,20,258,0,260
    DATA 8,60,24,90,28,10,48,0,112,34,118,58,144,66,178,58,210,34,234,18,240,0,242
    DATA 0
END FUNCTION

' a filled polygon (up to 12 corners in qx, qy); the colour runs from the top one to the lower one
SUB Poly (n AS LONG, c1 AS _UNSIGNED LONG, c2 AS _UNSIGNED LONG)
    DIM y AS LONG, i AS LONG, j AS LONG, a AS SINGLE, b AS SINGLE, x AS SINGLE, lo AS SINGLE, hi AS SINGLE, yy AS SINGLE, t AS SINGLE, c AS _UNSIGNED LONG
    lo = 1E9: hi = -1E9
    FOR i = 0 TO n - 1
        IF qy(i) < lo THEN lo = qy(i)
        IF qy(i) > hi THEN hi = qy(i)
    NEXT
    c = c1
    FOR y = INT(lo) TO INT(hi)
        yy = y + 0.5: a = 1E9: b = -1E9: j = n - 1
        FOR i = 0 TO n - 1
            IF (qy(i) <= yy) <> (qy(j) <= yy) THEN
                x = qx(i) + (yy - qy(i)) / (qy(j) - qy(i)) * (qx(j) - qx(i))
                IF x < a THEN a = x
                IF x > b THEN b = x
            END IF
            j = i
        NEXT
        IF b >= a THEN
            IF c1 <> c2 THEN t = (yy - lo) / (hi - lo + 0.01): c = Blend~&(c1, c2, t)
            LINE (INT(a + 0.5), y)-(INT(b + 0.5) - 1, y), c
        END IF
    NEXT
END SUB

FUNCTION Blend~& (a AS _UNSIGNED LONG, b AS _UNSIGNED LONG, t AS SINGLE)
    Blend~& = _RGBA32(_RED32(a) + (_RED32(b) - _RED32(a)) * t, _GREEN32(a) + (_GREEN32(b) - _GREEN32(a)) * t, _BLUE32(a) + (_BLUE32(b) - _BLUE32(a)) * t, _ALPHA32(a) + (_ALPHA32(b) - _ALPHA32(a)) * t)
END FUNCTION

' a smooth font of the system when there is one, else the built-in letters
FUNCTION Letters& (size AS LONG)
    Letters& = 16
    RESTORE fonts
    DO
        READ f$
        IF f$ = "" THEN EXIT FUNCTION
        IF _FILEEXISTS(f$) THEN
            f& = _LOADFONT(f$, size)
            IF f& > 0 THEN Letters& = f&: EXIT FUNCTION
        END IF
    LOOP
    fonts:
    DATA "C:\Windows\Fonts\segoeui.ttf","/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf","/System/Library/Fonts/Supplemental/Arial.ttf",""
END FUNCTION

SUB Say (x, y, f&, s$, c~&)
    _FONT f&
    COLOR c~&, 0
    _PRINTSTRING (x, y), s$
END SUB
