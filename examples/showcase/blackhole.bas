' Black hole: light bends around the hole, so the far side of the glowing disc is
' seen above and below it. Nothing is faked: every ray is followed step by step
' through the curved space of a hole without spin.
' Keys: arrows = move around it, Space = pause, P = fine picture, Esc = quit.
' How it works: a cube is drawn around the camera with _DRAW3D, so every pixel
' runs the WGSL shader below once with the direction of its view ray.
' Command line: "photo 12.5" shows the moment 12.5 s in fine quality.
CONST SW = 1600, SH = 900

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex blackhole"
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
DATA "// noise on a ring: x = radius, y = angle in turns, wraps after n cells"
DATA "fn ring(x: f32, turn: f32, n: f32) -> f32 {"
DATA "    let p = vec2f(x, fract(turn) * n); let i = floor(p); let f = p - i; let u = f * f * (3.0 - 2.0 * f);"
DATA "    let y0 = i.y; let y1 = (i.y + 1.0) % n;"
DATA "    return mix(mix(hash(vec2f(i.x, y0)), hash(vec2f(i.x + 1.0, y0)), u.x), mix(hash(vec2f(i.x, y1)), hash(vec2f(i.x + 1.0, y1)), u.x), u.y);"
DATA "}"
DATA "fn streaks(r: f32, turn: f32) -> f32 {"
DATA "    var s = 0.0;"
DATA "    s += 0.36 * ring(r * 2.2, turn, 9.0);"
DATA "    s += 0.28 * ring(r * 6.0 + 7.0, turn, 17.0);"
DATA "    s += 0.21 * ring(r * 15.0 + 3.0, turn, 31.0);"
DATA "    s += 0.15 * ring(r * 38.0 + 9.0, turn, 53.0);"
DATA "    return s;"
DATA "}"
DATA "fn sky(d: vec3f) -> vec3f {"
DATA "    var c = vec3f(0.0);"
DATA "    for (var k = 0; k < 3; k++) {"
DATA "        let s = 70.0 + 75.0 * f32(k);"
DATA "        let q = d * s; let id = floor(q); let h = hash3(id + f32(k) * 17.0);"
DATA "        if (h > 0.975) {"
DATA "            let o = vec3f(hash3(id + 3.1), hash3(id + 5.7), hash3(id + 9.2)) * 0.6 + 0.2;"
DATA "            let w = length(q - id - o);"
DATA "            let tint = mix(vec3f(1.0, 0.72, 0.5), vec3f(0.6, 0.78, 1.0), hash3(id + 21.0));"
DATA "            c += tint * exp(-w * w * 90.0) * pow((h - 0.975) * 40.0, 5.0) * 7.0;"
DATA "        }"
DATA "    }"
DATA "    let band = exp(-pow(dot(d, normalize(vec3f(0.35, 0.86, -0.37))) * 3.2, 2.0));"
DATA "    var n = 0.0; var a = 0.5; var q = d * 4.0;"
DATA "    for (var k = 0; k < 5; k++) { n += a * noise3(q); q = q * 2.1 + 5.3; a *= 0.5; }"
DATA "    let dust = smoothstep(0.35, 0.75, n);"
DATA "    return c + band * dust * mix(vec3f(0.05, 0.035, 0.09), vec3f(0.13, 0.08, 0.09), n) * 0.4;"
DATA "}"
DATA "// the glowing gas at a point of the disc; w = how much it hides"
DATA "fn disc(p: vec3f, d: vec3f, time: f32) -> vec4f {"
DATA "    let r = length(p.xz);"
DATA "    if (r < 2.7 || r > 13.5) { return vec4f(0.0); }"
DATA "    let turn = atan2(p.z, p.x) / 6.2831853;"
DATA "    let speed = 1.1 / pow(r, 1.5);"
DATA "    // the inner gas laps the outer: blend two short stretches of time"
DATA "    let f1 = fract(time / 16.0); let f2 = fract(time / 16.0 + 0.5);"
DATA "    let s1 = streaks(r, turn + (f1 - 0.5) * 16.0 * speed); let s2 = streaks(r + 40.0, turn + (f2 - 0.5) * 16.0 * speed);"
DATA "    let s = mix(s1, s2, abs(f1 * 2.0 - 1.0));"
DATA "    let edge = smoothstep(2.7, 3.4, r) * smoothstep(13.5, 7.0, r);"
DATA "    let gas = pow(smoothstep(0.24, 0.80, s), 1.5);"
DATA "    // gas that comes towards the eye is brighter and bluer"
DATA "    let v = normalize(vec3f(p.z, 0.0, -p.x)) * min(0.62, 0.95 / sqrt(r - 1.0));"
DATA "    let shift = sqrt(1.0 - dot(v, v)) / (1.0 + dot(v, d)) * sqrt(1.0 - 1.0 / r);"
DATA "    let heat = pow(3.2 / r, 0.8) * shift;"
DATA "    let tone = mix(vec3f(1.0, 0.20, 0.035), mix(vec3f(1.0, 0.52, 0.17), vec3f(0.80, 0.90, 1.0), smoothstep(0.7, 1.35, heat)), smoothstep(0.12, 0.72, heat));"
DATA "    let light = tone * pow(shift, 3.0) * pow(3.4 / r, 1.7) * (0.12 + 2.6 * gas) * 4.2;"
DATA "    let hide = clamp(edge * (0.25 + 1.1 * gas), 0.0, 0.96);"
DATA "    return vec4f(light * edge, hide);"
DATA "}"
DATA "fn view(uv: vec2f, time: f32, look: vec2f) -> vec3f {"
DATA "    let a = look.x + time * 0.03 + 0.4; let e = 0.115 + look.y;"
DATA "    let away = 19.0;"
DATA "    var p = vec3f(sin(a) * cos(e), sin(e), cos(a) * cos(e)) * away;"
DATA "    let f = normalize(-p); let s = normalize(cross(f, vec3f(0.27, 1.0, 0.0))); let u = cross(s, f);"
DATA "    var d = normalize(f * 1.75 + s * (uv.x - 0.05) + u * (uv.y + 0.02));"
DATA "    let j = cross(p, d); let h2 = dot(j, j);"
DATA "    var c = vec3f(0.0); var clear = 1.0; var halo = vec3f(0.0);"
DATA "    for (var k = 0; k < 420; k++) {"
DATA "        let r2 = dot(p, p); let r = sqrt(r2);"
DATA "        if (r < 1.0) { clear = 0.0; break; }"
DATA "        if (r > 34.0 && dot(p, d) > 0.0) { break; }"
DATA "        var h = clamp(0.055 * r, 0.02, 0.9);"
DATA "        if (r < 15.0) { h = min(h, max(0.045, abs(p.y) * 0.45 + 0.02)); }"
DATA "        let bend = -1.5 * h2 * p / (r2 * r2 * r);"
DATA "        d += bend * h;"
DATA "        let q = p + d * h;"
DATA "        if (p.y * q.y < 0.0) {"
DATA "            let m = p + (q - p) * (p.y / (p.y - q.y));"
DATA "            let g = disc(m, normalize(d), time);"
DATA "            c += clear * g.rgb; clear *= 1.0 - g.a;"
DATA "        }"
DATA "        let rr = length(q.xz);"
DATA "        halo += clear * h * vec3f(1.0, 0.42, 0.13) * 0.045 * exp(-abs(q.y) * 2.4) * smoothstep(2.4, 4.0, rr) * exp(-rr * 0.27);"
DATA "        p = q;"
DATA "        if (clear < 0.02) { break; }"
DATA "    }"
DATA "    return c + halo + clear * sky(normalize(d));"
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
