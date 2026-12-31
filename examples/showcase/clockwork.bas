' Clockwork: the wheels of a watch in brass, gold and steel. The teeth really mesh,
' and the hands show the time of the computer.
' Keys: arrows = look around, Space = pause, P = fine picture, Esc = quit.
' How it works: a cube is drawn around the camera with _DRAW3D, so every pixel
' runs the WGSL shader below once with the direction of its view ray.
' Command line: "photo 12.5" shows the moment 12.5 s in fine quality.
CONST SW = 1600, SH = 900

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex clockwork"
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
    ' the hands, in radians; for a photo they stand at 10:08:36, as in a shop window
    s = TIMER: IF fine% = 3 AND paused% THEN s = 36516
    _SHADERPARAM look&, 4, s / 43200 * 6.2831853: _SHADERPARAM look&, 5, (s / 3600 - INT(s / 3600)) * 6.2831853
    _SHADERPARAM look&, 6, (s / 60 - INT(s / 60)) * 6.2831853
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
DATA "var<private> params2: vec4f;"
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
DATA "const TAU = 6.2831853;"
DATA "fn rot(p: vec2f, a: f32) -> vec2f { return vec2f(p.x * cos(a) - p.y * sin(a), p.x * sin(a) + p.y * cos(a)); }"
DATA "fn plate(d: f32, y: f32, h: f32) -> f32 { let w = vec2f(d, abs(y) - h); return min(max(w.x, w.y), 0.0) + length(max(w, vec2f(0.0))) - 0.008; }"
DATA "// a wheel of n teeth: rim, spokes and hub; the tooth size is the same for all"
DATA "const M = 0.052;"
DATA "fn wheel(p: vec3f, n: f32, a: f32, spokes: f32, h: f32) -> f32 {"
DATA "    let r = length(p.xz); let rp = n * M * 0.5;"
DATA "    if (r > rp + 0.4) { return max(r - rp - 0.12, abs(p.y) - h - 0.05); }"
DATA "    let q = rot(p.xz, a); let g = atan2(q.y, q.x);"
DATA "    let k = abs(fract(g / TAU * n) - 0.5) * 2.0;"
DATA "    let tooth = rp + M * 0.98 * (smoothstep(0.26, 0.74, k) - 0.55);"
DATA "    var d = (r - tooth) * 0.62;"
DATA "    if (rp > 0.32) {"
DATA "        let rim = rp - 0.115; let hub = 0.085 + rp * 0.07;"
DATA "        let s = (fract(g / TAU * spokes + 0.5) - 0.5) * TAU / spokes;"
DATA "        let arm = abs(sin(s)) * r - (0.028 + 0.020 * r / rp);"
DATA "        d = max(d, -max(max(r - rim, hub - r), -arm));"
DATA "    }"
DATA "    return plate(d, p.y, h);"
DATA "}"
DATA "fn cyl(p: vec3f, r: f32, h: f32) -> f32 { return plate(length(p.xz) - r, p.y, h); }"
DATA "// the train: centre x, z, height, teeth. Every wheel turns against its neighbour."
DATA "struct Gear { c: vec3f, n: f32, a: f32, mat: f32 };"
DATA "const N = 9;"
DATA "fn gear(k: i32, time: f32) -> Gear {"
DATA "    let w = time * 0.30;"
DATA "    switch (k) {"
DATA "        case 0: { return Gear(vec3f(0.0, 0.0, 0.0), 64.0, w, 1.0); }"
DATA "        case 1: { return Gear(vec3f(2.2880, 0.0, 0.0), 24.0, -w * 64.0 / 24.0 + 0.1309, 2.0); }"
DATA "        case 2: { return Gear(vec3f(2.2880, 0.16, 0.0), 52.0, -w * 64.0 / 24.0, 1.0); }"
DATA "        case 3: { return Gear(vec3f(2.2880 + 0.9360, 0.16, -1.6212), 20.0, w * 64.0 / 24.0 * 52.0 / 20.0, 2.0); }"
DATA "        case 4: { return Gear(vec3f(-1.4708, 0.0, 1.4708), 16.0, -w * 4.0, 2.0); }"
DATA "        case 5: { return Gear(vec3f(-1.4708, 0.16, 1.4708), 44.0, -w * 4.0, 3.0); }"
DATA "        case 6: { return Gear(vec3f(-1.6200, 0.0, -1.4600), 20.0, -w * 64.0 / 20.0, 2.0); }"
DATA "        case 7: { return Gear(vec3f(-1.6200, 0.16, -1.4600), 48.0, -w * 64.0 / 20.0, 1.0); }"
DATA "        default: { return Gear(vec3f(0.55, 0.0, 2.3400), 28.0, -w * 64.0 / 28.0, 3.0); }"
DATA "    }"
DATA "}"
DATA "fn hand(p: vec3f, a: f32, l: f32, w: f32, y: f32) -> f32 {"
DATA "    let q = rot(p.xz, a); let k = clamp(q.y / l, 0.0, 1.0);"
DATA "    let body = max(abs(q.x) - w * (1.0 - 0.72 * k), max(q.y - l, -q.y - l * 0.24));"
DATA "    return plate(max(body, -max(abs(q.x) - w * 0.42 * (1.0 - k), max(q.y - l * 0.72, l * 0.22 - q.y))) * 0.8, p.y - y, 0.012);"
DATA "}"
DATA "var<private> clock: vec3f;"
DATA "var<private> now: f32;"
DATA "var<private> train: array<Gear, 9>;"
DATA "// x = distance, y = metal: 0 base plate, 1 brass, 2 steel, 3 red gold, 4 blue steel, 5 ruby, 6 silver ring"
DATA "fn world(p: vec3f) -> vec2f {"
DATA "    var b = vec2f(p.y + 0.20, 0.0);"
DATA "    // sunk rings round the wheels"
DATA "    for (var k = 0; k < N; k++) {"
DATA "        let g = train[k]; let q = p - g.c; let rp = g.n * M * 0.5;"
DATA "        if (length(q.xz) > rp + 0.5) { let far = length(q.xz) - rp - 0.12; if (far < b.x) { b = vec2f(max(far, 0.05), 0.0); } }"
DATA "        else {"
DATA "            let d = wheel(q, g.n, g.a, 5.0 + f32(k % 2), 0.045); if (d < b.x) { b = vec2f(d, g.mat); }"
DATA "        }"
DATA "        let axle = cyl(q - vec3f(0.0, 0.0, 0.0), 0.040, 0.30); if (axle < b.x) { b = vec2f(axle, 2.0); }"
DATA "        let jewel = max(cyl(q - vec3f(0.0, -0.02, 0.0), 0.115, 0.115), 0.052 - length(q.xz)); if (jewel < b.x) { b = vec2f(jewel, 5.0); }"
DATA "    }"
DATA "    // hour ring over the big wheel"
DATA "    let r = length(p.xz);"
DATA "    var ring = plate(abs(r - 1.78) - 0.215, p.y - 0.36, 0.022); if (ring < b.x) { b = vec2f(ring, 6.0); }"
DATA "    let s = TAU / 12.0; let a = atan2(p.z, p.x); let i = floor(a / s + 0.5) * s; let q = rot(p.xz, -i);"
DATA "    let bar = plate(max(abs(q.x - 1.76) - 0.125, abs(q.y) - 0.026), p.y - 0.405, 0.020); if (bar < b.x) { b = vec2f(bar, 1.0); }"
DATA "    let s2 = TAU / 60.0; let i2 = floor(a / s2 + 0.5) * s2; let q2 = rot(p.xz, -i2);"
DATA "    let dot2 = plate(max(abs(q2.x - 1.945) - 0.026, abs(q2.y) - 0.009), p.y - 0.392, 0.006); if (dot2 < b.x) { b = vec2f(dot2, 2.0); }"
DATA "    // posts that carry the ring"
DATA "    let i3 = (floor(a / (TAU / 4.0)) + 0.5) * TAU / 4.0; let q3 = rot(p.xz, -i3);"
DATA "    let post = cyl(vec3f(q3.x - 1.78, p.y - 0.08, q3.y), 0.055, 0.29); if (post < b.x) { b = vec2f(post, 2.0); }"
DATA "    let h1 = hand(p, clock.x, 1.05, 0.105, 0.44); let h2 = hand(p, clock.y, 1.62, 0.080, 0.49); let h3 = hand(p, clock.z, 1.72, 0.020, 0.535);"
DATA "    if (min(h1, h2) < b.x) { b = vec2f(min(h1, h2), 2.0); }"
DATA "    if (h3 < b.x) { b = vec2f(h3, 3.0); }"
DATA "    let cap = cyl(p - vec3f(0.0, 0.42, 0.0), 0.085, 0.15); if (cap < b.x) { b = vec2f(cap, 1.0); }"
DATA "    return b;"
DATA "}"
DATA "fn studio(d: vec3f) -> vec3f {"
DATA "    var c = mix(vec3f(0.035, 0.030, 0.034), vec3f(0.14, 0.15, 0.19), smoothstep(-0.2, 0.9, d.y));"
DATA "    let q = d.xz / max(d.y, 0.05);"
DATA "    if (d.y > 0.05) {"
DATA "        c += vec3f(4.6, 4.1, 3.4) * smoothstep(0.35, 0.0, abs(q.x + 0.95) - 0.40) * smoothstep(0.4, 0.0, abs(q.y - 0.5) - 1.1);"
DATA "        c += vec3f(1.5, 2.1, 3.2) * smoothstep(0.35, 0.0, abs(q.x - 1.55) - 0.28) * smoothstep(0.4, 0.0, abs(q.y + 0.1) - 1.5);"
DATA "        c += vec3f(2.6, 1.8, 1.0) * smoothstep(0.5, 0.0, abs(q.y - 3.2) - 0.5) * smoothstep(1.0, 0.0, abs(q.x) - 2.4);"
DATA "    }"
DATA "    return c;"
DATA "}"
DATA "fn march(ro: vec3f, rd: vec3f, far: f32, steps: i32) -> vec2f {"
DATA "    var t = 0.0; if (rd.y < 0.0) { t = max((ro.y - 0.62) / -rd.y, 0.0); }"
DATA "    for (var k = 0; k < steps; k++) {"
DATA "        let m = world(ro + rd * t); if (m.x < 0.0006 * max(t, 0.6)) { return vec2f(t, m.y); }"
DATA "        t += m.x * 0.85; if (t > far) { break; }"
DATA "    }"
DATA "    return vec2f(-1.0);"
DATA "}"
DATA "fn normal(p: vec3f, h: f32) -> vec3f {"
DATA "    var n = vec3f(0.0);"
DATA "    for (var k = 0; k < 4; k++) {"
DATA "        let e = 0.57735 * (2.0 * vec3f(f32(((k + 3) >> 1u) & 1), f32((k >> 1u) & 1), f32(k & 1)) - 1.0);"
DATA "        n += e * world(p + e * h).x;"
DATA "    }"
DATA "    return normalize(n);"
DATA "}"
DATA "// metal: tinted mirror of the studio, brushed so that the light spreads"
DATA "fn metal(p: vec3f, n0: vec3f, rd: vec3f, kind: f32, ao: f32, sh: f32) -> vec3f {"
DATA "    var tint = vec3f(0.95, 0.66, 0.27); var rough = 0.10; var n = n0;"
DATA "    if (kind == 0.0) {"
DATA "        tint = vec3f(0.055, 0.062, 0.085); rough = 0.24;"
DATA "        // overlapping polished circles"
DATA "        let s = 0.42; let row = floor(p.z / (s * 0.8)); let u = vec2f(p.x + 0.5 * s * (row % 2.0), p.z); let c = (floor(vec2f(u.x / s, u.y / (s * 0.8))) + 0.5) * vec2f(s, s * 0.8);"
DATA "        let v = u - c; let l = length(v) + 0.001; n = normalize(n + vec3f(v.x, 0.0, v.y) / l * 0.10 * sin(l * 150.0) + vec3f(v.x, 0.0, v.y) * 0.45);"
DATA "    }"
DATA "    if (kind == 2.0) { tint = vec3f(0.74, 0.76, 0.80); }"
DATA "    if (kind == 3.0) { tint = vec3f(0.98, 0.50, 0.32); }"
DATA "    if (kind == 4.0) { tint = vec3f(0.07, 0.16, 0.62); }"
DATA "    if (kind == 5.0) { tint = vec3f(0.85, 0.02, 0.10); }"
DATA "    if (kind == 6.0) { tint = vec3f(0.035, 0.070, 0.20); rough = 0.16; }"
DATA "    if (n.y > 0.8 && kind != 0.0) { let g = noise3(vec3f(length(p.xz) * 240.0, 1.0, 3.0)) - 0.5; n = normalize(n + vec3f(g, 0.0, -g) * 0.05); }"
DATA "    let r = reflect(rd, n); var e = vec3f(0.0);"
DATA "    let s1 = normalize(cross(r, vec3f(0.3, 0.2, 0.9))); let s2 = cross(r, s1);"
DATA "    e = studio(r) * 0.4 + (studio(normalize(r + s1 * rough)) + studio(normalize(r - s1 * rough)) + studio(normalize(r + s2 * rough)) + studio(normalize(r - s2 * rough))) * 0.15;"
DATA "    let key = normalize(vec3f(-0.65, 0.9, 0.35)); let f = pow(1.0 - max(dot(n, -rd), 0.0), 5.0);"
DATA "    var c = mix(tint, vec3f(1.0), f * 0.45) * e * (0.25 + 0.75 * sh) * ao;"
DATA "    c += tint * (max(dot(n, key), 0.0) * sh * 0.85 + 0.09) * ao * vec3f(1.0, 0.93, 0.84);"
DATA "    if (kind == 5.0) { c += vec3f(1.3, 0.03, 0.12) * 0.45; }"
DATA "    return c;"
DATA "}"
DATA "fn view(uv: vec2f, time: f32, look: vec2f) -> vec3f {"
DATA "    clock = params2.xyz; now = time;"
DATA "    let a = look.x + 0.10 * sin(time * 0.07); let e = 0.83 + look.y * 0.8;"
DATA "    let aim = vec3f(0.10, 0.1, 0.12); let ro = aim + vec3f(sin(a) * cos(e), sin(e), -cos(a) * cos(e)) * 6.1;"
DATA "    let f = normalize(aim - ro); let s = normalize(cross(vec3f(0.0, 1.0, 0.0), f)); let u = cross(f, s);"
DATA "    let rd = normalize(f * 2.25 + s * uv.x + u * uv.y);"
DATA "    for (var k = 0; k < N; k++) { train[k] = gear(k, time); }"
DATA "    let key = normalize(vec3f(-0.65, 0.9, 0.35));"
DATA "    var c = vec3f(0.0); var keep = vec3f(1.0); var o = ro; var d = rd; var edge = 1.0;"
DATA "    // the second time round is one bounce, so that the metals see each other"
DATA "    for (var b = 0; b < 2; b++) {"
DATA "        let h = march(o, d, select(2.2, 16.0, b == 0), select(40, 130, b == 0));"
DATA "        if (h.x < 0.0) { break; }"
DATA "        let p = o + d * h.x; let n = normal(p, 0.0014);"
DATA "        var ao = 0.0; var sh = 1.0; var t = 0.02;"
DATA "        // shadow and dark corners in one loop: first 5 steps along the normal"
DATA "        for (var k = 0; k < 24; k++) {"
DATA "            if (k < 5) { let w = 0.045 * f32(k + 1); ao += max(w - world(p + n * w).x, 0.0) / f32(k + 1); }"
DATA "            else if (sh > 0.02 && t < 1.4) { let w = world(p + n * 0.004 + key * t).x; sh = min(sh, 9.0 * w / t); t += clamp(w, 0.02, 0.16); }"
DATA "        }"
DATA "        ao = clamp(1.0 - ao * 3.2, 0.0, 1.0); sh = clamp(sh, 0.0, 1.0);"
DATA "        let m = metal(p, n, d, h.y, ao, sh);"
DATA "        if (b == 0) { c = m; edge = exp(-pow(length(p.xz) * 0.105, 4.0)); keep = select(vec3f(0.9, 0.7, 0.4), vec3f(0.7), h.y == 0.0 || h.y == 2.0 || h.y == 6.0); }"
DATA "        else { c = mix(c, m * keep, 0.42); }"
DATA "        o = p + n * 0.006; d = reflect(d, n);"
DATA "    }"
DATA "    return c * edge * 0.62;"
DATA "}"
DATA "// one pixel: the mean of n x n rays, then film-like tones and a little grain"
DATA "fn shade(i: ShadeIn) -> vec4<f32> {"
DATA "    params2 = i.params[1];"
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
