' A night garden: seven plants grow from a few rewriting rules (Lindenmayer
' systems), sway in the wind and carry flowers. The rules are in the DATA lines:
' F = grow, + and - = turn, [ and ] = branch, L = leaf, O = flower. Fireflies
' wander about and the pond mirrors it all.
' Keys: Space = grow again, Esc = quit.
DEFSNG A-Z
CONST SCRW = 960, SCRH = 600, GROUND = 452, PI = 3.14159265
CONST PLANTS = 7, KINDS = 5, FLIES = 46, NESTED = 60

SCREEN _NEWIMAGE(SCRW, SCRH, 32)
_TITLE "QBNex night garden"
RANDOMIZE USING 3
' rules: start, what F and X become, how often, angle, length of a step
DIM SHARED rulef$(KINDS), rulex$(KINDS), rounds(KINDS), angle(KINDS), size(KINDS), thick(KINDS)
DIM SHARED lr(KINDS), lg(KINDS), lb(KINDS), fr(KINDS), fg(KINDS), fb(KINDS)
DIM SHARED kind(PLANTS) AS LONG, rootx(PLANTS), scale(PLANTS), text$(PLANTS)
DIM SHARED flyx(FLIES), flyy(FLIES), flyp(FLIES), time, sky&, scene&
FOR k = 1 TO KINDS
    READ rulef$(k), rulex$(k), rounds(k), angle(k), size(k), thick(k), lr(k), lg(k), lb(k), fr(k), fg(k), fb(k)
NEXT
DATA "FF","F[+X]F[-X]+X",5,20,6.1,5,90,190,110,255,150,200
DATA "FF","F-[[XO]+XL]+F[+FXO]-XL",4,23,7.4,6,70,170,120,150,190,255
DATA "FF","F[+XL][-XL]FXO",5,27,6.0,4,140,200,90,255,225,130
DATA "FF","F[-XL]F[+XL]F[-XO]XO",4,16,5.2,4,60,150,130,215,150,255
DATA "F","F[+L][-L]FX",12,34,8.5,3,100,200,110,255,120,110
DATA 2,120,1.02, 5,215,1.0, 1,330,0.92, 4,452,1.0, 3,590,1.0, 2,745,0.86, 1,872,0.8
FOR i = 1 TO PLANTS
    READ kind(i), rootx(i), scale(i)
    text$(i) = "X"
    FOR j = 1 TO rounds(kind(i)): text$(i) = Rewrite$(text$(i), rulef$(kind(i)), rulex$(kind(i))): NEXT
NEXT
FOR i = 1 TO FLIES: flyx(i) = RND * SCRW: flyy(i) = 170 + RND * 270: flyp(i) = RND * 100: NEXT

sky& = PaintSky&
scene& = _NEWIMAGE(SCRW, SCRH, 32)
DO
    time = time + 1 / 60
    _DEST scene&
    _PUTIMAGE (0, 0), sky&, scene&
    FOR i = 1 TO PLANTS: Grow i: NEXT
    Grass
    Fireflies
    _DEST 0
    _PUTIMAGE (0, 0), scene&, 0
    Pond
    _DISPLAY
    _LIMIT 60
    k$ = INKEY$
    IF k$ = " " THEN time = 0
LOOP UNTIL k$ = CHR$(27)
SYSTEM

' One round of rewriting: every F and every X is replaced by its rule.
FUNCTION Rewrite$ (s$, f$, x$)
    r$ = ""
    FOR i = 1 TO LEN(s$)
        c$ = MID$(s$, i, 1)
        IF c$ = "F" THEN c$ = f$ ELSE IF c$ = "X" THEN c$ = x$
        r$ = r$ + c$
    NEXT
    Rewrite$ = r$
END FUNCTION

' Draws a plant by reading its text: each letter moves or turns a pen. The plant is
' as old as "age" says: a branch appears when the pen has gone far enough.
SUB Grow (p)
    DIM sx(NESTED), sy(NESTED), sa(NESTED), sd(NESTED), sw(NESTED), deep AS LONG
    k = kind(p): x = rootx(p): y = GROUND + 6: a = PI / 2: stp = size(k) * scale(p)
    turn = angle(k) * PI / 180: w = thick(k) * scale(p): far = 0
    age = (time - p * 0.35) * 105: IF age <= 0 THEN EXIT SUB
    bend = 0.013 * SIN(time * 1.3 + p) + 0.007 * SIN(time * 2.9 + p * 2) + 0.006
    FOR i& = 1 TO LEN(text$(p))
        SELECT CASE ASC(text$(p), i&)
            CASE 70 ' F
                IF far < age THEN
                    part = (age - far) / 12: IF part > 1 THEN part = 1
                    nx = x + COS(a) * stp * part: ny = y - SIN(a) * stp * part
                    fresh = far / 420: IF fresh > 1 THEN fresh = 1
                    Stem x, y, nx, ny, w, _RGB32(38 + 40 * fresh, 50 + 90 * fresh, 52 + 40 * fresh)
                    x = nx: y = ny
                END IF
                far = far + stp: a = a - bend * (0.4 + far / 260): w = w * 0.985
            CASE 43: a = a + turn
            CASE 45: a = a - turn
            CASE 91
                deep = deep + 1
                sx(deep) = x: sy(deep) = y: sa(deep) = a: sd(deep) = far: sw(deep) = w
                w = w * 0.72
            CASE 93
                x = sx(deep): y = sy(deep): a = sa(deep): far = sd(deep): w = sw(deep)
                deep = deep - 1
            CASE 76 ' L
                IF far < age THEN Leaf x, y, a, (age - far) / 60, k, p
            CASE 79 ' O
                IF far + 60 < age THEN Flower x, y, (age - far - 60) / 90, k, p
        END SELECT
    NEXT
END SUB

SUB Stem (x1, y1, x2, y2, w, c~&)
    IF w < 1.2 THEN LINE (x1, y1)-(x2, y2), c~&: EXIT SUB
    FOR i = -w / 2 TO w / 2 STEP 0.8
        LINE (x1 + i, y1)-(x2 + i, y2), c~&
    NEXT
END SUB

SUB Leaf (x, y, a, grown, k, p)
    IF grown > 1 THEN grown = 1
    r = 11 * grown * scale(p)
    b = a + 0.25 * SIN(time * 2 + x)
    FOR s = -1 TO 1 STEP 2
        FOR t = 0 TO 1 STEP 0.09
            h = SIN(t * PI) * 0.28 * r
            q = 0.7 + 0.3 * t
            LINE (x + COS(b) * r * t, y - SIN(b) * r * t)-(x + COS(b) * r * t - SIN(b) * h * s, y - SIN(b) * r * t - COS(b) * h * s), _RGBA32(lr(k) * q * (0.85 + 0.15 * s), lg(k) * q * (0.85 + 0.15 * s), lb(k) * q, 210)
        NEXT
    NEXT
END SUB

SUB Flower (x, y, grown, k, p)
    IF grown > 1 THEN grown = 1
    r = 3.4 * grown * scale(p)
    Glow x, y, r * 6, fr(k), fg(k), fb(k), 26 + 10 * SIN(time * 2 + x)
    FOR i = 0 TO 4
        b = i * 2 * PI / 5 + x
        Glow x + COS(b) * r, y + SIN(b) * r, r * 1.15, fr(k), fg(k), fb(k), 230
    NEXT
    Glow x, y, r * 0.9, 255, 250, 210, 255
END SUB

' A round spot that fades out.
SUB Glow (cx, cy, r, red, green, blue, strength)
    FOR yy = INT(cy - r) TO INT(cy + r)
        FOR xx = INT(cx - r) TO INT(cx + r)
            d = ((xx - cx) ^ 2 + (yy - cy) ^ 2) / (r * r + 0.01)
            IF d < 1 THEN PSET (xx, yy), _RGBA32(red, green, blue, strength * (1 - d) ^ 1.5)
        NEXT
    NEXT
END SUB

SUB Grass
    FOR x = 0 TO SCRW STEP 3
        h = 9 + 13 * ABS(SIN(x * 12.9) * COS(x * 4.1))
        s = 3 * SIN(time * 1.6 + x * 0.02) + 2 * SIN(time * 3.1 + x * 0.05) + 5 * SIN(x * 7)
        LINE (x, GROUND + 8)-(x + s * 0.4, GROUND + 8 - h * 0.6), _RGB32(16, 40, 40)
        LINE (x + s * 0.4, GROUND + 8 - h * 0.6)-(x + s, GROUND + 8 - h), _RGB32(30, 74, 58)
    NEXT
END SUB

SUB Fireflies
    FOR i = 1 TO FLIES
        p = flyp(i)
        x = flyx(i) + 60 * SIN(time * 0.31 + p) + 22 * SIN(time * 0.83 + p * 2)
        y = flyy(i) + 34 * SIN(time * 0.43 + p * 3) + 12 * COS(time * 1.1 + p)
        k = 0.5 + 0.5 * SIN(time * 2.2 + p * 5): k = k * k
        Glow x, y, 13, 190, 255, 110, 70 * k
        Glow x, y, 3, 245, 255, 190, 255 * k
    NEXT
END SUB

' The water shows the garden upside down, moved a little by the waves.
SUB Pond
    FOR y = 0 TO SCRH - GROUND - 14
        dist = y / (SCRH - GROUND)
        src = GROUND + 6 - y * 2.1
        shift = (1.2 + 6 * dist) * SIN(y * 0.9 / (0.25 + dist) + time * 2.4)
        _PUTIMAGE (shift - 8, GROUND + 12 + y)-(SCRW + 7 + shift, GROUND + 12 + y), scene&, 0, (0, src)-(SCRW - 1, src)
        LINE (0, GROUND + 12 + y)-(SCRW, GROUND + 12 + y), _RGBA32(6, 14, 34, 96 + 90 * dist)
    NEXT
    LINE (0, GROUND + 11)-(SCRW, GROUND + 11), _RGBA32(150, 190, 220, 60)
END SUB

' A dark plain of the moon: 0 outside, soft at its edge.
FUNCTION Sea (x, y, r)
    k = 1.5 - SQR(x * x + y * y) / r * 1.5
    IF k > 1 THEN k = 1
    IF k > 0 THEN Sea = 0.11 * k
END FUNCTION

' Night sky with stars, a moon with its halo, mist and two chains of hills.
FUNCTION PaintSky&
    s& = _NEWIMAGE(SCRW, SCRH, 32)
    _DEST s&
    mx = 705: my = 118
    FOR y = 0 TO SCRH - 1
        k = y / GROUND: IF k > 1 THEN k = 1
        FOR x = 0 TO SCRW - 1
            d = SQR((x - mx) ^ 2 + (y - my) ^ 2)
            h = 1 / (1 + (d / 70) ^ 1.6)
            PSET (x, y), _RGB32(8 + 34 * k * k + 70 * h, 14 + 54 * k * k + 80 * h, 36 + 62 * k + 92 * h)
        NEXT
    NEXT
    FOR i = 1 TO 260: Glow RND * SCRW, RND ^ 1.3 * 330, 0.8 + RND * 1.3, 215, 225, 255, 60 + RND * 170: NEXT
    FOR y = -46 TO 46
        FOR x = -46 TO 46
            d = SQR(x * x + y * y)
            IF d < 46 THEN
                k = 0.86 + 0.14 * SQR(1 - (d / 46) ^ 2)
                k = k - Sea(x + 14, y + 12, 17) - Sea(x - 9, y + 17, 12) - Sea(x + 20, y - 8, 13) - Sea(x - 14, y - 4, 10) - Sea(x + 2, y - 26, 8)
                IF d > 45 THEN PSET (mx + x, my + y), _RGBA32(250, 244, 220, 120) ELSE PSET (mx + x, my + y), _RGB32(252 * k, 246 * k, 222 * k)
            END IF
        NEXT
    NEXT
    FOR x = 0 TO SCRW
        y = GROUND - 78 - 32 * SIN(x * 0.006 + 1) - 16 * SIN(x * 0.017) - 4 * SIN(x * 0.06)
        LINE (x, y)-(x, SCRH), _RGB32(26, 48, 78)
    NEXT
    FOR x = 0 TO SCRW
        y = GROUND - 34 - 22 * SIN(x * 0.009 + 4) - 8 * SIN(x * 0.031 + 2) - 3 * ABS(SIN(x * 0.3))
        LINE (x, y)-(x, SCRH), _RGB32(15, 32, 54)
    NEXT
    FOR y = 0 TO 90: LINE (0, GROUND - 90 + y)-(SCRW, GROUND - 90 + y), _RGBA32(120, 160, 200, 34 * SIN(y / 90 * PI)): NEXT
    LINE (0, GROUND)-(SCRW, SCRH), _RGB32(9, 22, 30), BF
    _DEST 0
    PaintSky& = s&
END FUNCTION
