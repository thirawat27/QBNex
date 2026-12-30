' Voxel island: a small world of blocks with beaches, meadows, snowy peaks, trees,
' water and drifting clouds. BASIC makes the land from noise, paints the block
' textures and turns the visible sides into meshes; the GPU draws them
' (_MESH*, _CAMERA, _LIGHT, _DRAW3D) while the sun goes round.
' With no key pressed the camera flies around the island.
' Keys: WASD = fly, mouse or arrows = look, Q/E = down/up, T = time of day, N = new
' island, Esc = quit.
CONST SW = 960, SH = 600, PI = 3.14159265
CONST LAND = 96, TALL = 34, CHUNK = 16, SEA = 9, TILE = 32, KINDS = 9, SHADES = 4
CONST GRASS = 1, SOIL = 2, STONE = 3, SAND = 4, SNOW = 5, TRUNKS = 6, LEAF = 7, FLOWERS = 8

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex voxel island"
IF _GPU3D = 0 THEN
    COLOR _RGB32(255, 200, 140)
    _PRINTSTRING (SW \ 2 - 160, SH \ 2), "No GPU adapter: the island needs one."
    SLEEP
    SYSTEM
END IF
DIM SHARED block(LAND + 1, TALL + 1, LAND + 1) AS _BYTE, ground(LAND + 1, LAND + 1) AS LONG
DIM SHARED chunks&(LAND \ CHUNK, LAND \ CHUNK), atlas&, water&, clouds&
DIM SHARED blocksh&, watersh&, cloudsh&, seed, corners AS LONG
DIM SHARED ex, ey, ez, yaw, pitch, day, manual

atlas& = PaintAtlas&
MakeShaders
sun& = _LIGHT(1, -0.4, -1, -0.3, _RGB32(255, 255, 255), 1)
clouds& = CloudMesh&
water& = WaterMesh&
seed = 4
IF INSTR(UCASE$(COMMAND$), "SEED=") THEN seed = VAL(MID$(COMMAND$, INSTR(UCASE$(COMMAND$), "SEED=") + 5))
MakeIsland
day = 0.2
DO
    time = time + 1 / 60: day = day + 1 / 60 / 70
    Fly time
    ' sun and sky
    a = (day - INT(day)) * 2 * PI
    sunx = COS(a) * 0.85: suny = SIN(a): sunz = 0.45
    up = suny * 2.2 + 0.25: IF up < 0 THEN up = 0
    IF up > 1 THEN up = 1
    dusk = 1 - ABS(suny) * 2.6: IF dusk < 0 THEN dusk = 0
    IF suny < -0.15 THEN dusk = dusk * 0.4
    r = 14 + 116 * up + 100 * dusk: g = 20 + 158 * up + 6 * dusk: b = 44 + 186 * up - 50 * dusk * up
    Sky r, g, b, up, dusk
    _FREELIGHT sun&
    IF suny > -0.05 THEN
        sun& = _LIGHT(1, -sunx, -suny - 0.12, -sunz, _RGB32(255, 244 - 80 * dusk, 226 - 150 * dusk), 1.05 * up + 0.05)
    ELSE
        sun& = _LIGHT(1, sunx, suny - 0.1, -sunz, _RGB32(120, 150, 255), 0.3) ' moon light
    END IF
    _AMBIENT _RGB32(130 + 30 * dusk, 150, 190), 0.28 + 0.4 * up
    _CAMERA (ex, ey, ez) TO (ex + SIN(yaw) * COS(pitch), ey + SIN(pitch), ez + COS(yaw) * COS(pitch)), 62
    _CAMERARANGE 0.2, 400
    FogFor blocksh&, r, g, b: FogFor watersh&, r, g, b: FogFor cloudsh&, r, g, b
    _SHADERPARAM watersh&, 3, time: _SHADERPARAM watersh&, 8, sunx: _SHADERPARAM watersh&, 9, suny: _SHADERPARAM watersh&, 10, sunz
    _SHADERPARAM cloudsh&, 3, time

    _CLEAR3D 0
    FOR i = 0 TO LAND \ CHUNK - 1
        FOR j = 0 TO LAND \ CHUNK - 1
            IF chunks&(i, j) > 0 THEN _DRAW3D chunks&(i, j)
        NEXT
    NEXT
    _DRAW3D clouds&, LAND / 2, TALL + 9, LAND / 2
    _DRAW3D water&, LAND / 2, SEA + 0.82, LAND / 2
    _DISPLAY
    _LIMIT 60
    k$ = UCASE$(INKEY$)
    IF k$ = "N" THEN seed = seed + 1: MakeIsland
    IF k$ = "T" THEN day = day + 0.06
LOOP UNTIL k$ = CHR$(27)
SYSTEM

' ---- camera ----------------------------------------------------------------------

SUB Fly (time) STATIC
    DO WHILE _MOUSEINPUT
        IF _MOUSEBUTTON(1) AND held THEN yaw = yaw - (_MOUSEX - mx) * 0.005: pitch = pitch - (_MOUSEY - my) * 0.005: manual = time + 20
        held = _MOUSEBUTTON(1): mx = _MOUSEX: my = _MOUSEY
    LOOP
    ahead = _KEYDOWN(115) - _KEYDOWN(119): side = _KEYDOWN(97) - _KEYDOWN(100): lift = _KEYDOWN(113) - _KEYDOWN(101)
    turn = _KEYDOWN(19712) - _KEYDOWN(19200): nod = _KEYDOWN(20480) - _KEYDOWN(18432)
    IF ahead <> 0 OR side <> 0 OR lift <> 0 OR turn <> 0 OR nod <> 0 THEN manual = time + 20
    IF time < manual THEN
        yaw = yaw + turn * 0.03: pitch = pitch + nod * 0.02
        IF pitch > 1.4 THEN pitch = 1.4
        IF pitch < -1.4 THEN pitch = -1.4
        ex = ex + (SIN(yaw) * COS(pitch) * ahead - COS(yaw) * side) * 0.25
        ey = ey + SIN(pitch) * ahead * 0.25 + lift * 0.2
        ez = ez + (COS(yaw) * COS(pitch) * ahead + SIN(yaw) * side) * 0.25
    ELSE
        t = time * 0.12 + 0.6: far = 50 + 9 * SIN(time * 0.17)
        ex = LAND / 2 + SIN(t) * far: ez = LAND / 2 + COS(t) * far: ey = 25 + 5 * SIN(time * 0.21)
        yaw = _ATAN2(LAND / 2 - ex, LAND / 2 - ez): pitch = -0.3 + 0.05 * SIN(time * 0.19)
    END IF
END SUB

' Gradient sky with stars at night, drawn behind the 3D picture.
SUB Sky (r, g, b, up, dusk)
    FOR y = 0 TO SH - 1 STEP 4
        k = y / SH: k = k * k * 1.1: IF k > 1 THEN k = 1
        LINE (0, y)-(SW - 1, y + 3), _RGB32(r * (0.45 + 0.55 * k) + 50 * dusk * k, g * (0.62 + 0.38 * k), b * (0.86 + 0.14 * k)), BF
    NEXT
    IF up < 0.45 THEN
        FOR i = 1 TO 220
            PSET ((SIN(i * 91.7) * 0.5 + 0.5) * SW, (SIN(i * 37.3) * 0.5 + 0.5) * SH * 0.6), _RGBA32(255, 255, 255, 220 * (1 - up / 0.45))
        NEXT
    END IF
END SUB

SUB FogFor (sh&, r, g, b)
    _SHADERPARAM sh&, 0, ex: _SHADERPARAM sh&, 1, ey: _SHADERPARAM sh&, 2, ez
    _SHADERPARAM sh&, 4, r / 255: _SHADERPARAM sh&, 5, g / 255: _SHADERPARAM sh&, 6, b / 255
END SUB

' ---- the land --------------------------------------------------------------------

SUB MakeIsland
    ERASE block, ground
    FOR x = 1 TO LAND
        FOR z = 1 TO LAND
            d = SQR((x - LAND / 2) ^ 2 + (z - LAND / 2) ^ 2) / (LAND / 2)
            h = Noise(x * 0.035, z * 0.035) * 13 + Noise(x * 0.08 + 9, z * 0.08) * 6 + Noise(x * 0.2, z * 0.2 + 5) * 2
            ridge = 1 - ABS(Noise(x * 0.045 + 31, z * 0.045 + 7) * 2 - 1)
            h = 3 + h + ridge ^ 4 * 17 - 21 * d ^ 2.6
            IF h < 2 THEN h = 2
            IF h > TALL - 7 THEN h = TALL - 7
            top = INT(h): ground(x, z) = top
            FOR y = 0 TO top
                kind = STONE
                IF y > top - 3 AND top < 21 THEN kind = SOIL
                IF top <= SEA + 1 AND y > top - 3 THEN kind = SAND
                IF y = top THEN
                    IF top > SEA + 1 AND top < 19 THEN kind = GRASS
                    IF top >= 23 THEN kind = SNOW
                END IF
                block(x, y, z) = kind
            NEXT
        NEXT
    NEXT
    FOR x = 4 TO LAND - 3
        FOR z = 4 TO LAND - 3
            h = ground(x, z)
            IF block(x, h, z) = GRASS THEN
                IF Hash(x, z) < 0.022 + 0.05 * (Noise(x * 0.06, z * 0.06 + 50) > 0.55) * -1 THEN Tree x, h, z
                IF Hash(x + 50, z) < 0.05 AND block(x, h, z) = GRASS THEN block(x, h, z) = FLOWERS
            END IF
        NEXT
    NEXT
    FOR i = 0 TO LAND \ CHUNK - 1
        FOR j = 0 TO LAND \ CHUNK - 1: BuildChunk i, j: NEXT
    NEXT
END SUB

SUB Tree (x, h, z)
    trunk = 4 + INT(Hash(z, x) * 2)
    FOR y = h + trunk - 2 TO h + trunk + 1
        r = 2: IF y >= h + trunk THEN r = 1
        FOR a = -r TO r
            FOR b = -r TO r
                IF NOT (ABS(a) = r AND ABS(b) = r AND (r = 2 OR y > h + trunk)) THEN
                    IF block(x + a, y, z + b) = 0 THEN block(x + a, y, z + b) = LEAF
                END IF
            NEXT
        NEXT
    NEXT
    FOR y = h + 1 TO h + trunk: block(x, y, z) = TRUNKS: NEXT
    block(x, h, z) = SOIL
END SUB

' A mesh of all block sides in one chunk that touch air.
SUB BuildChunk (ci, cj)
    IF chunks&(ci, cj) > 0 THEN _FREEMESH chunks&(ci, cj)
    corners = 0
    _MESHBEGIN
    FOR x = ci * CHUNK + 1 TO ci * CHUNK + CHUNK
        FOR z = cj * CHUNK + 1 TO cj * CHUNK + CHUNK
            FOR y = 1 TO TALL
                kind = block(x, y, z)
                IF kind THEN
                    top = kind: bottom = kind: around = kind
                    IF kind = GRASS OR kind = FLOWERS THEN around = 0: bottom = SOIL
                    IF block(x, y + 1, z) = 0 THEN Face x, y, z, 0, top
                    IF block(x, y - 1, z) = 0 THEN Face x, y, z, 1, bottom
                    IF block(x + 1, y, z) = 0 THEN Face x, y, z, 2, around
                    IF block(x - 1, y, z) = 0 THEN Face x, y, z, 3, around
                    IF block(x, y, z + 1) = 0 THEN Face x, y, z, 4, around
                    IF block(x, y, z - 1) = 0 THEN Face x, y, z, 5, around
                END IF
            NEXT
        NEXT
    NEXT
    m& = _MESHEND
    chunks&(ci, cj) = m&
    IF m& > 0 THEN _MESHTEXTURE m&, atlas&: _MESHSHADER m&, blocksh&
END SUB

' One side of a block. The atlas has every tile in four shades: a side in a nook,
' with blocks around its corners, takes a darker one.
SUB Face (x, y, z, side, which)
    DIM vx(3), vy(3), vz(3)
    openness = 0
    FOR k = 0 TO 3
        p = k AND 1: q = k \ 2
        SELECT CASE side
            CASE 0: vx(k) = p: vy(k) = 1: vz(k) = q: openness = openness + Free(x, y + 1, z, 2 * p - 1, 0, 2 * q - 1)
            CASE 1: vx(k) = p: vy(k) = 0: vz(k) = 1 - q
            CASE 2: vx(k) = 1: vy(k) = 1 - q: vz(k) = 1 - p: openness = openness + Free(x + 1, y, z, 0, 1 - 2 * q, 1 - 2 * p)
            CASE 3: vx(k) = 0: vy(k) = 1 - q: vz(k) = p: openness = openness + Free(x - 1, y, z, 0, 1 - 2 * q, 2 * p - 1)
            CASE 4: vx(k) = p: vy(k) = 1 - q: vz(k) = 1: openness = openness + Free(x, y, z + 1, 2 * p - 1, 1 - 2 * q, 0)
            CASE 5: vx(k) = 1 - p: vy(k) = 1 - q: vz(k) = 0: openness = openness + Free(x, y, z - 1, 1 - 2 * p, 1 - 2 * q, 0)
        END SELECT
    NEXT
    shade = INT(openness / 4 * (SHADES - 1) + 0.5)
    FOR k = 0 TO 3
        _MESHVERTEX x + vx(k), y + vy(k), z + vz(k), (which + 0.03 + 0.94 * (k AND 1)) / KINDS, (shade + 0.03 + 0.94 * (k \ 2)) / SHADES
    NEXT
    _MESHTRIANGLE corners, corners + 2, corners + 1
    _MESHTRIANGLE corners + 1, corners + 2, corners + 3
    corners = corners + 4
END SUB

' How many of the three neighbours of a corner are air: 0 (a nook) to 1 (open).
FUNCTION Free (x, y, z, dx, dy, dz)
    n = 0
    IF dx = 0 THEN
        a = block(x, y + dy, z) <> 0: b = block(x, y, z + dz) <> 0
    ELSEIF dy = 0 THEN
        a = block(x + dx, y, z) <> 0: b = block(x, y, z + dz) <> 0
    ELSE
        a = block(x + dx, y, z) <> 0: b = block(x, y + dy, z) <> 0
    END IF
    c = block(x + dx, y + dy, z + dz) <> 0
    IF a AND b THEN c = -1
    Free = 1 + (a + b + c) / 3
END FUNCTION

FUNCTION Hash (x, z)
    q# = SIN(x * 127.1 + z * 311.7 + seed * 17.17) * 43758.5453
    Hash = q# - INT(q#)
END FUNCTION

FUNCTION Noise (x, z)
    i = INT(x): j = INT(z): a = x - i: b = z - j
    a = a * a * (3 - 2 * a): b = b * b * (3 - 2 * b)
    n1 = Hash(i, j) + (Hash(i + 1, j) - Hash(i, j)) * a
    n2 = Hash(i, j + 1) + (Hash(i + 1, j + 1) - Hash(i, j + 1)) * a
    Noise = n1 + (n2 - n1) * b
END FUNCTION

FUNCTION WaterMesh&
    m& = _MESHPLANE(500, 500)
    _MESHCOLOR m&, _RGBA32(40, 120, 190, 200): _MESHSHADER m&, watersh&
    WaterMesh& = m&
END FUNCTION

' Flat boxes, scattered; the shader lets them drift.
FUNCTION CloudMesh&
    _MESHBEGIN
    v& = 0
    FOR i = 1 TO 60
        x = (Hash(i, 1) - 0.5) * 260: z = (Hash(i, 2) - 0.5) * 260: y = Hash(i, 3) * 6
        w = 6 + Hash(i, 4) * 14: d = 5 + Hash(i, 5) * 10
        FOR k = 0 TO 7
            _MESHVERTEX x + (k AND 1) * w, y + ((k \ 2) AND 1) * 1.6, z + (k \ 4) * d
        NEXT
        RESTORE boxsides
        FOR k = 1 TO 12: READ a, b, c: _MESHTRIANGLE v& + a, v& + b, v& + c: NEXT
        v& = v& + 8
    NEXT
    m& = _MESHEND
    _MESHCOLOR m&, _RGBA32(255, 255, 255, 190): _MESHSHADER m&, cloudsh&
    CloudMesh& = m&
END FUNCTION

boxsides:
DATA 0,1,2,1,3,2,4,6,5,5,6,7,0,4,1,1,4,5,2,3,6,3,7,6,0,2,4,2,6,4,1,5,3,3,5,7

' ---- textures and shaders ----------------------------------------------------------

' A strip of 32 x 32 tiles: 0 = grassy side, then the kinds of blocks.
FUNCTION PaintAtlas&
    t& = _NEWIMAGE(TILE * KINDS, TILE * SHADES, 32)
    RESTORE tilecolours
    _DEST t&
    FOR k = 0 TO KINDS - 1
        READ r, g, b, rough
        FOR x = 0 TO TILE - 1
            FOR y = 0 TO TILE - 1
                n = Hash((x \ 2) + k * 40, y \ 2): m = 1 + (n - 0.5) * rough: qr = r: qg = g: qb = b
                IF k = 0 AND y < 7 + 4 * Hash(x \ 2, 77) THEN qr = 96: qg = 158: qb = 62
                IF k = STONE AND (y + 5 * (x \ 11)) MOD 12 = 0 THEN m = m * 0.8
                IF k = TRUNKS AND x MOD 6 < 2 THEN m = m * 0.72
                IF k = LEAF AND n < 0.25 THEN m = m * 0.62
                IF k = FLOWERS THEN
                    fx = (x MOD 11) - 5: fy = ((y + 5 * (x \ 11)) MOD 16) - 8: d = fx * fx + fy * fy
                    IF d < 9 THEN qr = 250: qg = 110 + 60 * (x \ 11): qb = 150: m = 1
                    IF d < 2 THEN qr = 255: qg = 230: qb = 90
                END IF
                FOR shade = 0 TO SHADES - 1
                    l = m * (0.52 + 0.48 * shade / (SHADES - 1))
                    PSET (k * TILE + x, shade * TILE + y), _RGB32(qr * l, qg * l, qb * l)
                NEXT
            NEXT
        NEXT
    NEXT
    _DEST 0
    PaintAtlas& = t&
END FUNCTION

tilecolours:
DATA 124,88,58,0.35, 98,162,64,0.3, 124,88,58,0.35, 128,130,136,0.22, 226,208,152,0.16
DATA 240,244,252,0.07, 104,76,48,0.3, 58,118,46,0.55, 98,162,64,0.3

SUB MakeShaders
    nl$ = CHR$(10)
    fog$ = "fn fog(c: vec3f, i: ShadeIn) -> vec3f {" + nl$
    fog$ = fog$ + "  let d = length(i.params[0].xyz - i.world);" + nl$
    fog$ = fog$ + "  return mix(c, i.params[1].xyz, clamp((d - 55.0) / 120.0, 0.0, 1.0)); }" + nl$
    main$ = "fn shade(i: ShadeIn) -> vec4<f32> {" + nl$
    s$ = "  return vec4f(fog(i.base.rgb * i.light, i), 1.0); }"
    blocksh& = MakeShader(fog$ + main$ + s$)
    s$ = "  let t = i.params[0].w; let p = i.world.xz;" + nl$
    s$ = s$ + "  let w = vec2f(cos(p.x * 1.3 + t * 1.4) + 0.6 * cos(p.x * 2.9 - p.y * 1.7 + t * 2.1), cos(p.y * 1.5 + t * 1.1) + 0.6 * sin(p.y * 3.1 + p.x * 1.3 - t * 1.8));" + nl$
    s$ = s$ + "  let n = normalize(vec3f(w.x * 0.09, 1.0, w.y * 0.09)); let v = normalize(i.params[0].xyz - i.world);" + nl$
    s$ = s$ + "  let f = 0.05 + 0.95 * pow(1.0 - max(dot(n, v), 0.0), 4.0);" + nl$
    s$ = s$ + "  let sun = normalize(i.params[2].xyz); let h = normalize(sun + v);" + nl$
    s$ = s$ + "  let glint = pow(max(dot(n, h), 0.0), 180.0) * 1.6 * step(0.0, sun.y);" + nl$
    s$ = s$ + "  let c = mix(i.base.rgb * i.light, i.params[1].xyz, f) + vec3f(glint);" + nl$
    s$ = s$ + "  return vec4f(fog(c, i), clamp(i.base.a + f * 0.3, 0.0, 1.0)); }"
    watersh& = MakeShader(fog$ + main$ + s$)
    s$ = "  return vec4f(mix(i.base.rgb * (i.light * 0.5 + 0.35), i.params[1].xyz, 0.25), i.base.a); }"
    cloudsh& = MakeShader(fog$ + main$ + s$)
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
