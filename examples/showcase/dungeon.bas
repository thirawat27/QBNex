' The dungeon: a first-person walk through a maze, drawn column by column with a
' ray caster like the shooters of the early 90s, with textured walls, floor and
' ceiling, flickering torches and mist. The maze is new every time and all the
' textures are painted by the program. Find the glowing gate.
' With no key pressed the walker finds the way itself.
' Keys: arrows or WASD = walk and turn, M = map, Esc = quit.
DEFSNG A-Z
CONST VW = 480, VH = 300, ZOOM = 2 '     size of the view, screen pixels per view pixel
CONST MAZE = 23, TEX = 64, PI = 3.14159265, MAXTORCH = 60
CONST FOV = 0.66 '                       half the width of the view plane

SCREEN _NEWIMAGE(VW * ZOOM, VH * ZOOM, 32)
_TITLE "QBNex dungeon"
RANDOMIZE TIMER
IF INSTR(UCASE$(COMMAND$), "SEED=") THEN RANDOMIZE USING VAL(MID$(COMMAND$, INSTR(UCASE$(COMMAND$), "SEED=") + 5))
' maze: 0 = open, 1 = brick, 2 = mossy stone, 3 = the gate; way: steps to the gate
DIM SHARED cell(MAZE, MAZE) AS LONG, way(MAZE, MAZE) AS LONG, seen(MAZE, MAZE) AS LONG
DIM SHARED shine(MAZE * 4, MAZE * 4) '        light of the torches, four samples per cell
DIM SHARED texr(4, TEX - 1, TEX - 1), texg(4, TEX - 1, TEX - 1), texb(4, TEX - 1, TEX - 1)
DIM SHARED torx(MAXTORCH), tory(MAXTORCH), torches AS LONG
DIM SHARED far(VW - 1), px, py, dirx, diry, bob, time, flicker, manual, showmap AS LONG
DIM SHARED page&

page& = _NEWIMAGE(VW, VH, 32)
PaintTextures
showmap = -1
NewMaze
DO
    time = time + 1 / 60
    flicker = 0.94 + 0.06 * SIN(time * 11) * SIN(time * 7.3 + 1)
    Walk
    _DEST page&
    CastFloor
    CastWalls
    DrawTorches
    _DEST 0
    _PUTIMAGE (0, 0)-(VW * ZOOM - 1, VH * ZOOM - 1), page&, 0
    IF showmap THEN DrawMap
    _DISPLAY
    _LIMIT 60
    k$ = UCASE$(INKEY$)
    IF k$ = "M" THEN showmap = NOT showmap
    IF way(INT(px), INT(py)) <= 1 THEN NewMaze
LOOP UNTIL k$ = CHR$(27)
SYSTEM

' ---- the maze --------------------------------------------------------------------

SUB NewMaze
    DIM stackx(MAZE * MAZE) AS LONG, stacky(MAZE * MAZE) AS LONG, deep AS LONG
    FOR x = 0 TO MAZE - 1
        FOR y = 0 TO MAZE - 1
            cell(x, y) = 1: seen(x, y) = 0
            IF SIN(x * 0.7) + SIN(y * 0.6 + 1) > 0.4 THEN cell(x, y) = 2
        NEXT
    NEXT
    ' dig from cell to cell two steps at a time; at a dead end go back
    deep = 1: stackx(1) = 1: stacky(1) = 1: cell(1, 1) = 0
    DO WHILE deep > 0
        x = stackx(deep): y = stacky(deep): found = 0
        first = INT(RND * 4)
        FOR i = 0 TO 3
            Side (first + i) MOD 4, sx, sy
            nx = x + 2 * sx: ny = y + 2 * sy
            IF nx > 0 AND ny > 0 AND nx < MAZE - 1 AND ny < MAZE - 1 THEN
                IF cell(nx, ny) <> 0 THEN
                    cell(nx, ny) = 0: cell(x + sx, y + sy) = 0
                    deep = deep + 1: stackx(deep) = nx: stacky(deep) = ny: found = 1
                    EXIT FOR
                END IF
            END IF
        NEXT
        IF found = 0 THEN deep = deep - 1
    LOOP
    ' a few more openings, so there is more than one way, and the gate
    FOR i = 1 TO MAZE * 2
        x = 1 + INT(RND * (MAZE - 2)): y = 1 + INT(RND * (MAZE - 2))
        IF (x + y) MOD 2 = 1 THEN cell(x, y) = 0
    NEXT
    cell(MAZE - 2, MAZE - 1) = 3
    MeasureWay
    PlaceTorches
    px = 1.5: py = 1.5: dirx = 0: diry = 1
    IF cell(1, 2) <> 0 THEN dirx = 1: diry = 0
END SUB

SUB Side (d, sx, sy)
    sx = (d = 1) - (d = 0): sy = (d = 3) - (d = 2)
END SUB

' Steps to the gate from every open cell, a wave that starts at the gate.
SUB MeasureWay
    DIM qx(MAZE * MAZE) AS LONG, qy(MAZE * MAZE) AS LONG, head AS LONG, tail AS LONG
    FOR x = 0 TO MAZE - 1
        FOR y = 0 TO MAZE - 1: way(x, y) = 9999: NEXT
    NEXT
    head = 1: tail = 1: qx(1) = MAZE - 2: qy(1) = MAZE - 2: way(MAZE - 2, MAZE - 2) = 1
    DO WHILE head <= tail
        x = qx(head): y = qy(head): head = head + 1
        FOR d = 0 TO 3
            Side d, sx, sy
            IF cell(x + sx, y + sy) = 0 THEN
                IF way(x + sx, y + sy) = 9999 THEN
                    way(x + sx, y + sy) = way(x, y) + 1
                    tail = tail + 1: qx(tail) = x + sx: qy(tail) = y + sy
                END IF
            END IF
        NEXT
    LOOP
END SUB

' Torches hang where a wall meets an open cell; their light stops at walls.
SUB PlaceTorches
    torches = 0
    FOR x = 1 TO MAZE - 2
        FOR y = 1 TO MAZE - 2
            IF cell(x, y) = 0 AND (x * 7 + y * 13) MOD 6 = 0 AND torches < MAXTORCH THEN
                FOR d = 0 TO 3
                    Side d, sx, sy
                    IF cell(x + sx, y + sy) <> 0 THEN
                        torches = torches + 1
                        torx(torches) = x + 0.5 + sx * 0.4: tory(torches) = y + 0.5 + sy * 0.4
                        EXIT FOR
                    END IF
                NEXT
            END IF
        NEXT
    NEXT
    FOR i = 0 TO MAZE * 4
        FOR j = 0 TO MAZE * 4
            x = i / 4: y = j / 4: light = 0.05
            FOR t = 1 TO torches
                d = (x - torx(t)) ^ 2 + (y - tory(t)) ^ 2
                IF d < 16 THEN IF Clear(torx(t), tory(t), x, y) THEN light = light + 0.72 / (0.45 + d)
            NEXT
            d = (x - (MAZE - 1.5)) ^ 2 + (y - (MAZE - 1.2)) ^ 2
            shine(i, j) = light + 0.5 / (0.6 + d)
        NEXT
    NEXT
END SUB

' True when no wall stands between two places (their last 0.3 do not count).
FUNCTION Clear (x1, y1, x2, y2)
    d = SQR((x2 - x1) ^ 2 + (y2 - y1) ^ 2)
    Clear = -1
    FOR s = 0.15 TO d - 0.3 STEP 0.15
        IF cell(INT(x1 + (x2 - x1) * s / d), INT(y1 + (y2 - y1) * s / d)) <> 0 THEN Clear = 0: EXIT FUNCTION
    NEXT
END FUNCTION

' ---- walking -----------------------------------------------------------------------

SUB Walk
    turn = (_KEYDOWN(19712) OR _KEYDOWN(100)) - (_KEYDOWN(19200) OR _KEYDOWN(97))
    forward = (_KEYDOWN(20480) OR _KEYDOWN(115)) - (_KEYDOWN(18432) OR _KEYDOWN(119))
    IF turn <> 0 OR forward <> 0 THEN manual = time + 6
    turn = -turn * 0.045: speed = forward * 0.035
    IF time >= manual THEN Guide turn, speed
    c = COS(turn): s = SIN(turn)
    q = dirx * c - diry * s: diry = dirx * s + diry * c: dirx = q
    nx = px + dirx * speed: ny = py + diry * speed
    pad = 0.22
    IF cell(INT(nx + pad * SGN(nx - px)), INT(py)) = 0 THEN px = nx
    IF cell(INT(px), INT(ny + pad * SGN(ny - py))) = 0 THEN py = ny
    bob = bob + ABS(speed) * 6
    seen(INT(px), INT(py)) = 1
END SUB

' Heads for the neighbour cell that is one step closer to the gate.
SUB Guide (turn, speed)
    x = INT(px): y = INT(py)
    FOR hop = 1 TO 2 ' look two cells ahead, for rounder corners
        bx = x: by = y
        FOR d = 0 TO 3
            Side d, sx, sy
            IF way(x + sx, y + sy) < way(bx, by) AND cell(x + sx, y + sy) = 0 THEN bx = x + sx: by = y + sy
        NEXT
        IF hop = 1 THEN gx = bx + 0.5: gy = by + 0.5 ELSE gx = gx * 0.62 + (bx + 0.5) * 0.38: gy = gy * 0.62 + (by + 0.5) * 0.38
        x = bx: y = by
    NEXT
    a = _ATAN2(gy - py, gx - px) - _ATAN2(diry, dirx)
    IF a > PI THEN a = a - 2 * PI
    IF a < -PI THEN a = a + 2 * PI
    turn = a * 0.07
    IF turn > 0.05 THEN turn = 0.05
    IF turn < -0.05 THEN turn = -0.05
    speed = 0.032 * (1 - ABS(a) * 0.8): IF speed < 0 THEN speed = 0
END SUB

' ---- the picture ---------------------------------------------------------------------

' Light of the torches at a place, smooth between the samples; far away is darker.
FUNCTION Lit (x, y, d)
    fx = x * 4: fy = y * 4: i& = INT(fx): j& = INT(fy): sx = fx - i&: sy = fy - j&
    IF i& < 0 OR j& < 0 OR i& >= MAZE * 4 OR j& >= MAZE * 4 THEN Lit = 0: EXIT FUNCTION
    l = shine(i&, j&) * (1 - sx) * (1 - sy) + shine(i& + 1, j&) * sx * (1 - sy) + shine(i&, j& + 1) * (1 - sx) * sy + shine(i& + 1, j& + 1) * sx * sy
    Lit = (l * flicker + 0.32 / (1 + d * d * 0.7)) / (1 + d * d * 0.012)
END FUNCTION

FUNCTION Paint~& (t&, u&, v&, l)
    r = texr(t&, u&, v&) * l * 1.1: g = texg(t&, u&, v&) * l * 0.84: b = texb(t&, u&, v&) * l * 0.62
    IF r > 255 THEN r = 255
    IF g > 255 THEN g = 255
    IF b > 255 THEN b = 255
    Paint~& = _RGB32(r, g, b)
END FUNCTION

SUB CastFloor
    mid = VH / 2 + 3 * SIN(bob)
    planex = -diry * FOV: planey = dirx * FOV
    FOR y& = 0 TO VH - 1
        IF y& > mid THEN
            d = VH * 0.5 / (y& - mid + 0.5): t& = 3
        ELSE
            d = VH * 0.5 / (mid - y& + 0.5): t& = 4
        END IF
        IF d < 14 THEN
            fx = px + (dirx - planex) * d: fy = py + (diry - planey) * d
            stepx = 2 * planex * d / VW: stepy = 2 * planey * d / VW
            FOR x& = 0 TO VW - 1
                l = Lit(fx, fy, d)
                PSET (x&, y&), Paint~&(t&, INT((fx - INT(fx)) * TEX) AND 63, INT((fy - INT(fy)) * TEX) AND 63, l)
                fx = fx + stepx: fy = fy + stepy
            NEXT
        ELSE
            LINE (0, y&)-(VW - 1, y&), _RGB32(4, 3, 4)
        END IF
    NEXT
END SUB

SUB CastWalls
    mid = VH / 2 + 3 * SIN(bob)
    planex = -diry * FOV: planey = dirx * FOV
    FOR x& = 0 TO VW - 1
        k = 2 * x& / VW - 1
        rx = dirx + planex * k: ry = diry + planey * k
        IF rx = 0 THEN rx = 0.000001
        IF ry = 0 THEN ry = 0.000001
        ' step from grid line to grid line until there is a wall
        mx& = INT(px): my& = INT(py): ddx = ABS(1 / rx): ddy = ABS(1 / ry)
        IF rx < 0 THEN stx& = -1: sdx = (px - mx&) * ddx ELSE stx& = 1: sdx = (mx& + 1 - px) * ddx
        IF ry < 0 THEN sty& = -1: sdy = (py - my&) * ddy ELSE sty& = 1: sdy = (my& + 1 - py) * ddy
        DO
            IF sdx < sdy THEN
                sdx = sdx + ddx: mx& = mx& + stx&: face& = 0
            ELSE
                sdy = sdy + ddy: my& = my& + sty&: face& = 1
            END IF
        LOOP UNTIL cell(mx&, my&) <> 0
        IF face& = 0 THEN d = sdx - ddx: u = py + d * ry ELSE d = sdy - ddy: u = px + d * rx
        IF d < 0.05 THEN d = 0.05
        far(x&) = d
        h = VH / d
        y1& = INT(mid - h / 2): y2& = INT(mid + h / 2)
        a& = y1&: IF a& < 0 THEN a& = 0
        b& = y2&: IF b& > VH - 1 THEN b& = VH - 1
        t& = cell(mx&, my&) - 1: u& = INT((u - INT(u)) * TEX) AND 63
        ' light just in front of the wall
        l = Lit(px + rx * (d - 0.06), py + ry * (d - 0.06), d)
        IF face& THEN l = l * 0.8
        IF t& = 2 THEN l = 1.6 + 0.3 * SIN(time * 3)
        FOR y& = a& TO b&
            PSET (x&, y&), Paint~&(t&, u&, INT((y& - y1&) / h * TEX) AND 63, l)
        NEXT
    NEXT
END SUB

' A torch is a flame of soft dots that always faces the walker.
SUB DrawTorches
    planex = -diry * FOV: planey = dirx * FOV
    det = 1 / (planex * diry - dirx * planey)
    FOR i = 1 TO torches
        rx = torx(i) - px: ry = tory(i) - py
        sidew = det * (diry * rx - dirx * ry): d = det * (planex * ry - planey * rx)
        IF d > 0.25 AND d < 12 THEN
            sx = VW / 2 * (1 + sidew / d): size = VH / d
            IF sx > -40 AND sx < VW + 40 THEN
                x& = INT(sx): IF x& < 0 THEN x& = 0
                IF x& > VW - 1 THEN x& = VW - 1
                IF far(x&) > d - 0.35 THEN
                    y = VH / 2 + 3 * SIN(bob) - size * 0.06
                    LINE (sx - size * 0.012, y)-(sx + size * 0.012, y + size * 0.14), _RGB32(44, 28, 18), BF
                    FOR k = 0 TO 6
                        w = SIN(time * 9 + i * 3 + k) * size * 0.006 * k
                        r = size * 0.034 * (1 - k / 8)
                        Blob sx + w, y - k * size * 0.017, r * 2.2, 255, 90 + k * 8, 20, 40
                        Blob sx + w, y - k * size * 0.017, r, 255, 235 - k * 16, 120 - k * 12, 190
                    NEXT
                    Blob sx, y - size * 0.03, size * 0.2, 255, 120, 40, 26
                END IF
            END IF
        END IF
    NEXT
END SUB

' A round soft spot of light.
SUB Blob (cx, cy, r, red, green, blue, strength)
    IF r < 0.7 THEN r = 0.7
    FOR y = INT(cy - r) TO INT(cy + r)
        FOR x = INT(cx - r) TO INT(cx + r)
            d = ((x - cx) ^ 2 + (y - cy) ^ 2) / (r * r)
            IF d < 1 THEN PSET (x, y), _RGBA32(red, green, blue, strength * (1 - d))
        NEXT
    NEXT
END SUB

SUB DrawMap
    s = 7: ox = VW * ZOOM - MAZE * s - 14: oy = 14
    LINE (ox - 4, oy - 4)-(ox + MAZE * s + 3, oy + MAZE * s + 3), _RGBA32(0, 0, 0, 150), BF
    FOR x = 0 TO MAZE - 1
        FOR y = 0 TO MAZE - 1
            c~& = 0
            IF cell(x, y) <> 0 THEN c~& = _RGBA32(150, 130, 110, 150)
            IF seen(x, y) THEN c~& = _RGBA32(255, 170, 70, 90)
            IF cell(x, y) = 3 THEN c~& = _RGB32(90, 220, 255)
            IF c~& THEN LINE (ox + x * s, oy + y * s)-(ox + x * s + s - 1, oy + y * s + s - 1), c~&, BF
        NEXT
    NEXT
    CIRCLE (ox + px * s, oy + py * s), 3, _RGB32(255, 255, 255)
    PAINT (ox + px * s, oy + py * s), _RGB32(255, 255, 255)
    LINE (ox + px * s, oy + py * s)-(ox + (px + dirx * 1.8) * s, oy + (py + diry * 1.8) * s), _RGB32(255, 255, 255)
END SUB

' ---- textures: 0 brick, 1 mossy stone, 2 gate, 3 floor, 4 ceiling -------------------

SUB PaintTextures
    FOR y = 0 TO TEX - 1
        FOR x = 0 TO TEX - 1
            n = Noise(x, y, 8) * 0.55 + Noise(x + 40, y, 16) * 0.3 + Noise(x, y + 40, 32) * 0.15
            ' brick: rows of 16, every other row shifted
            row = y \ 16: bx = (x + 16 * (row AND 1)) MOD 32: byy = y MOD 16
            edge = 1: IF bx < 2 OR byy < 2 THEN edge = 0.35
            IF bx = 2 OR byy = 2 THEN edge = 1.25
            tint = 0.8 + 0.4 * Hash(row, ((x + 16 * (row AND 1)) \ 32) MOD 2)
            k = edge * (0.55 + 0.7 * n) * tint
            Texel 0, x, y, 176 * k, 104 * k, 78 * k
            ' stone blocks with moss in the wet places
            bx = x MOD 32: byy = (y + 32 * ((x \ 32) AND 1) * 0.5) MOD 32
            edge = 1: IF bx < 2 OR byy < 2 THEN edge = 0.4
            IF bx = 2 OR byy = 2 THEN edge = 1.2
            k = edge * (0.5 + 0.8 * n): m = Noise(x + 9, y + 21, 8) * 1.6 - 0.75: IF m < 0 THEN m = 0
            IF m > 1 THEN m = 1
            Texel 1, x, y, (140 - 70 * m) * k, (138 - 10 * m) * k, (128 - 80 * m) * k
            ' the gate: rings of light
            d = SQR((x - 31.5) ^ 2 + (y - 31.5) ^ 2): g = 0.5 + 0.5 * SIN(d * 0.55)
            IF d > 30 THEN g = 0.12
            Texel 2, x, y, 40 + 60 * g, 120 + 120 * g, 170 + 180 * g
            ' floor slabs and rough ceiling
            edge = 1: IF x MOD 32 < 1 OR y MOD 32 < 1 THEN edge = 0.45
            k = edge * (0.45 + 0.75 * n)
            Texel 3, x, y, 132 * k, 118 * k, 104 * k
            k = 0.35 + 0.7 * n
            Texel 4, x, y, 96 * k, 86 * k, 80 * k
        NEXT
    NEXT
END SUB

SUB Texel (t, x, y, r, g, b)
    texr(t, x, y) = r: texg(t, x, y) = g: texb(t, x, y) = b
END SUB

FUNCTION Hash (x, y)
    q = SIN(x * 127.1 + y * 311.7) * 43758.5453
    Hash = q - INT(q)
END FUNCTION

' Smooth noise that repeats after TEX pixels, "cells" squares across.
FUNCTION Noise (x, y, cells)
    fx = x / TEX * cells: fy = y / TEX * cells
    i = INT(fx): j = INT(fy): sx = fx - i: sy = fy - j
    sx = sx * sx * (3 - 2 * sx): sy = sy * sy * (3 - 2 * sy)
    i = i MOD cells: j = j MOD cells: i2 = (i + 1) MOD cells: j2 = (j + 1) MOD cells
    a = Hash(i, j) + (Hash(i2, j) - Hash(i, j)) * sx
    b = Hash(i, j2) + (Hash(i2, j2) - Hash(i, j2)) * sx
    Noise = a + (b - a) * sy
END FUNCTION
