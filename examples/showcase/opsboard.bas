' Control room: a live dashboard of a simulated computing centre: gauges, a scrolling
' traffic chart, a heat map of 128 machines, a ring chart and a log. Everything is
' drawn at twice the size and scaled down, which makes the lines smooth.
' Now and then a rack overheats and the numbers show it.
' Keys: Space = cause an incident, Esc = quit.
DEFSNG A-Z
CONST SW = 1040, SH = 640, S = 2, PI = 3.14159265 ' S: how much larger the drawing is
CONST HIST = 160, COLS = 16, ROWS = 8, LOGS = 7, AREAS = 4

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex control room"
RANDOMIZE USING 12
DIM SHARED big&, inter~&, card~&, rim~&, dimtext~&, text~&
DIM SHARED cyan~&, violet~&, amber~&, green~&, red~&
DIM SHARED reqs(HIST), errs(HIST), late(HIST), head AS LONG, heat(COLS, ROWS), hot AS LONG, hotuntil
DIM SHARED cpu, ram, net, disk, time, now, served#
DIM SHARED region$(AREAS), share(AREAS), rcol(AREAS) AS _UNSIGNED LONG
DIM SHARED log$(LOGS), logc(LOGS) AS _UNSIGNED LONG

inter~& = _RGB32(11, 14, 24): card~& = _RGB32(20, 25, 41): rim~& = _RGB32(38, 46, 72)
dimtext~& = _RGB32(122, 134, 168): text~& = _RGB32(232, 237, 250)
cyan~& = _RGB32(64, 206, 255): violet~& = _RGB32(150, 120, 255): amber~& = _RGB32(255, 184, 77)
green~& = _RGB32(74, 222, 152): red~& = _RGB32(255, 92, 120)
FOR i = 1 TO AREAS: READ region$(i), share(i): NEXT
DATA Asia,38,Europe,27,Americas,24,Africa,11
rcol(1) = cyan~&: rcol(2) = violet~&: rcol(3) = amber~&: rcol(4) = green~&
big& = _NEWIMAGE(SW * S, SH * S, 32)
served# = 18402116
FOR i = 1 TO HIST * 6: Simulate: NEXT
DO
    Simulate
    _DEST big&
    CLS , inter~&
    Header
    Gauge 24, 76, "CPU LOAD", cpu, cyan~&
    Gauge 196, 76, "MEMORY", ram, violet~&
    Gauge 368, 76, "NETWORK", net, green~&
    Gauge 540, 76, "STORAGE", disk, amber~&
    RegionRing 712, 76
    Traffic 24, 250
    Machines 712, 250
    Journal 24, 500
    _DEST 0
    _PUTIMAGE (0, 0)-(SW - 1, SH - 1), big&, 0, , _SMOOTH
    _DISPLAY
    _LIMIT 60
    k$ = INKEY$
    IF k$ = " " THEN Incident
LOOP UNTIL k$ = CHR$(27)
SYSTEM

' ---- the simulation ---------------------------------------------------------------

SUB Simulate STATIC
    time = time + 1 / 60: tick& = tick& + 1
    trouble = 0: IF time < hotuntil THEN trouble = 1
    IF tick& MOD 1500 = 0 THEN Incident
    IF tick& MOD 6 = 0 THEN
        head = head + 1: IF head > HIST THEN head = 1
        now = 5200 + 1500 * SIN(time * 0.23) + 700 * SIN(time * 0.9 + 1) + 420 * (RND - 0.5) + 900 * SIN(time * 0.061)
        IF trouble THEN now = now * 0.72
        reqs(head) = now
        errs(head) = 40 + 60 * RND + trouble * (500 + 500 * RND)
        late(head) = 22 + 5 * SIN(time * 0.7) + 4 * RND + trouble * 38
    END IF
    served# = served# + now / 60
    cpu = cpu + (0.42 + now / 17000 + 0.22 * trouble + 0.03 * SIN(time * 2.1) - cpu) * 0.04
    ram = ram + (0.63 + 0.06 * SIN(time * 0.17) - ram) * 0.04
    net = net + (now / 9200 - net) * 0.05
    disk = 0.47 + 0.015 * SIN(time * 0.05)
    FOR c = 1 TO COLS
        FOR r = 1 TO ROWS
            goal = 0.32 + 0.16 * SIN(c * 0.8 + time * 0.31) * SIN(r * 0.9 - time * 0.23) + now / 26000 + 0.07 * RND
            IF trouble AND ABS(c - hot) <= 1 THEN goal = 1.02 - 0.12 * ABS(c - hot) - r * 0.012
            heat(c, r) = heat(c, r) + (goal - heat(c, r)) * 0.035
        NEXT
    NEXT
    IF tick& MOD 210 = 0 AND trouble = 0 THEN
        SELECT CASE INT(RND * 5)
            CASE 0: Report "backup of shard " + Num$(INT(RND * 90) + 10) + " finished", green~&
            CASE 1: Report "deployed build " + Num$(4100 + INT(time)) + " to 32 machines", cyan~&
            CASE 2: Report "cache warmed, hit rate " + Num$(93 + INT(RND * 6)) + "%", violet~&
            CASE 3: Report "certificate renewed for api-" + Num$(INT(RND * 8) + 1), green~&
            CASE 4: Report "scaled out: 2 more workers in Asia", cyan~&
        END SELECT
    END IF
    IF wastrouble = 1 AND trouble = 0 THEN Report "rack " + CHR$(64 + hot) + " is back to normal", green~&
    wastrouble = trouble
END SUB

SUB Incident
    IF time < hotuntil THEN EXIT SUB
    hot = 3 + INT(RND * (COLS - 4)): hotuntil = time + 7
    Report "rack " + CHR$(64 + hot) + " overheats, moving its work", red~&
END SUB

SUB Report (s$, c~&)
    FOR i = LOGS TO 2 STEP -1: log$(i) = log$(i - 1): logc(i) = logc(i - 1): NEXT
    m = INT(time)
    log$(1) = "14:" + RIGHT$("0" + Num$(20 + (m \ 60) MOD 40), 2) + ":" + RIGHT$("0" + Num$(m MOD 60), 2) + "  " + s$
    logc(1) = c~&
END SUB

FUNCTION Num$ (n)
    Num$ = LTRIM$(STR$(n))
END FUNCTION

' ---- the panels (coordinates in screen pixels) ----------------------------------------

SUB Header
    Label 24, 22, "CONTROL ROOM", 2, text~&
    state$ = "ALL SYSTEMS NORMAL": c~& = green~&
    IF time < hotuntil THEN state$ = "INCIDENT IN RACK " + CHR$(64 + hot): c~& = red~&
    Pill SW - 24 - LEN(state$) * 8 - 40, 22, LEN(state$) * 8 + 40, 30, c~&
    k = 0.6 + 0.4 * SIN(time * 5)
    Dot SW - 24 - LEN(state$) * 8 - 24, 37, 4 + k, c~&
    Label SW - 24 - LEN(state$) * 8 - 12, 29, state$, 1, c~&
    n$ = _TRIM$(STR$(INT(served#))): t$ = ""
    DO WHILE LEN(n$) > 3: t$ = "," + RIGHT$(n$, 3) + t$: n$ = LEFT$(n$, LEN(n$) - 3): LOOP
    Label 260, 29, n$ + t$ + " requests served", 1, dimtext~&
END SUB

SUB Panel (x, y, w, h, title$)
    RoundBox x, y, w, h, 10, rim~&
    RoundBox x + 1, y + 1, w - 2, h - 2, 9, card~&
    Label x + 16, y + 12, title$, 1, dimtext~&
END SUB

SUB Gauge (x, y, title$, v, c~&)
    Panel x, y, 158, 160, title$
    IF v > 1 THEN v = 1
    shown~& = c~&: IF v > 0.85 THEN shown~& = red~&
    cx = x + 79: cy = y + 98
    Ring cx, cy, 42, 9, 0.375, 0.75, rim~&
    Ring cx, cy, 42, 9, 0.375, 0.75 * v, shown~&
    a = (0.375 + 0.75 * v) * 2 * PI
    Dot cx + COS(a) * 42, cy + SIN(a) * 42, 6, text~&
    t$ = Num$(INT(v * 100 + 0.5))
    Label cx - LEN(t$) * 8 - 2, cy - 16, t$, 2, text~&
    Label cx + LEN(t$) * 8, cy - 2, "%", 1, dimtext~&
END SUB

SUB RegionRing (x, y)
    Panel x, y, 304, 160, "TRAFFIC BY REGION"
    from = 0.75
    FOR i = 1 TO AREAS
        k = share(i) / 100 + 0.012 * SIN(time * 0.4 + i * 1.6)
        Ring x + 76, y + 96, 40, 14, from + 0.006, k - 0.012, rcol(i)
        from = from + k
        yy = y + 32 + i * 24
        Dot x + 154, yy + 8, 4, rcol(i)
        Label x + 168, yy, region$(i), 1, text~&
        Label x + 258, yy, RIGHT$(" " + Num$(INT(k * 100 + 0.5)), 2) + "%", 1, dimtext~&
    NEXT
END SUB

SUB Traffic (x, y)
    w = 674: h = 236
    Panel x, y, w, h, "REQUESTS PER SECOND"
    Label x + w - 246, y + 12, Num$(INT(now)) + " req/s", 1, cyan~&
    Label x + w - 116, y + 12, Num$(INT(late(head))) + " ms", 1, amber~&
    left = x + 52: wide = w - 72: low = y + h - 22: high = h - 66
    FOR g = 0 TO 4
        yy = low - high * g / 4
        LINE (left * S, yy * S)-((left + wide) * S, yy * S), rim~&
        Label x + 14, yy - 8, RIGHT$("  " + Num$(g * 2.5), 3) + "k", 1, dimtext~&
    NEXT
    FOR i = 1 TO HIST - 1
        a = (head + i - 1) MOD HIST + 1: b = (head + i) MOD HIST + 1
        x1 = left + wide * (i - 1) / (HIST - 2): x2 = left + wide * i / (HIST - 2)
        y1 = low - high * reqs(a) / 10000: y2 = low - high * reqs(b) / 10000
        FOR xx = x1 * S TO x2 * S - 1
            yy = y1 + (y2 - y1) * (xx / S - x1) / (x2 - x1)
            Fade xx, yy * S, low * S, cyan~&
        NEXT
        IF i < HIST - 1 THEN
            Thick x1, y1, x2, y2, 1.6, cyan~&
            Thick x1, low - high * late(a) / 100, x2, low - high * late(b) / 100, 1.1, amber~&
        END IF
        e = high * errs(b) / 10000
        LINE (x1 * S, (low - e) * S)-(x1 * S + 5, low * S), red~&, BF
    NEXT
    Dot left + wide, low - high * reqs(head) / 10000, 3 + SIN(time * 6), text~&
END SUB

' A column that is stronger at its top.
SUB Fade (x, top, bottom, c~&)
    FOR k = 0 TO 5
        a = top + (bottom - top) * k / 6: b = top + (bottom - top) * (k + 1) / 6 - 1
        LINE (x, a)-(x, b), _RGBA32(_RED32(c~&), _GREEN32(c~&), _BLUE32(c~&), 70 - k * 12)
    NEXT
END SUB

SUB Machines (x, y)
    Panel x, y, 304, 366, "128 MACHINES, TEMPERATURE"
    FOR c = 1 TO COLS
        FOR r = 1 TO ROWS
            px = x + 16 + (c - 1) * 17.1: py = y + 42 + (r - 1) * 32
            RoundBox px, py, 14, 28, 3, Heatcolour~&(heat(c, r))
        NEXT
        Label x + 19 + (c - 1) * 17.1, y + 300, CHR$(64 + c), 1, dimtext~&
    NEXT
    FOR i = 0 TO 159: LINE ((x + 72 + i) * S, (y + 334) * S)-((x + 73 + i) * S, (y + 342) * S), Heatcolour~&(i / 159), BF: NEXT
    Label x + 16, y + 330, "20 C", 1, dimtext~&
    Label x + 248, y + 330, "90 C", 1, dimtext~&
END SUB

FUNCTION Heatcolour~& (v)
    IF v < 0 THEN v = 0
    IF v > 1 THEN v = 1
    SELECT CASE v
        CASE IS < 0.4: k = v / 0.4: Heatcolour~& = _RGB32(28 + 12 * k, 50 + 110 * k, 96 + 80 * k)
        CASE IS < 0.7: k = (v - 0.4) / 0.3: Heatcolour~& = _RGB32(40 + 215 * k, 160 + 24 * k, 176 - 99 * k)
        CASE ELSE: k = (v - 0.7) / 0.3: Heatcolour~& = _RGB32(255, 184 - 112 * k, 77 + 20 * k)
    END SELECT
END FUNCTION

SUB Journal (x, y)
    Panel x, y, 674, 116, "LOG"
    FOR i = 1 TO 4
        IF log$(i) <> "" THEN
            Dot x + 22, y + 26 + i * 18, 3, logc(i)
            c~& = text~&: IF i > 1 THEN c~& = dimtext~&
            Label x + 36, y + 18 + i * 18, log$(i), 1, c~&
        END IF
    NEXT
END SUB

' ---- drawing with smooth edges (S times larger) ------------------------------------------

SUB Label (x, y, t$, size, c~&) STATIC
    IF strip& = 0 THEN strip& = _NEWIMAGE(640, 16, 32)
    _DEST strip&
    CLS , 0
    COLOR c~&, 0
    _PRINTSTRING (0, 0), t$
    _DEST big&
    w = LEN(t$) * 8
    _PUTIMAGE (x * S, y * S)-((x + w * size) * S - 1, (y + 16 * size) * S - 1), strip&, big&, (0, 0)-(w - 1, 15)
END SUB

SUB RoundBox (x, y, w, h, r, c~&)
    x1 = x * S: y1 = y * S: x2 = (x + w) * S - 1: y2 = (y + h) * S - 1: q = r * S
    FOR i = 0 TO q
        d = q - SQR(q * q - (q - i) * (q - i))
        LINE (x1 + d, y1 + i)-(x2 - d, y1 + i), c~&
        LINE (x1 + d, y2 - i)-(x2 - d, y2 - i), c~&
    NEXT
    LINE (x1, y1 + q)-(x2, y2 - q), c~&, BF
END SUB

SUB Pill (x, y, w, h, c~&)
    RoundBox x, y, w, h, h / 2 - 0.5, c~&
    RoundBox x + 1, y + 1, w - 2, h - 2, h / 2 - 1.5, inter~&
END SUB

SUB Dot (x, y, r, c~&)
    q = r * S
    FOR i = -INT(q) TO INT(q)
        d = SQR(q * q - i * i)
        LINE (x * S - d, y * S + i)-(x * S + d, y * S + i), c~&
    NEXT
END SUB

' Part of a ring; "from" and "part" are fractions of a turn, 0 = right, clockwise.
SUB Ring (x, y, r, w, from, part, c~&)
    IF part <= 0 THEN EXIT SUB
    a1 = (r - w / 2) * S: a2 = (r + w / 2) * S
    FOR yy = -INT(a2) TO INT(a2)
        FOR xx = -INT(a2) TO INT(a2)
            d = xx * xx + yy * yy
            IF d >= a1 * a1 AND d <= a2 * a2 THEN
                t = _ATAN2(yy, xx) / (2 * PI) - from
                t = t - INT(t)
                IF t <= part THEN PSET (x * S + xx, y * S + yy), c~&
            END IF
        NEXT
    NEXT
END SUB

SUB Thick (x1, y1, x2, y2, w, c~&)
    n = INT((ABS(x2 - x1) + ABS(y2 - y1)) * S / 2) + 1
    FOR i = 0 TO n
        Dot x1 + (x2 - x1) * i / n, y1 + (y2 - y1) * i / n, w / 2 + 0.3, c~&
    NEXT
END SUB
