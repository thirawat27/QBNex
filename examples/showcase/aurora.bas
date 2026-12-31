' Northern lights over a frozen lake: curtains of light, stars, snowy peaks and
' their reflection in the ice.
' Keys: arrows = look around, Space = pause, P = fine picture, Esc = quit.
' How it works: a cube is drawn around the camera with _DRAW3D, so every pixel
' runs the WGSL shader below once with the direction of its view ray.
' Command line: "photo 12.5" shows the moment 12.5 s in fine quality.
CONST SW = 1600, SH = 900

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex aurora"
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
DATA "fn rot(p: vec2f, a: f32) -> vec2f { return vec2f(p.x * cos(a) - p.y * sin(a), p.x * sin(a) + p.y * cos(a)); }"
DATA "fn noise2(p: vec2f) -> f32 {"
DATA "    let i = floor(p); let f = p - i; let u = f * f * (3.0 - 2.0 * f);"
DATA "    return mix(mix(hash(i), hash(i + vec2f(1.0, 0.0)), u.x), mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), u.x), u.y);"
DATA "}"
DATA "fn ridge(p0: vec2f, k: i32) -> f32 {"
DATA "    var p = p0; var s = 0.0; var a = 0.5;"
DATA "    for (var j = 0; j < k; j++) { s += a * (1.0 - abs(noise2(p) * 2.0 - 1.0)); p = rot(p * 2.03, 0.6) + 7.1; a *= 0.5; }"
DATA "    return s;"
DATA "}"
DATA "// how much of the curtain passes over a point of the ground"
DATA "fn curtain(p0: vec2f, time: f32) -> f32 {"
DATA "    var p = p0; p += 1.3 * vec2f(noise2(p * 0.45 + time * 0.045), noise2(p * 0.45 + 9.0 - time * 0.035)) + 0.32 * vec2f(noise2(p * 1.7 + time * 0.10), noise2(p * 1.7 + 4.0));"
DATA "    let band = abs(sin(p.x * 0.85 + 0.5 * sin(p.y * 0.55)));"
DATA "    let line = pow(1.0 - band, 9.0) + 0.45 * pow(1.0 - abs(sin(p.x * 1.55 + p.y * 0.35 + 1.4)), 14.0);"
DATA "    let rays = noise2(vec2f(p.y * 6.0 + time * 0.12, p.x)) * 0.55 + noise2(vec2f(p.y * 19.0 - time * 0.2, p.x * 2.0)) * 0.45;"
DATA "    return line * (0.12 + 1.75 * rays * rays);"
DATA "}"
DATA "fn lights(d: vec3f, time: f32, steps: i32, grain: f32) -> vec3f {"
DATA "    if (d.y < 0.02) { return vec3f(0.0); }"
DATA "    var c = vec3f(0.0); let n = f32(steps);"
DATA "    for (var k = 0; k < steps; k++) {"
DATA "        let h = (f32(k) + grain) / n;"
DATA "        let q = d.xz * (1.0 + 1.55 * h) / (d.y + 0.12);"
DATA "        let v = curtain(q * 0.95 + vec2f(0.55, 0.0), time);"
DATA "        let up = smoothstep(0.0, 0.05, h) * exp(-h * 3.3);"
DATA "        let tone = mix(mix(vec3f(0.10, 1.0, 0.42), vec3f(0.08, 0.62, 0.85), smoothstep(0.08, 0.42, h)), vec3f(0.85, 0.16, 0.75), smoothstep(0.28, 0.85, h));"
DATA "        c += v * up * tone;"
DATA "    }"
DATA "    return c / n * 13.0 * smoothstep(0.02, 0.18, d.y) * (0.45 + 0.55 * smoothstep(3.2, 0.6, length(d.xz) / (d.y + 0.12)));"
DATA "}"
DATA "fn stars(d: vec3f) -> vec3f {"
DATA "    var c = vec3f(0.0);"
DATA "    for (var k = 0; k < 3; k++) {"
DATA "        let q = d * (90.0 + 80.0 * f32(k)); let id = floor(q); let h = hash3(id + f32(k) * 13.0);"
DATA "        if (h > 0.972) {"
DATA "            let w = length(q - id - 0.2 - 0.6 * vec3f(hash3(id + 3.1), hash3(id + 5.7), hash3(id + 9.2)));"
DATA "            c += mix(vec3f(1.0, 0.8, 0.65), vec3f(0.65, 0.8, 1.0), hash3(id + 21.0)) * exp(-w * w * 70.0) * pow((h - 0.972) * 36.0, 4.0) * 3.0;"
DATA "        }"
DATA "    }"
DATA "    return c;"
DATA "}"
DATA "fn sky(d: vec3f, time: f32, steps: i32, grain: f32) -> vec3f {"
DATA "    let up = max(d.y, 0.0);"
DATA "    var c = mix(vec3f(0.022, 0.075, 0.095), vec3f(0.006, 0.013, 0.040), pow(up, 0.4));"
DATA "    return c + stars(d) + lights(d, time, steps, grain);"
DATA "}"
DATA "fn land(p: vec2f, k: i32) -> f32 {"
DATA "    let far = smoothstep(9.0, 19.0, p.y + 1.6 * sin(p.x * 0.35)) ;"
DATA "    return far * (ridge(p * 0.16 + 3.2, k) - 0.36) * (8.5 + 4.0 * noise2(p * 0.08 + 5.0)) - 0.12;"
DATA "}"
DATA "fn peaks(ro: vec3f, rd: vec3f) -> f32 {"
DATA "    if (rd.y > 0.42) { return -1.0; }"
DATA "    var t = 8.0; var before = t;"
DATA "    for (var k = 0; k < 170; k++) {"
DATA "        let p = ro + rd * t; let h = p.y - land(p.xz, 7);"
DATA "        if (h < 0.0) {"
DATA "            var a = before; var z = t;"
DATA "            for (var j = 0; j < 7; j++) { let m = 0.5 * (a + z); let q = ro + rd * m; if (q.y < land(q.xz, 8)) { z = m; } else { a = m; } }"
DATA "            return z;"
DATA "        }"
DATA "        before = t;"
DATA "        t += max(h * 0.32, 0.006 * t); if (t > 62.0) { break; }"
DATA "    }"
DATA "    return -1.0;"
DATA "}"
DATA "fn glow(time: f32) -> vec3f { return vec3f(0.16, 0.85, 0.50) * (0.85 + 0.15 * sin(time * 0.4)); }"
DATA "fn snow(p: vec3f, t: f32, time: f32) -> vec3f {"
DATA "    let e = max(0.0014 * t, 0.01);"
DATA "    let n = normalize(vec3f(land(p.xz - vec2f(e, 0.0), 9) - land(p.xz + vec2f(e, 0.0), 9), 2.0 * e, land(p.xz - vec2f(0.0, e), 9) - land(p.xz + vec2f(0.0, e), 9)));"
DATA "    let white = smoothstep(0.40, 0.70, n.y + 0.12 * noise2(p.xz * 3.0));"
DATA "    let base = mix(vec3f(0.035, 0.04, 0.05), vec3f(0.42, 0.55, 0.80), white);"
DATA "    let lit = glow(time) * (0.05 + 0.34 * max(dot(n, normalize(vec3f(-0.35, 0.75, -0.55))), 0.0)) + vec3f(0.24, 0.16, 0.42) * 0.55 * max(dot(n, normalize(vec3f(0.8, 0.3, -0.4))), 0.0);"
DATA "    return mix(base * lit, vec3f(0.014, 0.055, 0.065), 1.0 - exp(-pow(t * 0.022, 2.0)));"
DATA "}"
DATA "fn world(ro: vec3f, rd: vec3f, time: f32, steps: i32, grain: f32) -> vec3f {"
DATA "    let t = peaks(ro, rd);"
DATA "    if (t > 0.0) { return snow(ro + rd * t, t, time); }"
DATA "    return sky(rd, time, steps, grain);"
DATA "}"
DATA "fn view(uv: vec2f, time: f32, look: vec2f) -> vec3f {"
DATA "    let ro = vec3f(0.0, 0.62, 0.0); let e = 0.27 + look.y; let a = look.x + 0.05 * sin(time * 0.05);"
DATA "    let b = normalize(vec3f(uv, 1.35));"
DATA "    let g = vec3f(b.x, b.y * cos(e) + b.z * sin(e), b.z * cos(e) - b.y * sin(e));"
DATA "    let rd = vec3f(g.x * cos(a) + g.z * sin(a), g.y, g.z * cos(a) - g.x * sin(a));"
DATA "    let grain = fract(sin(dot(uv, vec2f(12.99, 78.23))) * 43758.5);"
DATA "    let t = peaks(ro, rd);"
DATA "    if (rd.y > 0.0 || (t > 0.0 && t < ro.y / -rd.y)) { if (t > 0.0) { return snow(ro + rd * t, t, time); } return sky(rd, time, 60, grain); }"
DATA "    // the ice: a dull mirror with cracks and drifts of snow"
DATA "    let d = ro.y / -rd.y; let p = ro + rd * d;"
DATA "    let wob = (vec2f(noise2(p.xz * 5.0), noise2(p.xz * 5.0 + 8.0)) - 0.5) * 0.030 + (vec2f(noise2(p.xz * 31.0), noise2(p.xz * 31.0 + 5.0)) - 0.5) * 0.035;"
DATA "    let r = normalize(reflect(rd, normalize(vec3f(wob.x, 1.0, wob.y))));"
DATA "    let mirror = world(p, vec3f(r.x, abs(r.y), r.z), time, 26, grain);"
DATA "    let fres = 0.22 + 0.78 * pow(1.0 - max(-rd.y, 0.0), 4.0);"
DATA "    // cracks: borders of warped cells, a second set lies deeper in the ice"
DATA "    var crack = 0.0;"
DATA "    for (var k = 0; k < 2; k++) {"
DATA "        let q0 = (p.xz + rd.xz / -rd.y * 0.10 * f32(k)) * (1.15 + 0.9 * f32(k)); let q = q0 + 0.35 * vec2f(noise2(q0 * 2.3), noise2(q0 * 2.3 + 7.0)) + 0.08 * vec2f(noise2(q0 * 11.0), noise2(q0 * 11.0 + 7.0));"
DATA "        let i = floor(q); var d1 = 9.0; var d2 = 9.0;"
DATA "        for (var y = -1; y < 2; y++) { for (var x = -1; x < 2; x++) {"
DATA "            let c = i + vec2f(f32(x), f32(y)); let w = length(c + 0.15 + 0.7 * vec2f(hash(c), hash(c + 31.0)) - q);"
DATA "            if (w < d1) { d2 = d1; d1 = w; } else if (w < d2) { d2 = w; }"
DATA "        } }"
DATA "        let gap = d2 - d1;"
DATA "        crack += (exp(-gap * gap * 2600.0 / (1.0 + d * d * 0.35)) + 0.16 * exp(-gap * 16.0)) * (0.75 - 0.4 * f32(k)) / (1.0 + d * 0.16);"
DATA "    }"
DATA "    var c = mix(vec3f(0.006, 0.030, 0.042), mirror * 0.85, fres);"
DATA "    c += crack * vec3f(0.20, 0.62, 0.58) * 0.36;"
DATA "    let drift = smoothstep(0.60, 0.78, noise2(p.xz * vec2f(0.55, 1.3) + 2.0) * 0.65 + noise2(p.xz * vec2f(2.4, 5.0)) * 0.25 + noise2(p.xz * 19.0) * 0.10);"
DATA "    c = mix(c, vec3f(0.10, 0.30, 0.27) * (0.65 + 0.35 * noise2(p.xz * 40.0)), drift * 0.75);"
DATA "    return mix(c, vec3f(0.016, 0.062, 0.072), 1.0 - exp(-pow(d * 0.03, 2.0)));"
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
