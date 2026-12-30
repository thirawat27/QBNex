' Physics in 3D: three simulations worked out in BASIC and drawn on the GPU with
' the high-level 3D API (_MESH*, _CAMERA, _LIGHT, _DRAW3D) and small WGSL shaders.
'   1 Silk        a sheet of 2,809 points falls onto a ball, slides and flutters
'   2 Dominoes    240 dominoes on a spiral knock each other over
'   3 Chaos       60 double pendulums that start 0.0002 degrees apart
' The physics advances 1/60 s per frame, so every run looks the same.
' Keys: 1-3 or N = scene, R = again, A = automatic tour, Esc = quit.
' Command line: SCENE=k starts with scene k.
CONST PI = 3.14159265
CONST SCENES = 3, SW = 960, SH = 600
CONST CLOTH = 52, REST = 0.1, BALLR = 1.05 '       silk: cells per side, their size
CONST DOMINOES = 240, DH = 0.62, DW = 0.34, THICK = 0.085, GAP = 0.36
CONST PENDULUMS = 60, TRAIL = 90, G = 9.81

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex 3D physics"
IF _GPU3D = 0 THEN
    COLOR _RGB32(255, 200, 140)
    _PRINTSTRING (SW \ 2 - 160, SH \ 2), "No GPU adapter: the 3D scenes need one."
    SLEEP
    SYSTEM
END IF

DIM SHARED satin&, plastic&, floorsh&, glow&, silk&, ball&, ground&, rod&
DIM SHARED domino&(DOMINOES), orb&(PENDULUMS)
DIM SHARED frame&, scenename$(SCENES)
scenename$(1) = "Silk": scenename$(2) = "Dominoes": scenename$(3) = "Chaos"
' silk: place now and one step ago
DIM SHARED cx(CLOTH, CLOTH), cy(CLOTH, CLOTH), cz(CLOTH, CLOTH)
DIM SHARED ox(CLOTH, CLOTH), oy(CLOTH, CLOTH), oz(CLOTH, CLOTH)
' dominoes: place, direction, lean and its speed
DIM SHARED dx(DOMINOES), dz(DOMINOES), da(DOMINOES), lean(DOMINOES), spin(DOMINOES)
' double pendulums: angles and speeds, and where the lower ends have been
DIM SHARED a1(PENDULUMS) AS DOUBLE, a2(PENDULUMS) AS DOUBLE
DIM SHARED w1(PENDULUMS) AS DOUBLE, w2(PENDULUMS) AS DOUBLE
DIM SHARED tx(PENDULUMS, TRAIL - 1), ty(PENDULUMS, TRAIL - 1)

MakeShaders
MakeMeshes
_AMBIENT _RGB32(120, 140, 190), 0.5
sun& = _LIGHT(1, -0.5, -1, -0.45, _RGB32(255, 244, 226), 1)
fill& = _LIGHT(1, 0.7, -0.3, 0.6, _RGB32(110, 150, 255), 0.35)

scene% = 1: tour% = -1
p = INSTR(UCASE$(COMMAND$), "SCENE=")
IF p THEN scene% = VAL(MID$(COMMAND$, p + 6)): tour% = 0
IF scene% < 1 OR scene% > SCENES THEN scene% = 1
Start scene%
DO
    _LIMIT 60
    k$ = UCASE$(INKEY$)
    IF k$ = "A" THEN tour% = NOT tour%
    IF k$ = "R" THEN Start scene%
    IF k$ = "N" OR (tour% AND frame& > 60 * 13) THEN scene% = scene% MOD SCENES + 1: Start scene%
    IF k$ >= "1" AND k$ <= CHR$(48 + SCENES) THEN scene% = VAL(k$): tour% = 0: Start scene%
    frame& = frame& + 1
    Backdrop scene%
    _CLEAR3D 0
    SELECT CASE scene%
        CASE 1: StepSilk: DrawSilk
        CASE 2: StepDominoes: DrawDominoes
        CASE 3: StepChaos: DrawChaos
    END SELECT
    _DISPLAY
LOOP UNTIL k$ = CHR$(27)
SYSTEM

SUB Start (scene%)
    frame& = 0
    _TITLE "QBNex 3D physics - " + scenename$(scene%)
    SELECT CASE scene%
        CASE 1
            FOR i = 0 TO CLOTH
                FOR j = 0 TO CLOTH
                    cx(i, j) = (i - CLOTH / 2) * REST + 0.25: cz(i, j) = (j - CLOTH / 2) * REST - 0.1
                    cy(i, j) = 3 + 0.02 * SIN(i * 0.7) * COS(j * 0.5)
                    ox(i, j) = cx(i, j): oy(i, j) = cy(i, j): oz(i, j) = cz(i, j)
                NEXT
            NEXT
        CASE 2
            ' an outgoing spiral with the same gap between neighbours
            t = 2.2
            FOR i = 1 TO DOMINOES
                r = 0.34 * t
                dx(i) = r * COS(t): dz(i) = r * SIN(t)
                da(i) = ATN(1 / t) - t ' along the spiral
                lean(i) = 0: spin(i) = 0
                t = t + GAP / SQR(r * r + 0.34 * 0.34)
            NEXT
            spin(1) = 1.6
        CASE 3
            FOR i = 1 TO PENDULUMS
                a1(i) = 2.2 + i * 0.0000035: a2(i) = 2.75: w1(i) = 0: w2(i) = 0
                FOR j = 0 TO TRAIL - 1: Ends i, tx(i, j), ty(i, j): NEXT
            NEXT
    END SELECT
END SUB

' ---- silk: points held together by springs that cannot stretch (Verlet) ---------

SUB StepSilk
    time = frame& / 60
    FOR stp = 1 TO 4
        gust = 0.00002 * (1 + SIN(time * 1.7)) * (time > 3)
        FOR i = 0 TO CLOTH
            FOR j = 0 TO CLOTH
                nx = cx(i, j) + (cx(i, j) - ox(i, j)) * 0.996 - gust * SIN(j * 0.2 + time * 3) * 2
                ny = cy(i, j) + (cy(i, j) - oy(i, j)) * 0.996 - 0.00016
                nz = cz(i, j) + (cz(i, j) - oz(i, j)) * 0.996 - gust * COS(i * 0.17 + time * 2)
                ox(i, j) = cx(i, j): oy(i, j) = cy(i, j): oz(i, j) = cz(i, j)
                cx(i, j) = nx: cy(i, j) = ny: cz(i, j) = nz
            NEXT
        NEXT
        FOR pass = 1 TO 5
            FOR i = 0 TO CLOTH
                FOR j = 0 TO CLOTH
                    IF i < CLOTH THEN Hold i, j, i + 1, j, REST
                    IF j < CLOTH THEN Hold i, j, i, j + 1, REST
                    IF i < CLOTH AND j < CLOTH THEN Hold i, j, i + 1, j + 1, REST * 1.41421
                    IF i < CLOTH - 1 THEN Hold i, j, i + 2, j, REST * 2
                    IF j < CLOTH - 1 THEN Hold i, j, i, j + 2, REST * 2
                NEXT
            NEXT
        NEXT
        FOR i = 0 TO CLOTH
            FOR j = 0 TO CLOTH: Collide i, j: NEXT
        NEXT
    NEXT
END SUB

' Pulls two points of the sheet back to the distance they should have.
SUB Hold (i, j, k, l, want)
    ux = cx(k, l) - cx(i, j): uy = cy(k, l) - cy(i, j): uz = cz(k, l) - cz(i, j)
    d = SQR(ux * ux + uy * uy + uz * uz) + 0.00001
    q = 0.5 * (d - want) / d
    ux = ux * q: uy = uy * q: uz = uz * q
    cx(i, j) = cx(i, j) + ux: cy(i, j) = cy(i, j) + uy: cz(i, j) = cz(i, j) + uz
    cx(k, l) = cx(k, l) - ux: cy(k, l) = cy(k, l) - uy: cz(k, l) = cz(k, l) - uz
END SUB

' Keeps a point outside of the ball and above the floor; touching rubs.
SUB Collide (i, j)
    hy = cy(i, j) - BALLR
    d = SQR(cx(i, j) ^ 2 + hy * hy + cz(i, j) ^ 2)
    IF d < BALLR + 0.03 THEN
        q = (BALLR + 0.03) / d
        cx(i, j) = cx(i, j) * q: cz(i, j) = cz(i, j) * q: cy(i, j) = BALLR + hy * q
        Rub i, j, 0.12
    END IF
    IF cy(i, j) < 0.02 THEN cy(i, j) = 0.02: Rub i, j, 0.5
END SUB

SUB Rub (i, j, k)
    ox(i, j) = ox(i, j) + (cx(i, j) - ox(i, j)) * k
    oy(i, j) = oy(i, j) + (cy(i, j) - oy(i, j)) * k
    oz(i, j) = oz(i, j) + (cz(i, j) - oz(i, j)) * k
END SUB

SUB DrawSilk
    t = frame& / 60 * 0.22 + 0.6
    LookFrom 4.6 * SIN(t), 2.7, 4.6 * COS(t), 0, 0.85, 0, 46
    _DRAW3D ground&
    _DRAW3D ball&, 0, BALLR, 0, 0, 0, 0, BALLR, BALLR, BALLR
    _MESHBEGIN
    FOR i = 0 TO CLOTH
        FOR j = 0 TO CLOTH: _MESHVERTEX cx(i, j), cy(i, j), cz(i, j), i / CLOTH, j / CLOTH: NEXT
    NEXT
    FOR i = 0 TO CLOTH - 1
        FOR j = 0 TO CLOTH - 1
            v& = i * (CLOTH + 1) + j
            _MESHTRIANGLE v&, v& + 1, v& + CLOTH + 1
            _MESHTRIANGLE v& + 1, v& + CLOTH + 2, v& + CLOTH + 1
        NEXT
    NEXT
    IF silk& THEN _FREEMESH silk&
    silk& = _MESHEND
    _MESHCOLOR silk&, _RGB32(214, 40, 70)
    _MESHSHADER silk&, satin&
    _DRAW3D silk&
END SUB

' ---- dominoes: each one is a bar that tips over its lower edge --------------------

SUB StepDominoes
    h = 1 / 240
    FOR stp = 1 TO 4
        FOR i = 1 TO DOMINOES
            IF spin(i) > 0 THEN
                spin(i) = spin(i) + 0.75 * G / DH * SIN(lean(i)) * h
                lean(i) = lean(i) + spin(i) * h
                IF i = DOMINOES THEN
                    limit = PI / 2 ' the last one falls flat
                ELSE
                    ' its top edge hits the back of the next one, or rests on it
                    IF spin(i + 1) = 0 AND lean(i + 1) = 0 AND DH * SIN(lean(i)) > GAP - THICK THEN
                        spin(i + 1) = spin(i) * 0.85: spin(i) = spin(i) * 0.75
                    END IF
                    limit = lean(i + 1) + 0.47
                    IF limit > 1.16 THEN limit = 1.16
                END IF
                IF lean(i) >= limit THEN
                    lean(i) = limit
                    IF i = DOMINOES OR limit = 1.16 THEN spin(i) = 0 ELSE spin(i) = spin(i + 1) + 0.0001
                END IF
            END IF
        NEXT
    NEXT
END SUB

SUB DrawDominoes
    t = frame& / 60
    LookFrom 7.6 * SIN(t * 0.12 + 0.4), 5.6, 7.6 * COS(t * 0.12 + 0.4), 0, 0, 0, 48
    _DRAW3D ground&
    FOR i = 1 TO DOMINOES
        ' turned around the lower front edge
        s = SIN(lean(i)): c = COS(lean(i)): h = THICK / 2
        fwd = h - h * c + DH / 2 * s: up = h * s + DH / 2 * c
        a = da(i)
        _DRAW3D domino&(i), dx(i) + SIN(a) * fwd, up, dz(i) + COS(a) * fwd, _R2D(lean(i)), _R2D(a), 0
    NEXT
END SUB

' ---- double pendulums, fourth-order Runge-Kutta ----------------------------------

SUB StepChaos
    DIM h AS DOUBLE, p1 AS DOUBLE, p2 AS DOUBLE, p3 AS DOUBLE, p4 AS DOUBLE
    DIM q1 AS DOUBLE, q2 AS DOUBLE, q3 AS DOUBLE, q4 AS DOUBLE
    h = 1 / 240
    FOR i = 1 TO PENDULUMS
        FOR stp = 1 TO 4
            Accel a1(i), a2(i), w1(i), w2(i), p1, q1
            Accel a1(i) + h / 2 * w1(i), a2(i) + h / 2 * w2(i), w1(i) + h / 2 * p1, w2(i) + h / 2 * q1, p2, q2
            Accel a1(i) + h / 2 * w1(i) + h * h / 4 * p1, a2(i) + h / 2 * w2(i) + h * h / 4 * q1, w1(i) + h / 2 * p2, w2(i) + h / 2 * q2, p3, q3
            Accel a1(i) + h * w1(i) + h * h / 2 * p2, a2(i) + h * w2(i) + h * h / 2 * q2, w1(i) + h * p3, w2(i) + h * q3, p4, q4
            a1(i) = a1(i) + h * w1(i) + h * h / 6 * (p1 + p2 + p3)
            a2(i) = a2(i) + h * w2(i) + h * h / 6 * (q1 + q2 + q3)
            w1(i) = w1(i) + h / 6 * (p1 + 2 * p2 + 2 * p3 + p4)
            w2(i) = w2(i) + h / 6 * (q1 + 2 * q2 + 2 * q3 + q4)
        NEXT
        k = frame& MOD TRAIL
        Ends i, tx(i, k), ty(i, k)
    NEXT
END SUB

' Angular accelerations of two equal rods and weights of length and mass 1.
SUB Accel (t1#, t2#, v1#, v2#, r1#, r2#)
    d# = t1# - t2#
    m# = 3 - COS(2 * d#)
    r1# = (-3 * G * SIN(t1#) - G * SIN(t1# - 2 * t2#) - 2 * SIN(d#) * (v2# * v2# + v1# * v1# * COS(d#))) / m#
    r2# = 2 * SIN(d#) * (2 * v1# * v1# + 2 * G * COS(t1#) + v2# * v2# * COS(d#)) / m#
END SUB

SUB Ends (i, ex, ey)
    ex = SIN(a1(i)) + SIN(a2(i)): ey = -COS(a1(i)) - COS(a2(i))
END SUB

SUB DrawChaos
    t = frame& / 60
    LookFrom 2.2 * SIN(t * 0.3), 2.6, 5.4, 0, 2.05, 0, 50
    _DRAW3D ground&
    FOR i = 1 TO PENDULUMS
        z = (i - PENDULUMS / 2) * 0.028
        jx = SIN(a1(i)): jy = -COS(a1(i))
        Bar 0, 2.35, z, jx, 2.35 + jy, z, 0.012
        ex = jx + SIN(a2(i)): ey = jy - COS(a2(i))
        Bar jx, 2.35 + jy, z, ex, 2.35 + ey, z, 0.012
        _DRAW3D orb&(i), ex, 2.35 + ey, z, 0, 0, 0, 0.055, 0.055, 0.055
        FOR j = 1 TO TRAIL - 1 STEP 3
            k = (frame& - j + TRAIL * 2) MOD TRAIL
            r = 0.03 * (1 - j / TRAIL)
            _DRAW3D orb&(i), tx(i, k), 2.35 + ty(i, k), z, 0, 0, 0, r, r, r
        NEXT
    NEXT
END SUB

' A thin rod between two points of a plane parallel to the screen.
SUB Bar (x1, y1, z1, x2, y2, z2, w)
    d = SQR((x2 - x1) ^ 2 + (y2 - y1) ^ 2)
    _DRAW3D rod&, (x1 + x2) / 2, (y1 + y2) / 2, (z1 + z2) / 2, 0, 0, _R2D(_ATAN2(y2 - y1, x2 - x1)), d, w, w
END SUB

' ---- shared: camera, sky, shaders, meshes ----------------------------------------

SUB LookFrom (ex, ey, ez, lx, ly, lz, fov)
    _CAMERA (ex, ey, ez) TO (lx, ly, lz), fov
    SetEye satin&, ex, ey, ez: SetEye plastic&, ex, ey, ez: SetEye floorsh&, ex, ey, ez: SetEye glow&, ex, ey, ez
END SUB

SUB SetEye (sh&, ex, ey, ez)
    _SHADERPARAM sh&, 0, ex: _SHADERPARAM sh&, 1, ey: _SHADERPARAM sh&, 2, ez
END SUB

' A soft vertical gradient behind the 3D picture.
SUB Backdrop (scene%)
    _DEST 0
    FOR y = 0 TO SH - 1
        k = y / SH
        SELECT CASE scene%
            CASE 1: c~& = _RGB32(26 + 40 * k, 30 + 40 * k, 46 + 46 * k)
            CASE 2: c~& = _RGB32(20 + 30 * k, 38 + 40 * k, 60 + 40 * k)
            CASE 3: c~& = _RGB32(8 + 14 * k, 8 + 12 * k, 20 + 26 * k)
        END SELECT
        LINE (0, y)-(SW - 1, y), c~&
    NEXT
END SUB

FUNCTION Hue~& (h, v)
    r = ABS(h * 6 - 3) - 1: gr = 2 - ABS(h * 6 - 2): b = 2 - ABS(h * 6 - 4)
    Hue~& = _RGB32(255 * v * Soft(r), 255 * v * Soft(gr), 255 * v * Soft(b))
END FUNCTION

FUNCTION Soft (x)
    IF x < 0 THEN x = 0
    IF x > 1 THEN x = 1
    Soft = 0.12 + 0.88 * x
END FUNCTION

SUB MakeShaders
    nl$ = CHR$(10)
    head$ = "fn shade(i: ShadeIn) -> vec4<f32> {" + nl$
    head$ = head$ + "  let v = normalize(i.params[0].xyz - i.world); let l = normalize(vec3f(0.5, 1.0, 0.45));" + nl$
    head$ = head$ + "  let h = normalize(l + v); let nv = max(dot(i.normal, v), 0.0); let nh = max(dot(i.normal, h), 0.0);" + nl$
    ' cloth: a broad sheen, a bright edge, and a fine pattern woven in with the uv coordinates
    s$ = "  let w = 0.92 + 0.08 * sin(i.uv.x * 160.0) * sin(i.uv.y * 160.0);" + nl$
    s$ = s$ + "  let edge = step(0.035, i.uv.x) * step(i.uv.x, 0.965) * step(0.035, i.uv.y) * step(i.uv.y, 0.965);" + nl$
    s$ = s$ + "  let c = mix(vec3f(0.95, 0.72, 0.30), i.base.rgb, edge) * w;" + nl$
    s$ = s$ + "  let sheen = pow(1.0 - nv, 3.0) * 0.55 + pow(nh, 14.0) * 0.35;" + nl$
    s$ = s$ + "  return vec4f(c * i.light + (c * 0.7 + 0.3) * sheen, 1.0); }"
    satin& = MakeShader(head$ + s$)
    s$ = "  return vec4f(i.base.rgb * i.light + vec3f(pow(nh, 70.0) * 0.7 + pow(1.0 - nv, 4.0) * 0.25), 1.0); }"
    plastic& = MakeShader(head$ + s$)
    ' floor: soft tiles that fade out into the background
    s$ = "  let q = abs(fract(i.world.xz * 0.8) - 0.5); let line = smoothstep(0.47, 0.5, max(q.x, q.y));" + nl$
    s$ = s$ + "  let fade = clamp(1.25 - length(i.world.xz) / 7.0, 0.0, 1.0);" + nl$
    s$ = s$ + "  let c = i.base.rgb * i.light * (1.0 - 0.35 * line) + vec3f(pow(nh, 30.0) * 0.12);" + nl$
    s$ = s$ + "  return vec4f(c, fade); }"
    floorsh& = MakeShader(head$ + s$)
    s$ = "  return vec4f(i.base.rgb * (0.75 + 0.45 * nv) + vec3f(pow(nv, 6.0) * 0.25), 1.0); }"
    glow& = MakeShader(head$ + s$)
END SUB

FUNCTION MakeShader& (src$)
    h& = _SHADER(src$)
    IF h& = -1 THEN
        PRINT "shader error: "; _SHADERERROR$
        SLEEP
        SYSTEM
    END IF
    MakeShader& = h&
END FUNCTION

SUB MakeMeshes
    ball& = Sphere&(40, 24, _RGB32(236, 238, 245), plastic&)
    rod& = _MESHCUBE(1): _MESHCOLOR rod&, _RGB32(150, 160, 190)
    ground& = _MESHPLANE(18, 18): _MESHCOLOR ground&, _RGB32(96, 106, 140): _MESHSHADER ground&, floorsh&
    FOR i = 1 TO DOMINOES
        domino&(i) = Box&(DW, DH, THICK)
        _MESHCOLOR domino&(i), Hue~&(i / DOMINOES * 0.85, 1): _MESHSHADER domino&(i), plastic&
    NEXT
    FOR i = 1 TO PENDULUMS
        orb&(i) = Sphere&(10, 6, Hue~&(i / PENDULUMS * 0.8, 1), glow&)
    NEXT
END SUB

FUNCTION Sphere& (slices, stacks, c~&, sh&)
    _MESHBEGIN
    FOR i = 0 TO stacks
        th = i / stacks * PI
        FOR j = 0 TO slices
            ph = j / slices * 2 * PI
            _MESHVERTEX SIN(th) * COS(ph), COS(th), SIN(th) * SIN(ph)
        NEXT
    NEXT
    FOR i = 0 TO stacks - 1
        FOR j = 0 TO slices - 1
            v& = i * (slices + 1) + j
            _MESHTRIANGLE v&, v& + 1, v& + slices + 1
            _MESHTRIANGLE v& + 1, v& + slices + 2, v& + slices + 1
        NEXT
    NEXT
    m& = _MESHEND
    _MESHCOLOR m&, c~&: _MESHSHADER m&, sh&
    Sphere& = m&
END FUNCTION

' A box with its own four corners on every side, so the edges stay sharp.
FUNCTION Box& (w, h, d)
    _MESHBEGIN
    FOR side = 0 TO 5
        axis = side \ 2: s = 1 - 2 * (side AND 1)
        FOR k = 0 TO 3
            p = 1 - 2 * (k AND 1): q = 1 - 2 * (k \ 2)
            SELECT CASE axis
                CASE 0: _MESHVERTEX s * w / 2, p * s * h / 2, q * d / 2
                CASE 1: _MESHVERTEX q * w / 2, s * h / 2, p * s * d / 2
                CASE 2: _MESHVERTEX p * s * w / 2, q * h / 2, s * d / 2
            END SELECT
        NEXT
        _MESHTRIANGLE side * 4, side * 4 + 1, side * 4 + 2
        _MESHTRIANGLE side * 4 + 1, side * 4 + 3, side * 4 + 2
    NEXT
    Box& = _MESHEND
END FUNCTION
