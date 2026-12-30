' Path tracer in plain BASIC: a small room lit by one lamp in the ceiling.
' Every pixel follows real light paths, so the soft shadows, the colour that
' the walls bleed onto the floor and the bright spot under the glass ball are
' not drawn: they come out of the simulation. The picture starts noisy and
' gets cleaner with every pass. The hot loops run through the Cranelift JIT.
' Keys: Space = start again, Esc = quit.
DEFSNG A-Z
CONST SCRW = 720, SCRH = 540
CONST NS = 3, BOUNCES = 7, FAR = 1E9, EPS = 0.001
CONST MATTE = 0, MIRROR = 1, GLASS = 2, LAMP = 3
CONST ROOMX = 1.6, ROOMTOP = 2.4, BACKZ = 3.4, FRONTZ = -2.2
CONST LAMPX = 0.55, LAMPZ0 = 0.95, LAMPZ1 = 2.05, LAMPPOWER = 11, PI = 3.14159265

SCREEN _NEWIMAGE(SCRW, SCRH, 32)
_TITLE "QBNex path tracer"
RANDOMIZE 7

' spheres: centre, radius, material
DIM SHARED sx(NS), sy(NS), sz(NS), sr(NS), sm(NS) AS LONG
FOR i = 1 TO NS: READ sx(i), sy(i), sz(i), sr(i), sm(i): NEXT
DATA -0.72,0.62,2.35,0.62,1
DATA 0.66,0.48,1.35,0.48,2
DATA -0.35,0.24,0.9,0.24,0

' the hit that Trace found: distance, normal, colour, material
DIM SHARED ht, hnx, hny, hnz, hr, hg, hb, hm AS LONG
DIM SHARED sumr(SCRW - 1, SCRH - 1), sumg(SCRW - 1, SCRH - 1), sumb(SCRW - 1, SCRH - 1)
DIM SHARED lr, lg, lb

pass& = 0
DO
    pass& = pass& + 1
    FOR y = 0 TO SCRH - 1
        FOR x = 0 TO SCRW - 1
            ' a random point inside the pixel smooths the edges
            dx = (x + RND - SCRW / 2) / SCRH
            dy = (SCRH / 2 - y - RND) / SCRH
            dz = 1.25
            k = 1 / SQR(dx * dx + dy * dy + dz * dz)
            Radiance 0, 1.2, -2.1, dx * k, dy * k, dz * k
            sumr(x, y) = sumr(x, y) + lr
            sumg(x, y) = sumg(x, y) + lg
            sumb(x, y) = sumb(x, y) + lb
            PSET (x, y), _RGB32(Film(sumr(x, y) / pass&), Film(sumg(x, y) / pass&), Film(sumb(x, y) / pass&))
        NEXT
    NEXT
    _TITLE "QBNex path tracer - " + LTRIM$(STR$(pass&)) + " paths per pixel"
    _DISPLAY
    k$ = INKEY$
    IF k$ = " " THEN
        pass& = 0
        ERASE sumr, sumg, sumb
    END IF
LOOP UNTIL k$ = CHR$(27)
SYSTEM

' Follows one light path from (ox, oy, oz) along (dx, dy, dz) backwards; the
' light it brings is left in lr, lg, lb. Every matte point on the way asks for
' the light that comes straight from the lamp, so the lamp itself only counts
' where it is seen: directly, in the mirror or through the glass.
SUB Radiance (ox0, oy0, oz0, dx0, dy0, dz0)
    ox = ox0: oy = oy0: oz = oz0: dx = dx0: dy = dy0: dz = dz0
    lr = 0: lg = 0: lb = 0
    tr = 1: tg = 1: tb = 1 ' what is left of the light after the surfaces so far
    seen = -1
    FOR bounce = 1 TO BOUNCES
        Trace ox, oy, oz, dx, dy, dz
        IF ht >= FAR THEN EXIT SUB
        IF hm = LAMP THEN
            IF seen THEN AddLamp tr, tg, tb
            EXIT SUB
        END IF
        ox = ox + dx * ht: oy = oy + dy * ht: oz = oz + dz * ht
        tr = tr * hr: tg = tg * hg: tb = tb * hb
        cosi = dx * hnx + dy * hny + dz * hnz
        seen = (hm <> MATTE)
        SELECT CASE hm
            CASE MIRROR
                Reflect dx, dy, dz, cosi
            CASE GLASS
                Refract dx, dy, dz, cosi
            CASE ELSE
                IF cosi > 0 THEN hnx = -hnx: hny = -hny: hnz = -hnz
                nx = hnx: ny = hny: nz = hnz
                FromLamp ox, oy, oz, nx, ny, nz, tr, tg, tb
                Scatter dx, dy, dz, nx, ny, nz
        END SELECT
        ox = ox + dx * EPS: oy = oy + dy * EPS: oz = oz + dz * EPS
    NEXT
END SUB

SUB AddLamp (r, g, b)
    lr = lr + r * LAMPPOWER: lg = lg + g * 0.86 * LAMPPOWER: lb = lb + b * 0.66 * LAMPPOWER
END SUB

' Light from a random point of the lamp that reaches a matte point with normal
' (nx, ny, nz), if nothing is in between.
SUB FromLamp (ox, oy, oz, nx, ny, nz, tr, tg, tb)
    vx = (RND * 2 - 1) * LAMPX - ox: vy = ROOMTOP - oy: vz = LAMPZ0 + RND * (LAMPZ1 - LAMPZ0) - oz
    q = vx * vx + vy * vy + vz * vz
    k = 1 / SQR(q): vx = vx * k: vy = vy * k: vz = vz * k
    c = vx * nx + vy * ny + vz * nz
    IF c <= 0 OR vy <= 0 THEN EXIT SUB
    Trace ox + nx * EPS, oy + ny * EPS, oz + nz * EPS, vx, vy, vz
    IF hm <> LAMP THEN EXIT SUB
    k = c * vy * 2 * LAMPX * (LAMPZ1 - LAMPZ0) / (PI * q)
    AddLamp tr * k, tg * k, tb * k
END SUB

SUB Reflect (dx, dy, dz, cosi)
    dx = dx - 2 * cosi * hnx: dy = dy - 2 * cosi * hny: dz = dz - 2 * cosi * hnz
END SUB

' Matte: a random direction, more often steep than flat (cosine weighted).
SUB Scatter (dx, dy, dz, nx, ny, nz)
    DO
        rx = RND * 2 - 1: ry = RND * 2 - 1: rz = RND * 2 - 1
        q = rx * rx + ry * ry + rz * rz
    LOOP UNTIL q < 1 AND q > 0.0001
    k = 0.999 / SQR(q)
    dx = nx + rx * k: dy = ny + ry * k: dz = nz + rz * k
    k = 1 / SQR(dx * dx + dy * dy + dz * dz)
    dx = dx * k: dy = dy * k: dz = dz * k
END SUB

' Glass: bends the ray, or mirrors it as often as Schlick's formula says.
SUB Refract (dx, dy, dz, cosi)
    nx = hnx: ny = hny: nz = hnz: eta = 1 / 1.5: c = -cosi
    IF cosi > 0 THEN nx = -nx: ny = -ny: nz = -nz: eta = 1.5: c = cosi
    s2 = eta * eta * (1 - c * c)
    IF s2 < 1 THEN
        ct = SQR(1 - s2)
        IF eta > 1 THEN q = 1 - ct ELSE q = 1 - c
        IF RND > 0.04 + 0.96 * q * q * q * q * q THEN
            k = eta * c - ct
            dx = eta * dx + k * nx: dy = eta * dy + k * ny: dz = eta * dz + k * nz
            EXIT SUB
        END IF
    END IF
    Reflect dx, dy, dz, cosi
END SUB

' Nearest thing on the ray: the three spheres, then the six sides of the room.
SUB Trace (ox, oy, oz, dx, dy, dz)
    ht = FAR
    FOR i = 1 TO NS
        px = sx(i) - ox: py = sy(i) - oy: pz = sz(i) - oz
        b = px * dx + py * dy + pz * dz
        disc = b * b - px * px - py * py - pz * pz + sr(i) * sr(i)
        IF disc > 0 THEN
            disc = SQR(disc)
            t = b - disc
            IF t < EPS THEN t = b + disc
            IF t > EPS AND t < ht THEN ht = t: hit = i
        END IF
    NEXT
    IF ht < FAR THEN
        hnx = (ox + dx * ht - sx(hit)) / sr(hit)
        hny = (oy + dy * ht - sy(hit)) / sr(hit)
        hnz = (oz + dz * ht - sz(hit)) / sr(hit)
        hm = sm(hit)
        IF hm = MATTE THEN hr = 0.95: hg = 0.62: hb = 0.16 ELSE hr = 0.97: hg = 0.97: hb = 0.97
    END IF
    IF dx < 0 THEN Wall (-ROOMX - ox) / dx, 1, 0, 0, 0.78, 0.13, 0.11
    IF dx > 0 THEN Wall (ROOMX - ox) / dx, -1, 0, 0, 0.12, 0.32, 0.72
    IF dy < 0 THEN Wall -oy / dy, 0, 1, 0, 0.76, 0.74, 0.7
    IF dz > 0 THEN Wall (BACKZ - oz) / dz, 0, 0, -1, 0.76, 0.74, 0.7
    IF dz < 0 THEN Wall (FRONTZ - oz) / dz, 0, 0, 1, 0.5, 0.5, 0.5
    IF dy > 0 THEN
        t = (ROOMTOP - oy) / dy
        IF t < ht THEN
            Wall t, 0, -1, 0, 0.76, 0.74, 0.7
            lz = oz + dz * t
            IF ABS(ox + dx * t) < LAMPX AND lz > LAMPZ0 AND lz < LAMPZ1 THEN hm = LAMP
        END IF
    END IF
END SUB

SUB Wall (t, nx, ny, nz, r, g, b)
    IF t < EPS OR t >= ht THEN EXIT SUB
    ht = t: hnx = nx: hny = ny: hnz = nz: hr = r: hg = g: hb = b: hm = MATTE
END SUB

' Light to a screen value: the highlights roll off like on film.
FUNCTION Film (v)
    c = v * (2.51 * v + 0.03) / (v * (2.43 * v + 0.59) + 0.14)
    IF c > 1 THEN c = 1
    Film = 255 * SQR(c)
END FUNCTION
