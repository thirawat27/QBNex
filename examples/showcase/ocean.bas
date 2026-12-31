' Open sea: waves made of 30 layers of rolling swell, with foam, a low sun, clouds
' and a sailing ship that rides them. No model, no picture file.
' Keys: arrows = look around, Space = pause, P = fine picture, Esc = quit.
' How it works: a cube is drawn around the camera with _DRAW3D, so every pixel
' runs the WGSL shader below once with the direction of its view ray.
' Command line: "photo 12.5" shows the moment 12.5 s in fine quality.
CONST SW = 1600, SH = 900

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex ocean"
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
DATA "fn fbm(p0: vec3f) -> f32 {"
DATA "    var p = p0; var n = 0.0; var a = 0.5;"
DATA "    for (var k = 0; k < 6; k++) { n += a * noise3(p); p = vec3f(1.6 * p.x - 1.2 * p.z, p.y * 2.0, 1.2 * p.x + 1.6 * p.z) + 3.7; a *= 0.5; }"
DATA "    return n;"
DATA "}"
DATA "// height of the sea; every layer is pushed along by the slope of the one before"
DATA "fn sea(p0: vec2f, time: f32, layers: i32) -> f32 {"
DATA "    var p = p0 * 0.17; var turn = 0.0; var f = 1.0; var speed = 1.15; var w = 1.0; var sum = 0.0; var total = 0.0;"
DATA "    for (var k = 0; k < layers; k++) {"
DATA "        let d = vec2f(sin(turn), cos(turn));"
DATA "        let x = dot(d, p) * f + time * speed;"
DATA "        let h = exp(sin(x) - 1.0);"
DATA "        p -= d * h * cos(x) * w * 0.30;"
DATA "        sum += h * w; total += w;"
DATA "        w *= 0.81; f *= 1.18; speed *= 1.07; turn += 1232.4;"
DATA "    }"
DATA "    return (sum / total - 0.42) * 3.6;"
DATA "}"
DATA "fn sunray() -> vec3f { return normalize(vec3f(-0.30, 0.115, 1.0)); }"
DATA "fn sky(d: vec3f, time: f32, clouds: bool) -> vec3f {"
DATA "    let sun = sunray(); let s = max(dot(d, sun), 0.0); let up = max(d.y, 0.0);"
DATA "    var c = mix(vec3f(1.05, 0.43, 0.16), vec3f(0.42, 0.27, 0.38), smoothstep(0.0, 0.20, up));"
DATA "    c = mix(c, vec3f(0.065, 0.13, 0.30), smoothstep(0.08, 0.62, up));"
DATA "    c += vec3f(1.0, 0.50, 0.17) * (0.55 * pow(s, 9.0) + 0.9 * pow(s, 90.0));"
DATA "    c += vec3f(1.0, 0.82, 0.5) * 9.0 * smoothstep(0.99935, 0.9997, s);"
DATA "    if (clouds && d.y > 0.01) {"
DATA "        let q = d.xz / (d.y + 0.10);"
DATA "        let n = fbm(vec3f(q.x * 0.85, time * 0.012, q.y * 0.85 + time * 0.01));"
DATA "        let n2 = fbm(vec3f(q.x * 0.85 + sun.x * 0.22, time * 0.012, q.y * 0.85 + 0.22 + time * 0.01));"
DATA "        let k = smoothstep(0.44, 0.70, n) * smoothstep(0.01, 0.12, d.y);"
DATA "        let thin = clamp((n - n2) * 5.0 + 0.45, 0.0, 1.0);"
DATA "        let lit = mix(vec3f(0.17, 0.12, 0.20), vec3f(1.5, 0.62, 0.27), thin * (0.45 + 0.55 * s));"
DATA "        c = mix(c, lit + vec3f(1.0, 0.6, 0.3) * pow(s, 24.0) * (1.0 - k) * 1.5, k * 0.92);"
DATA "    }"
DATA "    return c;"
DATA "}"
DATA "fn box(p: vec3f, b: vec3f) -> f32 { let q = abs(p) - b; return length(max(q, vec3f(0.0))) + min(max(q.x, max(q.y, q.z)), 0.0); }"
DATA "// a sail filled by the wind: narrower at the top, bent forward"
DATA "fn sail(p: vec3f, w: f32, h: f32) -> f32 {"
DATA "    let x = p.x / (w * (1.0 - 0.16 * p.y / h));"
DATA "    let q = vec3f(p.x, p.y, p.z - 0.32 * w * (1.0 - x * x) * (1.0 - pow(abs(p.y / h), 2.0)));"
DATA "    return box(q, vec3f(w * (1.0 - 0.16 * p.y / h), h, 0.03)) * 0.6;"
DATA "}"
DATA "// x = distance, y = what: 1 hull, 2 sail, 3 rope or mast"
DATA "fn ship(p0: vec3f, time: f32) -> vec2f {"
DATA "    var p = p0 - vec3f(6.5, 0.15 + 0.55 * sea(vec2f(6.5, 33.0), time, 5), 33.0);"
DATA "    let far = length(p - vec3f(0.0, 5.0, 0.0)) - 10.5;"
DATA "    if (far > 2.0) { return vec2f(far, 0.0); }"
DATA "    let r = 0.07 * sin(time * 0.7); p = vec3f(p.x * cos(r) - p.y * sin(r), p.x * sin(r) + p.y * cos(r), p.z);"
DATA "    let a = 0.95; p = vec3f(p.x * cos(a) - p.z * sin(a), p.y, p.x * sin(a) + p.z * cos(a));"
DATA "    let e = 0.06 * sin(time * 0.8 + 1.0); p = vec3f(p.x, p.y * cos(e) - p.z * sin(e), p.y * sin(e) + p.z * cos(e));"
DATA "    let z = p.z / 5.6; let deck = 1.25 + 0.9 * z * z + 0.35 * smoothstep(-0.55, -0.6, z);"
DATA "    let wide = 1.35 * sqrt(max(0.0, 1.0 - pow(abs(z), 3.0))) * (0.55 + 0.45 * clamp(p.y * 0.8 + 0.5, 0.0, 1.0));"
DATA "    var d = max(max(abs(p.x) - wide, abs(p.z) - 5.6), max(p.y - deck, -p.y - 3.5)) * 0.6;"
DATA "    var best = vec2f(d, 1.0);"
DATA "    for (var k = 0; k < 3; k++) {"
DATA "        let mz = 3.0 - 3.05 * f32(k); let tall = select(9.6, 7.9, k != 1); let q = p - vec3f(0.0, 0.0, mz);"
DATA "        d = max(length(q.xz) - 0.10, max(q.y - tall, -q.y));"
DATA "        if (d < best.x) { best = vec2f(d, 3.0); }"
DATA "        let s = tall / 9.6;"
DATA "        d = min(sail(q - vec3f(0.0, 3.25 * s, 0.2), 1.95 * s, 1.15 * s), min(sail(q - vec3f(0.0, 5.75 * s, 0.2), 1.65 * s, 1.10 * s), sail(q - vec3f(0.0, 7.9 * s, 0.2), 1.25 * s, 0.85 * s)));"
DATA "        if (d < best.x) { best = vec2f(d, 2.0); }"
DATA "    }"
DATA "    let b = p - vec3f(0.0, 2.3, 5.4); let t = clamp(dot(b, vec3f(0.0, 0.42, 0.907)), 0.0, 2.9);"
DATA "    d = length(b - vec3f(0.0, 0.42, 0.907) * t) - 0.08;"
DATA "    // jib: a triangle between bowsprit and foremast"
DATA "    let j = p - vec3f(0.0, 2.7, 3.4); let jib = max(max(abs(p.x - 0.25 * sin(clamp(j.z, 0.0, 4.0) * 0.8)) - 0.03, -j.z + 0.15), max(-j.y + j.z * 0.35, j.y * 0.55 + j.z - 3.7)) * 0.6;"
DATA "    if (d < best.x) { best = vec2f(d, 3.0); }"
DATA "    if (jib < best.x) { best = vec2f(jib, 2.0); }"
DATA "    return best;"
DATA "}"
DATA "fn hitship(ro: vec3f, rd: vec3f, time: f32, limit: f32) -> vec4f {"
DATA "    var t = 15.0;"
DATA "    for (var k = 0; k < 110; k++) {"
DATA "        let q = ship(ro + rd * t, time);"
DATA "        if (q.x < 0.0011 * t) {"
DATA "            let p = ro + rd * t; var n = vec3f(0.0);"
DATA "            for (var j = 0; j < 4; j++) { let e = 2.0 * vec3f(f32(((j + 3) >> 1u) & 1), f32((j >> 1u) & 1), f32(j & 1)) - 1.0; n += e * ship(p + e * 0.012, time).x; }"
DATA "            n = normalize(n);"
DATA "            let sun = sunray(); let lit = max(dot(n, sun), 0.0);"
DATA "            var c = vec3f(0.060, 0.030, 0.018) * (0.6 + 4.5 * lit) * (0.7 + 0.3 * step(0.18, fract(p.y * 2.6)));"
DATA "            if (q.y == 2.0) { c = vec3f(0.36, 0.25, 0.19) * (0.42 + 1.4 * lit) + vec3f(0.95, 0.42, 0.15) * 0.62 * max(-dot(n, sun), 0.0); }"
DATA "            return vec4f(c, t);"
DATA "        }"
DATA "        t += q.x; if (t > limit) { break; }"
DATA "    }"
DATA "    return vec4f(-1.0);"
DATA "}"
DATA "fn view(uv: vec2f, time: f32, look: vec2f) -> vec3f { return pow(picture(uv, time, look), vec3f(1.22)) * 0.50; }"
DATA "fn picture(uv: vec2f, time: f32, look: vec2f) -> vec3f {"
DATA "    let ro = vec3f(0.0, 2.55 + 0.25 * sin(time * 0.6), 0.0);"
DATA "    let roll = 0.025 * sin(time * 0.43); let w = vec2f(uv.x * cos(roll) - uv.y * sin(roll), uv.x * sin(roll) + uv.y * cos(roll));"
DATA "    let b = normalize(vec3f(w.x, w.y, 1.75)); let e = 0.085 + look.y;"
DATA "    let g = vec3f(b.x, b.y * cos(e) + b.z * sin(e), b.z * cos(e) - b.y * sin(e));"
DATA "    let rd = vec3f(g.x * cos(look.x) + g.z * sin(look.x), g.y, g.z * cos(look.x) - g.x * sin(look.x));"
DATA "    let sun = sunray();"
DATA "    var t = -1.0;"
DATA "    if (rd.y < 0.03) {"
DATA "        var s = max(0.4, (ro.y - 1.9) / max(-rd.y, 0.02) * 0.6); var before = s;"
DATA "        for (var k = 0; k < 130; k++) {"
DATA "            let p = ro + rd * s; let h = p.y - sea(p.xz, time, 13);"
DATA "            if (h < 0.0015 * s) {"
DATA "                var a = before; var z = s;"
DATA "                for (var j = 0; j < 6; j++) { let m = 0.5 * (a + z); let q = ro + rd * m; if (q.y < sea(q.xz, time, 13)) { z = m; } else { a = m; } }"
DATA "                t = z; break;"
DATA "            }"
DATA "            before = s; s += max(h * 0.55, 0.006 * s);"
DATA "            if (s > 260.0) { break; }"
DATA "        }"
DATA "        if (t < 0.0 && rd.y < -0.002) { t = min((ro.y) / -rd.y, 900.0); }"
DATA "    }"
DATA "    let boat = hitship(ro, rd, time, select(60.0, t, t > 0.0));"
DATA "    if (boat.w > 0.0) { return mix(boat.rgb, vec3f(0.75, 0.33, 0.16), 0.07); }"
DATA "    if (t < 0.0) { return sky(rd, time, true); }"
DATA "    let p = ro + rd * t; let e2 = max(0.004, 0.0016 * t);"
DATA "    let h = sea(p.xz, time, 30);"
DATA "    var n = normalize(vec3f(h - sea(p.xz + vec2f(e2, 0.0), time, 30), e2, h - sea(p.xz + vec2f(0.0, e2), time, 30)));"
DATA "    n = normalize(mix(n, vec3f(0.0, 1.0, 0.0), clamp(1.0 - exp(-t * 0.0065), 0.0, 0.9)));"
DATA "    var r = reflect(rd, n); r.y = abs(r.y) + 0.01; r = normalize(r);"
DATA "    let fres = 0.02 + 0.98 * pow(1.0 - max(dot(n, -rd), 0.0), 5.0);"
DATA "    var mirror = sky(r, time, false);"
DATA "    let mb = hitship(p, r, time, 50.0); if (mb.w > 0.0) { mirror = mb.rgb; }"
DATA "    // light that shines through the thin tops of the waves"
DATA "    let crest = clamp(h * 0.55 + 0.25, 0.0, 1.0);"
DATA "    let through = pow(max(dot(rd, sun), 0.0), 3.0) * crest * crest;"
DATA "    var c = vec3f(0.006, 0.030, 0.045) + vec3f(0.03, 0.17, 0.16) * crest * 0.32 + vec3f(0.12, 0.42, 0.30) * through * 0.75;"
DATA "    c = mix(c, mirror, clamp(fres, 0.0, 1.0));"
DATA "    c += vec3f(1.0, 0.55, 0.22) * pow(max(dot(r, sun), 0.0), 420.0) * 7.0;"
DATA "    let foam = smoothstep(0.62, 1.35, h + 0.55 * (noise3(vec3f(p.xz * 1.6, time * 0.3)) - 0.5)) * smoothstep(0.42, 0.75, noise3(vec3f(p.xz * 9.0, time * 0.7)) * 0.6 + noise3(vec3f(p.xz * 27.0, time)) * 0.4);"
DATA "    c = mix(c, vec3f(0.85, 0.62, 0.52) * 0.8, foam * 0.75 * exp(-t * 0.02));"
DATA "    let flat2 = normalize(vec3f(rd.x, 0.015, rd.z));"
DATA "    return mix(c, sky(flat2, time, false), 1.0 - exp(-pow(t * 0.0045, 1.5)));"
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
