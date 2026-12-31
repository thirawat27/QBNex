' Mandelbulb: the Mandelbrot formula in three dimensions, a shape with detail at
' every size. The rays stop where the distance estimate says the surface is.
' Keys: arrows = look around, Space = pause, P = fine picture, Esc = quit.
' How it works: a cube is drawn around the camera with _DRAW3D, so every pixel
' runs the WGSL shader below once with the direction of its view ray.
' Command line: "photo 12.5" shows the moment 12.5 s in fine quality.
CONST SW = 1600, SH = 900

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex mandelbulb"
IF _GPU3D = 0 THEN
    PRINT "No GPU adapter: this picture needs one."
    SLEEP
    SYSTEM
END IF

RESTORE picture
DO
    READ l$
    IF l$ = "~" THEN EXIT DO
    src$ = src$ + l$ + CHR$(10)
LOOP
look& = _SHADER(src$)
IF look& = -1 THEN
    PRINT "shader error: "; _SHADERERROR$
    SLEEP
    SYSTEM
END IF
dome& = _MESHCUBE(1)
_MESHSHADER dome&, look&
_CAMERA (0, 0, 0) TO (0, 0, 1), 60
_CAMERARANGE 0.1, 100

fine% = 1
IF LEFT$(LCASE$(COMMAND$), 5) = "photo" THEN fine% = 3: time = VAL(MID$(COMMAND$, 6)): paused% = -1
DO
    _LIMIT 60
    k$ = UCASE$(INKEY$)
    IF k$ = " " THEN paused% = NOT paused%
    IF k$ = "P" THEN fine% = 4 - fine%
    IF paused% = 0 THEN time = time + 1 / 60
    IF _KEYDOWN(19200) THEN yaw = yaw - 0.012
    IF _KEYDOWN(19712) THEN yaw = yaw + 0.012
    IF _KEYDOWN(18432) THEN pitch = pitch + 0.008
    IF _KEYDOWN(20480) THEN pitch = pitch - 0.008
    IF pitch > 0.5 THEN pitch = 0.5
    IF pitch < -0.5 THEN pitch = -0.5
    _SHADERPARAM look&, 0, time: _SHADERPARAM look&, 1, fine%
    _SHADERPARAM look&, 2, yaw: _SHADERPARAM look&, 3, pitch
    _CLEAR3D 0
    _DRAW3D dome&, 0, 0, 0, 0, 0, 0, 20, 20, 20
    _DISPLAY
LOOP UNTIL k$ = CHR$(27)
SYSTEM

' ---- the picture (WGSL) --------------------------------------------------------
' params: 0 time, 1 samples per side of a pixel, 2 yaw, 3 pitch
picture:
DATA "fn hash(p: vec2f) -> f32 {"
DATA "    let q = fract(p * vec2f(0.1031, 0.1030) + 0.37);"
DATA "    let r = q + dot(q, q.yx + 33.33);"
DATA "    return fract((r.x + r.y) * r.x * 7.13);"
DATA "}"
DATA "fn hash3(p: vec3f) -> f32 {"
DATA "    var q = fract(p * 0.1031);"
DATA "    q += dot(q, q.zyx + 31.32);"
DATA "    return fract((q.x + q.y) * q.z);"
DATA "}"
DATA "fn noise3(p: vec3f) -> f32 {"
DATA "    let i = floor(p); let f = p - i; let u = f * f * (3.0 - 2.0 * f);"
DATA "    let a = mix(mix(hash3(i), hash3(i + vec3f(1.0, 0.0, 0.0)), u.x), mix(hash3(i + vec3f(0.0, 1.0, 0.0)), hash3(i + vec3f(1.0, 1.0, 0.0)), u.x), u.y);"
DATA "    let b = mix(mix(hash3(i + vec3f(0.0, 0.0, 1.0)), hash3(i + vec3f(1.0, 0.0, 1.0)), u.x), mix(hash3(i + vec3f(0.0, 1.0, 1.0)), hash3(i + vec3f(1.0)), u.x), u.y);"
DATA "    return mix(a, b, u.z);"
DATA "}"
DATA "// distance to the bulb; the smallest distances seen on the way give the colours"
DATA "fn bulb(p: vec3f, power: f32) -> vec4f {"
DATA "    var z = p; var dr = 1.0; var r = length(z); var trap = vec3f(9.0);"
DATA "    for (var k = 0; k < 9; k++) {"
DATA "        if (r > 2.0) { break; }"
DATA "        let th = acos(clamp(z.y / r, -1.0, 1.0)) * power; let ph = atan2(z.z, z.x) * power;"
DATA "        let zr = pow(r, power - 1.0); dr = zr * power * dr + 1.0;"
DATA "        z = zr * r * vec3f(sin(th) * cos(ph), cos(th), sin(th) * sin(ph)) + p;"
DATA "        r = length(z);"
DATA "        trap = min(trap, vec3f(r, abs(z.y), length(z.xz - vec2f(0.4, 0.2))));"
DATA "    }"
DATA "    return vec4f(0.5 * log(r) * r / dr, trap);"
DATA "}"
DATA "fn back(d: vec3f) -> vec3f {"
DATA "    let g = noise3(d * 2.2 + 3.0) * 0.6 + noise3(d * 5.0) * 0.4;"
DATA "    var c = mix(vec3f(0.010, 0.012, 0.030), vec3f(0.050, 0.022, 0.075), g) + vec3f(0.26, 0.09, 0.035) * pow(max(dot(d, normalize(vec3f(0.55, 0.25, 0.8))), 0.0), 7.0);"
DATA "    for (var k = 0; k < 2; k++) {"
DATA "        let q = d * (110.0 + 90.0 * f32(k)); let id = floor(q); let h = hash3(id + 5.0);"
DATA "        if (h > 0.985) { let w = length(q - id - 0.5); c += vec3f(0.8, 0.85, 1.0) * exp(-w * w * 40.0) * (h - 0.985) * 55.0; }"
DATA "    }"
DATA "    return c;"
DATA "}"
DATA "fn view(uv: vec2f, time: f32, look: vec2f) -> vec3f {"
DATA "    let a = 2.35 + look.x + time * 0.05; let e = 0.42 + look.y; let away = 2.12;"
DATA "    let aim = vec3f(0.0, 0.03, 0.0);"
DATA "    let ro = aim + vec3f(sin(a) * cos(e), sin(e), cos(a) * cos(e)) * away;"
DATA "    let f = normalize(aim - ro); let s = normalize(cross(f, vec3f(0.12, 1.0, 0.0))); let u = cross(s, f);"
DATA "    let rd = normalize(f * 1.55 + s * uv.x + u * uv.y);"
DATA "    let power = 8.0 + 0.6 * sin(time * 0.13);"
DATA "    var t = 0.6; var m = vec4f(0.0); var hit = false; var halo = 0.0;"
DATA "    for (var k = 0; k < 190; k++) {"
DATA "        m = bulb(ro + rd * t, power);"
DATA "        halo += exp(-m.x * 26.0) * 0.012;"
DATA "        if (m.x < 0.00038 * t) { hit = true; break; }"
DATA "        t += m.x * 0.82; if (t > 4.5) { break; }"
DATA "    }"
DATA "    let glow = vec3f(1.0, 0.36, 0.13) * halo * 0.40;"
DATA "    if (!hit) { return back(rd) + glow; }"
DATA "    let p = ro + rd * t; let h = 0.00045 * t; let o = vec2f(1.0, -1.0) * h;"
DATA "    let n = normalize(o.xyy * bulb(p + o.xyy, power).x + o.yyx * bulb(p + o.yyx, power).x + o.yxy * bulb(p + o.yxy, power).x + o.xxx * bulb(p + o.xxx, power).x);"
DATA "    var shade = 0.0; var w = 1.0;"
DATA "    for (var k = 1; k < 7; k++) { let d = 0.011 * f32(k * k); shade += w * max(d - bulb(p + n * d, power).x, 0.0); w *= 0.62; }"
DATA "    let ao = clamp(1.0 - 5.5 * shade, 0.0, 1.0);"
DATA "    let key = normalize(s * -0.55 + u * 0.75 - f * 0.45);"
DATA "    var sh = 1.0; var q = 0.006;"
DATA "    for (var k = 0; k < 44; k++) { let d = bulb(p + n * 0.0015 + key * q, power).x; sh = min(sh, 13.0 * d / q); q += clamp(d, 0.004, 0.09); if (sh < 0.01 || q > 1.6) { break; } }"
DATA "    sh = clamp(sh, 0.0, 1.0);"
DATA "    let c1 = clamp(pow(m.y, 3.0) * 1.35, 0.0, 1.0); let c2 = clamp(m.z * 2.6, 0.0, 1.0); let c3 = clamp(m.w * 1.25, 0.0, 1.0);"
DATA "    var base = mix(vec3f(0.62, 0.10, 0.045), vec3f(0.05, 0.26, 0.42), c1);"
DATA "    base = mix(base, vec3f(0.92, 0.60, 0.22), (1.0 - c2) * 0.75);"
DATA "    base = mix(base, vec3f(0.80, 0.78, 0.72), smoothstep(0.55, 0.95, c3) * 0.35);"
DATA "    let dif = max(dot(n, key), 0.0) * sh; let rim = pow(1.0 - max(dot(n, -rd), 0.0), 4.0);"
DATA "    let half = normalize(key - rd);"
DATA "    var c = base * (dif * vec3f(4.6, 4.0, 3.3) + ao * (0.5 + 0.5 * n.y) * vec3f(0.42, 0.62, 1.05) + ao * max(dot(n, normalize(s * 0.9 - u * 0.4 + f * 0.2)), 0.0) * vec3f(1.6, 0.45, 0.75));"
DATA "    c += pow(max(dot(n, half), 0.0), 46.0) * sh * vec3f(1.6, 1.4, 1.2) * 0.7 + rim * ao * vec3f(0.35, 0.5, 0.9) * 0.6;"
DATA "    // light from the inside, seen in the deep folds"
DATA "    c += vec3f(1.0, 0.25, 0.05) * pow(1.0 - ao, 2.0) * 0.45 * (1.0 - c1);"
DATA "    return c + glow * 0.4;"
DATA "}"
DATA "// one pixel: the mean of n x n rays, then film-like tones and a little grain"
DATA "fn shade(i: ShadeIn) -> vec4<f32> {"
DATA "    let v = normalize(i.world);"
DATA "    let uv = vec2f(-v.x, v.y) / v.z * 1.7320508;"
DATA "    let n = i32(i.params[0].y);"
DATA "    var c = vec3f(0.0);"
DATA "    for (var y = 0; y < n; y++) {"
DATA "        for (var x = 0; x < n; x++) {"
DATA "            let o = (vec2f(f32(x), f32(y)) + 0.5) / f32(n) - 0.5;"
DATA "            c += min(view(uv + o * 2.0 / 900.0, i.params[0].x, i.params[0].zw), vec3f(8.0));"
DATA "        }"
DATA "    }"
DATA "    c /= f32(n * n);"
DATA "    c *= 1.0 - 0.16 * dot(uv, uv) * 0.5;"
DATA "    c = c * (2.51 * c + 0.03) / (c * (2.43 * c + 0.59) + 0.14);"
DATA "    c = pow(clamp(c, vec3f(0.0), vec3f(1.0)), vec3f(0.4545));"
DATA "    c = mix(c, c * c * (3.0 - 2.0 * c), 0.45);"
DATA "    let g = fract(sin(dot(uv, vec2f(127.1, 311.7))) * 43758.5);"
DATA "    return vec4f(c + (g - 0.5) / 160.0, 1.0);"
DATA "}"
DATA "~"
