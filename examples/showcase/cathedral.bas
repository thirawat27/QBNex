' The endless cathedral: a cube with square holes, smaller holes in what is left,
' and so on (the Menger sponge), repeated for ever. Lamps, shadows, fog and a
' floor of water make halls of it that nobody has modelled.
' Keys: arrows = look around, Space = pause, P = fine picture, Esc = quit.
' How it works: a cube is drawn around the camera with _DRAW3D, so every pixel
' runs the WGSL shader below once with the direction of its view ray.
' Command line: "photo 12.5" shows the moment 12.5 s in fine quality.
CONST SW = 1600, SH = 900

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex cathedral"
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
DATA "// a cube with square holes, holes in what is left, and so on; without the outer"
DATA "// cube the halls go on for ever. y = how deep in the folds"
DATA "fn hall(p1: vec3f) -> vec2f {"
DATA "    let p = p1 - 1.0;"
DATA "    var d = -1e5; var s = 1.0; var deep = 0.0;"
DATA "    for (var k = 0; k < 5; k++) {"
DATA "        let a = p * s - 2.0 * floor(p * s * 0.5) - 1.0; s *= 3.0;"
DATA "        let r = abs(1.0 - 3.0 * abs(a));"
DATA "        let c = (min(max(r.x, r.y), min(max(r.y, r.z), max(r.z, r.x))) - 1.0) / s;"
DATA "        if (c > d) { d = c; deep = f32(k); }"
DATA "    }"
DATA "    return vec2f(d, deep);"
DATA "}"
DATA "const FLOOR = 0.74;"
DATA "// lamps hang where the halls cross"
DATA "fn lamps(ro: vec3f, rd: vec3f, limit: f32) -> vec3f {"
DATA "    var c = vec3f(0.0);"
DATA "    for (var k = 0; k < 9; k++) {"
DATA "        for (var j = -1; j < 2; j++) {"
DATA "            let q = vec3f(1.0 + 2.0 * f32(j), 1.16, 2.0 * (floor(ro.z * 0.5) + f32(k)) + 1.0) - ro;"
DATA "            let t = dot(q, rd); if (t < 0.0 || t > limit) { continue; }"
DATA "            let d2 = max(dot(q, q) - t * t, 0.0);"
DATA "            c += vec3f(1.0, 0.56, 0.22) * (0.00022 / (d2 + 0.00006) + 0.0035 * exp(-d2 * 14.0)) * exp(-t * 0.17);"
DATA "        }"
DATA "    }"
DATA "    return c;"
DATA "}"
DATA "fn trace(ro: vec3f, rd: vec3f, steps: i32) -> vec2f {"
DATA "    var t = 0.004;"
DATA "    for (var k = 0; k < steps; k++) {"
DATA "        let m = hall(ro + rd * t); if (m.x < 0.0005 * t) { return vec2f(t, m.y); }"
DATA "        t += m.x; if (t > 24.0) { break; }"
DATA "    }"
DATA "    return vec2f(24.0, -1.0);"
DATA "}"
DATA "fn fog(d: vec3f) -> vec3f { return mix(vec3f(0.050, 0.105, 0.175), vec3f(0.16, 0.24, 0.33), exp(-abs(d.y) * 4.0)); }"
DATA "fn lit(ro: vec3f, rd: vec3f, h: vec2f) -> vec3f {"
DATA "    if (h.y < 0.0) { return fog(rd); }"
DATA "    let p = ro + rd * h.x; var n = vec3f(0.0); let e = 0.0006 * max(h.x, 0.3);"
DATA "    for (var k = 0; k < 4; k++) { let v = 0.57735 * (2.0 * vec3f(f32(((k + 3) >> 1u) & 1), f32((k >> 1u) & 1), f32(k & 1)) - 1.0); n += v * hall(p + v * e).x; }"
DATA "    n = normalize(n);"
DATA "    var ao = 0.0; for (var k = 1; k < 6; k++) { let d = 0.013 * f32(k * k); ao += max(d - hall(p + n * d).x, 0.0) / f32(k); }"
DATA "    ao = clamp(1.0 - ao * 3.4, 0.0, 1.0);"
DATA "    let lamp = vec3f(2.0 * floor(p.x * 0.5) + 1.0, 1.16, 2.0 * floor(p.z * 0.5) + 1.0); let l = lamp - p; let d2 = dot(l, l); let ld = l / sqrt(d2);"
DATA "    var sh = 1.0; var t = 0.01; let far = sqrt(d2);"
DATA "    for (var k = 0; k < 22; k++) { let d = hall(p + n * 0.002 + ld * t).x; sh = min(sh, 16.0 * d / t); t += clamp(d, 0.008, 0.2); if (sh < 0.02 || t > far) { break; } }"
DATA "    sh = clamp(sh, 0.0, 1.0);"
DATA "    let vein = noise3(p * 7.0 + 2.5 * noise3(p * 13.0)); let grain = noise3(p * 90.0);"
DATA "    var base = mix(vec3f(0.30, 0.27, 0.245), vec3f(0.52, 0.48, 0.42), smoothstep(0.3, 0.7, vein)) * (0.82 + 0.3 * grain);"
DATA "    if (h.y == 1.0) { base = mix(base, vec3f(0.62, 0.40, 0.14), 0.75); }"
DATA "    let dif = max(dot(n, ld), 0.0) * sh; let half = normalize(ld - rd);"
DATA "    var c = base * (vec3f(1.0, 0.56, 0.25) * dif * 1.55 / (d2 + 0.09) + ao * (vec3f(0.09, 0.15, 0.24) * (0.8 + 0.4 * n.y) + vec3f(0.26, 0.12, 0.045) * exp(-d2 * 0.8)));"
DATA "    c += vec3f(1.0, 0.6, 0.3) * pow(max(dot(n, half), 0.0), 60.0) * sh * 0.55 / (d2 + 0.2);"
DATA "    // embers in the smallest holes"
DATA "    if (h.y >= 3.0) { c += vec3f(1.0, 0.34, 0.07) * 0.10 * (1.0 - ao); }"
DATA "    return mix(c, fog(rd), 1.0 - exp(-pow(h.x * 0.105, 1.5)));"
DATA "}"
DATA "fn view(uv: vec2f, time: f32, look: vec2f) -> vec3f {"
DATA "    let ro = vec3f(1.0 + 0.10 * sin(time * 0.2), 0.96, time * 0.16 - 1.55);"
DATA "    let b = normalize(vec3f(uv, 1.02)); let e = 0.02 + look.y; let a = 0.10 + look.x + 0.12 * sin(time * 0.1);"
DATA "    let g = vec3f(b.x, b.y * cos(e) + b.z * sin(e), b.z * cos(e) - b.y * sin(e));"
DATA "    let rd = vec3f(g.x * cos(a) + g.z * sin(a), g.y, g.z * cos(a) - g.x * sin(a));"
DATA "    var o = ro; var d = rd; var c = vec3f(0.0); var keep = 1.0;"
DATA "    // the second time round is what the water mirrors"
DATA "    for (var k = 0; k < 2; k++) {"
DATA "        let h = trace(o, d, select(80, 150, k == 0)); let w = (o.y - FLOOR) / max(-d.y, 1e-5);"
DATA "        if (k == 0 && d.y < 0.0 && w < h.x) {"
DATA "            let p = o + d * w; let q = p.xz * 26.0; let s = 0.030 / (1.0 + w * 0.8);"
DATA "            let n = normalize(vec3f((noise3(vec3f(q, time * 0.8)) - 0.5) * s, 1.0, (noise3(vec3f(q, time * 0.8 + 40.0)) - 0.5) * s));"
DATA "            let f = 0.10 + 0.90 * pow(1.0 - max(-d.y, 0.0), 3.0); let far = 1.0 - exp(-pow(w * 0.105, 1.5));"
DATA "            c += (lit(o, d, h) * vec3f(0.10, 0.26, 0.27) * (1.0 - f)) * (1.0 - far) + fog(d) * far * 0.6 + lamps(o, d, w);"
DATA "            keep = f * (1.0 - far * 0.6); o = p; d = reflect(d, n); d.y = abs(d.y);"
DATA "        } else { c += keep * (lit(o, d, h) + lamps(o, d, h.x)); break; }"
DATA "    }"
DATA "    return c * 0.95;"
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
