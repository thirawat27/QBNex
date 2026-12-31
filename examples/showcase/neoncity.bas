' Neon city: a wet street at night, flying cars, signs and rain. Every tower and
' every window comes from a few lines of arithmetic; the road mirrors them all.
' Keys: arrows = look around, Space = pause, P = fine picture, Esc = quit.
' How it works: a cube is drawn around the camera with _DRAW3D, so every pixel
' runs the WGSL shader below once with the direction of its view ray.
' Command line: "photo 12.5" shows the moment 12.5 s in fine quality.
CONST SW = 1600, SH = 900

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex neoncity"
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
DATA "const PAL = array<vec3f, 6>(vec3f(1.0, 0.08, 0.42), vec3f(0.05, 0.75, 1.0), vec3f(1.0, 0.42, 0.06), vec3f(0.55, 0.15, 1.0), vec3f(0.10, 1.0, 0.62), vec3f(1.0, 0.75, 0.25));"
DATA "struct Hit { t: f32, n: vec3f, cell: vec2f, size: vec3f, p: vec3f };"
DATA "// one tower for each square of the ground; the squares nearest x = 0 are the street"
DATA "fn tower(c: vec2f) -> vec3f {"
DATA "    let h = hash(c + 11.0); let far = abs(c.x + 0.5);"
DATA "    let tall = 5.0 + 11.0 * h * h + 5.0 * smoothstep(1.0, 5.0, far) + 14.0 * step(0.90, hash(c + 47.0));"
DATA "    return vec3f(1.62 + 0.28 * hash(c + 3.0), tall, 1.62 + 0.30 * hash(c + 5.0));"
DATA "}"
DATA "fn boxhit(ro: vec3f, rd: vec3f, c: vec3f, b: vec3f) -> vec4f {"
DATA "    let m = 1.0 / rd; let n = m * (ro - c); let k = abs(m) * b; let t1 = -n - k; let t2 = -n + k;"
DATA "    let a = max(max(t1.x, t1.y), t1.z); let z = min(min(t2.x, t2.y), t2.z);"
DATA "    if (a > z || z < 0.0 || a < 0.0) { return vec4f(-1.0); }"
DATA "    return vec4f(a, -sign(rd) * step(t1.yzx, t1.xyz) * step(t1.zxy, t1.xyz));"
DATA "}"
DATA "const CELL = 4.4;"
DATA "fn trace(ro: vec3f, rd: vec3f) -> Hit {"
DATA "    var best = Hit(1e6, vec3f(0.0), vec2f(0.0), vec3f(0.0), vec3f(0.0));"
DATA "    // walk over the squares the ray passes"
DATA "    var c = floor(ro.xz / CELL); let st = sign(rd.xz); let inv = 1.0 / max(abs(rd.xz), vec2f(1e-5));"
DATA "    var side = (st * (c - ro.xz / CELL) + st * 0.5 + 0.5) * inv; "
DATA "    for (var k = 0; k < 64; k++) {"
DATA "        if (c.x != 0.0 && c.x != -1.0) {"
DATA "            let s = tower(c); let m = vec3f((c.x + 0.5) * CELL, s.y * 0.5, (c.y + 0.5) * CELL);"
DATA "            let h = boxhit(ro, rd, m, vec3f(s.x, s.y * 0.5, s.z));"
DATA "            if (h.x > 0.0 && h.x < best.t) { best = Hit(h.x, h.yzw, c, s, ro + rd * h.x - vec3f(m.x, 0.0, m.z)); }"
DATA "            // a set-back top"
DATA "            let h2 = boxhit(ro, rd, vec3f(m.x, s.y * 0.575, m.z), vec3f(s.x * 0.62, s.y * 0.575, s.z * 0.62));"
DATA "            if (h2.x > 0.0 && h2.x < best.t) { best = Hit(h2.x, h2.yzw, c + 0.25, s, ro + rd * h2.x - vec3f(m.x, 0.0, m.z)); }"
DATA "        }"
DATA "        if (min(side.x, side.y) * CELL > best.t) { break; }"
DATA "        if (side.x < side.y) { side.x += inv.x; c.x += st.x; } else { side.y += inv.y; c.y += st.y; }"
DATA "        if (min(side.x, side.y) * CELL > 190.0) { break; }"
DATA "    }"
DATA "    return best;"
DATA "}"
DATA "fn wall(h: Hit, dist: f32, time: f32) -> vec3f {"
DATA "    let id = hash(h.cell + 71.0); let own = PAL[i32(id * 5.99)];"
DATA "    if (h.n.y > 0.5) { return vec3f(0.004); }"
DATA "    let along = select(h.p.x, h.p.z, abs(h.n.x) > 0.5); let face = h.cell * 3.0 + h.n.xz * 5.0;"
DATA "    let q = vec2f(along * 5.2, h.p.y * 3.4); let w = floor(q); let f = fract(q);"
DATA "    let r = hash(w + face * 7.0); let r2 = hash(w * 1.7 + face + 19.0);"
DATA "    let blur = clamp(dist * 0.012, 0.02, 0.35);"
DATA "    let pane = smoothstep(0.10 - blur, 0.10 + blur, f.x) * smoothstep(0.90 + blur, 0.90 - blur, f.x) * smoothstep(0.22 - blur, 0.22 + blur, f.y) * smoothstep(0.86 + blur, 0.86 - blur, f.y);"
DATA "    let floorlit = step(0.80, hash(vec2f(w.y, face.x * 3.1 + face.y)));"
DATA "    let on = step(0.66 - 0.45 * floorlit, r);"
DATA "    let warm = mix(vec3f(1.0, 0.62, 0.28), mix(vec3f(0.45, 0.75, 1.0), own, 0.4), step(0.62, r2));"
DATA "    var c = vec3f(0.010, 0.011, 0.020) + pane * vec3f(0.006, 0.010, 0.018) + pane * on * warm * (0.10 + 1.0 * r2 * r2);"
DATA "    // light strips on the edges of some towers"
DATA "    let half = select(h.size.x, h.size.z, abs(h.n.x) > 0.5);"
DATA "    if (id > 0.45) { c += own * (exp(-abs(half - abs(along)) * 34.0) * 1.6 + exp(-abs(h.p.y - h.size.y) * 22.0) * 2.4); }"
DATA "    // shop fronts: a sign over a window with shelves, blinds and people"
DATA "    if (h.p.y < 1.5) {"
DATA "        let shop = floor(along * 0.62 + 0.5); let s = hash(vec2f(shop, face.x + face.y * 3.0)); let tone = PAL[i32(s * 5.99)]; let lamp = mix(tone, vec3f(1.0, 0.72, 0.42), 0.55);"
DATA "        let u = vec2f(fract(along * 0.62 + 0.5) - 0.5, h.p.y / 1.5); let open = step(0.28, s);"
DATA "        let glass = step(abs(u.x), 0.44) * step(0.10, u.y) * step(u.y, 0.66) * step(0.035, abs(fract(u.x * 4.0) - 0.5) * 0.25 + 0.01);"
DATA "        let man = min(length((vec2f(u.x - 0.6 * (s - 0.5), u.y - 0.44)) * vec2f(2.4, 1.0)) - 0.055, length((vec2f(u.x - 0.6 * (s - 0.5), u.y - 0.20)) * vec2f(1.7, 0.62)) - 0.10);"
DATA "        let shelf = 0.55 + 0.45 * hash(floor(vec2f(u.x * 26.0, u.y * 13.0)) + s * 90.0);"
DATA "        c = vec3f(0.010, 0.010, 0.016) + glass * lamp * open * (0.10 + 0.62 * shelf * smoothstep(0.0, 0.7, u.y)) * smoothstep(-0.01, 0.02, man);"
DATA "        let t = u.x * 15.0; let glyph = step(0.42, hash(floor(vec2f(t * 3.0, u.y * 34.0)) + s * 77.0)) * step(0.14, fract(t)) ;"
DATA "        c += tone * glyph * step(abs(u.x), 0.34) * step(0.76, u.y) * step(u.y, 0.90) * 2.6;"
DATA "        c += tone * exp(-abs(u.y - 0.71) * 70.0) * step(abs(u.x), 0.46) * 1.8 + tone * exp(-abs(u.y - 0.95) * 90.0) * step(abs(u.x), 0.46) * 0.9;"
DATA "    }"
DATA "    // big screens on the street side: bars of light that change all the time"
DATA "    if (abs(h.n.x) > 0.5 && hash(h.cell + 5.5) > 0.52 && h.p.y > 2.2 && h.p.y < 5.3 && abs(along) < 1.25) {"
DATA "        let u = vec2f(along / 1.25, (h.p.y - 3.75) / 1.55); let tone2 = PAL[i32(hash(h.cell + 8.8) * 5.99)];"
DATA "        let kind = hash(h.cell + 2.2); var v = 0.0;"
DATA "        if (kind < 0.35) { let l = length(u * vec2f(0.8, 1.0)); v = smoothstep(0.08, 0.0, abs(l - 0.62)) + smoothstep(0.42, 0.34, l) * (0.45 + 0.55 * sin(u.y * 26.0 - time * 3.0)); }"
DATA "        else if (kind < 0.7) { let g = floor(vec2f(u.x * 7.0, u.y * 9.0)); v = step(0.46, hash(g + floor(time * 0.7) * 3.0 + face)) * step(abs(fract(u.x * 7.0) - 0.5), 0.38) * step(abs(fract(u.y * 9.0) - 0.5), 0.38); }"
DATA "        else { v = step(u.y * 0.5 + 0.5, 0.25 + 0.65 * noise3(vec3f(floor(u.x * 8.0) * 1.7, time * 1.2, id * 40.0))) * step(abs(fract(u.x * 8.0) - 0.5), 0.36); }"
DATA "        let rim = smoothstep(0.94, 0.97, max(abs(u.x), abs(u.y)));"
DATA "        c = tone2 * (0.10 + 1.9 * v) + own * rim * 2.6;"
DATA "    }"
DATA "    return c;"
DATA "}"
DATA "// signs that stick out over the pavement, and flying cars: glow added along the ray"
DATA "fn segdist(ro: vec3f, rd: vec3f, a: vec3f, b: vec3f) -> vec2f {"
DATA "    let u = b - a; let w = ro - a; let uu = dot(u, u); let ud = dot(u, rd); let uw = dot(u, w); let dw = dot(rd, w);"
DATA "    let s = clamp((uw - ud * dw) / max(uu - ud * ud, 1e-4), 0.0, 1.0); let t = max(s * ud - dw, 0.0);"
DATA "    return vec2f(length(ro + rd * t - a - u * s), t);"
DATA "}"
DATA "fn glows(ro: vec3f, rd: vec3f, limit: f32, time: f32) -> vec3f {"
DATA "    var c = vec3f(0.0);"
DATA "    for (var k = 0; k < 13; k++) {"
DATA "        let i = f32(k) + floor(ro.z / CELL);"
DATA "        for (var s = 0; s < 2; s++) {"
DATA "            let sd = f32(s) * 2.0 - 1.0; let h = hash(vec2f(i, sd * 3.0 + 9.0));"
DATA "            if (h < 0.30) { continue; }"
DATA "            let x = sd * (3.75 + 0.35 * h); let z = (i + 0.15 + 0.2 * h) * CELL; let y = 2.0 + 3.6 * hash(vec2f(i, sd + 21.0)); let tone = PAL[i32(hash(vec2f(i, sd + 33.0)) * 5.99)];"
DATA "            let q = segdist(ro, rd, vec3f(x, y, z), vec3f(x, y + 1.3 + 1.9 * h, z));"
DATA "            let q2 = segdist(ro, rd, vec3f(x + sd * 0.42, y, z), vec3f(x + sd * 0.42, y + 1.3 + 1.9 * h, z));"
DATA "            if (q.y < limit) { c += tone * (0.0011 / (q.x * q.x + 0.0004) + 0.012 / (q.x + 0.05)) * exp(-q.y * 0.022); }"
DATA "            if (q2.y < limit) { c += tone * 0.0007 / (q2.x * q2.x + 0.0004) * exp(-q2.y * 0.022); }"
DATA "        }"
DATA "    }"
DATA "    for (var k = 0; k < 14; k++) {"
DATA "        let i = f32(k); let lane = f32(k % 4); let way = select(-1.0, 1.0, k % 2 == 0);"
DATA "        let y = 4.6 + 1.5 * lane; let x = (lane - 1.5) * 0.85; let v = (3.5 + 2.0 * hash(vec2f(i, 2.0))) * way;"
DATA "        let z = ro.z + 3.0 + (fract((i * 7.3 + time * v) / 78.0) * 78.0);"
DATA "        let tone = select(vec3f(1.0, 0.10, 0.06), vec3f(0.85, 0.93, 1.0), way < 0.0);"
DATA "        for (var s = 0; s < 2; s++) {"
DATA "            let q = segdist(ro, rd, vec3f(x + (f32(s) - 0.5) * 0.42, y, z), vec3f(x + (f32(s) - 0.5) * 0.42, y, z + way * -1.6));"
DATA "            if (q.y < limit) { c += tone * (0.0010 / (q.x * q.x + 0.0006) + 0.004 / (q.x + 0.03)) * exp(-q.y * 0.012); }"
DATA "        }"
DATA "    }"
DATA "    return c;"
DATA "}"
DATA "fn air(rd: vec3f) -> vec3f { return mix(vec3f(0.30, 0.065, 0.22), vec3f(0.018, 0.030, 0.085), smoothstep(-0.05, 0.55, rd.y)); }"
DATA "fn scene(ro: vec3f, rd: vec3f, limit: f32, time: f32) -> vec3f {"
DATA "    let h = trace(ro, rd);"
DATA "    var c = air(rd) * 0.8; var d = 190.0;"
DATA "    if (h.t < 1e5) { d = h.t; c = mix(wall(h, d, time), air(rd), 1.0 - exp(-pow(d * 0.0155, 1.6))); }"
DATA "    return c + glows(ro, rd, min(d, limit), time);"
DATA "}"
DATA "fn view(uv: vec2f, time: f32, look: vec2f) -> vec3f {"
DATA "    let ro = vec3f(0.55 * sin(time * 0.11), 1.05, time * 1.5);"
DATA "    let e = 0.17 + look.y; let a = look.x + 0.04 * sin(time * 0.17);"
DATA "    let b = normalize(vec3f(uv, 1.35));"
DATA "    let g = vec3f(b.x, b.y * cos(e) + b.z * sin(e), b.z * cos(e) - b.y * sin(e));"
DATA "    let rd = vec3f(g.x * cos(a) + g.z * sin(a), g.y, g.z * cos(a) - g.x * sin(a));"
DATA "    var c = vec3f(0.0);"
DATA "    let ground = select(1e6, ro.y / -rd.y, rd.y < 0.0); let h = trace(ro, rd);"
DATA "    if (ground < h.t && ground < 170.0) {"
DATA "        let p = ro + rd * ground;"
DATA "        // puddles are smooth, the asphalt between them is rough"
DATA "        let wet = smoothstep(0.42, 0.60, noise3(vec3f(p.xz * 0.75, 1.0)) * 0.7 + noise3(vec3f(p.xz * 2.7, 4.0)) * 0.3);"
DATA "        var n = (vec2f(noise3(vec3f(p.xz * 34.0, 1.0)), noise3(vec3f(p.xz * 34.0, 8.0))) - 0.5) * mix(0.11, 0.008, wet);"
DATA "        // rings where the drops fall"
DATA "        for (var k = 0; k < 3; k++) {"
DATA "            let q = p.xz * 2.6 + f32(k) * 3.7; let i = floor(q); let r = hash(i + f32(k) * 9.0); let w = fract(q) - 0.5 - 0.35 * (vec2f(r, hash(i + 3.0)) - 0.5);"
DATA "            let age = fract(time * 1.1 + r * 7.0); let l = length(w); n += w / (l + 0.01) * sin((l - age * 0.42) * 70.0) * exp(-abs(l - age * 0.42) * 38.0) * (1.0 - age) * 0.085;"
DATA "        }"
DATA "        let r = normalize(reflect(rd, normalize(vec3f(n.x, 1.0, n.y))));"
DATA "        let m = scene(p + vec3f(0.0, 0.01, 0.0), vec3f(r.x, abs(r.y), r.z), 1e5, time);"
DATA "        let fres = 0.16 + 0.84 * pow(1.0 - max(-rd.y, 0.0), 4.0);"
DATA "        c = vec3f(0.008, 0.008, 0.014) + m * mix(0.50, 1.0, wet) * fres;"
DATA "        // lane marks and kerbs"
DATA "        let mark = smoothstep(0.07, 0.05, abs(p.x)) * step(0.5, fract(p.z * 0.28)); c += mark * vec3f(0.30, 0.26, 0.22) * 0.5;"
DATA "        c += (PAL[1] * smoothstep(0.05, 0.02, abs(p.x + 3.05)) + PAL[0] * smoothstep(0.05, 0.02, abs(p.x - 3.05))) * 1.1;"
DATA "        c = mix(c, air(rd), 1.0 - exp(-pow(ground * 0.0155, 1.6)));"
DATA "        c += glows(ro, rd, ground, time);"
DATA "    } else { c = scene(ro, rd, 1e5, time); }"
DATA "    // rain in four layers"
DATA "    for (var k = 1; k < 5; k++) {"
DATA "        let s = 5.0 + 6.0 * f32(k); let q = vec2f((uv.x + uv.y * 0.07) * s * 3.4, uv.y * s * 0.16 + time * (3.2 - 0.3 * f32(k)) + hash(vec2f(floor((uv.x + uv.y * 0.07) * s * 3.4), f32(k))) * 9.0);"
DATA "        let r = hash(floor(q) + f32(k) * 5.0); let f = fract(q);"
DATA "        c += vec3f(0.42, 0.40, 0.62) * step(0.80, r) * smoothstep(0.10, 0.0, abs(f.x - 0.5)) * smoothstep(0.0, 0.25, f.y) * smoothstep(0.42, 0.25, f.y) * 0.16;"
DATA "    }"
DATA "    return c * 1.15;"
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
