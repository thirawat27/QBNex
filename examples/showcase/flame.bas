' Fractal flame: one point jumps about by a few random rules, hundreds of millions
' of times. The picture is only the count of how often it lands on each spot, on a
' logarithmic scale. All of it runs on the processor, in plain BASIC.
' Keys: Space = next flame, S = a random one, Esc = quit.
' Command line: the number of a flame to start with.
CONST SW = 1600, SH = 900, SS = 2
CONST GW = SW * SS, GH = SH * SS
CONST PI = 3.14159265358979#
CONST NV = 7

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex flame"
DIM SHARED den(GW * GH) AS SINGLE, hr(GW * GH) AS SINGLE, hg(GW * GH) AS SINGLE, hb(GW * GH) AS SINGLE
DIM SHARED ca(5) AS DOUBLE, cb(5) AS DOUBLE, cc(5) AS DOUBLE, cd(5) AS DOUBLE, ce(5) AS DOUBLE, cf(5) AS DOUBLE
DIM SHARED kind(5) AS LONG, vary(5) AS DOUBLE, chance(5) AS DOUBLE, tint(5) AS DOUBLE
DIM SHARED pr(255) AS SINGLE, pg(255) AS SINGLE, pb(255) AS SINGLE
DIM SHARED rules AS LONG, sym AS LONG, seed AS _UNSIGNED LONG
DIM SHARED midx AS DOUBLE, midy AS DOUBLE, zoom AS DOUBLE
DIM SHARED px AS DOUBLE, py AS DOUBLE, pc AS DOUBLE

DIM good(50) AS LONG
DO
    READ g&
    IF g& < 0 THEN EXIT DO
    good(count%) = g&: count% = count% + 1
LOOP
DATA 14,7,22,5,17,8,18,-1

now% = 0: number& = good(0)
IF VAL(COMMAND$) > 0 THEN number& = VAL(COMMAND$)
DO
    MakeFlame number&
    pass% = 0
    DO
        IF pass% < 100 THEN
            Jump 3000000
            pass% = pass% + 1
            Develop
        END IF
        _LIMIT 30
        _DISPLAY
        k$ = UCASE$(INKEY$)
    LOOP UNTIL k$ = " " OR k$ = "S" OR k$ = CHR$(27)
    IF k$ = "S" THEN number& = INT(TIMER * 10) MOD 100000 + 1
    IF k$ = " " THEN now% = (now% + 1) MOD count%: number& = good(now%)
LOOP UNTIL k$ = CHR$(27)
SYSTEM

' the rules, the colours and the frame of flame number n
SUB MakeFlame (n AS LONG)
    x = RND(-n)
    RANDOMIZE USING n
    seed = n * 7919 + 1
    rules = 2 + INT(RND * 3)
    sym = 1 + INT(RND * RND * 5)
    total = 0
    FOR i% = 0 TO rules - 1
        a = RND * 2 * PI: s = 0.45 + RND * 0.55: skew = (RND - 0.5) * 0.9
        ca(i%) = COS(a) * s: cb(i%) = -SIN(a + skew) * s: cd(i%) = SIN(a) * s: ce(i%) = COS(a + skew) * s
        cc(i%) = (RND - 0.5) * 2: cf(i%) = (RND - 0.5) * 2
        kind(i%) = INT(RND * NV): vary(i%) = 0.55 + RND * 0.45
        chance(i%) = 0.25 + RND: total = total + chance(i%)
        tint(i%) = i% / (rules - 0.999)
    NEXT
    sum = 0
    FOR i% = 0 TO rules - 1: sum = sum + chance(i%) / total: chance(i%) = sum: NEXT
    chance(rules - 1) = 1.1
    ' three waves of colour make a smooth palette
    p1 = RND: p2 = p1 + 0.10 + RND * 0.25: p3 = p2 + 0.10 + RND * 0.25: f = 0.6 + RND * 0.5
    FOR i% = 0 TO 255
        t = i% / 255 * f
        pr(i%) = 0.52 + 0.48 * COS(2 * PI * (t + p1)): pg(i%) = 0.42 + 0.42 * COS(2 * PI * (t + p2)): pb(i%) = 0.55 + 0.45 * COS(2 * PI * (t + p3))
    NEXT
    ERASE den, hr, hg, hb
    ' a trial run finds where the flame is
    px = 0.1: py = 0.2: pc = 0.5
    DIM tx(20000) AS DOUBLE, ty(20000) AS DOUBLE
    mx = 0: my = 0
    FOR i& = -50 TO 20000
        Hop
        IF i& >= 0 THEN tx(i&) = px: ty(i&) = py: mx = mx + px / 20001: my = my + py / 20001
    NEXT
    dev = 0
    FOR i& = 0 TO 20000
        dx = ABS(tx(i&) - mx) * 0.5: dy = ABS(ty(i&) - my)
        IF dx > 6 THEN dx = 6
        IF dy > 6 THEN dy = 6
        dev = dev + (dx + dy) / 20001
    NEXT
    IF dev < 0.01 THEN dev = 0.01
    midx = mx: midy = my: zoom = GH * 0.235 / dev
END SUB

' one jump, for the trial run
SUB Hop
    DIM x AS DOUBLE, y AS DOUBLE, r AS DOUBLE, a AS DOUBLE
    q = RND: i% = 0
    WHILE q > chance(i%): i% = i% + 1: WEND
    x = ca(i%) * px + cb(i%) * py + cc(i%): y = cd(i%) * px + ce(i%) * py + cf(i%)
    Bend kind(i%), vary(i%), x, y, RND
    IF sym > 1 THEN
        a = INT(RND * sym) * 2 * PI / sym
        r = x * COS(a) - y * SIN(a): y = x * SIN(a) + y * COS(a): x = r
    END IF
    IF ABS(x) + ABS(y) > 1E6 THEN x = RND: y = RND
    px = x: py = y
END SUB

SUB Bend (k AS LONG, v AS DOUBLE, x AS DOUBLE, y AS DOUBLE, u AS DOUBLE)
    DIM r AS DOUBLE, a AS DOUBLE, nx AS DOUBLE, ny AS DOUBLE
    r = SQR(x * x + y * y) + 1E-9
    SELECT CASE k
        CASE 0: nx = SIN(x): ny = SIN(y)
        CASE 1: nx = x / (r * r): ny = y / (r * r)
        CASE 2: nx = x * SIN(r * r) - y * COS(r * r): ny = x * COS(r * r) + y * SIN(r * r)
        CASE 3: a = _ATAN2(x, y) / 2: IF u > 0.5 THEN a = a + PI
            nx = SQR(r) * COS(a): ny = SQR(r) * SIN(a)
        CASE 4: a = _ATAN2(x, y): nx = r * SIN(a + r): ny = r * COS(a - r)
        CASE 5: a = _ATAN2(x, y) / PI: nx = a * SIN(PI * r): ny = a * COS(PI * r)
        CASE 6: a = 2 / (r + 1): nx = a * x * 1.2: ny = a * y * 1.2
    END SELECT
    x = nx * v + x * (1 - v): y = ny * v + y * (1 - v)
END SUB

' n jumps; each adds its colour to the spot where it lands
SUB Jump (n AS LONG)
    DIM x AS DOUBLE, y AS DOUBLE, nx AS DOUBLE, ny AS DOUBLE, r AS DOUBLE, a AS DOUBLE, v AS DOUBLE, u AS DOUBLE, c AS DOUBLE
    DIM turnc(8) AS DOUBLE, turns(8) AS DOUBLE
    DIM i AS LONG, j AS LONG, k AS LONG, gx AS LONG, gy AS LONG, p AS LONG
    DIM s AS _UNSIGNED LONG
    FOR i = 0 TO sym - 1: turnc(i) = COS(i * 2 * PI / sym): turns(i) = SIN(i * 2 * PI / sym): NEXT
    x = px: y = py: c = pc: s = seed
    $CHECKING:OFF
    FOR i = 1 TO n
        s = s * 1664525 + 1013904223: u = s / 4294967296#
        j = 0
        WHILE u > chance(j): j = j + 1: WEND
        nx = ca(j) * x + cb(j) * y + cc(j): ny = cd(j) * x + ce(j) * y + cf(j)
        v = vary(j): r = SQR(nx * nx + ny * ny) + 1E-9
        SELECT CASE kind(j)
            CASE 0: x = SIN(nx): y = SIN(ny)
            CASE 1: x = nx / (r * r): y = ny / (r * r)
            CASE 2: a = r * r: x = nx * SIN(a) - ny * COS(a): y = nx * COS(a) + ny * SIN(a)
            CASE 3: a = _ATAN2(nx, ny) / 2
                s = s * 1664525 + 1013904223: IF s > 2147483647 THEN a = a + PI
                x = SQR(r) * COS(a): y = SQR(r) * SIN(a)
            CASE 4: a = _ATAN2(nx, ny): x = r * SIN(a + r): y = r * COS(a - r)
            CASE 5: a = _ATAN2(nx, ny) / PI: x = a * SIN(PI * r): y = a * COS(PI * r)
            CASE 6: a = 2.4 / (r + 1): x = a * nx: y = a * ny
        END SELECT
        x = x * v + nx * (1 - v): y = y * v + ny * (1 - v)
        IF sym > 1 THEN
            s = s * 1664525 + 1013904223: k = INT(s / 4294967296# * sym)
            r = x * turnc(k) - y * turns(k): y = x * turns(k) + y * turnc(k): x = r
        END IF
        IF ABS(x) + ABS(y) > 1E6 THEN x = u: y = 1 - u
        c = (c + tint(j)) * 0.5
        gx = (x - midx) * zoom + GW / 2: gy = (y - midy) * zoom + GH / 2
        IF gx >= 0 AND gx < GW AND gy >= 0 AND gy < GH THEN
            p = gy * GW + gx: k = c * 255
            den(p) = den(p) + 1: hr(p) = hr(p) + pr(k): hg(p) = hg(p) + pg(k): hb(p) = hb(p) + pb(k)
        END IF
    NEXT
    $CHECKING:ON
    px = x: py = y: pc = c: seed = s
END SUB

' from counts to light: logarithm, then gamma; each pixel is the mean of 2 x 2 counts
SUB Develop
    DIM m AS _MEM, o AS _OFFSET
    DIM x AS LONG, y AS LONG, i AS LONG, j AS LONG, p AS LONG, r AS SINGLE, g AS SINGLE, b AS SINGLE, l AS SINGLE, f AS SINGLE, d AS SINGLE, top AS SINGLE
    m = _MEMIMAGE(0)
    FOR p = 0 TO GW * GH - 1 STEP 7
        IF den(p) > 0 THEN total# = total# + den(p): used& = used& + 1
    NEXT
    IF used& = 0 THEN EXIT SUB
    top = LOG(1 + 14 * total# / used&)
    mean = total# / used&
    $CHECKING:OFF
    FOR y = 0 TO SH - 1
        o = m.OFFSET + y * SW * 4
        FOR x = 0 TO SW - 1
            r = 0: g = 0: b = 0
            FOR j = 0 TO 1
                p = (y * 2 + j) * GW + x * 2
                FOR i = 0 TO 1
                    d = den(p)
                    IF d > 0 THEN
                        l = LOG(1 + d) / top: f = l ^ 0.62 * l / d
                        r = r + hr(p) * f: g = g + hg(p) * f: b = b + hb(p) * f
                    END IF
                    p = p + 1
                NEXT
            NEXT
            r = r * 0.62 + 0.002: g = g * 0.62 + 0.002: b = b * 0.62 + 0.007
            ' bright spots go to white instead of a flat colour
            l = (r + g + b) * 0.12: r = r + l * l: g = g + l * l: b = b + l * l
            r = 1 - EXP(-r * 1.9): g = 1 - EXP(-g * 1.9): b = 1 - EXP(-b * 1.9)
            _MEMPUT m, o, _RGB32(SQR(r) * r ^ 0.12 * 255, SQR(g) * g ^ 0.12 * 255, SQR(b) * b ^ 0.12 * 255) AS _UNSIGNED LONG
            o = o + 4
        NEXT
    NEXT
    $CHECKING:ON
    _MEMFREE m
END SUB
