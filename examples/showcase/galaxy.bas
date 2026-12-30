' Two galaxies collide: 24,000 stars circle two heavy cores that pull at each
' other. The long arms and the bridge between the galaxies are not drawn, they
' are what gravity does to the discs. Stars add up as light in a floating-point
' picture that is spread out for the glow and developed like a photograph.
' Mouse: drag to turn, wheel to zoom. Keys: Space = start again, Esc = quit.
DEFSNG A-Z
CONST SCRW = 960, SCRH = 600, PI = 3.14159265
CONST STARS = 24000, CORES = 2, DT = 0.016, SOFTEN = 0.045
CONST BLW = SCRW \ 4, BLH = SCRH \ 4, RADIUS = 5 '   the glow: a small blurred copy

SCREEN _NEWIMAGE(SCRW, SCRH, 32)
_TITLE "QBNex colliding galaxies"
DIM SHARED x(STARS), y(STARS), z(STARS), vx(STARS), vy(STARS), vz(STARS)
DIM SHARED sr(STARS), sg(STARS), sb(STARS)
DIM SHARED cx(CORES), cy(CORES), cz(CORES), cvx(CORES), cvy(CORES), cvz(CORES), mass(CORES)
DIM SHARED hr(SCRW - 1, SCRH - 1), hg(SCRW - 1, SCRH - 1), hb(SCRW - 1, SCRH - 1)
DIM SHARED gr(BLW - 1, BLH - 1), gg(BLW - 1, BLH - 1), gb(BLW - 1, BLH - 1), tmp(BLW - 1, BLH - 1)
DIM SHARED tone(4095) AS LONG, yaw, pitch, zoom
FOR i = 0 TO 4095: tone(i) = 255 * (1 - EXP(-i / 1024 * 2.6)) ^ 0.75: NEXT

yaw = 0.5: pitch = 0.95: zoom = 150
Setup
DO
    Turn
    Gravity
    Expose
    Develop
    _DISPLAY
    _LIMIT 60
    k$ = INKEY$
    IF k$ = " " THEN Setup
LOOP UNTIL k$ = CHR$(27)
SYSTEM

SUB Setup
    RANDOMIZE USING 11
    ' cores: mass, place, velocity; a fly-by that ends in a merger
    mass(1) = 1: cx(1) = -1.55: cy(1) = 0.1: cz(1) = -0.55: cvx(1) = 0.36: cvy(1) = 0: cvz(1) = 0.14
    mass(2) = 0.62: cx(2) = 2.5: cy(2) = -0.16: cz(2) = 0.9: cvx(2) = -0.58: cvy(2) = 0: cvz(2) = -0.22
    n = STARS * 0.62
    Disc 1, 1, n, 1.35, 0.25, 0.1, 1
    Disc 2, n + 1, STARS, 0.95, -0.7, 0.5, 1
END SUB

' A flat disc of stars on circular orbits around core c, tilted around two axes.
SUB Disc (c, first, last, size, tiltx, tiltz, way)
    FOR i = first TO last
        d = 0.06 + size * RND ^ 1.45
        ph = RND * 2 * PI
        h = (RND + RND + RND - 1.5) * 0.035
        s = way * SQR(mass(c) * d * d / (d * d + SOFTEN) ^ 1.5) ' speed of a circular orbit
        px = d * COS(ph): py = h: pz = d * SIN(ph)
        wx = -s * SIN(ph): wy = 0: wz = s * COS(ph)
        Tilt px, py, pz, tiltx, tiltz
        Tilt wx, wy, wz, tiltx, tiltz
        x(i) = cx(c) + px: y(i) = cy(c) + py: z(i) = cz(c) + pz
        vx(i) = cvx(c) + wx: vy(i) = cvy(c) + wy: vz(i) = cvz(c) + wz
        ' old yellow stars in the middle, young blue ones and pink clouds outside
        k = d / size: IF k > 1 THEN k = 1
        b = 0.035 + 0.05 * RND * RND
        IF RND < 0.02 THEN b = b * 6
        IF c = 1 THEN
            sr(i) = b * (1.25 - 0.85 * k): sg(i) = b * (0.85 - 0.2 * k): sb(i) = b * (0.5 + 0.9 * k)
        ELSE
            sr(i) = b * (1.3 - 0.35 * k): sg(i) = b * (0.8 - 0.35 * k): sb(i) = b * (0.5 + 0.25 * k)
        END IF
        IF RND < 0.05 * k THEN sr(i) = b * 2.6: sg(i) = b * 0.5: sb(i) = b * 1.3
    NEXT
END SUB

SUB Tilt (px, py, pz, ax, az)
    q = py * COS(ax) - pz * SIN(ax): pz = py * SIN(ax) + pz * COS(ax): py = q
    q = px * COS(az) - py * SIN(az): py = px * SIN(az) + py * COS(az): px = q
END SUB

SUB Turn STATIC
    dragged = 0
    DO WHILE _MOUSEINPUT
        zoom = zoom * 0.9 ^ _MOUSEWHEEL
        IF _MOUSEBUTTON(1) AND held THEN
            yaw = yaw + (_MOUSEX - mx) * 0.006: pitch = pitch + (_MOUSEY - my) * 0.006
        END IF
        held = _MOUSEBUTTON(1): mx = _MOUSEX: my = _MOUSEY
    LOOP
    IF zoom < 40 THEN zoom = 40
    IF zoom > 900 THEN zoom = 900
    IF held = 0 THEN yaw = yaw + 0.0022
END SUB

' One step of everything: the cores pull at each other and at every star.
SUB Gravity
    dx = cx(2) - cx(1): dy = cy(2) - cy(1): dz = cz(2) - cz(1)
    q = dx * dx + dy * dy + dz * dz + 0.12
    k = DT / (q * SQR(q))
    cvx(1) = cvx(1) + dx * k * mass(2): cvy(1) = cvy(1) + dy * k * mass(2): cvz(1) = cvz(1) + dz * k * mass(2)
    cvx(2) = cvx(2) - dx * k * mass(1): cvy(2) = cvy(2) - dy * k * mass(1): cvz(2) = cvz(2) - dz * k * mass(1)
    ' the haloes of real galaxies brake each other when they overlap
    brake = 0.35 * DT * EXP(-q * 1.6)
    wx = (cvx(1) * mass(1) + cvx(2) * mass(2)) / (mass(1) + mass(2))
    wy = (cvy(1) * mass(1) + cvy(2) * mass(2)) / (mass(1) + mass(2))
    wz = (cvz(1) * mass(1) + cvz(2) * mass(2)) / (mass(1) + mass(2))
    FOR c = 1 TO CORES
        cvx(c) = cvx(c) + (wx - cvx(c)) * brake: cvy(c) = cvy(c) + (wy - cvy(c)) * brake: cvz(c) = cvz(c) + (wz - cvz(c)) * brake
        cx(c) = cx(c) + cvx(c) * DT: cy(c) = cy(c) + cvy(c) * DT: cz(c) = cz(c) + cvz(c) * DT
    NEXT
    ax = cx(1): ay = cy(1): az = cz(1): bx = cx(2): by = cy(2): bz = cz(2)
    ma = mass(1) * DT: mb = mass(2) * DT
    FOR i = 1 TO STARS
        dx = ax - x(i): dy = ay - y(i): dz = az - z(i)
        q = dx * dx + dy * dy + dz * dz + SOFTEN
        ka = ma / (q * SQR(q))
        ex = bx - x(i): ey = by - y(i): ez = bz - z(i)
        q = ex * ex + ey * ey + ez * ez + SOFTEN
        kb = mb / (q * SQR(q))
        vx(i) = vx(i) + dx * ka + ex * kb: vy(i) = vy(i) + dy * ka + ey * kb: vz(i) = vz(i) + dz * ka + ez * kb
        x(i) = x(i) + vx(i) * DT: y(i) = y(i) + vy(i) * DT: z(i) = z(i) + vz(i) * DT
    NEXT
END SUB

' Adds the light of every star to the picture.
SUB Expose
    ERASE hr, hg, hb
    ca = COS(yaw): sa = SIN(yaw): cp = COS(pitch): sp = SIN(pitch)
    FOR i = 1 TO STARS
        px = x(i) * ca - z(i) * sa: q = x(i) * sa + z(i) * ca
        py = y(i) * cp - q * sp: pz = y(i) * sp + q * cp + 6
        IF pz > 0.4 THEN
            k = zoom * 6 / pz
            fx = SCRW / 2 + px * k: fy = SCRH / 2 - py * k
            IF fx >= 0 AND fy >= 0 AND fx < SCRW - 1 AND fy < SCRH - 1 THEN
                ' shared between the four pixels around the star, so it moves smoothly
                a& = INT(fx): b& = INT(fy): sx = fx - a&: sy = fy - b&
                w = (1 - sx) * (1 - sy): Light a&, b&, i, w
                w = sx * (1 - sy): Light a& + 1, b&, i, w
                w = (1 - sx) * sy: Light a&, b& + 1, i, w
                w = sx * sy: Light a& + 1, b& + 1, i, w
            END IF
        END IF
    NEXT
END SUB

SUB Light (a&, b&, i, w)
    hr(a&, b&) = hr(a&, b&) + sr(i) * w * 4
    hg(a&, b&) = hg(a&, b&) + sg(i) * w * 4
    hb(a&, b&) = hb(a&, b&) + sb(i) * w * 4
END SUB

SUB Develop
    Glow hr(), gr(): Glow hg(), gg(): Glow hb(), gb()
    FOR b& = 0 TO SCRH - 1
        fy = b& / 4 - 0.375: j& = INT(fy): IF j& < 0 THEN j& = 0
        IF j& > BLH - 2 THEN j& = BLH - 2
        sy = fy - j&: IF sy < 0 THEN sy = 0
        FOR a& = 0 TO SCRW - 1
            fx = a& / 4 - 0.375: i& = INT(fx): IF i& < 0 THEN i& = 0
            IF i& > BLW - 2 THEN i& = BLW - 2
            sx = fx - i&: IF sx < 0 THEN sx = 0
            w0 = (1 - sx) * (1 - sy): w1 = sx * (1 - sy): w2 = (1 - sx) * sy: w3 = sx * sy
            r = hr(a&, b&) + gr(i&, j&) * w0 + gr(i& + 1, j&) * w1 + gr(i&, j& + 1) * w2 + gr(i& + 1, j& + 1) * w3
            g = hg(a&, b&) + gg(i&, j&) * w0 + gg(i& + 1, j&) * w1 + gg(i&, j& + 1) * w2 + gg(i& + 1, j& + 1) * w3
            b = hb(a&, b&) + gb(i&, j&) * w0 + gb(i& + 1, j&) * w1 + gb(i&, j& + 1) * w2 + gb(i& + 1, j& + 1) * w3
            PSET (a&, b&), _RGB32(Tone8(r + 0.012), Tone8(g + 0.013), Tone8(b + 0.028))
        NEXT
    NEXT
END SUB

FUNCTION Tone8& (bright)
    i& = bright * 1024
    IF i& > 4095 THEN i& = 4095
    Tone8& = tone(i&)
END FUNCTION

' A quarter-size copy of the picture, blurred twice with a sliding window.
SUB Glow (full(), small())
    FOR b& = 0 TO BLH - 1
        FOR a& = 0 TO BLW - 1
            q = 0
            FOR j& = b& * 4 TO b& * 4 + 3
                q = q + full(a& * 4, j&) + full(a& * 4 + 1, j&) + full(a& * 4 + 2, j&) + full(a& * 4 + 3, j&)
            NEXT
            small(a&, b&) = q / 16 * 0.9
        NEXT
    NEXT
    FOR round = 1 TO 2
        FOR b& = 0 TO BLH - 1
            q = 0
            FOR a& = -RADIUS TO BLW - 1
                IF a& + RADIUS < BLW THEN q = q + small(a& + RADIUS, b&)
                IF a& - RADIUS - 1 >= 0 THEN q = q - small(a& - RADIUS - 1, b&)
                IF a& >= 0 THEN tmp(a&, b&) = q / (2 * RADIUS + 1)
            NEXT
        NEXT
        FOR a& = 0 TO BLW - 1
            q = 0
            FOR b& = -RADIUS TO BLH - 1
                IF b& + RADIUS < BLH THEN q = q + tmp(a&, b& + RADIUS)
                IF b& - RADIUS - 1 >= 0 THEN q = q - tmp(a&, b& - RADIUS - 1)
                IF b& >= 0 THEN small(a&, b&) = q / (2 * RADIUS + 1)
            NEXT
        NEXT
    NEXT
END SUB
