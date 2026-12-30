' Neon Rush: an arcade racer with a road of hills and bends, drawn strip by
' strip like the classics of the 80s. Pass the traffic, stay on the road.
' With no key pressed the car drives itself.
' Keys: Left/Right = steer, Up = gas, Down = brake, Space = turbo, Esc = quit.
CONST SCRW = 960, SCRH = 600, HORIZON = 285
CONST PIECES = 1600, PIECELEN = 200, SEEN = 170, ROADW = 2000, CAMH = 1000, DEPTH = 0.92
CONST CARS = 46, TOPSPEED = 9600, PLAYERZ = 1000, NPART = 160, PI = 3.14159265

SCREEN _NEWIMAGE(SCRW, SCRH, 32)
_TITLE "QBNex Neon Rush"
RANDOMIZE USING 5
' road: bend and height of every segment
DIM SHARED bend(PIECES), hill(PIECES)
' traffic: distance, lane, speed, colour
DIM SHARED tz(CARS), tx(CARS), tv(CARS), tc(CARS) AS LONG
' projected strips of this frame: centre, half width, height, scale, clip line
DIM SHARED px(SEEN), pw(SEEN), py(SEEN), ps(SEEN), clip(SEEN)
DIM SHARED sx(NPART), sy(NPART), svx(NPART), svy(NPART), slife(NPART)
DIM SHARED sky&, trackz, carx, speed, turbo, lean, shake, score&, frame&, manual&

BuildRoad
sky& = PaintSky&
FOR i = 1 TO CARS
    tz(i) = i * PIECES * PIECELEN / CARS: tx(i) = INT(RND * 3) * 0.62 - 0.62
    tv(i) = 3000 + RND * 2600: tc(i) = 1 + INT(RND * 4)
NEXT
turbo = 1
DO
    frame& = frame& + 1
    Drive
    MoveTraffic
    DrawRoad
    DrawSparks
    DrawPlayer
    DrawPanel
    _DISPLAY
    _LIMIT 60
LOOP UNTIL _KEYDOWN(27)
SYSTEM

' ---- the road ------------------------------------------------------------------

SUB BuildRoad
    h = 0
    FOR i = 0 TO PIECES - 1
        t = i / PIECES * 2 * PI
        bend(i) = 2.4 * SIN(t * 7) * SIN(t * 3 + 1) + 1.6 * SIN(t * 13 + 2) * SIN(t * 2)
        hill(i) = 1500 * SIN(t * 9) * SIN(t * 2 + 0.6) + 800 * SIN(t * 17) + 900 * SIN(t * 4)
    NEXT
    bend(PIECES) = bend(0): hill(PIECES) = hill(0)
END SUB

FUNCTION HillAt (z)
    i& = INT(z / PIECELEN) MOD PIECES
    f = z / PIECELEN - INT(z / PIECELEN)
    HillAt = hill(i&) + (hill(i& + 1) - hill(i&)) * f
END FUNCTION

' ---- the game ------------------------------------------------------------------

SUB Drive STATIC
    piece& = INT((trackz + PLAYERZ) / PIECELEN) MOD PIECES
    steer = _KEYDOWN(19200) - _KEYDOWN(19712): gas = -_KEYDOWN(18432): brake = -_KEYDOWN(20480): boost = -_KEYDOWN(32)
    IF steer <> 0 OR gas OR brake OR boost THEN manual& = frame& + 300
    IF frame& >= manual& THEN Autopilot piece&, steer, gas, brake, boost

    limit = TOPSPEED
    IF boost AND turbo > 0.02 THEN limit = TOPSPEED * 1.35: turbo = turbo - 0.006: Spark 2
    IF turbo < 1 THEN turbo = turbo + 0.0014
    IF gas OR boost THEN speed = speed + (limit - speed) * 0.018 ELSE speed = speed * 0.992
    IF brake THEN speed = speed * 0.955
    IF ABS(carx) > 1.05 AND speed > 3200 THEN speed = speed * 0.965: shake = 3: Spark 1

    k = speed / TOPSPEED
    lean = lean + (steer - lean) * 0.16
    carx = carx + lean * 0.034 * k - bend(piece&) * 0.0068 * k * k ' the bend pushes outward
    IF carx > 1.7 THEN carx = 1.7
    IF carx < -1.7 THEN carx = -1.7
    trackz = trackz + speed / 60
    IF trackz >= PIECES * PIECELEN THEN trackz = trackz - PIECES * PIECELEN
    score& = score& + speed / 600
    shake = shake * 0.85
END SUB

' Looks for the lane with the most room ahead and steers there.
SUB Autopilot (piece&, steer, gas, brake, boost)
    best = -1: goal = carx
    FOR lane = -1 TO 1
        free = 9000
        FOR i = 1 TO CARS
            d = Ahead(tz(i))
            IF ABS(tx(i) - lane * 0.62) < 0.45 AND d < free AND d > -300 THEN free = d
        NEXT
        free = free - ABS(lane * 0.62 - carx) * 900
        IF free > best THEN best = free: goal = lane * 0.62
    NEXT
    steer = (goal - carx) * 3.2 + bend(piece&) * 0.2 * speed / TOPSPEED
    IF steer > 1 THEN steer = 1
    IF steer < -1 THEN steer = -1
    gas = 1: brake = 0: boost = 0
    IF best < 700 THEN gas = 0: brake = 1
    IF best > 6000 AND ABS(bend(piece&)) < 1.4 AND turbo > 0.8 THEN boost = 1
END SUB

' Distance from the player's car to a place on the track, the short way round.
FUNCTION Ahead (z)
    d = z - trackz - PLAYERZ
    IF d < -PIECES * PIECELEN / 2 THEN d = d + PIECES * PIECELEN
    IF d > PIECES * PIECELEN / 2 THEN d = d - PIECES * PIECELEN
    Ahead = d
END FUNCTION

SUB MoveTraffic
    FOR i = 1 TO CARS
        was = Ahead(tz(i))
        tz(i) = tz(i) + tv(i) / 60
        IF tz(i) >= PIECES * PIECELEN THEN tz(i) = tz(i) - PIECES * PIECELEN
        d = Ahead(tz(i))
        IF was > 0 AND d - speed / 60 <= 0 AND was < 2000 THEN
            IF ABS(tx(i) - carx) < 0.42 THEN
                speed = tv(i) * 0.7: shake = 14
                FOR k = 1 TO 6: Spark 3: NEXT
                IF frame& < manual& THEN SOUND 90, 2
            ELSE
                score& = score& + 100
            END IF
        END IF
    NEXT
END SUB

' ---- the picture ---------------------------------------------------------------

' The sky is painted once: a gradient, stars, a striped sun and two mountain chains.
FUNCTION PaintSky&
    s& = _NEWIMAGE(SCRW * 2, HORIZON + 120, 32)
    _DEST s&
    FOR y = 0 TO HORIZON + 119
        k = y / HORIZON: IF k > 1 THEN k = 1
        LINE (0, y)-(SCRW * 2, y), _RGB32(12 + 150 * k ^ 2.2, 6 + 38 * k ^ 3, 38 + 92 * k ^ 1.3)
    NEXT
    FOR i = 1 TO 420
        k = 80 + RND * 175
        PSET (RND * SCRW * 2, RND ^ 1.4 * HORIZON * 0.8), _RGBA32(255, 235, 255, k)
    NEXT
    FOR copy = 0 TO 1
        cx = SCRW / 2 + copy * SCRW: cy = HORIZON - 62: r = 118
        FOR y = -r - 70 TO r
            FOR x = -r - 70 TO r + 70
                d = SQR(x * x + y * y)
                k = (y + r) / (2 * r)
                gapy = (y + r) / 15.5: gap = 0
                IF k > 0.45 AND gapy - INT(gapy) < (k - 0.4) * 0.95 THEN gap = 1
                IF d <= r AND gap = 0 THEN
                    PSET (cx + x, cy + y), _RGB32(255, 226 - 170 * k, 96 + 74 * k)
                ELSEIF d > r AND d < r + 70 THEN
                    PSET (cx + x, cy + y), _RGBA32(255, 70, 150, 90 * (1 - (d - r) / 70) ^ 2)
                END IF
            NEXT
        NEXT
    NEXT
    Mountains 0.8, 74, 5, _RGB32(58, 22, 92), _RGB32(150, 60, 190)
    Mountains 2.6, 46, 11, _RGB32(24, 10, 52), _RGB32(60, 200, 240)
    _DEST 0
    PaintSky& = s&
END FUNCTION

' One chain of peaks with a bright ridge; it repeats after SCRW pixels.
SUB Mountains (phase, size, peaks, body~&, ridge~&)
    FOR x = 0 TO SCRW * 2 - 1
        t = x / SCRW * 2 * PI
        h = Peak(t * peaks / 2 + phase) * 0.55 + Peak(t * peaks * 1.5 + phase * 2) * 0.3 + Peak(t * peaks * 4 + phase) * 0.15
        y = HORIZON + 6 - h * size
        LINE (x, y)-(x, HORIZON + 119), body~&
        LINE (x, y)-(x, y + 1), ridge~&
    NEXT
END SUB

' A sharp peak where the sine has a round one: 0 to 1 in straight lines.
FUNCTION Peak (angle)
    k = angle / (2 * PI)
    Peak = 1 - ABS(2 * (k - INT(k)) - 1)
END FUNCTION

SUB DrawRoad STATIC
    near& = INT(trackz / PIECELEN): part = trackz / PIECELEN - near&
    camy = CAMH + HillAt(trackz + PLAYERZ)
    drift = drift + bend(near& MOD PIECES) * speed / TOPSPEED * 1.1
    drift = drift - INT(drift / SCRW) * SCRW
    jolt = (RND - 0.5) * shake
    pitch = (HillAt(trackz + 4000) - HillAt(trackz + PLAYERZ)) * -0.012
    _PUTIMAGE (0, jolt + pitch - 20), sky&, 0, (drift, 0)-(drift + SCRW - 1, HORIZON + 119)
    LINE (0, HORIZON + 60)-(SCRW, SCRH), _RGB32(16, 6, 34), BF

    ' project the strips from near to far; a hill hides what lies behind it
    curve = 0: slide = -bend(near& MOD PIECES) * part: low = SCRH
    FOR n = 0 TO SEEN
        z = (n - part) * PIECELEN + 260
        IF z < 60 THEN z = 60
        s = DEPTH / z
        ps(n) = s
        px(n) = SCRW / 2 + (curve - carx * ROADW) * s * SCRW / 2
        py(n) = HORIZON + jolt + pitch + (camy - hill((near& + n) MOD PIECES)) * s * SCRH / 2
        pw(n) = ROADW * s * SCRW / 2
        clip(n) = low
        IF py(n) < low THEN low = py(n)
        curve = curve + slide: slide = slide + bend((near& + n) MOD PIECES)
    NEXT
    ' and paint them from far to near, with what stands on them
    FOR n = SEEN - 1 TO 0 STEP -1
        IF py(n) > py(n + 1) AND py(n + 1) < clip(n) + 1 THEN Strip n, near& + n
        Scenery n, near& + n
        Traffic n, near& + n
    NEXT
END SUB

SUB Strip (n, piece&)
    fog = n / SEEN: fog = fog * fog
    IF (piece& \ 4) AND 1 THEN lit = 1 ELSE lit = 0
    ground~& = Mix~&(18 + 14 * lit, 8 + 4 * lit, 40 + 22 * lit, fog)
    tar~& = Mix~&(30 + 6 * lit, 26 + 6 * lit, 48 + 10 * lit, fog)
    IF lit THEN edge~& = Mix~&(255, 40, 150, fog * 0.5) ELSE edge~& = Mix~&(60, 230, 255, fog * 0.5)
    y1 = INT(py(n + 1)): y2 = INT(py(n)): IF y2 > SCRH - 1 THEN y2 = SCRH - 1
    FOR y = y1 TO y2
        k = (y - py(n + 1)) / (py(n) - py(n + 1)): IF k < 0 THEN k = 0
        IF k > 1 THEN k = 1
        x = px(n + 1) + (px(n) - px(n + 1)) * k: w = pw(n + 1) + (pw(n) - pw(n + 1)) * k
        LINE (0, y)-(SCRW - 1, y), ground~&
        LINE (x - w * 1.09, y)-(x + w * 1.09, y), edge~&
        LINE (x - w, y)-(x + w, y), tar~&
        IF lit THEN
            LINE (x - w * 0.345, y)-(x - w * 0.32, y), _RGB32(200, 190, 240)
            LINE (x + w * 0.32, y)-(x + w * 0.345, y), _RGB32(200, 190, 240)
        END IF
    NEXT
    ' neon lines across the ground every eighth segment
    IF piece& MOD 8 = 0 THEN
        c~& = _RGBA32(190, 60, 255, 150 * (1 - fog))
        LINE (0, y2)-(px(n) - pw(n) * 1.09, y2), c~&: LINE (px(n) + pw(n) * 1.09, y2)-(SCRW, y2), c~&
    END IF
END SUB

FUNCTION Mix~& (r, g, b, k)
    Mix~& = _RGB32(r + (120 - r) * k, g + (36 - g) * k, b + (124 - b) * k)
END FUNCTION

' Palm trees and glowing gates beside the road.
SUB Scenery (n, piece&)
    s = ps(n) * SCRW / 2
    IF py(n) > clip(n) + 2 OR s < 0.004 THEN EXIT SUB
    IF piece& MOD 90 = 0 THEN
        h = 2300 * s: w = pw(n) * 1.28
        FOR k = 0 TO 2
            c~& = _RGBA32(80 + 170 * (k = 1) * -1, 240 - 70 * k, 255, 120 + 60 * k)
            Beam px(n) - w, py(n), px(n) - w * 0.92, py(n) - h, 70 * s * (3 - k) / 2, c~&
            Beam px(n) + w, py(n), px(n) + w * 0.92, py(n) - h, 70 * s * (3 - k) / 2, c~&
            Beam px(n) - w * 0.94, py(n) - h, px(n) + w * 0.94, py(n) - h, 70 * s * (3 - k) / 2, c~&
        NEXT
    ELSEIF piece& MOD 10 = 0 THEN
        side = 1: IF (piece& \ 10) AND 1 THEN side = -1
        Palm px(n) + side * pw(n) * (1.5 + (piece& MOD 7) * 0.13), py(n), 1500 * s, side
    END IF
END SUB

SUB Palm (x, y, size, side)
    IF size < 3 OR x < -size OR x > SCRW + size THEN EXIT SUB
    ink~& = _RGB32(14, 4, 26): rim~& = _RGB32(255, 60, 160)
    tx = x - side * size * 0.16: ty = y - size
    Beam x, y, x - side * size * 0.03, y - size * 0.5, size * 0.035, ink~&
    Beam x - side * size * 0.03, y - size * 0.5, tx, ty, size * 0.028, ink~&
    FOR k = 0 TO 7
        a = k / 8 * 2 * PI + 0.2
        lx = tx: ly = ty
        FOR j = 1 TO 4
            nx = tx + COS(a) * size * 0.12 * j: ny = ty + SIN(a) * size * 0.05 * j + size * 0.021 * j * j - size * 0.04
            Beam lx, ly, nx, ny, size * 0.028 * (1 - j / 6), ink~&
            IF size > 60 THEN LINE (lx, ly - size * 0.012)-(nx, ny - size * 0.012), rim~&
            lx = nx: ly = ny
        NEXT
    NEXT
END SUB

' A thick line, drawn as two triangles side by side.
SUB Beam (x1, y1, x2, y2, w, c~&)
    d = SQR((x2 - x1) ^ 2 + (y2 - y1) ^ 2)
    IF d < 0.5 THEN EXIT SUB
    nx = -(y2 - y1) / d * (w / 2 + 0.5): ny = (x2 - x1) / d * (w / 2 + 0.5)
    Quad x1 + nx, y1 + ny, x2 + nx, y2 + ny, x2 - nx, y2 - ny, x1 - nx, y1 - ny, c~&
END SUB

' A filled four-sided shape: a one-pixel picture stretched over two triangles.
SUB Quad (x1, y1, x2, y2, x3, y3, x4, y4, c~&) STATIC
    IF dot& = 0 THEN dot& = _NEWIMAGE(1, 1, 32)
    was& = _DEST: _DEST dot&: _DONTBLEND dot&: PSET (0, 0), c~&: _BLEND dot&: _DEST was&
    _MAPTRIANGLE (0, 0)-(0, 0)-(0, 0), dot& TO(x1, y1)-(x2, y2)-(x3, y3)
    _MAPTRIANGLE (0, 0)-(0, 0)-(0, 0), dot& TO(x1, y1)-(x3, y3)-(x4, y4)
END SUB

SUB Traffic (n, piece&)
    s = ps(n) * SCRW / 2
    IF py(n) > clip(n) + 3 THEN EXIT SUB
    FOR i = 1 TO CARS
        IF INT(tz(i) / PIECELEN) = piece& MOD PIECES AND n > 3 THEN
            SELECT CASE tc(i)
                CASE 1: r = 40: g = 200: b = 255
                CASE 2: r = 255: g = 190: b = 50
                CASE 3: r = 90: g = 255: b = 150
                CASE 4: r = 200: g = 110: b = 255
            END SELECT
            Car px(n) + tx(i) * pw(n), py(n), 720 * s, r, g, b, 0
        END IF
    NEXT
END SUB

' A car from behind: x, y is the middle of its shadow, w its width.
SUB Car (x, y, w, r, g, b, tilt)
    IF w < 2 THEN EXIT SUB
    h = w * 0.36: t = tilt * w * 0.07
    Quad x - w * 0.56, y - h * 0.05, x + w * 0.56, y - h * 0.05, x + w * 0.5, y + h * 0.12, x - w * 0.5, y + h * 0.12, _RGBA32(0, 0, 0, 150)
    ' wheels
    LINE (x - w * 0.46, y - h * 0.4)-(x - w * 0.3, y), _RGB32(8, 8, 14), BF
    LINE (x + w * 0.3, y - h * 0.4)-(x + w * 0.46, y), _RGB32(8, 8, 14), BF
    ' body, darker below, and the cabin
    Quad x - w * 0.5, y - h * 0.62, x + w * 0.5, y - h * 0.62, x + w * 0.48, y - h * 0.16, x - w * 0.48, y - h * 0.16, _RGB32(r * 0.42, g * 0.42, b * 0.42)
    Quad x - w * 0.44 + t, y - h * 0.84, x + w * 0.44 + t, y - h * 0.84, x + w * 0.5, y - h * 0.58, x - w * 0.5, y - h * 0.58, _RGB32(r, g, b)
    Quad x - w * 0.26 + t * 1.8, y - h * 1.32, x + w * 0.26 + t * 1.8, y - h * 1.32, x + w * 0.38 + t, y - h * 0.82, x - w * 0.38 + t, y - h * 0.82, _RGB32(r * 0.6, g * 0.6, b * 0.6)
    Quad x - w * 0.22 + t * 1.7, y - h * 1.24, x + w * 0.22 + t * 1.7, y - h * 1.24, x + w * 0.32 + t, y - h * 0.88, x - w * 0.32 + t, y - h * 0.88, _RGB32(20, 14, 44)
    ' lights with a glow
    LINE (x - w * 0.46, y - h * 0.56)-(x - w * 0.24, y - h * 0.4), _RGB32(255, 50, 80), BF
    LINE (x + w * 0.24, y - h * 0.56)-(x + w * 0.46, y - h * 0.4), _RGB32(255, 50, 80), BF
    IF w > 26 THEN
        LINE (x - w * 0.52, y - h * 0.64)-(x - w * 0.18, y - h * 0.32), _RGBA32(255, 40, 90, 70), BF
        LINE (x + w * 0.18, y - h * 0.64)-(x + w * 0.52, y - h * 0.32), _RGBA32(255, 40, 90, 70), BF
        LINE (x - w * 0.13, y - h * 0.5)-(x + w * 0.13, y - h * 0.3), _RGB32(230, 230, 240), BF
    END IF
END SUB

SUB DrawPlayer
    x = SCRW / 2 + lean * 26 + (RND - 0.5) * shake: y = SCRH - 34 + (RND - 0.5) * (shake + speed / TOPSPEED * 1.6)
    ' the road below reflects the neon under the car
    FOR k = 1 TO 5
        Quad x - 90 - k * 9, y - 8, x + 90 + k * 9, y - 8, x + 78 + k * 12, y + 6 + k * 3, x - 78 - k * 12, y + 6 + k * 3, _RGBA32(255, 40, 160, 26)
    NEXT
    Car x, y, 208, 255, 45, 130, -lean
END SUB

SUB Spark (kind)
    FOR i = 1 TO NPART
        IF slife(i) <= 0 THEN
            side = 1: IF RND < 0.5 THEN side = -1
            sx(i) = SCRW / 2 + lean * 26 + side * (58 + RND * 14): sy(i) = SCRH - 42
            svx(i) = side * RND * 3 * kind: svy(i) = -RND * 3 * kind: slife(i) = 1
            EXIT SUB
        END IF
    NEXT
END SUB

SUB DrawSparks
    FOR i = 1 TO NPART
        IF slife(i) > 0 THEN
            sx(i) = sx(i) + svx(i): sy(i) = sy(i) + svy(i) + 3: svy(i) = svy(i) + 0.25: slife(i) = slife(i) - 0.04
            LINE (sx(i), sy(i))-(sx(i) - svx(i) * 2, sy(i) - svy(i) * 2 - 6), _RGBA32(255, 120 + 130 * slife(i), 90, 255 * slife(i))
            CIRCLE (sx(i), sy(i)), 1.5, _RGBA32(255, 220, 160, 200 * slife(i))
        END IF
    NEXT
END SUB

SUB DrawPanel
    kmh = INT(speed / 40)
    LINE (18, 18)-(214, 78), _RGBA32(10, 4, 28, 170), BF
    LINE (18, 18)-(214, 78), _RGB32(60, 230, 255), B
    Big 30, 26, RIGHT$("  " + LTRIM$(STR$(kmh)), 3), 3, _RGB32(255, 255, 255)
    Big 112, 44, "KM/H", 1, _RGB32(60, 230, 255)
    LINE (112, 64)-(204, 70), _RGB32(50, 30, 80), BF
    IF turbo > 0 THEN LINE (112, 64)-(112 + 92 * turbo, 70), _RGB32(255, 60, 160), BF
    s$ = RIGHT$("0000000" + LTRIM$(STR$(score&)), 7)
    LINE (SCRW - 214, 18)-(SCRW - 18, 62), _RGBA32(10, 4, 28, 170), BF
    LINE (SCRW - 214, 18)-(SCRW - 18, 62), _RGB32(255, 60, 160), B
    Big SCRW - 204, 24, s$, 2, _RGB32(255, 220, 120)
    IF frame& >= manual& AND (frame& \ 40) AND 1 THEN Big SCRW / 2 - 124, 92, "ARROWS TO DRIVE", 2, _RGB32(255, 255, 255)
END SUB

' Text in the 8x16 font, enlarged.
SUB Big (x, y, t$, size, c~&)
    p& = _NEWIMAGE(LEN(t$) * 8, 16, 32)
    _DEST p&
    COLOR c~&, 0
    _PRINTSTRING (0, 0), t$
    _DEST 0
    _PUTIMAGE (x, y)-(x + LEN(t$) * 8 * size - 1, y + 16 * size - 1), p&, 0
    _FREEIMAGE p&
END SUB
