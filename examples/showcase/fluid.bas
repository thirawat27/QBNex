' Ink in water: a real fluid simulation (Jos Stam's "stable fluids"), solved in
' BASIC 60 times a second. Three nozzles pump coloured ink into a tank; the
' water carries the ink, swirls and mixes it. The tank is a small image that
' _PUTIMAGE scales up smoothly.
' Mouse: drag to stir and add ink. Keys: C = clear, Esc = quit.
DEFSNG A-Z
CONST GW = 256, GH = 160, ZOOM = 4 '        cells, screen pixels per cell
CONST SWEEPS = 24, SPIN = 0.32, FADE = 0.9965, DRAG = 0.9985
CONST NOZZLES = 3, PI = 3.14159265

SCREEN _NEWIMAGE(GW * ZOOM, GH * ZOOM, 32)
_TITLE "QBNex ink in water"
' velocity, pressure, ink; the "0" arrays hold the state before a step
DIM SHARED u(GW + 1, GH + 1), v(GW + 1, GH + 1), u0(GW + 1, GH + 1), v0(GW + 1, GH + 1)
DIM SHARED p(GW + 1, GH + 1), dv(GW + 1, GH + 1), curl(GW + 1, GH + 1)
DIM SHARED r(GW + 1, GH + 1), g(GW + 1, GH + 1), b(GW + 1, GH + 1)
DIM SHARED r0(GW + 1, GH + 1), g0(GW + 1, GH + 1), b0(GW + 1, GH + 1)
DIM SHARED tone(4095) AS LONG
FOR i = 0 TO 4095: x = i / 1024: tone(i) = 255 * (1 - EXP(-1.7 * x)) ^ 0.8: NEXT
tank& = _NEWIMAGE(GW, GH, 32)

DO
    time = time + 1 / 60
    Nozzle GW * 0.18, GH * 0.86, 0.9 + 0.45 * SIN(time * 1.1), 2.6, 1.0, 0.16, 0.10
    Nozzle GW * 0.82, GH * 0.86, PI - 0.9 + 0.45 * SIN(time * 0.9 + 2), 2.6, 0.05, 0.35, 1.0
    Nozzle GW * 0.5 + 40 * SIN(time * 0.5), GH * 0.1, -PI / 2 + 0.8 * COS(time * 0.8), 2.2, 0.95, 0.72, 0.08
    Stir
    StepFluid

    _DEST tank&
    FOR y = 1 TO GH
        FOR x = 1 TO GW
            PSET (x - 1, y - 1), _RGB32(Shade(r(x, y), 0.02), Shade(g(x, y), 0.03), Shade(b(x, y), 0.07))
        NEXT
    NEXT
    _DEST 0
    _PUTIMAGE (0, 0)-(GW * ZOOM - 1, GH * ZOOM - 1), tank&, 0, , _SMOOTH
    _DISPLAY
    _LIMIT 60
    k$ = UCASE$(INKEY$)
    IF k$ = "C" THEN ERASE r, g, b, u, v
LOOP UNTIL k$ = CHR$(27)
SYSTEM

FUNCTION Shade& (ink, ground)
    i& = (ink + ground) * 1024
    IF i& > 4095 THEN i& = 4095
    Shade& = tone(i&)
END FUNCTION

' Pushes water and ink out of a point in the direction "angle" (0 = right, up is positive).
SUB Nozzle (cx, cy, angle, force, cr, cg, cb)
    ax = COS(angle) * force: ay = -SIN(angle) * force
    FOR y = INT(cy) - 4 TO INT(cy) + 4
        FOR x = INT(cx) - 4 TO INT(cx) + 4
            IF x > 0 AND x <= GW AND y > 0 AND y <= GH THEN
                w = EXP(-((x - cx) ^ 2 + (y - cy) ^ 2) / 7)
                u(x, y) = u(x, y) + (ax - u(x, y)) * w: v(x, y) = v(x, y) + (ay - v(x, y)) * w
                r(x, y) = r(x, y) + cr * w * 0.55: g(x, y) = g(x, y) + cg * w * 0.55: b(x, y) = b(x, y) + cb * w * 0.55
            END IF
        NEXT
    NEXT
END SUB

' The mouse drags the water along and adds white ink.
SUB Stir STATIC
    DO WHILE _MOUSEINPUT: LOOP
    mx = _MOUSEX / ZOOM + 1: my = _MOUSEY / ZOOM + 1
    IF _MOUSEBUTTON(1) THEN
        dx = mx - lastx: dy = my - lasty
        d = SQR(dx * dx + dy * dy)
        IF d > 0.1 THEN
            speed = d: IF speed > 5 THEN speed = 5
            Nozzle mx, my, _ATAN2(-dy, dx), speed, 0.7, 0.7, 0.75
        END IF
    END IF
    lastx = mx: lasty = my
END SUB

SUB StepFluid
    Swirl
    Project
    Copy u(), u0(): Copy v(), v0()
    Copy r(), r0(): Copy g(), g0(): Copy b(), b0()
    ' every cell takes what the flow brings: look back along the velocity and mix
    ' the four cells around that place
    FOR y = 1 TO GH
        FOR x = 1 TO GW
            fx = x - u0(x, y): fy = y - v0(x, y)
            IF fx < 0.5 THEN fx = 0.5
            IF fx > GW + 0.5 THEN fx = GW + 0.5
            IF fy < 0.5 THEN fy = 0.5
            IF fy > GH + 0.5 THEN fy = GH + 0.5
            i& = INT(fx): j& = INT(fy)
            sx = fx - i&: sy = fy - j&
            a00 = (1 - sx) * (1 - sy): a10 = sx * (1 - sy): a01 = (1 - sx) * sy: a11 = sx * sy
            u(x, y) = DRAG * (a00 * u0(i&, j&) + a10 * u0(i& + 1, j&) + a01 * u0(i&, j& + 1) + a11 * u0(i& + 1, j& + 1))
            v(x, y) = DRAG * (a00 * v0(i&, j&) + a10 * v0(i& + 1, j&) + a01 * v0(i&, j& + 1) + a11 * v0(i& + 1, j& + 1))
            r(x, y) = FADE * (a00 * r0(i&, j&) + a10 * r0(i& + 1, j&) + a01 * r0(i&, j& + 1) + a11 * r0(i& + 1, j& + 1))
            g(x, y) = FADE * (a00 * g0(i&, j&) + a10 * g0(i& + 1, j&) + a01 * g0(i&, j& + 1) + a11 * g0(i& + 1, j& + 1))
            b(x, y) = FADE * (a00 * b0(i&, j&) + a10 * b0(i& + 1, j&) + a01 * b0(i&, j& + 1) + a11 * b0(i& + 1, j& + 1))
        NEXT
    NEXT
    Walls
END SUB

' Gives small whirls back the energy that the coarse grid takes from them.
SUB Swirl
    FOR y = 1 TO GH
        FOR x = 1 TO GW
            curl(x, y) = (v(x + 1, y) - v(x - 1, y) - u(x, y + 1) + u(x, y - 1)) * 0.5
        NEXT
    NEXT
    FOR y = 2 TO GH - 1
        FOR x = 2 TO GW - 1
            gx = (ABS(curl(x + 1, y)) - ABS(curl(x - 1, y))) * 0.5
            gy = (ABS(curl(x, y + 1)) - ABS(curl(x, y - 1))) * 0.5
            k = SPIN * curl(x, y) / (SQR(gx * gx + gy * gy) + 0.0001)
            u(x, y) = u(x, y) + gy * k: v(x, y) = v(x, y) - gx * k
        NEXT
    NEXT
END SUB

' Water cannot be squeezed: finds the pressure and takes away the part of the
' flow that would pile up (Gauss-Seidel with over-relaxation, last frame's
' pressure as the first guess).
SUB Project
    Walls
    FOR y = 1 TO GH
        FOR x = 1 TO GW
            dv(x, y) = (u(x + 1, y) - u(x - 1, y) + v(x, y + 1) - v(x, y - 1)) * 0.5
        NEXT
    NEXT
    FOR sweep = 1 TO SWEEPS
        FOR y = 1 TO GH
            FOR x = 1 TO GW
                p(x, y) = p(x, y) + 1.7 * ((p(x - 1, y) + p(x + 1, y) + p(x, y - 1) + p(x, y + 1) - dv(x, y)) * 0.25 - p(x, y))
            NEXT
        NEXT
        FOR x = 1 TO GW: p(x, 0) = p(x, 1): p(x, GH + 1) = p(x, GH): NEXT
        FOR y = 1 TO GH: p(0, y) = p(1, y): p(GW + 1, y) = p(GW, y): NEXT
    NEXT
    FOR y = 1 TO GH
        FOR x = 1 TO GW
            u(x, y) = u(x, y) - (p(x + 1, y) - p(x - 1, y)) * 0.5
            v(x, y) = v(x, y) - (p(x, y + 1) - p(x, y - 1)) * 0.5
        NEXT
    NEXT
    Walls
END SUB

' Nothing flows through the sides of the tank.
SUB Walls
    FOR y = 0 TO GH + 1: u(0, y) = -u(1, y): u(GW + 1, y) = -u(GW, y): v(0, y) = v(1, y): v(GW + 1, y) = v(GW, y): NEXT
    FOR x = 0 TO GW + 1: v(x, 0) = -v(x, 1): v(x, GH + 1) = -v(x, GH): u(x, 0) = u(x, 1): u(x, GH + 1) = u(x, GH): NEXT
END SUB

SUB Copy (from(), into())
    FOR y = 0 TO GH + 1
        FOR x = 0 TO GW + 1: into(x, y) = from(x, y): NEXT
    NEXT
END SUB
