' Little city: an island town seen from above at dusk. Every house, tower and tree is
' drawn by the program; the cars keep to their lanes and the lights come on one by one.
' Click a tool below and then a square to build.
' Keys: Space = grow a new town, N = day or night, Esc = quit.
DEFSNG A-Z
CONST SW = 1600, SH = 900, PI = 3.14159265, TOWNW = 22, TW = 72, TH = 36
CONST SEA = 0, ROAD = 1, PARK = 2, HOUSE = 3, TOWER = 4, SHOP = 5, LAKE = 6, SAND = 7, WHEEL = 8, GRASS = 9
CONST KINDS = 40, CARS = 70

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex little city"
DIM SHARED qx(12), qy(12), town(TOWNW + 1, TOWNW + 1) AS LONG, look(TOWNW + 1, TOWNW + 1) AS LONG, age(TOWNW + 1, TOWNW + 1)
DIM SHARED pic&(1, KINDS), high(KINDS), night AS LONG, water&, sheen&, lamp&
DIM SHARED cx(CARS), cy(CARS), cd(CARS) AS LONG, cc(CARS) AS _UNSIGNED LONG, cv(CARS), tick AS LONG
DIM SHARED people AS LONG, seed AS LONG, tool AS LONG, big&, mid&, small&
big& = Letters&(30): mid& = Letters&(20): small& = Letters&(15)
seed = 11: night = 1: tool = TOWER
RANDOMIZE USING 5
Paintall
Grow
DO
    _LIMIT 60
    tick = tick + 1
    k$ = UCASE$(INKEY$)
    IF k$ = " " THEN seed = seed + 1: Grow
    IF k$ = "N" THEN night = 1 - night
    _DEST 0
    _PUTIMAGE , water&, 0
    FOR i = 0 TO 90
        ' glints on the sea
        x = (i * 173.3 + 40 * SIN(tick * 0.01 + i)) MOD SW: y = (i * 97.7) MOD SH: w = 8 + 10 * SIN(tick * 0.03 + i * 1.7)
        IF w > 0 THEN LINE (x - w, y)-(x + w, y), _RGBA32(190, 220, 255, 26 + w)
    NEXT
    Mouse mx, my, press
    FOR s& = 2 TO 2 * TOWNW
        FOR x& = 1 TO TOWNW
            y& = s& - x&
            IF y& >= 1 AND y& <= TOWNW THEN
                IF town(x&, y&) <> SEA THEN Square x&, y&
            END IF
        NEXT
    NEXT
    IF mx >= 1 AND mx <= TOWNW AND my >= 1 AND my <= TOWNW THEN
        sx = SX0(mx, my): sy = SY0(mx, my)
        FOR i = 0 TO 1
            LINE (sx, sy - TH / 2 - i)-(sx + TW / 2, sy - i), _RGB32(255, 240, 150): LINE -(sx, sy + TH / 2 - i), _RGB32(255, 240, 150): LINE -(sx - TW / 2, sy - i), _RGB32(255, 240, 150): LINE -(sx, sy - TH / 2 - i), _RGB32(255, 240, 150)
        NEXT
        IF press AND town(mx, my) <> SEA AND town(mx, my) <> ROAD THEN town(mx, my) = tool: look(mx, my) = Pick&(tool): age(mx, my) = 0
    END IF
    _PUTIMAGE , sheen&, 0
    Board
    _DISPLAY
LOOP UNTIL k$ = CHR$(27)
SYSTEM

FUNCTION SX0 (x, y)
    SX0 = SW / 2 + (x - y) * TW / 2
END FUNCTION
FUNCTION SY0 (x, y)
    SY0 = 66 + (x + y - 2) * TH / 2
END FUNCTION

SUB Mouse (mx, my, press)
    press = 0
    WHILE _MOUSEINPUT: IF _MOUSEBUTTON(1) THEN press = -1
    WEND
    a = (_MOUSEX - SW / 2) / (TW / 2): b = (_MOUSEY - 66) / (TH / 2) + 2
    mx = INT((a + b) / 2 + 0.5): my = INT((b - a) / 2 + 0.5)
    IF _MOUSEX = 0 AND _MOUSEY = 0 THEN mx = 0
    IF _MOUSEY > 806 AND press THEN
        i = INT((_MOUSEX - 520) / 94): mx = 0
        IF i >= 0 AND i < 6 THEN tool = VAL(MID$("432589", i + 1, 1))
    END IF
END SUB

' one square of the town, and the cars on it
SUB Square (x AS LONG, y AS LONG)
    k = look(x, y): sx = SX0(x, y): sy = SY0(x, y)
    age(x, y) = age(x, y) + 0.03: g = age(x, y): IF g > 1 THEN g = 1
    IF town(x, y) = LAKE THEN sy = sy + 2 * SIN(tick * 0.03 + x + y) * 0.5
    _PUTIMAGE (sx - 48, sy + 48 - 320)-(sx + 47, sy + 47), pic&(night, k)
    IF g < 1 THEN LINE (sx - 2, sy - 120 * (1 - g))-(sx + 2, sy), _RGBA32(255, 250, 200, 200 * (1 - g)), BF
    SELECT CASE town(x, y)
        CASE ROAD
            IF night AND k < 34 THEN
                x1 = sx - 15.8: IF k = 1 THEN x1 = sx + 15.8
                _PUTIMAGE (x1 - 34, sy - 62)-(x1 + 34, sy + 6), lamp&
                _PUTIMAGE (x1 - 30, sy - 24)-(x1 + 30, sy + 8), lamp&
            END IF
            FOR i = 1 TO CARS
                IF INT(cx(i) + 0.5) = x AND INT(cy(i) + 0.5) = y THEN Car i
            NEXT
        CASE WHEEL: BigWheel sx, sy - 62
        CASE TOWER
            IF high(k) > 170 AND night THEN
                b = (SIN(tick * 0.06 + x * 3) > 0.2) * -1
                IF b THEN CIRCLE (sx, sy - high(k) - 9), 2, _RGB32(255, 70, 60): PAINT (sx, sy - high(k) - 9), _RGB32(255, 90, 80), _RGB32(255, 70, 60)
            END IF
    END SELECT
END SUB

SUB BigWheel (x, y)
    r = 50
    FOR i = 0 TO 11
        a = tick * 0.008 + i * PI / 6: u = x + COS(a) * r * 0.82: v = y + SIN(a) * r - COS(a) * r * 0.41 * 0.6
        LINE (x, y)-(u, v), _RGBA32(200, 215, 255, 150)
        b = a + PI / 6: LINE (u, v)-(x + COS(b) * r * 0.82, y + SIN(b) * r - COS(b) * r * 0.246), _RGB32(240, 200, 255)
        c~& = _RGB32(255, 90 + 80 * (i MOD 3), 120 + 60 * (i MOD 2)): LINE (u - 3, v)-(u + 3, v + 6), c~&, BF
        IF night THEN LINE (u - 1, v - 2)-(u + 1, v), _RGB32(255, 250, 210), BF
    NEXT
    LINE (x, y)-(x - 20, y + 66), _RGB32(170, 180, 215): LINE (x, y)-(x + 20, y + 66), _RGB32(170, 180, 215): LINE (x + 1, y)-(x + 21, y + 66), _RGB32(170, 180, 215)
END SUB

SUB Car (i)
    dx = (cd(i) = 1) - (cd(i) = 0): dy = (cd(i) = 3) - (cd(i) = 2)
    dx = -dx: dy = -dy
    ' keep to the left lane, as in Thailand
    lx = cx(i) + dy * 0.17: ly = cy(i) - dx * 0.17
    sx = SX0(lx, ly): sy = SY0(lx, ly) - 2
    ux = (dx - dy) * TW / 2 * 0.13: uy = (dx + dy) * TH / 2 * 0.13: wx = (dx + dy) * TW / 2 * 0.065: wy = (dy - dx) * TH / 2 * 0.065
    IF night THEN
        FOR j = 1 TO 3
            r = 5 + j * 4: _PUTIMAGE (sx + ux * (1 + j * 1.3) - r, sy + uy * (1 + j * 1.3) - r * 0.6)-(sx + ux * (1 + j * 1.3) + r, sy + uy * (1 + j * 1.3) + r * 0.6), lamp&
        NEXT
    END IF
    qx(0) = sx + ux + wx: qy(0) = sy + uy + wy: qx(1) = sx + ux - wx: qy(1) = sy + uy - wy: qx(2) = sx - ux - wx: qy(2) = sy - uy - wy: qx(3) = sx - ux + wx: qy(3) = sy - uy + wy
    Poly 4, _RGB32(20, 22, 34), _RGB32(20, 22, 34)
    FOR j = 1 TO 4
        FOR m = 0 TO 3: qy(m) = qy(m) - 1: NEXT
        Poly 4, Blend~&(cc(i), _RGB32(0, 0, 0), 0.35 - j * 0.08), Blend~&(cc(i), _RGB32(0, 0, 0), 0.35 - j * 0.08)
    NEXT
    FOR m = 0 TO 3: qx(m) = sx + (qx(m) - sx) * 0.6: qy(m) = sy - 7 + (qy(m) + 4 - sy) * 0.6: NEXT
    Poly 4, _RGB32(150, 190, 220), _RGB32(90, 120, 160)
    IF night THEN
        PSET (sx + ux + wx, sy + uy + wy - 2), _RGB32(255, 255, 220): PSET (sx + ux - wx, sy + uy - wy - 2), _RGB32(255, 255, 220)
        LINE (sx - ux + wx, sy - uy + wy - 3)-STEP(1, 1), _RGB32(255, 40, 40), BF: LINE (sx - ux - wx, sy - uy - wy - 3)-STEP(1, 1), _RGB32(255, 40, 40), BF
    END IF
    ' drive on; choose a way in the middle of a crossing
    cx(i) = cx(i) + dx * cv(i): cy(i) = cy(i) + dy * cv(i)
    IF ABS(cx(i) - INT(cx(i) + 0.5)) <= cv(i) / 2 AND ABS(cy(i) - INT(cy(i) + 0.5)) <= cv(i) / 2 THEN
        x = INT(cx(i) + 0.5): y = INT(cy(i) + 0.5): cx(i) = x: cy(i) = y
        ways$ = ""
        FOR d = 0 TO 3
            a = x + (d = 1) - (d = 0): b = y + (d = 3) - (d = 2)
            a = 2 * x - a: b = 2 * y - b
            IF a >= 0 AND a <= TOWNW AND b >= 0 AND b <= TOWNW THEN
                IF town(a, b) = ROAD AND d <> (cd(i) XOR 1) THEN ways$ = ways$ + CHR$(48 + d): IF d = cd(i) THEN ways$ = ways$ + CHR$(48 + d) + CHR$(48 + d)
            END IF
        NEXT
        IF ways$ = "" THEN cd(i) = cd(i) XOR 1 ELSE cd(i) = VAL(MID$(ways$, INT(RND * LEN(ways$)) + 1, 1))
    END IF
END SUB

FUNCTION Pick& (kind AS LONG)
    SELECT CASE kind
        CASE TOWER: Pick& = 10 + INT(RND * 14)
        CASE HOUSE: Pick& = 24 + INT(RND * 6)
        CASE SHOP: Pick& = 30 + INT(RND * 4)
        CASE PARK: Pick& = 4 + INT(RND * 4)
        CASE GRASS: Pick& = 8
        CASE WHEEL: Pick& = 9
    END SELECT
END FUNCTION

' lay out a town: coast, a lake, streets, towers in the middle and houses near the sea
SUB Grow
    x = RND(-seed): RANDOMIZE USING seed
    m = (TOWNW + 1) / 2: people = 0
    lakex = 5 + RND * 3: lakey = 14 + RND * 3
    FOR x& = 0 TO TOWNW + 1: FOR y& = 0 TO TOWNW + 1
            town(x&, y&) = SEA: age(x&, y&) = 1
            dx = x& - m: dy = y& - m: a = _ATAN2(dy, dx)
            r = (ABS(dx) ^ 4 + ABS(dy) ^ 4) ^ 0.25 + 0.7 * SIN(a * 3 + seed) + 0.5 * SIN(a * 5 + 1)
            IF r < 10.4 AND x& >= 1 AND x& <= TOWNW AND y& >= 1 AND y& <= TOWNW THEN
                town(x&, y&) = SAND: look(x&, y&) = 3
                IF r < 9.5 THEN
                    street = (x& MOD 4 = 2 OR y& MOD 5 = 3)
                    pond = ((x& - lakex) ^ 2 + (y& - lakey) ^ 2 * 0.8 < 5)
                    IF pond THEN
                        town(x&, y&) = LAKE: look(x&, y&) = 2
                    ELSEIF street THEN
                        town(x&, y&) = ROAD
                    ELSE
                        q = SQR(dx * dx + dy * dy) + (RND - 0.5) * 4
                        kind& = HOUSE
                        IF q < 6.6 THEN kind& = TOWER
                        IF q >= 5 AND q < 8 AND RND < 0.35 THEN kind& = SHOP
                        IF RND < 0.13 THEN kind& = PARK
                        IF (x& - lakex) ^ 2 + (y& - lakey) ^ 2 < 14 THEN kind& = PARK
                        town(x&, y&) = kind&: look(x&, y&) = Pick&(kind&)
                        ' the tallest stand in the middle
                        IF kind& = TOWER THEN
                            IF q < 3.4 THEN look(x&, y&) = 10 + INT(RND * 5) ELSE IF q > 5.2 THEN look(x&, y&) = 18 + INT(RND * 6)
                            people = people + 1200 + INT(RND * 900)
                        ELSE
                            people = people + 60 + INT(RND * 50)
                        END IF
                    END IF
                END IF
            END IF
    NEXT: NEXT
    IF town(17, 17) <> SEA THEN town(17, 16) = WHEEL: look(17, 16) = 9
    ' which way each piece of street runs
    FOR x& = 1 TO TOWNW: FOR y& = 1 TO TOWNW
            IF town(x&, y&) = ROAD THEN
                a = (town(x& - 1, y&) = ROAD) + (town(x& + 1, y&) = ROAD): b = (town(x&, y& - 1) = ROAD) + (town(x&, y& + 1) = ROAD)
                look(x&, y&) = 0
                IF a <> 0 AND b = 0 THEN look(x&, y&) = 1
                IF a <> 0 AND b <> 0 THEN look(x&, y&) = 34
            END IF
    NEXT: NEXT
    FOR i = 1 TO CARS
        DO: x& = 1 + INT(RND * TOWNW): y& = 1 + INT(RND * TOWNW): LOOP UNTIL town(x&, y&) = ROAD
        cx(i) = x&: cy(i) = y&: cd(i) = 2 * (x& MOD 4 = 2) * -1 + INT(RND * 2): cv(i) = 0.018 + RND * 0.014
        SELECT CASE INT(RND * 7)
            CASE 0: cc(i) = _RGB32(240, 70, 80)
            CASE 1: cc(i) = _RGB32(250, 200, 60)
            CASE 2: cc(i) = _RGB32(70, 150, 250)
            CASE 3: cc(i) = _RGB32(255, 120, 190)
            CASE 4: cc(i) = _RGB32(80, 200, 140)
            CASE ELSE: cc(i) = _RGB32(225, 230, 240)
        END SELECT
    NEXT
END SUB

' ---- the pictures: 96 x 320 pixels each, drawn at three times the size ---------------------

SUB Paintall
    FOR d& = 0 TO 1
        night = d&
        FOR k& = 0 TO 34
            IF k& <= 33 OR k& = 34 THEN
                x = RND(-(k& + 100)): RANDOMIZE USING k& + 100
                t& = _NEWIMAGE(288, 960, 32): _DEST t&
                Draw1 k&
                pic&(d&, k&) = _NEWIMAGE(96, 320, 32)
                Shrink t&, pic&(d&, k&)
                _FREEIMAGE t&
            END IF
        NEXT
    NEXT
    night = 1
    lamp& = _NEWIMAGE(64, 64, 32): _DEST lamp&
    FOR y = 0 TO 63: FOR x = 0 TO 63
            e = 1 - SQR((x - 31.5) ^ 2 + (y - 31.5) ^ 2) / 31.5
            IF e > 0 THEN PSET (x, y), _RGBA32(255, 205, 120, 190 * e * e)
    NEXT: NEXT
    water& = _NEWIMAGE(SW, SH, 32): _DEST water&
    FOR y = 0 TO SH - 1: FOR x = 0 TO SW - 1
            e = SQR(((x - 800) / 900) ^ 2 + ((y - 450) / 520) ^ 2): w = 0.5 + 0.5 * SIN(x * 0.013 + 3 * SIN(y * 0.02)) * SIN(y * 0.05 + 2 * SIN(x * 0.011))
            g = 1.25 - e: IF g < 0 THEN g = 0
            PSET (x, y), _RGB32(11 + 30 * g + 6 * w, 28 + 80 * g + 12 * w, 66 + 90 * g + 14 * w)
    NEXT: NEXT
    ' evening light from the left, dark from the right
    sheen& = _NEWIMAGE(SW, SH, 32): _DEST sheen&
    FOR y = 0 TO SH - 1: FOR x = 0 TO SW - 1
            e = 1 - SQR((x / 1500) ^ 2 + (y / 900) ^ 2)
            IF e > 0 THEN
                PSET (x, y), _RGBA32(255, 140, 70, 84 * e)
            ELSE
                PSET (x, y), _RGBA32(12, 10, 50, -90 * e)
            END IF
    NEXT: NEXT
    _DEST 0
END SUB

SUB Shrink (a AS LONG, b AS LONG)
    DIM x AS LONG, y AS LONG, i AS LONG, j AS LONG, c AS _UNSIGNED LONG, r AS LONG, g AS LONG, l AS LONG, n AS LONG
    _SOURCE a: _DEST b
    FOR y = 0 TO 319: FOR x = 0 TO 95
            r = 0: g = 0: l = 0: n = 0
            FOR j = 0 TO 2: FOR i = 0 TO 2
                    c = POINT(x * 3 + i, y * 3 + j): IF _ALPHA32(c) > 0 THEN n = n + 1: r = r + _RED32(c): g = g + _GREEN32(c): l = l + _BLUE32(c)
            NEXT: NEXT
            IF n > 0 THEN PSET (x, y), _RGBA32(r / n, g / n, l / n, 255 * n / 9)
    NEXT: NEXT
    _SOURCE 0
END SUB

' a point of the square: u, v = -0.5 to 0.5, z = height in pixels
FUNCTION PX (u, v)
    PX = 144 + (u - v) * TW / 2 * 3
END FUNCTION
FUNCTION PY (u, v, z)
    PY = 816 + (u + v) * TH / 2 * 3 - z * 3
END FUNCTION

FUNCTION Tone~& (r, g, b)
    ' evening makes everything bluer and darker
    IF night THEN Tone~& = _RGB32(r * 0.57 + 9, g * 0.53 + 7, b * 0.62 + 24) ELSE Tone~& = _RGB32(r, g, b)
END FUNCTION

SUB Slab (u1, v1, u2, v2, z, c1~&, c2~&)
    qx(0) = PX(u1, v1): qy(0) = PY(u1, v1, z): qx(1) = PX(u2, v1): qy(1) = PY(u2, v1, z): qx(2) = PX(u2, v2): qy(2) = PY(u2, v2, z): qx(3) = PX(u1, v2): qy(3) = PY(u1, v2, z)
    Poly 4, c1~&, c2~&
END SUB

' a box: left side in the evening sun, right side in the shade
SUB Block (u1, v1, u2, v2, z1, z2, r, g, b)
    qx(0) = PX(u1, v2): qy(0) = PY(u1, v2, z2): qx(1) = PX(u2, v2): qy(1) = PY(u2, v2, z2): qx(2) = PX(u2, v2): qy(2) = PY(u2, v2, z1): qx(3) = PX(u1, v2): qy(3) = PY(u1, v2, z1)
    Poly 4, Tone~&(r * 0.98 + 14, g * 0.88, b * 0.82), Tone~&(r * 0.72, g * 0.62, b * 0.64)
    qx(0) = PX(u2, v1): qy(0) = PY(u2, v1, z2): qx(1) = PX(u2, v2): qy(1) = PY(u2, v2, z2): qx(2) = PX(u2, v2): qy(2) = PY(u2, v2, z1): qx(3) = PX(u2, v1): qy(3) = PY(u2, v1, z1)
    Poly 4, Tone~&(r * 0.60, g * 0.62, b * 0.76), Tone~&(r * 0.40, g * 0.42, b * 0.56)
    Slab u1, v1, u2, v2, z2, Tone~&(r * 1.02, g * 1.02, b * 1.02), Tone~&(r * 0.9, g * 0.9, b * 0.94)
END SUB

SUB Windows (u1, v1, u2, v2, z1, z2, cols, rows, lit)
    FOR side = 0 TO 1
        FOR j = 0 TO rows - 1
            FOR i = 0 TO cols - 1
                a = (i + 0.2) / cols: b = (i + 0.8) / cols: za = z1 + (z2 - z1) * (j + 0.25) / rows: zb = z1 + (z2 - z1) * (j + 0.82) / rows
                IF side = 0 THEN
                    ua = u1 + (u2 - u1) * a: ub = u1 + (u2 - u1) * b: va = v2: vb = v2
                ELSE
                    ua = u2: ub = u2: va = v2 + (v1 - v2) * a: vb = v2 + (v1 - v2) * b
                END IF
                qx(0) = PX(ua, va): qy(0) = PY(ua, va, zb): qx(1) = PX(ub, vb): qy(1) = PY(ub, vb, zb): qx(2) = PX(ub, vb): qy(2) = PY(ub, vb, za): qx(3) = PX(ua, va): qy(3) = PY(ua, va, za)
                IF night AND RND < lit THEN
                    w = RND: IF w < 0.75 THEN c~& = _RGB32(255, 196 + 40 * w, 110 + 60 * w) ELSE c~& = _RGB32(180, 225, 255)
                    Poly 4, c~&, Blend~&(c~&, _RGB32(200, 90, 40), 0.25)
                ELSEIF side = 0 THEN
                    Poly 4, Tone~&(255, 190, 150), Tone~&(120, 140, 190)
                ELSE
                    Poly 4, Tone~&(100, 140, 200), Tone~&(50, 70, 120)
                END IF
            NEXT
        NEXT
    NEXT
END SUB

SUB Tree (u, v, s)
    x = PX(u, v): y = PY(u, v, 0)
    LINE (x - 2, y - 14 * s)-(x + 2, y), Tone~&(110, 75, 50), BF
    r = 15 * s
    FOR j = -r TO r: FOR i = -r TO r
            d = i * i + j * j
            IF d < r * r * (0.86 + 0.14 * RND) THEN
                l = 0.62 - (i + j * 1.2) / r * 0.32 + RND * 0.12
                PSET (x + i, y - 20 * s + j), Tone~&(70 * l + 50 * l * l, 175 * l, 85 * l)
            END IF
    NEXT: NEXT
END SUB

SUB Earth (depth, r, g, b)
    ' the soil under the edge of the island
    Block -0.5, -0.5, 0.5, 0.5, -depth, 0, r, g, b
END SUB

SUB Draw1 (k AS LONG)
    SELECT CASE k
        CASE 0, 1, 34
            Earth 12, 92, 96, 112
            Slab -0.5, -0.5, 0.5, 0.5, 0, Tone~&(84, 88, 106), Tone~&(76, 80, 98)
            c~& = Tone~&(188, 190, 200)
            IF k = 0 THEN
                Slab -0.5, -0.5, -0.40, 0.5, 1, c~&, c~&: Slab 0.40, -0.5, 0.5, 0.5, 1, c~&, c~&
                FOR i = 0 TO 2: Slab -0.015, -0.42 + i * 0.33, 0.015, -0.24 + i * 0.33, 0, _RGB32(225, 205, 130), _RGB32(225, 205, 130): NEXT
            ELSEIF k = 1 THEN
                Slab -0.5, -0.5, 0.5, -0.40, 1, c~&, c~&: Slab -0.5, 0.40, 0.5, 0.5, 1, c~&, c~&
                FOR i = 0 TO 2: Slab -0.42 + i * 0.33, -0.015, -0.24 + i * 0.33, 0.015, 0, _RGB32(225, 205, 130), _RGB32(225, 205, 130): NEXT
            ELSE
                FOR i = 0 TO 5
                    a = -0.36 + i * 0.13
                    Slab a, -0.49, a + 0.06, -0.40, 0, c~&, c~&: Slab a, 0.40, a + 0.06, 0.49, 0, c~&, c~&: Slab -0.49, a, -0.40, a + 0.06, 0, c~&, c~&: Slab 0.40, a, 0.49, a + 0.06, 0, c~&, c~&
                NEXT
            END IF
            IF k < 34 THEN
                ' a street lamp
                x = PX(-0.44, 0.0): IF k = 1 THEN x = PX(0.0, -0.44)
                y = PY(-0.44, 0.0, 0)
                LINE (x - 1, y - 60)-(x + 1, y), Tone~&(150, 155, 175), BF
                IF night THEN
                    LINE (x - 5, y - 64)-(x + 5, y - 57), _RGB32(255, 245, 200), BF
                END IF
            END IF
        CASE 2
            Earth 12, 90, 120, 90
            Slab -0.5, -0.5, 0.5, 0.5, -2, Tone~&(70, 170, 215), Tone~&(50, 130, 200)
            FOR i = 1 TO 9: u = RND - 0.5: v = RND - 0.5: LINE (PX(u * 0.8, v * 0.8) - 14, PY(u * 0.8, v * 0.8, -2))-STEP(28, 1), _RGBA32(235, 245, 255, 90), BF: NEXT
        CASE 3
            Earth 12, 250, 214, 150
            FOR i = 1 TO 160: u = RND - 0.5: v = RND - 0.5: PSET (PX(u, v), PY(u, v, 0)), Tone~&(224, 186, 126): NEXT
            IF RND < 2 THEN Tree 0.15, -0.1, 0.8
        CASE 4 TO 8
            Earth 12, 96, 172, 84
            FOR i = 1 TO 260: u = RND - 0.5: v = RND - 0.5: PSET (PX(u, v), PY(u, v, 0)), Tone~&(70, 140 + RND * 60, 66): NEXT
            IF k < 8 THEN
                IF k = 5 OR k = 7 THEN Slab -0.08, -0.5, 0.08, 0.5, 0, Tone~&(214, 194, 150), Tone~&(204, 184, 140)
                FOR i = 1 TO 5 + k MOD 3
                    v = -0.42 + i * 0.13: u = (0.18 + RND * 0.24) * (1 - 2 * (i MOD 2)): Tree u, v, 0.9 + RND * 0.75
                NEXT
            END IF
        CASE 9
            Earth 12, 150, 140, 170
            Block -0.3, -0.12, 0.3, 0.12, 0, 5, 230, 120, 150
        CASE 10 TO 23
            ' towers: glass, stone or brick, in one to three steps
            Earth 12, 150, 154, 168
            h = 70 + RND * 40: IF k < 15 THEN h = 175 + (k - 10) * 17 ELSE IF k < 18 THEN h = 120 + RND * 30
            style = k MOD 4
            r = 190: g = 205: b = 228: IF style = 1 THEN r = 236: g = 196: b = 170
            IF style = 2 THEN r = 140: g = 180: b = 215
            IF style = 3 THEN r = 222: g = 214: b = 226
            steps = 1 + (k MOD 3): IF h < 110 THEN steps = 1
            z = 0: e = 0.41: lit = 0.40 + RND * 0.25
            FOR i = 1 TO steps
                z2 = h * (0.45 + 0.55 * i / steps): IF steps = 1 THEN z2 = h
                Block -e, -e, e, e, z, z2, r, g, b
                Windows -e, -e, e, e, z + 5, z2 - 3, 5 + (style = 2), INT((z2 - z) / 8.5), lit
                z = z2: e = e * 0.74
            NEXT
            e = e / 0.74
            IF k MOD 2 = 0 THEN
                Block -e * 0.5, -e * 0.5, e * 0.2, e * 0.2, z, z + 7, 170, 176, 190
                x = PX(0, 0): LINE (x - 1, PY(0, 0, z + 30))-(x + 1, PY(0, 0, z)), Tone~&(210, 215, 230), BF
                high(k) = z + 22
            ELSE
                Slab -e * 0.8, -e * 0.8, e * 0.8, e * 0.8, z, Tone~&(100, 180, 96), Tone~&(84, 160, 84): high(k) = z
            END IF
            IF k < 14 AND night THEN
                ' a band of light round the top
                c~& = _RGB32(90, 220, 255): IF k MOD 2 THEN c~& = _RGB32(255, 90, 190)
                FOR j = 0 TO 5
                    LINE (PX(-e, e), PY(-e, e, z) + j)-(PX(e, e), PY(e, e, z) + j), c~&: LINE (PX(e, e), PY(e, e, z) + j)-(PX(e, -e), PY(e, -e, z) + j), c~&
                NEXT
            END IF
        CASE 24 TO 29
            ' a house with a pitched roof and a garden
            Earth 12, 104, 178, 90
            Tree -0.34, -0.30, 0.8
            r = 245: g = 232: b = 214: IF k MOD 2 THEN r = 214: g = 228: b = 240
            h = 17 + (k MOD 3) * 5
            Block -0.27, -0.27, 0.27, 0.27, 0, h, r, g, b
            Windows -0.27, -0.27, 0.27, 0.27, 3, h, 3, 1 + (k MOD 3) \ 2, 0.65
            rr = 226: gg = 92: bb = 74: IF k MOD 3 = 1 THEN rr = 90: gg = 130: bb = 200
            IF k MOD 3 = 2 THEN rr = 240: gg = 150: bb = 80
            t = h + 15
            qx(0) = PX(-0.32, 0): qy(0) = PY(-0.32, 0, t): qx(1) = PX(0.32, 0): qy(1) = PY(0.32, 0, t): qx(2) = PX(0.32, -0.32): qy(2) = PY(0.32, -0.32, h - 1): qx(3) = PX(-0.32, -0.32): qy(3) = PY(-0.32, -0.32, h - 1)
            Poly 4, Tone~&(rr * 0.8, gg * 0.8, bb * 0.8), Tone~&(rr * 0.8, gg * 0.8, bb * 0.8)
            qx(0) = PX(0.27, 0): qy(0) = PY(0.27, 0, t - 1): qx(1) = PX(0.27, 0.27): qy(1) = PY(0.27, 0.27, h): qx(2) = PX(0.27, -0.27): qy(2) = PY(0.27, -0.27, h)
            Poly 3, Tone~&(r * 0.62, g * 0.62, b * 0.75), Tone~&(r * 0.52, g * 0.52, b * 0.66)
            qx(0) = PX(-0.32, 0): qy(0) = PY(-0.32, 0, t): qx(1) = PX(0.32, 0): qy(1) = PY(0.32, 0, t): qx(2) = PX(0.32, 0.32): qy(2) = PY(0.32, 0.32, h - 3): qx(3) = PX(-0.32, 0.32): qy(3) = PY(-0.32, 0.32, h - 3)
            Poly 4, Tone~&(rr * 1.05, gg * 1.05, bb * 1.05), Tone~&(rr * 0.82, gg * 0.82, bb * 0.82)
            Tree 0.36, 0.34, 0.62: Tree -0.36, 0.38, 0.5
        CASE 30 TO 33
            ' a market hall with striped awnings
            Earth 12, 176, 170, 168
            Block -0.38, -0.38, 0.38, 0.38, 0, 26, 238, 222, 206
            Windows -0.38, -0.38, 0.38, 0.38, 12, 25, 6, 1, 0.8
            FOR side = 0 TO 1: FOR i = 0 TO 7
                    a = -0.40 + i * 0.1: c~& = Tone~&(250, 246, 240): IF i MOD 2 THEN c~& = Tone~&(236, 80 + (k - 30) * 40, 96 + (k MOD 2) * 110)
                    IF side = 0 THEN
                        qx(0) = PX(a, 0.38): qy(0) = PY(a, 0.38, 13): qx(1) = PX(a + 0.1, 0.38): qy(1) = PY(a + 0.1, 0.38, 13): qx(2) = PX(a + 0.1, 0.49): qy(2) = PY(a + 0.1, 0.49, 8): qx(3) = PX(a, 0.49): qy(3) = PY(a, 0.49, 8)
                    ELSE
                        qx(0) = PX(0.38, a): qy(0) = PY(0.38, a, 13): qx(1) = PX(0.38, a + 0.1): qy(1) = PY(0.38, a + 0.1, 13): qx(2) = PX(0.49, a + 0.1): qy(2) = PY(0.49, a + 0.1, 8): qx(3) = PX(0.49, a): qy(3) = PY(0.49, a, 8)
                    END IF
                    Poly 4, c~&, Blend~&(c~&, _RGB32(30, 20, 60), 0.2 + side * 0.2)
            NEXT: NEXT
            Block -0.2, -0.25, 0.0, -0.05, 26, 33, 190, 195, 205: Block 0.1, 0.0, 0.25, 0.2, 26, 31, 190, 195, 205
    END SELECT
END SUB

' ---- the board --------------------------------------------------------------------------

SUB Plate (x, y, w, h)
    LINE (x, y + 6)-(x + w, y + h - 6), _RGBA32(16, 20, 46, 215), BF: LINE (x + 6, y)-(x + w - 6, y + 5), _RGBA32(16, 20, 46, 215), BF: LINE (x + 6, y + h - 5)-(x + w - 6, y + h), _RGBA32(16, 20, 46, 215), BF
    LINE (x + 6, y)-(x + w - 6, y), _RGBA32(140, 170, 255, 120)
END SUB

SUB Board
    Plate 24, 22, 330, 112
    Say 42, 32, big&, "Port Banana", _RGB32(255, 244, 214)
    Say 42, 70, small&, "Citizens", _RGB32(150, 170, 220): Say 42, 90, mid&, Dots$(people + tick \ 9), _RGB32(255, 255, 255)
    Say 160, 70, small&, "Treasury", _RGB32(150, 170, 220): Say 160, 90, mid&, Dots$(1284500 + tick * 7), _RGB32(255, 214, 110)
    Say 274, 70, small&, "Mood", _RGB32(150, 170, 220): Say 274, 90, mid&, "94%", _RGB32(120, 235, 160)
    ' map of the island
    Plate 1376, 22, 200, 200
    FOR x = 1 TO TOWNW: FOR y = 1 TO TOWNW
            SELECT CASE town(x, y)
                CASE SEA: c~& = _RGB32(30, 70, 120)
                CASE ROAD: c~& = _RGB32(130, 136, 160)
                CASE PARK, GRASS: c~& = _RGB32(84, 180, 96)
                CASE HOUSE: c~& = _RGB32(240, 150, 90)
                CASE TOWER: c~& = _RGB32(120, 190, 255)
                CASE SHOP: c~& = _RGB32(250, 100, 150)
                CASE LAKE: c~& = _RGB32(60, 150, 220)
                CASE ELSE: c~& = _RGB32(225, 200, 150)
            END SELECT
            LINE (1376 + 12 + (x - 1) * 8, 34 + (y - 1) * 8)-STEP(6, 6), c~&, BF
    NEXT: NEXT
    Plate 520, 800, 564, 84
    FOR i = 0 TO 5
        k = VAL(MID$("432589", i + 1, 1)): x = 524 + i * 94
        IF k = tool THEN LINE (x + 4, 806)-(x + 88, 878), _RGBA32(90, 130, 255, 110), BF: LINE (x + 4, 806)-(x + 88, 878), _RGB32(150, 185, 255), B
        p& = VAL(MID$("212406300908", i * 2 + 1, 2))
        h = 130: IF k = TOWER THEN h = 200
        _PUTIMAGE (x + 26, 810)-(x + 66, 810 + 46), pic&(0, p&), 0, (0, 320 - h)-(95, 319)
        t$ = MID$("Tower House Park  Shop  Wheel Grass ", i * 6 + 1, 6): _FONT small&: Say x + 46 - _PRINTWIDTH(_TRIM$(t$)) / 2, 859, small&, _TRIM$(t$), _RGB32(225, 232, 255)
    NEXT
END SUB

FUNCTION Dots$ (v AS LONG)
    n$ = LTRIM$(STR$(v)): t$ = ""
    DO WHILE LEN(n$) > 3: t$ = "," + RIGHT$(n$, 3) + t$: n$ = LEFT$(n$, LEN(n$) - 3): LOOP
    Dots$ = n$ + t$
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
