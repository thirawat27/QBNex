' Strange attractors: three short equations push a point through space for ever, and
' it never comes back to the same place. Millions of points of the way, seen through
' a lens with a sharp and a soft zone, make the picture. Processor only, plain BASIC.
' Keys: Space or 1-5 = next one, arrows = turn, Esc = quit.
' Command line: the number of the attractor (1 to 5).
CONST SW = 1600, SH = 900
CONST PI = 3.14159265358979#

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex attractor"
DIM SHARED hr(SW * SH) AS SINGLE, hg(SW * SH) AS SINGLE, hb(SW * SH) AS SINGLE
DIM SHARED px AS DOUBLE, py AS DOUBLE, pz AS DOUBLE, seed AS _UNSIGNED LONG
DIM SHARED which AS LONG, yaw AS DOUBLE, pitch AS DOUBLE, passes AS LONG
DIM SHARED cx AS DOUBLE, cy AS DOUBLE, cz AS DOUBLE, size AS DOUBLE, quick AS DOUBLE
DIM SHARED name$(5)
name$(1) = "Aizawa": name$(2) = "Halvorsen": name$(3) = "Lorenz": name$(4) = "Dadras": name$(5) = "Thomas"

which = VAL(COMMAND$): IF which < 1 OR which > 5 THEN which = 1
Begin
DO
    IF passes < 160 THEN Walk 1500000: passes = passes + 1: Develop
    _LIMIT 30
    _DISPLAY
    k$ = INKEY$
    IF k$ = " " THEN which = which MOD 5 + 1: Begin
    IF k$ >= "1" AND k$ <= "5" AND LEN(k$) = 1 THEN which = VAL(k$): Begin
    IF LEN(k$) = 2 THEN
        SELECT CASE ASC(k$, 2)
            CASE 75: yaw = yaw - 0.15
            CASE 77: yaw = yaw + 0.15
            CASE 72: pitch = pitch + 0.15
            CASE 80: pitch = pitch - 0.15
        END SELECT
        Clean
    END IF
LOOP UNTIL k$ = CHR$(27)
SYSTEM

SUB Clean
    ERASE hr, hg, hb
    passes = 0
END SUB

' a short walk finds the middle, the size and the usual speed of the shape
SUB Begin
    DIM i AS LONG, dx AS DOUBLE, dy AS DOUBLE, dz AS DOUBLE, sx AS DOUBLE, sy AS DOUBLE, sz AS DOUBLE, h AS DOUBLE, n AS LONG
    Clean
    seed = 12345
    px = 0.1: py = 0.05: pz = 0.2
    IF which = 2 THEN px = -5: py = 0: pz = 0
    IF which = 3 THEN px = 1: py = 1: pz = 20
    IF which = 4 THEN px = 1: py = 2: pz = 1
    IF which = 5 THEN px = 1.1: py = 1.1: pz = -0.01
    lx = 1E9: ly = 1E9: lz = 1E9: ux = -1E9: uy = -1E9: uz = -1E9
    quick = 0
    FOR i = 1 TO 200000
        Slope px, py, pz, dx, dy, dz
        h = Stride#
        px = px + dx * h: py = py + dy * h: pz = pz + dz * h
        IF i > 20000 THEN
            IF px < lx THEN lx = px
            IF py < ly THEN ly = py
            IF pz < lz THEN lz = pz
            IF px > ux THEN ux = px
            IF py > uy THEN uy = py
            IF pz > uz THEN uz = pz
            quick = quick + SQR(dx * dx + dy * dy + dz * dz) / 180000
        END IF
    NEXT
    cx = (lx + ux) / 2: cy = (ly + uy) / 2: cz = (lz + uz) / 2
    size = SQR((ux - lx) ^ 2 + (uy - ly) ^ 2 + (uz - lz) ^ 2) / 2
    SELECT CASE which
        CASE 1: yaw = 0.5: pitch = 0.75
        CASE 2: yaw = 0.78: pitch = 0.62
        CASE 3: yaw = 0.75: pitch = 0.12
        CASE 4: yaw = 0.35: pitch = 0.5
        CASE 5: yaw = 0.6: pitch = 0.7
    END SELECT
END SUB

FUNCTION Stride#
    SELECT CASE which
        CASE 1: Stride# = 0.008
        CASE 2: Stride# = 0.003
        CASE 3: Stride# = 0.004
        CASE 4: Stride# = 0.005
        CASE 5: Stride# = 0.04
    END SELECT
END FUNCTION

SUB Slope (x AS DOUBLE, y AS DOUBLE, z AS DOUBLE, dx AS DOUBLE, dy AS DOUBLE, dz AS DOUBLE)
    SELECT CASE which
        CASE 1
            dx = (z - 0.7) * x - 3.5 * y: dy = 3.5 * x + (z - 0.7) * y
            dz = 0.6 + 0.95 * z - z * z * z / 3 - (x * x + y * y) * (1 + 0.25 * z) + 0.1 * z * x * x * x
        CASE 2
            dx = -1.4 * x - 4 * y - 4 * z - y * y: dy = -1.4 * y - 4 * z - 4 * x - z * z: dz = -1.4 * z - 4 * x - 4 * y - x * x
        CASE 3
            dx = 10 * (y - x): dy = x * (28 - z) - y: dz = x * y - 8 / 3 * z
        CASE 4
            dx = y - 3 * x + 2.7 * y * z: dy = 1.7 * y - x * z + z: dz = 2 * x * y - 9 * z
        CASE 5
            dx = SIN(y) - 0.208186 * x: dy = SIN(z) - 0.208186 * y: dz = SIN(x) - 0.208186 * z
    END SELECT
END SUB

' n steps; out of focus points are spread over a disc
SUB Walk (n AS LONG)
    DIM x AS DOUBLE, y AS DOUBLE, z AS DOUBLE, dx AS DOUBLE, dy AS DOUBLE, dz AS DOUBLE, h AS DOUBLE
    DIM a AS DOUBLE, b AS DOUBLE, c AS DOUBLE, d AS DOUBLE, u AS DOUBLE, v AS DOUBLE, w AS DOUBLE, f AS DOUBLE, blur AS DOUBLE
    DIM cyaw AS DOUBLE, syaw AS DOUBLE, cp AS DOUBLE, sp AS DOUBLE, t AS SINGLE, l AS SINGLE
    DIM i AS LONG, gx AS LONG, gy AS LONG, p AS LONG, s AS _UNSIGNED LONG
    x = px: y = py: z = pz: h = Stride#: s = seed
    cyaw = COS(yaw): syaw = SIN(yaw): cp = COS(pitch): sp = SIN(pitch)
    $CHECKING:OFF
    FOR i = 1 TO n
        Slope x, y, z, dx, dy, dz
        ' half a step more, so that the way stays smooth
        a = x + dx * h * 0.5: b = y + dy * h * 0.5: c = z + dz * h * 0.5
        Slope a, b, c, dx, dy, dz
        ' any point of the step will do
        s = s * 1664525 + 1013904223: w = s / 4294967296# * h
        a = (x + dx * w - cx) / size: b = (y + dy * w - cy) / size: c = (z + dz * w - cz) / size
        x = x + dx * h: y = y + dy * h: z = z + dz * h
        u = a * cyaw - b * syaw: v = a * syaw + b * cyaw
        d = v * cp - c * sp: v = v * sp + c * cp
        f = 1 / (2.5 + d)
        blur = ABS(d + 0.28) - 0.05: IF blur < 0 THEN blur = 0
        blur = blur * blur * 30 * f
        s = s * 1664525 + 1013904223: w = s / 4294967296# * 6.28318
        s = s * 1664525 + 1013904223: blur = blur * SQR(s / 4294967296#) + 0.35
        gx = SW * 0.5 + u * f * 1950 + COS(w) * blur: gy = SH / 2 - v * f * 1950 + SIN(w) * blur
        IF gx >= 0 AND gx < SW AND gy >= 0 AND gy < SH THEN
            p = gy * SW + gx
            t = SQR(dx * dx + dy * dy + dz * dz) / quick * 0.40: IF t > 1 THEN t = 1
            l = f * f * 6
            ' slow = blue, middle = magenta, fast = gold
            IF t < 0.5 THEN
                t = t * 2
                hr(p) = hr(p) + (0.05 + 0.85 * t) * l: hg(p) = hg(p) + (0.26 - 0.12 * t) * l: hb(p) = hb(p) + (0.95 - 0.35 * t) * l
            ELSE
                t = t * 2 - 1
                hr(p) = hr(p) + (0.90 + 0.10 * t) * l: hg(p) = hg(p) + (0.14 + 0.56 * t) * l: hb(p) = hb(p) + (0.60 - 0.45 * t) * l
            END IF
        END IF
    NEXT
    $CHECKING:ON
    px = x: py = y: pz = z: seed = s
END SUB

SUB Develop
    DIM m AS _MEM, o AS _OFFSET, p AS LONG, r AS SINGLE, g AS SINGLE, b AS SINGLE, k AS SINGLE, l AS SINGLE, x AS LONG, y AS LONG, v AS SINGLE
    m = _MEMIMAGE(0): o = m.OFFSET: k = 0.10 / passes
    $CHECKING:OFF
    FOR y = 0 TO SH - 1
        FOR x = 0 TO SW - 1
            r = LOG(1 + hr(p) * k * 3) * 0.62: g = LOG(1 + hg(p) * k * 3) * 0.62: b = LOG(1 + hb(p) * k * 3) * 0.62
            v = ((x - SW / 2) * (x - SW / 2) + (y - SH / 2) * (y - SH / 2)) / 843000: v = 0.05 * (1 - v)
            IF v < 0 THEN v = 0
            r = r + v * 0.10 + 0.002: g = g + v * 0.12 + 0.002: b = b + v * 0.34 + 0.006
            r = 1 - EXP(-r * 1.55): g = 1 - EXP(-g * 1.55): b = 1 - EXP(-b * 1.55)
            _MEMPUT m, o, _RGB32(r ^ 0.66 * 255, g ^ 0.66 * 255, b ^ 0.66 * 255) AS _UNSIGNED LONG
            o = o + 4: p = p + 1
        NEXT
    NEXT
    $CHECKING:ON
    _MEMFREE m
    COLOR _RGB32(150, 160, 190), 0
    _PRINTSTRING (32, SH - 48), name$(which) + " attractor"
    _PRINTSTRING (32, SH - 30), LTRIM$(STR$(INT(passes * 1.5))) + " million points"
END SUB
