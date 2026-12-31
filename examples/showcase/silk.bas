' Silk: tens of thousands of threads follow an invisible wind. Each is faint; where
' many run side by side they shine like cloth. Processor only, plain BASIC.
' Keys: Space = another wind, Esc = quit. Command line: the number of a wind.
CONST SW = 1600, SH = 900, SS = 2
CONST GW = SW * SS, GH = SH * SS

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex silk"
DIM SHARED hr(GW * GH) AS SINGLE, hg(GW * GH) AS SINGLE, hb(GW * GH) AS SINGLE
DIM SHARED grid(255, 255) AS SINGLE, passes AS LONG
wind& = VAL(COMMAND$): IF wind& = 0 THEN wind& = 1
Begin wind&
DO
    IF passes < 120 THEN Weave 700: passes = passes + 1: Develop
    _LIMIT 30
    _DISPLAY
    k$ = INKEY$
    IF k$ = " " THEN wind& = wind& + 1: Begin wind&
LOOP UNTIL k$ = CHR$(27)
SYSTEM

SUB Begin (n AS LONG)
    x = RND(-n)
    RANDOMIZE USING n
    FOR y% = 0 TO 255: FOR x% = 0 TO 255: grid(x%, y%) = RND: NEXT: NEXT
    ERASE hr, hg, hb
    passes = 0
END SUB

FUNCTION Noise! (x AS SINGLE, y AS SINGLE)
    DIM ix AS LONG, iy AS LONG, fx AS SINGLE, fy AS SINGLE, a AS SINGLE, b AS SINGLE, jx AS LONG, jy AS LONG
    ix = INT(x): iy = INT(y): fx = x - ix: fy = y - iy
    ix = ix AND 255: iy = iy AND 255: jx = (ix + 1) AND 255: jy = (iy + 1) AND 255
    fx = fx * fx * fx * (fx * (fx * 6 - 15) + 10): fy = fy * fy * fy * (fy * (fy * 6 - 15) + 10)
    a = grid(ix, iy) + (grid(jx, iy) - grid(ix, iy)) * fx
    b = grid(ix, jy) + (grid(jx, jy) - grid(ix, jy)) * fx
    Noise! = a + (b - a) * fy
END FUNCTION

' a sheet is a row of threads that start side by side and stay together
SUB Weave (threads AS LONG)
    DIM x AS SINGLE, y AS SINGLE, vx AS SINGLE, vy AS SINGLE, a AS SINGLE, e AS SINGLE, l AS SINGLE, i AS LONG, j AS LONG, p AS LONG
    DIM gx AS LONG, gy AS LONG, fx AS SINGLE, fy AS SINGLE, r AS SINGLE, g AS SINGLE, b AS SINGLE, w AS SINGLE, sheet AS LONG, q AS SINGLE, steps AS LONG
    sheet = passes MOD 6
    steps = 2300
    $CHECKING:OFF
    FOR i = 1 TO threads
        q = RND
        ' every sheet starts on its own slanting line at the left
        x = -420 + 120 * q * (sheet AND 1): y = GH * (0.02 + 0.19 * sheet) + (q - 0.5) * GH * 0.40
        w = 1.1 * sheet
        SELECT CASE sheet
            CASE 0: r = 1.0: g = 0.32 + 0.35 * q: b = 0.10
            CASE 1: r = 1.0: g = 0.10 + 0.12 * q: b = 0.30 + 0.25 * q
            CASE 2: r = 0.72 + 0.2 * q: g = 0.10: b = 0.90
            CASE 3: r = 0.20 + 0.2 * q: g = 0.26: b = 1.0
            CASE 4: r = 0.04: g = 0.55 + 0.2 * q: b = 0.95
            CASE 5: r = 0.10: g = 0.90: b = 0.62 + 0.2 * q
        END SELECT
        FOR j = 1 TO steps
            e = 0.00092
            a = (Noise!(x * e + 20 + w * 0.10, y * e * 1.25 + 7) - 0.5) * 3.3 + (Noise!(x * e * 2.7 + 50, y * e * 2.7 + w * 0.3) - 0.5) * 0.9
            vx = COS(a) + 0.25: vy = SIN(a) * 1.25
            l = 2.1 / SQR(vx * vx + vy * vy): x = x + vx * l: y = y + vy * l
            gx = INT(x): gy = INT(y)
            IF gx >= GW - 1 THEN EXIT FOR
            IF gx >= 0 AND gy >= 0 AND gy < GH - 1 THEN
                fx = x - gx: fy = y - gy: p = gy * GW + gx
                l = (1 - fx) * (1 - fy): hr(p) = hr(p) + r * l: hg(p) = hg(p) + g * l: hb(p) = hb(p) + b * l
                p = p + 1: l = fx * (1 - fy): hr(p) = hr(p) + r * l: hg(p) = hg(p) + g * l: hb(p) = hb(p) + b * l
                p = p + GW: l = fx * fy: hr(p) = hr(p) + r * l: hg(p) = hg(p) + g * l: hb(p) = hb(p) + b * l
                p = p - 1: l = (1 - fx) * fy: hr(p) = hr(p) + r * l: hg(p) = hg(p) + g * l: hb(p) = hb(p) + b * l
            END IF
        NEXT
    NEXT
    $CHECKING:ON
END SUB

SUB Develop
    DIM m AS _MEM, o AS _OFFSET, p AS LONG, r AS SINGLE, g AS SINGLE, b AS SINGLE, k AS SINGLE, x AS LONG, y AS LONG, l AS SINGLE
    m = _MEMIMAGE(0): o = m.OFFSET: k = 2.3 / (passes + 2)
    $CHECKING:OFF
    FOR y = 0 TO SH - 1
        p = y * 2 * GW
        FOR x = 0 TO SW - 1
            r = (hr(p) + hr(p + 1) + hr(p + GW) + hr(p + GW + 1)) * k: g = (hg(p) + hg(p + 1) + hg(p + GW) + hg(p + GW + 1)) * k: b = (hb(p) + hb(p + 1) + hb(p + GW) + hb(p + GW + 1)) * k
            l = (r + g + b) * 0.035: l = l * l: r = r * 0.42 + l + 0.004: g = g * 0.42 + l + 0.004: b = b * 0.42 + l + 0.012
            r = 1 - EXP(-r): g = 1 - EXP(-g): b = 1 - EXP(-b)
            _MEMPUT m, o, _RGB32(r ^ 0.7 * 255, g ^ 0.7 * 255, b ^ 0.7 * 255) AS _UNSIGNED LONG
            o = o + 4: p = p + 2
        NEXT
    NEXT
    $CHECKING:ON
    _MEMFREE m
END SUB
