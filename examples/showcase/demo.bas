' Megademo: a homage to the demo scene, with every pixel and every note worked out
' while it runs. Six parts change with the music: stars and a logo of light,
' plasma, a tunnel, a rotating zoomer, a morphing cloud of dots, and fire. The tune
' (drums, bass, chords, lead, echo) is synthesised sample by sample for _SNDRAW.
' Keys: 1-6 = jump to a part, M = music on/off, Esc = quit.
' Command line: WAV=file writes one round of the tune into a sound file and ends.
DEFSNG A-Z
CONST VW = 480, VH = 300, ZOOM = 2, PI = 3.14159265, TAU = 6.2831853
CONST BPM = 124, BARS = 32, PARTS = 6, PARTLEN = 60 / BPM * 16 '  a part lasts four bars
CONST STARS = 700, DOTS = 640, ECHO = 16384

SCREEN _NEWIMAGE(VW * ZOOM, VH * ZOOM, 32)
_TITLE "QBNex megademo"
DIM SHARED sine(1023), page&, time, beat
DIM SHARED starx(STARS), stary(STARS), starz(STARS)
DIM SHARED far(VW - 1, VH - 1) AS LONG, turn(VW - 1, VH - 1) AS LONG, cloth(255, 255) AS LONG
DIM SHARED smoke(255, 255) AS LONG, firecolour(255) AS _UNSIGNED LONG
DIM SHARED melody(127), bass(15), chord(3, 2), rate
DIM SHARED echol(ECHO - 1), echor(ECHO - 1)

RANDOMIZE USING 9
Prepare
RESTORE tune
FOR i = 0 TO 127: READ melody(i): NEXT
FOR i = 0 TO 3: READ chord(i, 0), chord(i, 1), chord(i, 2): NEXT
FOR i = 0 TO 15: READ bass(i): NEXT
p = INSTR(UCASE$(COMMAND$), "WAV=")
IF p THEN WriteTune MID$(COMMAND$, p + 4): SYSTEM

rate = _SNDRATE
page& = _NEWIMAGE(VW, VH, 32)
music = -1
DO
    IF music THEN Pump
    time = time + 1 / 60
    beat = 1 - (time * BPM / 60 - INT(time * BPM / 60)): beat = beat * beat ' 1 on the beat, then falling
    part = INT(time / PARTLEN) MOD PARTS
    into = time - INT(time / PARTLEN) * PARTLEN
    _DEST page&
    SELECT CASE part
        CASE 0: Starfield: Logo into
        CASE 1: Plasma
        CASE 2: Tunnel
        CASE 3: Zoomer
        CASE 4: Cloud into
        CASE 5: Fire
    END SELECT
    Scroller
    ' a flash hides the change to the next part
    fade = 0: IF into < 0.5 THEN fade = 1 - into * 2
    IF fade > 0 THEN LINE (0, 0)-(VW, VH), _RGBA32(255, 255, 255, 255 * fade * fade), BF
    _DEST 0
    _PUTIMAGE (0, 0)-(VW * ZOOM - 1, VH * ZOOM - 1), page&, 0
    _DISPLAY
    _LIMIT 60
    k$ = UCASE$(INKEY$)
    IF k$ = "M" THEN music = NOT music
    IF k$ >= "1" AND k$ <= "6" THEN time = (VAL(k$) - 1) * PARTLEN
LOOP UNTIL k$ = CHR$(27)
SYSTEM

SUB Prepare
    FOR i = 0 TO 1023: sine(i) = SIN(i / 1024 * TAU): NEXT
    FOR i = 1 TO STARS: starx(i) = (RND - 0.5) * 900: stary(i) = (RND - 0.5) * 600: starz(i) = RND * 500 + 1: NEXT
    ' the tunnel: how deep and at which angle every pixel looks into it
    FOR y = 0 TO VH - 1
        FOR x = 0 TO VW - 1
            d = SQR((x - VW / 2) ^ 2 + (y - VH / 2) ^ 2) + 0.5
            far(x, y) = 9000 / d
            turn(x, y) = (_ATAN2(y - VH / 2, x - VW / 2) / TAU + 1) * 512
        NEXT
    NEXT
    ' a woven pattern with a diamond in each square
    FOR y = 0 TO 255
        FOR x = 0 TO 255
            a = x AND 63: b = y AND 63: d = ABS(a - 32) + ABS(b - 32)
            k = 90 + 45 * SIN((x XOR y) * 0.05) + 25 * (((x \ 4 + y \ 4) AND 1))
            IF d < 24 THEN k = 235 - d * 5
            IF a < 3 OR b < 3 THEN k = 24
            cloth(x, y) = k
        NEXT
    NEXT
    FOR i = 0 TO 255
        r = i * 3: g = (i - 70) * 2.2: b = (i - 170) * 3
        IF r > 255 THEN r = 255
        IF g < 0 THEN g = 0
        IF g > 255 THEN g = 255
        IF b < 0 THEN b = 0
        firecolour(i) = _RGB32(r, g, b)
    NEXT
    ' smooth noise that repeats every 256 cells, blended from 16 x 16 random values
    DIM knot(15, 15)
    FOR y = 0 TO 15: FOR x = 0 TO 15: knot(x, y) = 255 * RND: NEXT: NEXT
    FOR y = 0 TO 255
        a = y \ 16: b = (a + 1) AND 15: v = (y AND 15) / 16: v = v * v * (3 - 2 * v)
        FOR x = 0 TO 255
            c = x \ 16: d = (c + 1) AND 15: u = (x AND 15) / 16: u = u * u * (3 - 2 * u)
            smoke(x, y) = (knot(c, a) * (1 - u) + knot(d, a) * u) * (1 - v) + (knot(c, b) * (1 - u) + knot(d, b) * u) * v
        NEXT
    NEXT
END SUB

FUNCTION Wave (x) ' a fast sine, x in turns
    Wave = sine(INT(x * 1024) AND 1023)
END FUNCTION

' ---- the parts ----------------------------------------------------------------------

SUB Starfield
    LINE (0, 0)-(VW, VH), _RGBA32(4, 4, 18, 120), BF
    a = Wave(time * 0.05) * 0.8: c = COS(a): s = SIN(a)
    FOR i = 1 TO STARS
        starz(i) = starz(i) - 3 - 7 * beat
        IF starz(i) < 1 THEN starz(i) = starz(i) + 500
        x = starx(i) * c - stary(i) * s: y = starx(i) * s + stary(i) * c
        k = 120 / starz(i): q = 120 / (starz(i) + 14)
        l = 255 * (1 - starz(i) / 500)
        LINE (VW / 2 + x * q, VH / 2 + y * q)-(VW / 2 + x * k, VH / 2 + y * k), _RGB32(l * 0.75, l * 0.85, l)
    NEXT
END SUB

' The name, built from bars of light: 1 bits of the 8x16 font become glowing dots.
SUB Logo (into) STATIC
    IF mask& = 0 THEN
        mask& = _NEWIMAGE(40, 16, 32)
        _DEST mask&: COLOR _RGB32(255, 255, 255), 0: _PRINTSTRING (0, 0), "QBNEX": _DEST page&
    END IF
    _SOURCE mask&
    FOR y = 2 TO 12
        FOR x = 0 TO 39
            IF _RED32(POINT(x, y)) > 128 THEN
                wx = VW / 2 + (x - 19.5) * 10.4: wy = VH / 2 - 14 + (y - 7) * 11 + 9 * Wave(time * 0.6 + x * 0.025)
                l = 0.6 + 0.4 * Wave(time * 0.5 - x * 0.03 + y * 0.02)
                k = (into * 1.4 - x * 0.03): IF k > 1 THEN k = 1
                IF k > 0 THEN
                    LINE (wx - 5, wy - 5)-(wx + 5, wy + 5), _RGBA32(80 + 150 * l, 60 + 90 * beat, 255, 70 * k), BF
                    LINE (wx - 4, wy - 4)-(wx + 3, wy + 3), _RGBA32(90 + 165 * l, 120 + 100 * l, 255, 255 * k), BF
                    LINE (wx - 4, wy - 4)-(wx + 3, wy - 3), _RGBA32(255, 255, 255, 200 * k), BF
                END IF
            END IF
        NEXT
    NEXT
    _SOURCE 0
END SUB

SUB Plasma
    a = time * 0.13: b = time * 0.09
    FOR y = 0 TO VH - 1 STEP 2
        k1 = Wave(y * 0.0031 + a) * 0.5: k2 = y * 0.0023 - b * 1.7
        FOR x = 0 TO VW - 1 STEP 2
            dx = x - VW / 2 - 90 * k1: dy = y - VH / 2
            v = Wave(x * 0.0027 + k1 + a) + Wave(k2 + x * 0.0014) + Wave(SQR(dx * dx + dy * dy) * 0.005 - time * 0.35) + beat * 0.25
            r = 128 + 127 * Wave(v * 0.17 + 0.02): g = 90 + 90 * Wave(v * 0.17 + 0.36): bl = 160 + 95 * Wave(v * 0.17 + 0.62)
            LINE (x, y)-(x + 1, y + 1), _RGB32(r, g, bl), BF
        NEXT
    NEXT
    ' copper bars in front
    FOR i = 0 TO 5
        cy = VH / 2 - 14 + 86 * Wave(time * 0.34 + i * 0.055)
        FOR j = -7 TO 7
            l = COS(j / 7.5 * PI / 2)
            LINE (0, cy + j)-(VW, cy + j), _RGBA32(255 * l, (70 + i * 34) * l, (190 - i * 24) * l, 235)
        NEXT
    NEXT
END SUB

SUB Tunnel
    s1& = INT(time * 150) AND 1023: s2& = INT(time * 46 + 40 * Wave(time * 0.07)) AND 1023
    r = 0.65 + 0.35 * Wave(time * 0.06): g = 0.5 + 0.3 * Wave(time * 0.06 + 0.3): b = 0.8 + 0.2 * Wave(time * 0.06 + 0.6)
    FOR y& = 0 TO VH - 1
        FOR x& = 0 TO VW - 1
            d& = far(x&, y&)
            c = cloth((d& + s1&) AND 255, (turn(x&, y&) + s2& + d& \ 6) AND 255)
            l = 62 / (d& + 26): IF l > 1 THEN l = 1
            l = l * (1 + beat * 0.6)
            PSET (x&, y&), _RGB32(c * l * r, c * l * g, c * l * b)
        NEXT
    NEXT
END SUB

SUB Zoomer
    a = time * 0.09: scal = 0.75 + 0.55 * Wave(time * 0.11) + 0.12 * beat
    c = Wave(a + 0.25) * scal: s = Wave(a) * scal
    u0 = 300 * Wave(time * 0.05) - VW / 2 * c + VH / 2 * s: v0 = 300 * Wave(time * 0.04) - VW / 2 * s - VH / 2 * c
    FOR y& = 0 TO VH - 1
        u = u0 - y& * s: v = v0 + y& * c
        FOR x& = 0 TO VW - 1
            iu& = INT(u) AND 1023: iv& = INT(v) AND 1023
            k = cloth(iu& AND 255, iv& AND 255)
            SELECT CASE ((iu& \ 64) + (iv& \ 64)) AND 3
                CASE 0: PSET (x&, y&), _RGB32(k, k * 0.42, k * 0.55)
                CASE 1: PSET (x&, y&), _RGB32(k * 0.3, k * 0.62, k)
                CASE 2: PSET (x&, y&), _RGB32(k, k * 0.78, k * 0.3)
                CASE 3: PSET (x&, y&), _RGB32(k * 0.5, k * 0.35, k * 0.9)
            END SELECT
            u = u + c: v = v + s
        NEXT
    NEXT
END SUB

' Dots on a sphere, a knot, a wavy sheet and a cube, flowing from one into the next.
SUB Cloud (into)
    FOR y = 0 TO VH - 1
        LINE (0, y)-(VW, y), _RGB32(10 + 26 * y / VH, 8 + 10 * y / VH, 30 + 52 * y / VH)
    NEXT
    phase = into / PARTLEN * 4: form = INT(phase): k = (phase - form) * 3 - 2: IF k < 0 THEN k = 0
    k = k * k * (3 - 2 * k)
    ca = COS(time * 0.9): sa = SIN(time * 0.9): cb = COS(time * 0.55): sb = SIN(time * 0.55)
    FOR i = 0 TO DOTS - 1
        Figure form, i, x1, y1, z1
        Figure (form + 1) MOD 4, i, x2, y2, z2
        x = x1 + (x2 - x1) * k: y = y1 + (y2 - y1) * k: z = z1 + (z2 - z1) * k
        q = x * ca - z * sa: z = x * sa + z * ca: x = q
        q = y * cb - z * sb: z = y * sb + z * cb: y = q
        s = 300 / (3.4 + z): px = VW / 2 + x * s: py = VH / 2 - 12 + y * s
        l = (1.7 - z) / 3.2: r = 1 + 2.4 * l + beat
        IF l < 0.15 THEN l = 0.15
        t = i / DOTS
        c~& = _RGBA32((140 + 115 * Wave(t)) * l, (150 + 90 * Wave(t + 0.33)) * l, 255 * l, 230)
        LINE (px - r, py - r / 2)-(px + r, py + r / 2), c~&, BF
        LINE (px - r / 2, py - r)-(px + r / 2, py + r), c~&, BF
    NEXT
END SUB

SUB Figure (kind, i, x, y, z)
    t = i / DOTS
    SELECT CASE kind
        CASE 0
            y = 1 - 2 * t: r = SQR(1 - y * y) * 1.15: a = i * 2.39996
            x = COS(a) * r: z = SIN(a) * r: y = y * 1.15
        CASE 1
            a = t * TAU: r = 0.75 + 0.32 * COS(3 * a)
            b = i * 2.4
            x = r * COS(2 * a) + 0.12 * COS(b): y = r * SIN(2 * a) + 0.12 * SIN(b): z = 0.5 * SIN(3 * a) + 0.12 * COS(b)
        CASE 2
            x = ((i MOD 32) / 31 - 0.5) * 2.8: z = (INT(i / 32) / 19 - 0.5) * 2.2
            y = 0.3 * SIN(x * 3 + time * 3) + 0.2 * COS(z * 4 + time * 2)
        CASE 3
            a = (i \ 6) / (DOTS / 6): u = (a * 11 - INT(a * 11)) * 1.7 - 0.85: v = INT(a * 11) / 10 * 1.7 - 0.85
            w = 0.85: IF i AND 1 THEN w = -0.85
            SELECT CASE (i \ 2) MOD 3
                CASE 0: x = w: y = u: z = v
                CASE 1: x = u: y = w: z = v
                CASE 2: x = u: y = v: z = w
            END SELECT
    END SELECT
END SUB

' Three layers of smoke-like noise rise at their own speed; the more of it is
' left at a height, the hotter the flame there.
SUB Fire
    w& = VW \ 2: h& = VH \ 2
    FOR y& = 0 TO h& - 1
        cool = 270 * (1 - y& / h&) + 25 - 25 * beat
        FOR x& = 0 TO w& - 1
            sway& = (smoke(x& AND 255, (y& + time * 45) AND 255) - 128) \ 10
            c& = smoke((x& + sway&) AND 255, (y& \ 2 + time * 60) AND 255)
            c& = c& + smoke((x& * 2 + sway& + 91) AND 255, (y& + time * 130) AND 255) \ 2
            c& = c& + smoke((x& * 4 + 33) AND 255, (y& * 2 + time * 280) AND 255) \ 4 - cool
            IF c& < 0 THEN c& = 0 ELSE IF c& > 255 THEN c& = 255
            LINE (x& * 2, y& * 2)-(x& * 2 + 1, y& * 2 + 1), firecolour(c&), BF
        NEXT
    NEXT
    ' embers
    FOR i = 1 TO 60
        t = time * (0.25 + (i MOD 7) * 0.04) + i * 0.37: k = t - INT(t)
        x = VW * (0.5 + 0.48 * SIN(i * 12.7)) + 14 * SIN(time * 2 + i): y = VH * (1 - k)
        PSET (x, y), _RGBA32(255, 200, 90, 255 * (1 - k)): PSET (x + 1, y), _RGBA32(255, 140, 40, 200 * (1 - k))
    NEXT
END SUB

SUB Scroller STATIC
    IF strip& = 0 THEN
        t$ = "      WELCOME TO THE QBNEX MEGADEMO ...  EVERY PIXEL AND EVERY NOTE IS WORKED OUT LIVE IN BASIC ...  "
        t$ = t$ + "NO PICTURES, NO SAMPLES, NO LIBRARIES ...  STARS, PLASMA, TUNNEL, ZOOMER, DOTS AND FIRE ...  "
        t$ = t$ + "GREETINGS TO EVERYONE WHO TYPED IN A LISTING FROM A MAGAZINE AND STAYED UP ALL NIGHT ...      "
        wide = LEN(t$) * 8
        strip& = _NEWIMAGE(wide, 16, 32)
        _DEST strip&: COLOR _RGB32(255, 255, 255), 0: _PRINTSTRING (0, 0), t$: _DEST page&
    END IF
    LINE (0, VH - 40)-(VW, VH), _RGBA32(0, 0, 12, 130), BF
    from = time * 62
    FOR x = 0 TO VW - 1 STEP 2
        sx = (from + x / 2) - INT((from + x / 2) / wide) * wide
        y = VH - 36 + 5 * Wave(x * 0.004 + time * 0.7)
        _PUTIMAGE (x + 1, y + 1)-(x + 2, y + 32), strip&, page&, (sx, 0)-(sx, 15)
        LINE (x + 1, y + 1)-(x + 2, y + 32), _RGBA32(0, 0, 0, 0)
        _PUTIMAGE (x, y)-(x + 1, y + 31), strip&, page&, (sx, 0)-(sx, 15)
    NEXT
END SUB

' ---- the tune -------------------------------------------------------------------------

SUB Pump
    IF rate <= 0 THEN EXIT SUB
    DO WHILE _SNDRAWLEN < 0.09
        FOR i = 1 TO 256
            NextSample l, r
            _SNDRAW l, r
        NEXT
    LOOP
END SUB

' One stereo sample. A step is a sixteenth note; the drums, the bass, the chords and
' the lead join one after the other.
SUB NextSample (l, r) STATIC
    IF wait1 <= 0 THEN
        wait1 = wait1 + rate * 60 / BPM / 4
        bar = INT(stp / 16) MOD BARS: s = stp MOD 16: c = INT(bar) MOD 4
        IF s MOD 4 = 0 AND bar <> 15 THEN kick = 1: kickph = 0
        IF bar >= 4 AND s MOD 8 = 4 THEN snare = 1
        IF bar >= 2 AND s MOD 2 = 0 THEN hat = 0.6: IF s MOD 4 = 2 THEN hat = 1
        IF bar >= 4 AND bass(s) > -90 THEN bassf = Pitch(chord(c, 0) - 24 + bass(s)): bassenv = 1
        FOR n = 0 TO 2: padf(n) = Pitch(chord(c, n)): NEXT
        arpf = Pitch(chord(c, stp MOD 3) + 12 * ((stp \ 3) MOD 2) + 12): arpenv = 1
        m = melody(stp MOD 128)
        IF bar >= 8 AND m > 0 THEN leadf = Pitch(m): leadenv = 1
        stp = stp + 1
    END IF
    wait1 = wait1 - 1
    dt = 1 / rate
    ' drums: a falling sine, noise with a tone, short bright noise
    kick = kick * (1 - 7 * dt): kickph = kickph + (44 + 130 * kick ^ 6) * dt
    snare = snare * (1 - 15 * dt): hat = hat * (1 - 48 * dt)
    grain = RND * 2 - 1
    hiss = grain - lastnoise: lastnoise = grain
    drums = Wave(kickph) * kick * 0.95 + (grain * 0.45 + Wave(clock * 190) * 0.4) * snare * 0.5 + hiss * hat * 0.13
    ' bass: a saw through a filter that closes
    bassph = bassph + bassf * dt: bassph = bassph - INT(bassph): bassenv = bassenv * (1 - 5 * dt)
    q = (bassph * 2 - 1): cut = (120 + 1900 * bassenv * bassenv) * TAU * dt: IF cut > 0.9 THEN cut = 0.9
    low1 = low1 + (q - low1) * cut: low2 = low2 + (low1 - low2) * cut
    ' chords: two saws per note, ducked by the drum
    pad = 0
    FOR n = 0 TO 2
        padph(n) = padph(n) + padf(n) * dt: padph(n) = padph(n) - INT(padph(n))
        padpi(n) = padpi(n) + padf(n) * 1.006 * dt: padpi(n) = padpi(n) - INT(padpi(n))
        pad = pad + padph(n) + padpi(n) - 1
    NEXT
    pcut = (500 + 420 * Wave(clock * 0.06)) * TAU * dt
    padlow = padlow + (pad - padlow) * pcut: padlo2 = padlo2 + (padlow - padlo2) * pcut
    pad = padlo2 * 0.16 * (1 - 0.7 * kick)
    ' arpeggio: soft pulse; lead: two sines with vibrato
    arpph = arpph + arpf * dt: arpph = arpph - INT(arpph): arpenv = arpenv * (1 - 14 * dt)
    arp = SGN(arpph - 0.3) * arpenv * 0.055
    leadph = leadph + leadf * (1 + 0.004 * Wave(clock * 5.5)) * dt: leadenv = leadenv * (1 - 2.2 * dt)
    lead = (Wave(leadph) + 0.45 * Wave(leadph * 2) + 0.2 * Wave(leadph * 3)) * leadenv * 0.17
    clock = clock + dt
    ' echo, crossing from side to side
    at& = (at& + 1) AND (ECHO - 1)
    back& = (at& - INT(rate * 60 / BPM * 0.75)) AND (ECHO - 1)
    el = echol(back&): er = echor(back&)
    echol(at&) = arp + lead + er * 0.42: echor(at&) = arp * 0.6 + lead * 0.8 + el * 0.42
    mix = drums * 0.62 + low2 * 0.42
    l = mix + pad + arp + lead + el * 0.5: r = mix + pad * 0.9 + arp * 0.7 + lead + er * 0.5
    l = l / (1 + ABS(l) * 0.45): r = r / (1 + ABS(r) * 0.45)
END SUB

FUNCTION Pitch (note) ' MIDI number to frequency
    Pitch = 440 * 2 ^ ((note - 69) / 12)
END FUNCTION

SUB WriteTune (file$)
    rate = 44100
    n& = rate * 60 / BPM * 4 * BARS
    IF _FILEEXISTS(file$) THEN KILL file$
    OPEN file$ FOR BINARY AS #1
    h$ = "RIFF" + MKL$(36 + n& * 4) + "WAVEfmt " + MKL$(16) + MKI$(1) + MKI$(2)
    h$ = h$ + MKL$(44100) + MKL$(44100 * 4) + MKI$(4) + MKI$(16) + "data" + MKL$(n& * 4)
    PUT #1, , h$
    FOR i& = 1 TO n&
        NextSample l, r
        block$ = block$ + MKI$(l * 30000) + MKI$(r * 30000)
        IF LEN(block$) >= 32768 THEN PUT #1, , block$: block$ = ""
    NEXT
    PUT #1, , block$
    CLOSE #1
END SUB

tune:
DATA 76,0,0,74,0,0,72,0,74,0,0,76,0,0,79,0, 77,0,0,76,0,0,74,0,72,0,0,74,0,0,0,0
DATA 72,0,0,71,0,0,69,0,71,0,0,72,0,0,76,0, 74,0,0,72,0,0,71,0,74,0,0,0,0,0,0,0
DATA 76,0,0,79,0,0,81,0,79,0,0,76,0,0,72,0, 77,0,0,79,0,0,81,0,84,0,0,81,0,0,0,0
DATA 79,0,0,76,0,0,72,0,76,0,0,74,0,0,72,0, 71,0,0,74,0,0,79,0,76,0,0,0,0,0,0,0
DATA 57,60,64, 53,57,60, 48,52,55, 55,59,62
DATA 0,-99,0,12,-99,0,-99,12,0,-99,0,12,-99,7,10,12
