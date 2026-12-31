' Nebula: the Mandelbrot set from the other side (the "Buddhabrot"). Points that
' escape leave a trace of everywhere they went; short, middle and long journeys
' expose the blue, green and red plate of one photograph. Plain BASIC, no GPU.
' Keys: Space = begin again, Esc = quit.
CONST SW = 1600, SH = 900
CONST LONGWAY = 3000, MIDWAY = 400, SHORTWAY = 60

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex nebula"
DIM SHARED hr(SW * SH) AS SINGLE, hg(SW * SH) AS SINGLE, hb(SW * SH) AS SINGLE
DIM SHARED seed AS _UNSIGNED LONG, tries AS DOUBLE
' squares of the plane where long journeys start, found on the way
DIM SHARED spotx(200000) AS DOUBLE, spoty(200000) AS DOUBLE, spots AS LONG

seed = 2026
DO
    IF pass% < 600 THEN Expose 60000: pass% = pass% + 1: Develop
    _LIMIT 30
    _DISPLAY
    k$ = INKEY$
    IF k$ = " " THEN ERASE hr, hg, hb: pass% = 0: tries = 0
LOOP UNTIL k$ = CHR$(27)
SYSTEM

SUB Expose (n AS LONG)
    DIM i AS LONG, j AS LONG, k AS LONG, gx AS LONG, gy AS LONG, p AS LONG, s AS _UNSIGNED LONG
    DIM x AS DOUBLE, y AS DOUBLE, cx AS DOUBLE, cy AS DOUBLE, x2 AS DOUBLE, y2 AS DOUBLE, q AS DOUBLE, hop AS LONG
    s = seed
    $CHECKING:OFF
    FOR i = 1 TO n
        hop = 0
        IF spots > 500 AND (i AND 3) <> 0 THEN
            ' near a start that is known to be good
            s = s * 1664525 + 1013904223: k = INT(s / 4294967296# * spots)
            s = s * 1664525 + 1013904223: cx = spotx(k) + (s / 4294967296# - 0.5) * 0.004
            s = s * 1664525 + 1013904223: cy = spoty(k) + (s / 4294967296# - 0.5) * 0.004
            hop = 1
        ELSE
            s = s * 1664525 + 1013904223: cx = s / 4294967296# * 3 - 2.1
            s = s * 1664525 + 1013904223: cy = s / 4294967296# * 2.6 - 1.3
        END IF
        ' the two big bulbs never let go
        q = (cx - 0.25) * (cx - 0.25) + cy * cy
        IF q * (q + cx - 0.25) > 0.25 * cy * cy AND (cx + 1) * (cx + 1) + cy * cy > 0.0625 THEN
            x = 0: y = 0: x2 = 0: y2 = 0
            FOR j = 1 TO LONGWAY
                y = 2 * x * y + cy: x = x2 - y2 + cx: x2 = x * x: y2 = y * y
                IF x2 + y2 > 8 THEN EXIT FOR
            NEXT
            IF j < LONGWAY AND j > 6 THEN
                IF hop = 0 AND j > MIDWAY AND spots < 200000 THEN spotx(spots) = cx: spoty(spots) = cy: spots = spots + 1
                k = j: x = 0: y = 0: x2 = 0: y2 = 0
                FOR j = 1 TO k
                    y = 2 * x * y + cy: x = x2 - y2 + cx: x2 = x * x: y2 = y * y
                    ' lying on its side, with its mirror image
                    gx = SW * 0.60 + x * 400: gy = SH / 2 + y * 400
                    IF gx >= 0 AND gx < SW AND gy >= 0 AND gy < SH THEN
                        p = gy * SW + gx
                        IF k > MIDWAY THEN
                            hr(p) = hr(p) + 1: p = (SH - 1 - gy) * SW + gx: hr(p) = hr(p) + 1
                        ELSEIF k > SHORTWAY THEN
                            hg(p) = hg(p) + 1: p = (SH - 1 - gy) * SW + gx: hg(p) = hg(p) + 1
                        ELSE
                            hb(p) = hb(p) + 1: p = (SH - 1 - gy) * SW + gx: hb(p) = hb(p) + 1
                        END IF
                    END IF
                NEXT
            END IF
        END IF
    NEXT
    $CHECKING:ON
    seed = s
END SUB

SUB Develop
    DIM m AS _MEM, o AS _OFFSET, p AS LONG, r AS SINGLE, g AS SINGLE, b AS SINGLE, a AS SINGLE, c AS SINGLE, d AS SINGLE
    DIM mr AS DOUBLE, mg AS DOUBLE, mb AS DOUBLE
    FOR p = 0 TO SW * SH - 1 STEP 5: mr = mr + hr(p): mg = mg + hg(p): mb = mb + hb(p): NEXT
    mr = 288000 / (mr + 1): mg = 288000 / (mg + 1): mb = 288000 / (mb + 1)
    m = _MEMIMAGE(0): o = m.OFFSET
    $CHECKING:OFF
    FOR p = 0 TO SW * SH - 1
        a = hr(p) * mr: c = hg(p) * mg: d = hb(p) * mb
        ' long = gold, middle = rose, short = blue
        r = 0.30 * a + 0.15 * c + 0.020 * d: g = 0.15 * a + 0.045 * c + 0.075 * d: b = 0.035 * a + 0.13 * c + 0.23 * d
        r = 1 - EXP(-r * 0.34): g = 1 - EXP(-g * 0.34): b = 1 - EXP(-b * 0.34)
        _MEMPUT m, o, _RGB32(4 + r ^ 0.72 * 251, 4 + g ^ 0.72 * 251, 10 + b ^ 0.72 * 245) AS _UNSIGNED LONG
        o = o + 4
    NEXT
    $CHECKING:ON
    _MEMFREE m
END SUB
