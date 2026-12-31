' Delver: a dungeon crawler drawn with nothing but the 256 characters of 1981, each
' in its own colour. Torches, lava, crystals and mushrooms throw coloured light that
' walls really stop. It explores by itself until you press an arrow key.
' Keys: arrows = walk and fight, Space = a new dungeon, A = by itself again, Esc = quit.
DEFLNG A-Z
CONST COLS = 100, ROWS = 56, MW = 76, MH = 46, LIGHTS = 60, FOES = 80
CONST ROCK = 0, FLOORX = 1, WATER = 2, LAVA = 3, GRASSY = 4, DOOR = 5, GOLD = 6, STAIR = 7, BONES = 8, POTION = 9, BRIDGE = 10

SCREEN _NEWIMAGE(1600, 900, 32)
_TITLE "QBNex delver"
DIM SHARED page, cell(MW, MH), seen(MW, MH), sight(MW, MH), way(MW, MH), qux(8000), quy(8000)
DIM SHARED lx(LIGHTS), ly(LIGHTS), lr(LIGHTS) AS SINGLE, lg(LIGHTS) AS SINGLE, lb(LIGHTS) AS SINGLE, ls(LIGHTS), nl
DIM SHARED br(MW, MH) AS SINGLE, bg(MW, MH) AS SINGLE, bb(MW, MH) AS SINGLE, grain(MW, MH) AS SINGLE
DIM SHARED fx(FOES), fy(FOES), fk(FOES), fh(FOES), fname$(6), fchar$(6), fcol(6) AS _UNSIGNED LONG, fmax(6)
DIM SHARED px, py, hp, purse, depth, level, xp, turns, auto, tick, hurt, msg$(8), mcol(8) AS _UNSIGNED LONG, potions, seed

page = _NEWIMAGE(800, 450, 32)
_DEST page: _FONT 8
FOR i = 1 TO 6: READ fname$(i), fchar$(i), r, g, b, fmax(i): fcol(i) = _RGB32(r, g, b): NEXT
DATA cave rat,r,214,150,110,3, goblin,g,110,230,90,6, skeleton,s,235,235,220,8, ogre,O,240,170,70,16, ghost,G,150,200,255,10, red dragon,D,255,70,50,40
hp = 60: level = 1: depth = 7: auto = -1: potions = 2: seed = 9
IF VAL(COMMAND$) > 0 THEN seed = VAL(COMMAND$)
Dig
DO
    _LIMIT 60
    tick = tick + 1
    k$ = UCASE$(INKEY$): mx = 0: my = 0
    IF LEN(k$) = 2 THEN
        SELECT CASE ASC(k$, 2)
            CASE 72: my = -1
            CASE 80: my = 1
            CASE 75: mx = -1
            CASE 77: mx = 1
        END SELECT
        IF mx OR my THEN auto = 0
    END IF
    IF k$ = "A" THEN auto = -1
    IF k$ = " " THEN seed = seed + 1: Dig
    IF auto AND tick MOD 3 = 0 THEN Think mx, my
    IF mx OR my THEN Turn mx, my
    IF tick MOD 3 = 1 THEN Light
    Show
    _DEST 0: _PUTIMAGE (0, 0)-(1599, 899), page, 0: _DEST page
    _DISPLAY
LOOP UNTIL k$ = CHR$(27)
SYSTEM

SUB Tell (s$, c AS _UNSIGNED LONG)
    FOR i = 8 TO 2 STEP -1: msg$(i) = msg$(i - 1): mcol(i) = mcol(i - 1): NEXT
    msg$(1) = s$: mcol(1) = c
END SUB

' ---- digging: rooms joined by tunnels, then caves, a river, lava and grass --------------------
SUB Dig
    DIM rx(20), ry(20), rw(20), rh(20)
    a! = RND(-seed): RANDOMIZE USING seed
    nl = 0
    FOR x = 0 TO MW: FOR y = 0 TO MH: cell(x, y) = ROCK: seen(x, y) = 0: grain(x, y) = RND: NEXT: NEXT
    FOR t = 1 TO 900
        IF n < 20 THEN
            w = 8 + INT(RND * 11): h = 6 + INT(RND * 6): x = 2 + INT(RND * (MW - w - 3)): y = 2 + INT(RND * (MH - h - 3)): ok = -1
            FOR i = 1 TO n
                IF x < rx(i) + rw(i) + 2 AND rx(i) < x + w + 2 AND y < ry(i) + rh(i) + 2 AND ry(i) < y + h + 2 THEN ok = 0
            NEXT
            IF ok THEN
                n = n + 1: rx(n) = x: ry(n) = y: rw(n) = w: rh(n) = h: cave = RND < 0.45
                FOR i = x TO x + w - 1: FOR j = y TO y + h - 1
                        e! = ((i - x - w / 2 + 0.5) / (w / 2)) ^ 2 + ((j - y - h / 2 + 0.5) / (h / 2)) ^ 2
                        IF NOT cave OR e! < 0.85 + RND * 0.5 THEN cell(i, j) = FLOORX
                NEXT: NEXT
            END IF
        END IF
    NEXT
    ' every room is joined to the nearest one that is already joined, and some to another
    FOR i = 2 TO n
        best = 9999
        FOR j = 1 TO i - 1
            d = ABS(rx(i) + rw(i) \ 2 - rx(j) - rw(j) \ 2) + ABS(ry(i) + rh(i) \ 2 - ry(j) - rh(j) \ 2): IF d < best THEN best = d: k = j
        NEXT
        Tunnel rx(i) + rw(i) \ 2, ry(i) + rh(i) \ 2, rx(k) + rw(k) \ 2, ry(k) + rh(k) \ 2
        IF i MOD 4 = 0 THEN k = 1 + INT(RND * (i - 1)): Tunnel rx(i) + rw(i) \ 2, ry(i) + rh(i) \ 2, rx(k) + rw(k) \ 2, ry(k) + rh(k) \ 2
    NEXT
    ' the river
    x! = 20 + RND * 12
    FOR y = 1 TO MH - 1
        x! = x! + SIN(y * 0.23 + seed) * 0.9 + (RND - 0.35) * 1.2
        FOR i = -2 TO 2
            u = INT(x!) + i
            IF u > 0 AND u < MW THEN IF cell(u, y) = FLOORX THEN cell(u, y) = BRIDGE ELSE cell(u, y) = WATER
        NEXT
    NEXT
    FOR y = 1 TO MH - 1: FOR x = 1 TO MW - 1
            IF cell(x, y) = BRIDGE AND ((x * 7 + y * 3) MOD 11 < 7) THEN IF cell(x, y - 1) = BRIDGE AND cell(x, y + 1) = BRIDGE THEN cell(x, y) = WATER
    NEXT: NEXT
    ' what is in the rooms
    FOR i = 1 TO n
        cx = rx(i) + rw(i) \ 2: cy = ry(i) + rh(i) \ 2
        SELECT CASE i MOD 6
            CASE 0: Pool cx, cy, LAVA, 2.0 + RND: AddLight cx, cy, 1.9, 0.55, 0.12, 2
            CASE 1: Torch rx(i), ry(i) - 1: Torch rx(i) + rw(i) - 1, ry(i) - 1
            CASE 2: Pool cx, cy, GRASSY, 4.5: AddLight cx + 1, cy, 0.25, 1.0, 0.45, 1
            CASE 3: AddLight cx - 1, cy, 0.85, 0.30, 1.35, 0: AddLight cx + 2, cy + 1, 0.2, 0.55, 1.5, 0
            CASE 4: Torch cx, ry(i) - 1: Pool cx, cy + 1, BONES, 1.2
            CASE 5: Torch rx(i) + 1, ry(i) + rh(i): Pool cx, cy, GOLD, 1.5
        END SELECT
        FOR j = 1 TO 2
            x = rx(i) + INT(RND * rw(i)): y = ry(i) + INT(RND * rh(i)): IF cell(x, y) = FLOORX THEN cell(x, y) = GOLD + (RND < 0.3) * -3
        NEXT
    NEXT
    px = rx(1) + rw(1) \ 2: py = ry(1) + rh(1) \ 2: cell(px, py) = FLOORX: cell(rx(n) + 1, ry(n) + 1) = STAIR
    FOR i = 1 TO FOES
        r = 2 + INT(RND * (n - 1)): fx(i) = rx(r) + INT(RND * rw(r)): fy(i) = ry(r) + INT(RND * rh(r)): fk(i) = 1 + INT(RND * 4.99): IF i = 1 THEN fk(i) = 6
        c = cell(fx(i), fy(i)): fh(i) = fmax(fk(i)): IF c = ROCK OR c = WATER OR c = LAVA THEN fh(i) = 0
    NEXT
    Look
    Light
    Tell "You climb down to level" + STR$(depth) + ".", _RGB32(255, 225, 150)
END SUB

SUB Tunnel (x1, y1, x2, y2)
    x = x1: y = y1: first = RND < 0.5
    DO UNTIL x = x2 AND y = y2
        IF (first AND x <> x2) OR y = y2 THEN x = x + SGN(x2 - x) ELSE y = y + SGN(y2 - y)
        IF cell(x, y) = ROCK THEN cell(x, y) = FLOORX
    LOOP
END SUB

SUB Pool (cx, cy, kind, r AS SINGLE)
    FOR x = cx - 7 TO cx + 7: FOR y = cy - 5 TO cy + 5
            IF x > 0 AND x < MW AND y > 0 AND y < MH THEN
                IF (x - cx) ^ 2 * 0.5 + (y - cy) ^ 2 < r * r * (0.6 + RND * 0.6) AND cell(x, y) = FLOORX THEN cell(x, y) = kind
            END IF
    NEXT: NEXT
END SUB

SUB AddLight (x, y, r AS SINGLE, g AS SINGLE, b AS SINGLE, kind)
    IF nl >= LIGHTS THEN EXIT SUB
    nl = nl + 1: lx(nl) = x: ly(nl) = y: lr(nl) = r * 1.35: lg(nl) = g * 1.35: lb(nl) = b * 1.35: ls(nl) = kind
END SUB

SUB Torch (x, y)
    IF cell(x, y) = ROCK THEN AddLight x, y, 1.75, 0.95, 0.38, 3
END SUB

' ---- light: each lamp reaches 13 squares, unless a wall is in the way --------------------------
FUNCTION Reach (x1, y1, x2, y2)
    dx = ABS(x2 - x1): dy = ABS(y2 - y1): sx = SGN(x2 - x1): sy = SGN(y2 - y1): e = dx - dy: x = x1: y = y1
    Reach = -1
    DO UNTIL x = x2 AND y = y2
        e2 = 2 * e
        IF e2 > -dy THEN e = e - dy: x = x + sx
        IF e2 < dx THEN e = e + dx: y = y + sy
        IF x = x2 AND y = y2 THEN EXIT FUNCTION
        IF cell(x, y) = ROCK THEN Reach = 0: EXIT FUNCTION
    LOOP
END FUNCTION

SUB Light
    DIM f AS SINGLE, d AS SINGLE
    FOR x = 0 TO MW: FOR y = 0 TO MH: br(x, y) = 0.05: bg(x, y) = 0.055: bb(x, y) = 0.10: NEXT: NEXT
    FOR i = 0 TO nl
        IF i = 0 THEN cx = px: cy = py ELSE cx = lx(i): cy = ly(i)
        f = 1: IF i = 0 OR ls(i) = 3 THEN f = 0.88 + 0.09 * SIN(tick * 0.31 + i * 9) + 0.07 * RND
        IF i > 0 THEN IF ls(i) = 2 OR ls(i) = 0 THEN f = 0.9 + 0.12 * SIN(tick * 0.045 + i)
        FOR x = cx - 13 TO cx + 13: FOR y = cy - 13 TO cy + 13
                IF x >= 0 AND x <= MW AND y >= 0 AND y <= MH THEN
                    d = (x - cx) ^ 2 + (y - cy) ^ 2
                    IF d < 169 THEN
                        IF Reach(cx, cy, x, y) THEN
                            d = f * (1 - d / 169) ^ 2 / (1 + d * 0.045)
                            IF i = 0 THEN
                                br(x, y) = br(x, y) + d * 1.0: bg(x, y) = bg(x, y) + d * 0.82: bb(x, y) = bb(x, y) + d * 0.52
                            ELSE
                                br(x, y) = br(x, y) + d * lr(i): bg(x, y) = bg(x, y) + d * lg(i): bb(x, y) = bb(x, y) + d * lb(i)
                            END IF
                        END IF
                    END IF
                END IF
        NEXT: NEXT
    NEXT
END SUB

SUB Look
    FOR x = 0 TO MW: FOR y = 0 TO MH
            sight(x, y) = 0
            IF (x - px) ^ 2 + (y - py) ^ 2 < 900 THEN IF Reach(px, py, x, y) THEN sight(x, y) = -1: seen(x, y) = -1
    NEXT: NEXT
END SUB

' ---- turns ------------------------------------------------------------------------------------
FUNCTION Foe (x, y)
    FOR i = 1 TO FOES
        IF fh(i) > 0 AND fx(i) = x AND fy(i) = y THEN Foe = i: EXIT FUNCTION
    NEXT
END FUNCTION

FUNCTION Free (x, y)
    c = cell(x, y): Free = (c <> ROCK AND c <> LAVA) ' the river is shallow
END FUNCTION

SUB Turn (mx, my)
    x = px + mx: y = py + my: turns = turns + 1: f = Foe(x, y)
    IF f THEN
        d = 2 + INT(RND * (4 + level)): fh(f) = fh(f) - d: n$ = fname$(fk(f))
        IF fh(f) <= 0 THEN
            Tell "The " + n$ + " falls.", _RGB32(255, 214, 110): xp = xp + fmax(fk(f)): IF cell(x, y) = FLOORX THEN cell(x, y) = BONES
            IF xp > level * level * 14 THEN level = level + 1: hp = 60: Tell "Welcome to level" + STR$(level) + "!", _RGB32(140, 255, 170)
        ELSE
            Tell "You hit the " + n$ + " for" + STR$(d) + ".", _RGB32(220, 225, 240)
        END IF
    ELSEIF Free(x, y) THEN
        px = x: py = y
        SELECT CASE cell(x, y)
            CASE GOLD: g = 5 + INT(RND * 40): purse = purse + g: cell(x, y) = FLOORX: Tell "You find" + STR$(g) + " gold.", _RGB32(255, 220, 90)
            CASE POTION: potions = potions + 1: cell(x, y) = FLOORX: Tell "A healing potion!", _RGB32(255, 130, 200)
            CASE STAIR: depth = depth + 1: seed = seed + 1: Dig: EXIT SUB
        END SELECT
    END IF
    FOR i = 1 TO FOES
        IF fh(i) > 0 THEN
            IF sight(fx(i), fy(i)) AND (fx(i) - px) ^ 2 + (fy(i) - py) ^ 2 < 120 THEN
                dx = SGN(px - fx(i)): dy = SGN(py - fy(i)): IF ABS(px - fx(i)) > ABS(py - fy(i)) THEN dy = 0 ELSE dx = 0
                IF fx(i) + dx = px AND fy(i) + dy = py THEN
                    IF RND < 0.55 THEN
                        d = 1 + INT(RND * (1 + fk(i))): hp = hp - d: hurt = 8: Tell "The " + fname$(fk(i)) + " hits you for" + STR$(d) + ".", _RGB32(255, 120, 110)
                        IF hp < 15 THEN IF potions > 0 THEN potions = potions - 1: hp = 60: Tell "You drink a potion.", _RGB32(255, 130, 200) ELSE hp = 30
                    END IF
                ELSEIF turns MOD 2 = 0 THEN
                    IF Free(fx(i) + dx, fy(i) + dy) AND Foe(fx(i) + dx, fy(i) + dy) = 0 THEN fx(i) = fx(i) + dx: fy(i) = fy(i) + dy
                END IF
            END IF
        END IF
    NEXT
    IF turns MOD 12 = 0 AND hp < 60 THEN hp = hp + 1
    Look
END SUB

' the way to the nearest foe, treasure or unknown square (breadth first)
SUB Think (mx, my)
    FOR x = 0 TO MW: FOR y = 0 TO MH: way(x, y) = -1: NEXT: NEXT
    a = 0: b = 1: qux(0) = px: quy(0) = py: way(px, py) = 4
    DO WHILE a < b
        x = qux(a): y = quy(a): a = a + 1
        goal = 0
        IF x <> px OR y <> py THEN
            IF cell(x, y) = GOLD OR cell(x, y) = POTION THEN goal = seen(x, y)
            IF sight(x, y) THEN IF Foe(x, y) THEN goal = -1
            FOR d = 0 TO 3
                IF seen(x + (d = 0) - (d = 1), y + (d = 2) - (d = 3)) = 0 THEN goal = -1
            NEXT
        END IF
        IF goal THEN Back x, y, mx, my: EXIT SUB
        FOR d = 0 TO 3
            ' d is the way back
            u = x - (d = 0) + (d = 1): v = y - (d = 2) + (d = 3)
            IF u > 0 AND u < MW AND v > 0 AND v < MH THEN
                IF cell(u, v) = STAIR AND way(u, v) = -1 THEN way(u, v) = d: downx = u: downy = v
                IF way(u, v) = -1 AND Free(u, v) AND (cell(u, v) <> STAIR) THEN way(u, v) = d: qux(b) = u: quy(b) = v: b = b + 1
            END IF
        NEXT
    LOOP
    ' nothing left to see here: down the stairs
    IF downx > 0 THEN Back downx, downy, mx, my ELSE depth = depth + 1: seed = seed + 1: Dig
END SUB

' the first step of the way found to x, y
SUB Back (tx, ty, mx, my)
    x = tx: y = ty
    DO
        d = way(x, y): u = x + (d = 0) - (d = 1): v = y + (d = 2) - (d = 3)
        IF u = px AND v = py THEN mx = x - px: my = y - py: EXIT SUB
        x = u: y = v
    LOOP
END SUB

' ---- the picture: 100 x 56 characters ------------------------------------------------------------
SUB Glyph (x, y, c, r AS SINGLE, g AS SINGLE, b AS SINGLE, r2 AS SINGLE, g2 AS SINGLE, b2 AS SINGLE)
    LINE (x * 8, y * 8 + 1)-(x * 8 + 7, y * 8 + 8), _RGB32(r2, g2, b2), BF
    IF c <> 32 THEN COLOR _RGB32(r, g, b), 0: _PRINTSTRING (x * 8, y * 8 + 1), CHR$(c)
END SUB

SUB Write1 (x, y, s$, c AS _UNSIGNED LONG)
    COLOR c, 0: _PRINTSTRING (x * 8, y * 8 + 1), s$
END SUB

SUB Show
    DIM r AS SINGLE, g AS SINGLE, b AS SINGLE, r2 AS SINGLE, g2 AS SINGLE, b2 AS SINGLE, a AS SINGLE, n AS SINGLE, u AS SINGLE, v AS SINGLE, w AS SINGLE
    LINE (0, 0)-(799, 449), _RGB32(7, 7, 13), BF
    FOR y = 0 TO MH - 1: FOR x = 0 TO MW - 1
            IF seen(x, y) THEN
                n = 0.72 + 0.56 * grain(x, y): c = 32: r = 0: g = 0: b = 0
                SELECT CASE cell(x, y)
                    CASE ROCK
                        c = 177: IF grain(x, y) > 0.55 THEN c = 178
                        r = 128 * n: g = 114 * n: b = 108 * n: r2 = 74 * n: g2 = 64 * n: b2 = 66 * n
                    CASE FLOORX, BONES, GOLD, POTION, STAIR
                        c = 250: IF grain(x, y) > 0.80 THEN c = 249
                        IF grain(x, y) < 0.10 THEN c = 44
                        r = 120: g = 112: b = 112: r2 = 34 * n: g2 = 31 * n: b2 = 36 * n
                        SELECT CASE cell(x, y)
                            CASE GOLD: c = 36: r = 255: g = 214: b = 70
                            CASE BONES: c = 37: r = 214: g = 206: b = 186
                            CASE POTION: c = 173: r = 255: g = 110: b = 200
                            CASE STAIR: c = 62: r = 255: g = 255: b = 255
                        END SELECT
                    CASE GRASSY
                        c = VAL(MID$("0340390050062310", INT(grain(x, y) * 5) * 3 + 1, 3)): r = 90 + 60 * grain(x, y): g = 220: b = 90: r2 = 14: g2 = 46 * n: b2 = 20
                        IF c = 231 THEN r = 150: g = 230: b = 210
                    CASE BRIDGE: c = 205: r = 190: g = 130: b = 76: r2 = 74: g2 = 46: b2 = 26
                    CASE WATER
                        w = SIN(x * 0.7 + y * 0.35 + tick * 0.05) + SIN(y * 0.8 - tick * 0.037 + x * 0.21)
                        c = 247: IF w < 0.1 THEN c = 126
                        r = 70 + 30 * w: g = 150 + 40 * w: b = 235: r2 = 10: g2 = 40 + 12 * w: b2 = 96 + 18 * w
                    CASE LAVA
                        w = SIN(x * 0.9 + tick * 0.03) + SIN(y * 1.1 - tick * 0.023 + x)
                        c = 247: r = 255: g = 200 + 30 * w: b = 80: r2 = 225 + 20 * w: g2 = 74 + 30 * w: b2 = 14
                END SELECT
                IF sight(x, y) THEN u = br(x, y): v = bg(x, y): w = bb(x, y) ELSE u = 0.24 + br(x, y) * 0.62: v = 0.26 + bg(x, y) * 0.62: w = 0.42 + bb(x, y) * 0.62
                IF cell(x, y) = LAVA AND sight(x, y) THEN u = 1: v = 1: w = 1
                ' much light turns to white, as in a photograph
                Glyph x, y, c, Film(r * u), Film(g * v), Film(b * w), Film(r2 * u), Film(g2 * v), Film(b2 * w)
            END IF
    NEXT: NEXT
    FOR i = 1 TO nl
        x = lx(i): y = ly(i)
        IF seen(x, y) THEN
            IF ls(i) = 3 THEN Write1 x, y, CHR$(15), _RGB32(255, 200 + 50 * RND, 90)
            IF ls(i) = 0 THEN Write1 x, y, CHR$(4), _RGB32(150 + lr(i) * 70, 190, 255)
            IF ls(i) = 1 THEN Write1 x, y, CHR$(6), _RGB32(150, 255, 190)
        END IF
    NEXT
    FOR i = 1 TO FOES
        IF fh(i) > 0 THEN
            x = fx(i): y = fy(i)
            IF sight(x, y) THEN
                LINE (x * 8, y * 8 + 1)-(x * 8 + 7, y * 8 + 8), _RGBA32(0, 0, 0, 150), BF
                Write1 x, y, fchar$(fk(i)), fcol(fk(i))
                IF fh(i) < fmax(fk(i)) THEN LINE (x * 8, y * 8 - 1)-(x * 8 + 7 * fh(i) / fmax(fk(i)), y * 8 - 1), _RGB32(255, 70, 70)
            END IF
        END IF
    NEXT
    LINE (px * 8, py * 8 + 1)-(px * 8 + 7, py * 8 + 8), _RGB32(255, 240, 190), BF: Write1 px, py, "@", _RGB32(30, 20, 40)
    IF hurt > 0 THEN hurt = hurt - 1: LINE (0, 0)-(MW * 8 - 1, MH * 8 - 1), _RGBA32(255, 0, 0, hurt * 2), BF
    Side
END SUB

FUNCTION Film! (v AS SINGLE)
    IF v > 150 THEN Film! = 150 + 105 * (1 - EXP(-(v - 150) / 130)) ELSE Film! = v
END FUNCTION

SUB Bar1 (y, t$, v, m, c AS _UNSIGNED LONG)
    Write1 79, y, t$, _RGB32(150, 156, 190)
    FOR i = 0 TO 13
        IF i < v * 14 / m THEN Write1 84 + i, y, CHR$(219), c ELSE Write1 84 + i, y, CHR$(176), _RGB32(60, 62, 90)
    NEXT
    Write1 84, y, LTRIM$(STR$(v)) + "/" + LTRIM$(STR$(m)), _RGB32(255, 255, 255)
END SUB

SUB Box1 (x, y, w, h, t$)
    c~& = _RGB32(108, 92, 150)
    Write1 x, y, CHR$(201) + STRING$(w - 2, 205) + CHR$(187), c~&: Write1 x, y + h - 1, CHR$(200) + STRING$(w - 2, 205) + CHR$(188), c~&
    FOR i = y + 1 TO y + h - 2: Write1 x, i, CHR$(186), c~&: Write1 x + w - 1, i, CHR$(186), c~&: NEXT
    LINE (x * 8 + 16, y * 8)-(x * 8 + 24 + LEN(t$) * 8, y * 8 + 8), _RGB32(7, 7, 13), BF: Write1 x + 2, y, t$, _RGB32(255, 214, 120)
END SUB

SUB Side
    Box1 77, 0, 23, 15, "DELVER"
    Write1 79, 2, "Mira the Bold", _RGB32(255, 255, 255): Write1 79, 3, "Dungeon level" + STR$(depth), _RGB32(170, 176, 210)
    Bar1 5, "Life", hp, 60, _RGB32(226, 60, 76): Bar1 7, "Mind", 24, 30, _RGB32(70, 110, 240): Bar1 9, "Exp", xp, level * level * 14, _RGB32(60, 170, 100)
    Write1 79, 11, "Gold  " + LTRIM$(STR$(purse)), _RGB32(255, 220, 90): Write1 79, 12, "Turn  " + LTRIM$(STR$(turns)), _RGB32(170, 176, 210): Write1 91, 11, "Lvl" + STR$(level), _RGB32(140, 255, 170)
    Box1 77, 15, 23, 10, "PACK"
    Write1 79, 17, CHR$(24) + " Sword of dawn", _RGB32(210, 226, 255): Write1 79, 18, CHR$(8) + " Oak shield", _RGB32(214, 160, 100): Write1 79, 19, CHR$(173) + " Potion x" + LTRIM$(STR$(potions)), _RGB32(255, 130, 200)
    Write1 79, 20, CHR$(15) + " Everlasting torch", _RGB32(255, 200, 100): Write1 79, 21, CHR$(12) + " Old silver key", _RGB32(200, 210, 230): Write1 79, 22, CHR$(236) + " Ring of sight", _RGB32(170, 140, 255)
    Box1 77, 25, 23, 21, "IN SIGHT"
    y = 27
    FOR i = 1 TO FOES
        IF fh(i) > 0 AND y < 44 THEN
            IF sight(fx(i), fy(i)) THEN
                Write1 79, y, fchar$(fk(i)) + " " + fname$(fk(i)), fcol(fk(i))
                FOR j = 0 TO 17: c~& = _RGB32(50, 50, 74): IF j < fh(i) * 18 / fmax(fk(i)) THEN c~& = _RGB32(200, 60, 70)
                    Write1 79 + j, y + 1, CHR$(220), c~&
                NEXT
                y = y + 3
            END IF
        END IF
    NEXT
    IF y = 27 THEN Write1 79, 27, "nobody ... yet", _RGB32(110, 114, 150)
    Box1 0, 46, 100, 10, "CHRONICLE"
    FOR i = 1 TO 8
        IF msg$(i) <> "" THEN COLOR mcol(i), 0: c~& = _RGBA32(_RED32(mcol(i)), _GREEN32(mcol(i)), _BLUE32(mcol(i)), 270 - i * 26 + (i = 1) * 16): Write1 2, 46 + i, msg$(i), c~&
    NEXT
    Write1 60, 53, CHR$(27) + CHR$(24) + CHR$(25) + CHR$(26) + " walk   A auto   Space new", _RGB32(110, 114, 150)
END SUB
