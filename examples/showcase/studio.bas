' Studio: a small music workstation. The song is synthesised sample by sample for
' _SNDRAW (drums, bass, chords, arpeggio, lead, echo), and every meter, wave and note
' on the screen shows what is being heard.
' Keys: Space = stop and go, 1-6 = mute a track, Up/Down = tempo, Esc = quit.
' Command line: WAV=file writes 81 seconds of the song into a sound file and ends.
DEFSNG A-Z
CONST SW = 1600, SH = 900, PI = 3.14159265, TRACKS = 6, STEPS = 64
CONST FFT = 1024, SCOPE = 2048

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex studio"
DIM SHARED qx(12), qy(12), back&, rate, bpm, playing AS LONG
DIM SHARED clock AS DOUBLE, spt AS DOUBLE, stepnow AS LONG, bar AS LONG
DIM SHARED tname$(TRACKS), tcol(TRACKS) AS _UNSIGNED LONG, vol(TRACKS), pan(TRACKS), mute(TRACKS) AS LONG, level(TRACKS), peak(TRACKS)
DIM SHARED wavel(SCOPE), waver(SCOPE), wp AS LONG, spec(200), hold(200)
DIM SHARED ph(20) AS DOUBLE, env(20), fr(20), lp(8), echol(40000), echor(40000), ep AS LONG, noise AS _UNSIGNED LONG
DIM SHARED chord(3, 3), bassn(3), lead(STEPS) AS LONG, arp(15) AS LONG, big&, mid&, small&
DIM SHARED tape$, taped AS LONG, masterl, masterr, re(FFT), im(FFT), history(260), hp AS LONG

big& = Letters&(30): mid& = Letters&(18): small& = Letters&(14)
rate = _SNDRATE: IF rate < 8000 THEN rate = 44100
bpm = 118: playing = -1: noise = 22222
RESTORE song
FOR i = 1 TO TRACKS: READ tname$(i), r, g, b, vol(i), pan(i): tcol(i) = _RGB32(r, g, b): NEXT
song:
DATA Drums,255,96,104,0.90,0, Bass,255,170,64,0.80,0, Pads,168,122,255,0.62,-0.2
DATA Arp,64,214,255,0.52,0.45, Lead,96,240,164,0.58,-0.15, Bells,255,130,214,0.42,-0.5
' A minor, F, C, G
DATA 57,60,64,69, 53,57,60,65, 48,55,60,64, 55,59,62,67
FOR i = 0 TO 3: FOR j = 0 TO 3: READ chord(i, j): NEXT: bassn(i) = VAL(MID$("33293631", i * 2 + 1, 2)): NEXT
DATA 0,1,2,3,2,1,3,2,0,2,1,3,2,3,1,2
FOR i = 0 TO 15: READ arp(i): NEXT
DATA 76,0,0,74,0,72,0,0,69,0,0,72,74,0,76,0
DATA 77,0,0,76,0,72,0,0,69,0,0,0,72,0,74,0
DATA 76,0,0,79,0,76,0,0,72,0,0,74,76,0,79,0
DATA 78,0,79,0,74,0,0,71,0,0,74,0,71,0,67,0
FOR i = 0 TO 63: READ lead(i): NEXT
i = INSTR(UCASE$(COMMAND$), "WAV=")
IF i THEN WriteSong MID$(COMMAND$, i + 4): SYSTEM
Paintback
DO
    _LIMIT 60
    k$ = INKEY$
    IF k$ = " " THEN playing = NOT playing
    IF k$ >= "1" AND k$ <= "6" AND LEN(k$) = 1 THEN mute(VAL(k$)) = NOT mute(VAL(k$))
    IF k$ = CHR$(0) + "H" AND bpm < 180 THEN bpm = bpm + 1
    IF k$ = CHR$(0) + "P" AND bpm > 60 THEN bpm = bpm - 1
    ' a frame of sound for every frame of picture, a little more while the card runs low
    IF playing THEN
        n& = rate / 60: IF _SNDRAWLEN < 0.10 THEN n& = n& * 1.5
        IF _SNDRAWLEN < 0.35 THEN Synth n&
    END IF
    Spectrum
    _PUTIMAGE , back&, 0
    Transport
    Arrange
    Roll
    Mixer
    Scopes
    _DISPLAY
LOOP UNTIL k$ = CHR$(27)
SYSTEM

FUNCTION Hz (key1)
    Hz = 440 * 2 ^ ((key1 - 69) / 12)
END FUNCTION

FUNCTION Hiss
    noise = noise * 1664525 + 1013904223
    Hiss = noise / 2147483648# - 1
END FUNCTION

FUNCTION Saw (i AS LONG, f)
    ph(i) = ph(i) + f / rate: IF ph(i) >= 1 THEN ph(i) = ph(i) - 1
    Saw = ph(i) * 2 - 1
END FUNCTION

' ---- the sound: voices 0 kick, 1 snare, 2 hat, 3 bass, 4-7 pads, 8 arp, 9 lead, 10 bells ------
SUB Synth (n AS LONG)
    DIM i AS LONG, s AS LONG, c AS LONG, k AS LONG, d AS LONG
    DIM t(6)
    spt = rate * 60 / bpm / 4
    FOR i = 1 TO n
        clock = clock + 1
        IF clock >= spt THEN
            clock = clock - spt: stepnow = (stepnow + 1) MOD STEPS: IF stepnow = 0 THEN bar = bar + 4
            s = stepnow: c = s \ 16
            IF s MOD 4 = 0 THEN env(0) = 1: ph(0) = 0
            IF s MOD 8 = 4 THEN env(1) = 1
            IF s MOD 2 = 0 THEN env(2) = 0.45 ELSE env(2) = 0.28
            IF s MOD 4 = 2 THEN env(2) = 0.9
            IF s MOD 4 <> 0 OR s MOD 16 = 0 THEN env(3) = 1: fr(3) = Hz(bassn(c) + 12 * (s MOD 4 = 2) * -1)
            FOR k = 0 TO 3: fr(4 + k) = Hz(chord(c, k)): NEXT
            env(8) = 1: fr(8) = Hz(chord(c, arp(s MOD 16)) + 12)
            IF lead(s) > 0 THEN env(9) = 1: fr(9) = Hz(lead(s))
            IF s MOD 8 = 0 OR s MOD 16 = 11 THEN env(10) = 1: fr(10) = Hz(chord(c, (s \ 8) MOD 4) + 24)
        END IF
        ' drums
        ph(0) = ph(0) + (44 + 150 * env(0) ^ 6) / rate: t(1) = SIN(ph(0) * 2 * PI) * env(0) ^ 1.5 * 0.9
        env(0) = env(0) * 0.99988: IF env(0) > 0.02 THEN env(0) = env(0) - 0.00006
        h = Hiss: t(1) = t(1) + (h * 0.55 + SIN(clock * 0.027) * 0.3) * env(1) ^ 2 * 0.55: env(1) = env(1) * 0.99978
        t(1) = t(1) + (h - lp(0)) * env(2) * 0.22: lp(0) = h: env(2) = env(2) * 0.9992
        duck = 1 - 0.62 * env(0) ^ 2
        ' bass: a saw through a filter that closes
        v = Saw(3, fr(3)): lp(1) = lp(1) + (v - lp(1)) * (0.025 + 0.16 * env(3) ^ 3): lp(2) = lp(2) + (lp(1) - lp(2)) * (0.05 + 0.2 * env(3) ^ 3)
        t(2) = lp(2) * (0.3 + 0.7 * env(3)) * 0.85 * duck: env(3) = env(3) * 0.99987
        ' pads: four pairs of saws, a little out of tune
        v = 0: FOR k = 4 TO 7: v = v + Saw(k, fr(k) * 1.003) + Saw(k + 8, fr(k) * 0.997): NEXT
        lp(3) = lp(3) + (v * 0.13 - lp(3)) * (0.07 + 0.04 * SIN(bar + stepnow * 0.1)): t(3) = lp(3) * duck * 0.62
        v = Saw(8, fr(8)): lp(4) = lp(4) + ((v > 0.2) * -1.4 + 0.5 - lp(4)) * (0.06 + 0.4 * env(8)): t(4) = lp(4) * env(8) ^ 2 * 0.5: env(8) = env(8) * 0.99978
        g = g + 5.2 / rate: v = Saw(9, fr(9) * (1 + 0.005 * SIN(g * 6.283))): lp(5) = lp(5) + (v - lp(5)) * 0.17: t(5) = lp(5) * env(9) * 0.66: env(9) = env(9) * 0.99993
        ph(10) = ph(10) + fr(10) / rate: t(6) = SIN(ph(10) * 6.28318 + 1.6 * env(10) * SIN(ph(10) * 22)) * env(10) ^ 2 * 0.5: env(10) = env(10) * 0.99991
        l = 0: r = 0: sendl = 0: sendr = 0
        FOR k = 1 TO TRACKS
            v = t(k) * vol(k): IF mute(k) THEN v = 0
            a = ABS(v): IF a > level(k) THEN level(k) = a
            l = l + v * (1 - pan(k)) * 0.62: r = r + v * (1 + pan(k)) * 0.62
            IF k > 3 THEN sendl = sendl + v * 0.4 * (1 - pan(k)): sendr = sendr + v * 0.4 * (1 + pan(k))
        NEXT
        ' echo: three sixteenths, from side to side
        d = ep - INT(spt * 3): IF d < 0 THEN d = d + 40000
        a = echol(d): b = echor(d): echol(ep) = sendl + b * 0.46: echor(ep) = sendr * 0.6 + a * 0.46: ep = ep + 1: IF ep >= 40000 THEN ep = 0
        l = l + a * 0.6: r = r + b * 0.6
        l = l / (1 + ABS(l) * 0.55): r = r / (1 + ABS(r) * 0.55)
        IF ABS(l) > masterl THEN masterl = ABS(l)
        IF ABS(r) > masterr THEN masterr = ABS(r)
        IF LEN(tape$) THEN
            MID$(tape$, taped * 4 + 1, 4) = MKI$(l * 22000) + MKI$(r * 22000): taped = taped + 1
        ELSE
            _SNDRAW l * 0.7, r * 0.7
        END IF
        wp = (wp + 1) MOD SCOPE: wavel(wp) = l: waver(wp) = r
    NEXT
    hp = (hp + 1) MOD 260: history(hp) = (masterl + masterr) / 2
END SUB

' ten rounds of the song into a sound file (16 bit, stereo); the tracks come in one by one
SUB WriteSong (file$)
    DIM turn AS LONG, frames AS LONG, ramp AS LONG
    rate = 44100: spt = rate * 60 / bpm / 4: frames = INT(spt * STEPS)
    tape$ = SPACE$(frames * 40): clock = spt: stepnow = STEPS - 1
    FOR turn = 0 TO 9
        FOR i = 1 TO TRACKS
            mute(i) = MID$("001101101111111110111111111111011111111111111111101111111111", turn * 6 + i, 1) = "0"
        NEXT
        Synth frames
    NEXT
    ramp = rate * 3
    FOR i = 0 TO ramp - 1
        p& = (taped - 1 - i) * 4 + 1
        MID$(tape$, p&, 4) = MKI$(CVI(MID$(tape$, p&, 2)) * i / ramp) + MKI$(CVI(MID$(tape$, p& + 2, 2)) * i / ramp)
    NEXT
    OPEN file$ FOR OUTPUT AS #1
    PRINT #1, "RIFF" + MKL$(36 + LEN(tape$)) + "WAVEfmt " + MKL$(16) + MKI$(1) + MKI$(2) + MKL$(rate) + MKL$(rate * 4) + MKI$(4) + MKI$(16) + "data" + MKL$(LEN(tape$)) + tape$;
    CLOSE #1
END SUB

SUB Spectrum STATIC
    DIM i AS LONG, j AS LONG, k AS LONG, m AS LONG, h AS LONG, a AS LONG, b AS LONG
    FOR i = 0 TO FFT - 1
        j = (wp - FFT + 1 + i + SCOPE) MOD SCOPE: re(i) = (wavel(j) + waver(j)) * (0.5 - 0.5 * COS(2 * PI * i / FFT)): im(i) = 0
    NEXT
    j = 0
    FOR i = 1 TO FFT - 1
        k = FFT \ 2: WHILE j AND k: j = j XOR k: k = k \ 2: WEND: j = j OR k
        IF i < j THEN SWAP re(i), re(j)
    NEXT
    m = 2
    WHILE m <= FFT
        h = m \ 2
        FOR k = 0 TO h - 1
            c = COS(2 * PI * k / m): s = -SIN(2 * PI * k / m)
            FOR a = k TO FFT - 1 STEP m
                b = a + h: x = re(b) * c - im(b) * s: y = re(b) * s + im(b) * c
                re(b) = re(a) - x: im(b) = im(a) - y: re(a) = re(a) + x: im(a) = im(a) + y
            NEXT
        NEXT
        m = m * 2
    WEND
    FOR i = 0 TO 63
        f = 1.6 * (FFT / 2.6 / 1.6) ^ (i / 63): k = INT(f): x = f - k
        v = SQR(re(k) ^ 2 + im(k) ^ 2) * (1 - x) + SQR(re(k + 1) ^ 2 + im(k + 1) ^ 2) * x
        v = LOG(1 + v * (0.35 + i * 0.05)) / 4.3: IF v > 1 THEN v = 1
        IF v > spec(i) THEN spec(i) = v ELSE spec(i) = spec(i) * 0.90 + v * 0.10
        IF spec(i) > hold(i) THEN hold(i) = spec(i) ELSE hold(i) = hold(i) - 0.006
    NEXT
    FOR i = 1 TO TRACKS
        IF level(i) > peak(i) THEN peak(i) = level(i) ELSE peak(i) = peak(i) * 0.92
        level(i) = 0
    NEXT
END SUB

' ---- the picture --------------------------------------------------------------------------

SUB Round (x, y, w, h, r, c~&)
    LINE (x + r, y)-(x + w - r, y + h), c~&, BF
    FOR i = 0 TO r - 1
        d = r - SQR(r * r - (r - i - 0.5) ^ 2): e = d - INT(d)
        LINE (x + i, y + d + 1)-(x + i, y + h - d - 1), c~&: LINE (x + w - i, y + d + 1)-(x + w - i, y + h - d - 1), c~&
        a~& = Fade~&(c~&, (1 - e) * _ALPHA32(c~&)): PSET (x + i, y + INT(d)), a~&: PSET (x + w - i, y + INT(d)), a~&: PSET (x + i, y + h - INT(d)), a~&: PSET (x + w - i, y + h - INT(d)), a~&
    NEXT
END SUB

FUNCTION Fade~& (c AS _UNSIGNED LONG, a)
    Fade~& = _RGBA32(_RED32(c), _GREEN32(c), _BLUE32(c), a)
END FUNCTION

SUB Panel (x, y, w, h, t$)
    Round x, y, w, h, 12, _RGB32(48, 54, 78)
    Round x + 1, y + 1, w - 2, h - 2, 11, _RGB32(25, 28, 43)
    IF t$ <> "" THEN Say x + 18, y + 10, small&, t$, _RGB32(140, 150, 186)
END SUB

SUB Paintback
    back& = _NEWIMAGE(SW, SH, 32): _DEST back&
    FOR y = 0 TO SH - 1: LINE (0, y)-(SW - 1, y), _RGB32(16 - y / 150, 18 - y / 150, 29 - y / 120): NEXT
    Panel 20, 16, 1560, 74, ""
    Panel 20, 104, 1050, 262, "Arrangement"
    Panel 20, 380, 1050, 300, "Piano roll"
    Panel 1086, 104, 494, 262, "Spectrum"
    Panel 1086, 380, 494, 142, "Oscilloscope"
    Panel 1086, 538, 494, 142, "Echo and filter"
    Panel 20, 694, 1560, 190, "Mixer"
    _DEST 0
END SUB

SUB Transport
    Say 44, 32, big&, "Night drive", _RGB32(240, 244, 255)
    Say 214, 42, small&, "made with QBNex", _RGB32(130, 140, 176)
    Round 640, 30, 46, 46, 23, _RGB32(74, 222, 152)
    IF playing THEN
        LINE (656, 43)-(660, 63), _RGB32(16, 30, 26), BF: LINE (666, 43)-(670, 63), _RGB32(16, 30, 26), BF
    ELSE
        FOR i = 0 TO 16: LINE (657 + i, 42 + i * 0.65)-(657 + i, 64 - i * 0.65), _RGB32(16, 30, 26): NEXT
    END IF
    Round 698, 30, 46, 46, 23, _RGB32(52, 58, 84): Round 713, 45, 16, 16, 3, _RGB32(220, 226, 245)
    Round 756, 30, 46, 46, 23, _RGB32(52, 58, 84): Round 770, 44, 18, 18, 9, _RGB32(255, 90, 104)
    Say 840, 26, small&, "Bar", _RGB32(130, 140, 176): Say 840, 44, big&, LTRIM$(STR$(bar + stepnow \ 16 + 1)) + "." + LTRIM$(STR$((stepnow \ 4) MOD 4 + 1)) + "." + LTRIM$(STR$(stepnow MOD 4 + 1)), _RGB32(240, 244, 255)
    Say 960, 26, small&, "Tempo", _RGB32(130, 140, 176): Say 960, 44, big&, LTRIM$(STR$(bpm)), _RGB32(240, 244, 255)
    Say 1050, 26, small&, "Key", _RGB32(130, 140, 176): Say 1050, 44, big&, "A minor", _RGB32(240, 244, 255)
    FOR i = 0 TO 3
        c~& = _RGB32(52, 58, 84): IF (stepnow \ 4) MOD 4 = i THEN c~& = _RGB32(255, 184, 77)
        Round 1186 + i * 26, 44, 18, 18, 9, c~&
    NEXT
    FOR j = 0 TO 1
        v = masterl: IF j THEN v = masterr
        Round 1330, 36 + j * 20, 226, 13, 6, _RGB32(40, 45, 66)
        FOR x = 0 TO 218 * v
            IF x < 218 THEN LINE (1334 + x, 39 + j * 20)-(1334 + x, 46 + j * 20), Blend~&(_RGB32(74, 222, 152), _RGB32(255, 196, 70), x / 218)
        NEXT
    NEXT
    masterl = masterl * 0.90: masterr = masterr * 0.90
END SUB

SUB Arrange
    p = (stepnow + clock / (spt + 1)) / STEPS
    FOR i = 1 TO TRACKS
        y = 136 + (i - 1) * 37
        Round 36, y, 128, 32, 6, _RGB32(36, 41, 61)
        LINE (36, y + 5)-(39, y + 27), tcol(i), BF
        c~& = _RGB32(226, 231, 248): IF mute(i) THEN c~& = _RGB32(100, 108, 140)
        Say 50, y + 7, small&, tname$(i), c~&
        g = peak(i) * 1.5: IF g > 1 THEN g = 1
        Round 142, y + 9, 13, 13, 6, Blend~&(_RGB32(50, 56, 80), tcol(i), g)
        FOR b = 0 TO 7
            ' clips: some tracks come in later
            IF b >= VAL(MID$("001124", i, 1)) AND NOT (i = 1 AND b = 4) THEN
                x = 172 + b * 110
                Round x, y, 106, 32, 5, Blend~&(tcol(i), _RGB32(25, 28, 43), 0.62)
                LINE (x + 3, y)-(x + 103, y + 3), tcol(i), BF
                l~& = Fade~&(tcol(i), 225)
                FOR k = 0 TO 97 STEP 2
                    s& = (b * 32 + k * 0.66) MOD 64
                    SELECT CASE i
                        CASE 1: h = 2: IF s& MOD 4 = 0 THEN h = 11 - (s& MOD 8) * 0.8 ELSE IF s& MOD 2 = 0 THEN h = 5
                            LINE (x + 5 + k, y + 18 - h)-(x + 5 + k, y + 18 + h), l~&
                        CASE 2: LINE (x + 5 + k, y + 38 - bassn(s& \ 16) * 0.5 - 4 * (s& MOD 4 = 2) * -1)-STEP(1, 2), l~&, BF
                        CASE 3: FOR j = 0 TO 3: LINE (x + 5 + k, y + 46 - chord(s& \ 16, j) * 0.48)-STEP(1, 1), l~&, BF: NEXT
                        CASE 4: LINE (x + 5 + k, y + 46 - chord(s& \ 16, arp(s& MOD 16)) * 0.48)-STEP(1, 2), l~&, BF
                        CASE 5: IF lead(s&) > 0 THEN LINE (x + 5 + k, y + 80 - lead(s&) * 0.82)-STEP(3, 2), l~&, BF
                        CASE 6: IF s& MOD 8 = 0 THEN LINE (x + 5 + k, y + 40 - chord(s& \ 16, (s& \ 8) MOD 4) * 0.36)-STEP(4, 2), l~&, BF
                    END SELECT
                NEXT
            END IF
        NEXT
    NEXT
    x = 172 + (((bar \ 4) MOD 4) + p) * 220
    LINE (x - 1, 130)-(x, 356), _RGB32(255, 255, 255), BF
    FOR i = 1 TO 7: LINE (x - i, 130)-(x - i, 356), _RGBA32(255, 255, 255, 34 - i * 5): NEXT
END SUB

SUB Roll
    ' lead, arpeggio and pads of four bars; notes light up when they sound
    p = stepnow + clock / (spt + 1): w = 15.1
    FOR n = 52 TO 81
        y = 668 - (n - 52) * 8.6: black = INSTR(".1.3.6.8.10.", "." + LTRIM$(STR$(n MOD 12)) + ".")
        c~& = _RGB32(31, 35, 53): IF black THEN c~& = _RGB32(27, 30, 46)
        LINE (92, y - 8)-(1058, y - 1), c~&, BF
        c~& = _RGB32(226, 230, 244): IF black THEN c~& = _RGB32(52, 57, 80)
        on1 = 0: IF lead(stepnow) = n OR chord(stepnow \ 16, arp(stepnow MOD 16)) + 12 = n THEN on1 = -1
        IF on1 AND playing THEN c~& = _RGB32(255, 184, 77)
        LINE (36, y - 8)-(86, y - 1), c~&, BF
    NEXT
    FOR s = 0 TO 64 STEP 4
        c~& = _RGBA32(120, 130, 180, 40): IF s MOD 16 = 0 THEN c~& = _RGBA32(150, 160, 215, 110)
        LINE (92 + s * w, 412)-(92 + s * w, 668), c~&
    NEXT
    FOR s& = 0 TO 63
        x = 92 + s& * w
        IF s& MOD 16 = 0 THEN
            FOR j = 0 TO 3: Note x, chord(s& \ 16, j), w * 16, tcol(3), 120, (p >= s& AND p < s& + 16): NEXT
        END IF
        Note x, chord(s& \ 16, arp(s& MOD 16)) + 12, w, tcol(4), 235, (p >= s& AND p < s& + 1)
        IF lead(s&) > 0 THEN
            l& = 1: WHILE s& + l& < 64 AND lead((s& + l&) MOD 64) = 0: l& = l& + 1: WEND
            Note x, lead(s&), w * l&, tcol(5), 245, (p >= s& AND p < s& + l&)
        END IF
    NEXT
    x = 92 + p * w: LINE (x - 1, 408)-(x, 672), _RGB32(255, 255, 255), BF
    FOR i = 1 TO 26: LINE (x - i, 408)-(x - i, 672), _RGBA32(255, 255, 255, 26 - i): NEXT
END SUB

SUB Note (x, n, w, c~&, a, lit)
    IF n < 52 OR n > 81 THEN EXIT SUB
    y = 668 - (n - 52) * 8.6
    d~& = Fade~&(c~&, a): IF lit AND playing THEN LINE (x - 2, y - 11)-(x + w, y + 2), Fade~&(c~&, 70), BF: d~& = Blend~&(c~&, _RGB32(255, 255, 255), 0.55)
    LINE (x + 1, y - 7)-(x + w - 2, y - 2), d~&, BF: LINE (x + 2, y - 8)-(x + w - 3, y - 1), Fade~&(d~&, a * 0.6), B
END SUB

SUB Knob (x, y, r, v, c~&, t$)
    FOR a = 0.75 * PI TO 2.25 * PI STEP 0.012
        d~& = _RGB32(54, 60, 88): IF a < (0.75 + 1.5 * v) * PI THEN d~& = c~&
        LINE (x + COS(a) * (r - 3), y + SIN(a) * (r - 3))-(x + COS(a) * r, y + SIN(a) * r), d~&
    NEXT
    Round x - r + 7, y - r + 7, r * 2 - 14, r * 2 - 14, r - 7, _RGB32(58, 64, 94)
    a = (0.75 + 1.5 * v) * PI
    FOR i = 0 TO 2: LINE (x + COS(a) * (r - 17) + (i AND 1), y + SIN(a) * (r - 17) + i \ 2)-(x + COS(a) * (r - 9) + (i AND 1), y + SIN(a) * (r - 9) + i \ 2), _RGB32(245, 248, 255): NEXT
    IF t$ <> "" THEN _FONT small&: Say x - _PRINTWIDTH(t$) / 2, y + r + 3, small&, t$, _RGB32(140, 150, 186)
END SUB

SUB Mixer
    FOR i = 1 TO TRACKS
        x = 40 + (i - 1) * 196
        Round x, 726, 182, 146, 9, _RGB32(33, 37, 56)
        LINE (x + 12, 726)-(x + 170, 729), tcol(i), BF
        Say x + 16, 738, mid&, tname$(i), _RGB32(236, 240, 252)
        Knob x + 44, 800, 25, pan(i) * 0.5 + 0.5, tcol(i), "Pan"
        ' fader
        LINE (x + 104, 746)-(x + 107, 858), _RGB32(18, 20, 32), BF
        y = 852 - vol(i) * 100: Round x + 90, y - 7, 31, 14, 4, _RGB32(214, 220, 240): LINE (x + 93, y)-(x + 118, y), _RGB32(70, 76, 104)
        FOR j = 0 TO 1
            v = peak(i) * (1.5 - 0.12 * j): IF v > 1 THEN v = 1
            FOR k = 0 TO 21
                c~& = _RGB32(46, 51, 74)
                IF k / 22 < v THEN c~& = tcol(i): IF k > 18 THEN c~& = _RGB32(255, 92, 100)
                LINE (x + 136 + j * 14, 856 - k * 5)-(x + 146 + j * 14, 859 - k * 5), c~&, BF
            NEXT
        NEXT
    NEXT
    ' loudness of the last seconds
    x = 1216: Round x, 726, 348, 146, 9, _RGB32(33, 37, 56): Say x + 16, 738, mid&, "Master", _RGB32(236, 240, 252)
    FOR i = 0 TO 259
        v = history((hp + 1 + i) MOD 260) * 48: c~& = Blend~&(_RGB32(120, 110, 255), _RGB32(64, 214, 255), i / 260)
        LINE (x + 44 + i, 812 - v)-(x + 44 + i, 812 + v), c~&
    NEXT
END SUB

SUB Scopes
    FOR i = 0 TO 63
        x = 1108 + i * 7.1: h = spec(i) * 200: IF h < 2 THEN h = 2
        c1~& = Hue~&(i / 64): c2~& = Blend~&(c1~&, _RGB32(25, 28, 43), 0.72)
        FOR y = 0 TO h: LINE (x, 350 - y)-(x + 4, 350 - y), Blend~&(c2~&, c1~&, y / h): NEXT
        LINE (x, 348 - hold(i) * 200)-(x + 4, 349 - hold(i) * 200), _RGB32(235, 240, 255), BF
    NEXT
    ' start the wave where it rises through zero, so that it stands still
    b& = wp - SCOPE \ 2 - 460 + SCOPE * 2
    FOR i = 0 TO 500: IF wavel((b& - i) MOD SCOPE) < 0 AND wavel((b& - i + 1) MOD SCOPE) >= 0 THEN EXIT FOR
    NEXT
    b& = b& - i
    LINE (1104, 462)-(1562, 462), _RGB32(48, 54, 78)
    FOR k = 0 TO 1
        FOR i = 0 TO 456
            v = wavel((b& + i * 2) MOD SCOPE): c~& = tcol(4): IF k = 0 THEN v = waver((b& + i * 2) MOD SCOPE): c~& = tcol(6)
            y = 462 - v * 82
            IF i > 0 THEN LINE (1104 + i, o)-(1105 + i, y), c~&: LINE (1104 + i, o + 1)-(1105 + i, y + 1), Fade~&(c~&, 130): LINE (1104 + i, o - 2)-(1105 + i, y - 2), Fade~&(c~&, 60)
            o = y
        NEXT
    NEXT
    Knob 1142, 612, 30, 0.46, tcol(4), "Feedback": Knob 1228, 612, 30, 0.6, tcol(6), "Mix"
    Knob 1314, 612, 30, 0.3 + 0.6 * env(3) ^ 2, tcol(2), "Cutoff": Knob 1400, 612, 30, 0.35, tcol(5), "Glide"
    ' the closing filter as a curve
    FOR i = 0 TO 104
        f = 0.25 + 0.6 * env(3) ^ 2: y = 1 / (1 + EXP((i / 104 - f) * 22)) + 0.28 * EXP(-((i / 104 - f) * 12) ^ 2)
        LINE (1454 + i, 654 - y * 66)-(1454 + i, 654), Fade~&(tcol(2), 70): LINE (1454 + i, 653 - y * 66)-(1454 + i, 655 - y * 66), tcol(2), BF
    NEXT
END SUB

FUNCTION Hue~& (t)
    IF t < 0.5 THEN Hue~& = Blend~&(_RGB32(255, 96, 140), _RGB32(168, 122, 255), t * 2) ELSE Hue~& = Blend~&(_RGB32(168, 122, 255), _RGB32(64, 224, 255), t * 2 - 1)
END FUNCTION

' a filled polygon (up to 12 corners in qx, qy); the colour runs from the top one to the lower one
SUB Poly (n AS LONG, c1 AS _UNSIGNED LONG, c2 AS _UNSIGNED LONG)
    DIM y AS LONG, i AS LONG, j AS LONG, a AS SINGLE, b AS SINGLE, x AS SINGLE, lo AS SINGLE, hi AS SINGLE, yy AS SINGLE, t AS SINGLE, c AS _UNSIGNED LONG
    lo = 1E9: hi = -1E9
    FOR i = 0 TO n - 1
        IF qy(i) < lo THEN lo = qy(i)
        IF qy(i) > hi THEN hi = qy(i)
    NEXT
    c = c1
    FOR y = INT(lo) TO INT(hi)
        yy = y + 0.5: a = 1E9: b = -1E9: j = n - 1
        FOR i = 0 TO n - 1
            IF (qy(i) <= yy) <> (qy(j) <= yy) THEN
                x = qx(i) + (yy - qy(i)) / (qy(j) - qy(i)) * (qx(j) - qx(i))
                IF x < a THEN a = x
                IF x > b THEN b = x
            END IF
            j = i
        NEXT
        IF b >= a THEN
            IF c1 <> c2 THEN t = (yy - lo) / (hi - lo + 0.01): c = Blend~&(c1, c2, t)
            LINE (INT(a + 0.5), y)-(INT(b + 0.5) - 1, y), c
        END IF
    NEXT
END SUB

FUNCTION Blend~& (a AS _UNSIGNED LONG, b AS _UNSIGNED LONG, t AS SINGLE)
    Blend~& = _RGBA32(_RED32(a) + (_RED32(b) - _RED32(a)) * t, _GREEN32(a) + (_GREEN32(b) - _GREEN32(a)) * t, _BLUE32(a) + (_BLUE32(b) - _BLUE32(a)) * t, _ALPHA32(a) + (_ALPHA32(b) - _ALPHA32(a)) * t)
END FUNCTION

' a smooth font of the system when there is one, else the built-in letters
FUNCTION Letters& (size AS LONG)
    Letters& = 16
    RESTORE fonts
    DO
        READ f$
        IF f$ = "" THEN EXIT FUNCTION
        IF _FILEEXISTS(f$) THEN
            f& = _LOADFONT(f$, size)
            IF f& > 0 THEN Letters& = f&: EXIT FUNCTION
        END IF
    LOOP
    fonts:
    DATA "C:\Windows\Fonts\segoeui.ttf","/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf","/System/Library/Fonts/Supplemental/Arial.ttf",""
END FUNCTION

SUB Say (x, y, f&, s$, c~&)
    _FONT f&
    COLOR c~&, 0
    _PRINTSTRING (x, y), s$
END SUB
