' Fractal explorer: a dive into the Mandelbrot set that never stops, coloured by
' how close each point's path comes to a cross (an "orbit trap"). The picture is
' worked out in double precision on the processor, a coarse one while it moves
' and a finer one as soon as it rests.
' Keys: mouse wheel = zoom, drag = move, J = the Julia set of the point under the
' mouse, C = colours, A = automatic dive, Esc = quit.
CONST SCRW = 960, SCRH = 600, MAXIT = 900, PLACES = 4, SCHEMES = 4

SCREEN _NEWIMAGE(SCRW, SCRH, 32)
_TITLE "QBNex fractals"
DIM SHARED cx AS DOUBLE, cy AS DOUBLE, span AS DOUBLE, jx AS DOUBLE, jy AS DOUBLE, julia AS LONG
DIM SHARED scheme AS LONG, shift
' where the automatic dive goes
DIM px(PLACES) AS DOUBLE, py(PLACES) AS DOUBLE
FOR i = 1 TO PLACES: READ px(i), py(i): NEXT
DATA -0.743643887037151,0.131825904205330
DATA -1.768778833,-0.001738996
DATA -0.10109636384562,0.95628651080914
DATA 0.250006,0.0000022

coarse& = _NEWIMAGE(SCRW \ 2, SCRH \ 2, 32)
fine& = _NEWIMAGE(SCRW, SCRH, 32)
place = 1: auto = -1: cx = px(1): cy = py(1): span = 3.2: row = 0
DO
    moved = 0
    DO WHILE _MOUSEINPUT
        mx = _MOUSEX: my = _MOUSEY
        wheel = _MOUSEWHEEL
        IF wheel THEN
            ' the point under the mouse stays where it is
            k# = 1.25 ^ wheel
            cx = cx + (mx - SCRW / 2) * span / SCRW * (1 - k#): cy = cy - (my - SCRH / 2) * span / SCRW * (1 - k#)
            span = span * k#: moved = 1: auto = 0
        END IF
        IF _MOUSEBUTTON(1) THEN
            IF held THEN cx = cx - (mx - lastx) * span / SCRW: cy = cy + (my - lasty) * span / SCRW: moved = 1: auto = 0
        END IF
        held = _MOUSEBUTTON(1): lastx = mx: lasty = my
    LOOP
    k$ = UCASE$(INKEY$)
    IF k$ = "C" THEN scheme = (scheme + 1) MOD SCHEMES: moved = 1
    IF k$ = "A" THEN auto = NOT auto: julia = 0
    IF k$ = "J" THEN
        auto = 0: moved = 1
        IF julia THEN
            julia = 0: cx = jx: cy = jy
        ELSE
            julia = -1: jx = cx + (lastx - SCRW / 2) * span / SCRW: jy = cy - (lasty - SCRH / 2) * span / SCRW
            cx = 0: cy = 0
        END IF
        span = 3.2
    END IF
    IF auto THEN
        moved = 1: span = span * 0.985: shift = shift + 0.0025
        IF span < 0.0000000001 OR (place = 4 AND span < 0.00001) THEN
            place = place MOD PLACES + 1: cx = px(place): cy = py(place): span = 3.2: scheme = (scheme + 1) MOD SCHEMES
        END IF
    END IF

    IF moved THEN
        Render coarse&, 2, 0, SCRH \ 2 - 1
        _PUTIMAGE (0, 0)-(SCRW - 1, SCRH - 1), coarse&, 0, , _SMOOTH
        row = 0
    ELSEIF row < SCRH THEN
        ' nothing moves: work out the full picture, a few rows per frame
        last = row + 23: IF last > SCRH - 1 THEN last = SCRH - 1
        Render fine&, 1, row, last
        _PUTIMAGE (0, row)-(SCRW - 1, last), fine&, 0, (0, row)-(SCRW - 1, last)
        row = last + 1
    END IF
    _DISPLAY
    _LIMIT 60
LOOP UNTIL k$ = CHR$(27)
SYSTEM

' Rows "first" to "last" of a picture whose pixels are "size" screen pixels wide.
SUB Render (image&, size, first, last)
    DIM x AS DOUBLE, y AS DOUBLE, x2 AS DOUBLE, y2 AS DOUBLE, u AS DOUBLE, v AS DOUBLE
    DIM a AS DOUBLE, b AS DOUBLE, unit AS DOUBLE, it AS LONG, limit AS LONG, i AS LONG, j AS LONG
    unit = span / SCRW * size
    limit = 120 - 38 * LOG(span): IF limit > MAXIT THEN limit = MAXIT
    was& = _DEST: _DEST image&
    FOR j = first TO last
        v = cy - (j - SCRH / size / 2) * unit
        FOR i = 0 TO SCRW / size - 1
            u = cx + (i - SCRW / size / 2) * unit
            IF julia THEN x = u: y = v: a = jx: b = jy ELSE x = 0: y = 0: a = u: b = v
            x2 = x * x: y2 = y * y: it = 0: trap = 1000
            DO WHILE x2 + y2 < 400 AND it < limit
                y = 2 * x * y + b: x = x2 - y2 + a
                x2 = x * x: y2 = y * y
                IF x2 < trap THEN trap = x2
                IF y2 < trap THEN trap = y2
                it = it + 1
            LOOP
            IF it >= limit THEN
                k = SQR(SQR(trap)) * 1.4: IF k > 1 THEN k = 1
                PSET (i, j), _RGB32(10 + 30 * k, 8 + 16 * k, 20 + 60 * k)
            ELSE
                n = it + 1 - LOG(LOG(x2 + y2) / 2 / 0.6931472) / 0.6931472
                PSET (i, j), Tint~&(SQR(n + 1) * 0.105 + shift, trap)
            END IF
        NEXT
    NEXT
    _DEST was&
END SUB

' Colour from a cosine palette; the trap draws the fine bright threads.
FUNCTION Tint~& (t, trap)
    SELECT CASE scheme
        CASE 0: pr = 0.02: pg = 0.17: pb = 0.36 '  gold and night blue
        CASE 1: pr = 0.55: pg = 0.42: pb = 0.28 '  sea
        CASE 2: pr = 0.92: pg = 0.24: pb = 0.12 '  ember
        CASE 3: pr = 0.70: pg = 0.05: pb = 0.38 '  orchid
    END SELECT
    glow = 1 - 7 * SQR(trap): IF glow < 0 THEN glow = 0
    glow = glow * glow * 0.55
    w = 0.5 + 0.5 * COS(6.2831853 * (t * 2.7 + 0.2)): w = 0.45 + 0.55 * w
    r = (0.5 + 0.5 * COS(6.2831853 * (t + pr))) * w + glow
    g = (0.45 + 0.45 * COS(6.2831853 * (t + pg))) * w + glow * 0.9
    b = (0.55 + 0.45 * COS(6.2831853 * (t + pb))) * w + glow * 0.75
    IF r > 1 THEN r = 1
    IF g > 1 THEN g = 1
    IF b > 1 THEN b = 1
    Tint~& = _RGB32(255 * r, 255 * g, 255 * b)
END FUNCTION
