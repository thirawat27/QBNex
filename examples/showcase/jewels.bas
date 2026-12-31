' Jewels: five cut stones on black glass. Every ray is bent, split into colours and
' reflected inside the stone up to eight times, as in a real brilliant.
' Keys: arrows = look around, Space = pause, P = fine picture, Esc = quit.
' How it works: a cube is drawn around the camera with _DRAW3D, so every pixel
' runs the WGSL shader below once with the direction of its view ray.
' Command line: "photo 12.5" shows the moment 12.5 s in fine quality.
CONST SW = 1600, SH = 900

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex jewels"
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
DATA "const STONES = 5;"
DATA "struct Cut { t: f32, n: vec3f };"
DATA "fn turn(p: vec3f, a: f32) -> vec3f { return vec3f(p.x * cos(a) + p.z * sin(a), p.y, p.z * cos(a) - p.x * sin(a)); }"
DATA "fn tilt(p: vec3f, a: f32) -> vec3f { return vec3f(p.x, p.y * cos(a) - p.z * sin(a), p.y * sin(a) + p.z * cos(a)); }"
DATA "// a round brilliant is the space inside its flat cuts: go through them all and keep"
DATA "// the last one the ray enters (x) and the first one it leaves (y)"
DATA "// each row: how many cuts in the ring, offset, slope, distance from the middle"
DATA "const CUTS = array<vec4f, 7>(vec4f(1.0, 0.0, 1.5707963, 0.345), vec4f(8.0, 0.0, 0.990, 0.655), vec4f(8.0, 0.5, 1.190, 0.535), vec4f(16.0, 0.5, 0.840, 0.755),"
DATA "    vec4f(32.0, 0.5, 0.0, 0.985), vec4f(8.0, 0.0, -0.855, 0.650), vec4f(16.0, 0.5, -0.825, 0.690));"
DATA "var<private> plane: array<vec4f, 89>;"
DATA "fn cutall() {"
DATA "    var i = 0; var table = CUTS;"
DATA "    for (var j = 0; j < 7; j++) {"
DATA "        let c = table[j];"
DATA "        for (var k = 0.0; k < c.x; k += 1.0) { let a = (k + c.y) * 6.2831853 / c.x; plane[i] = vec4f(cos(a) * cos(c.z), sin(c.z), sin(a) * cos(c.z), c.w); i++; }"
DATA "    }"
DATA "}"
DATA "fn gem(ro: vec3f, rd: vec3f, near: ptr<function, Cut>, far: ptr<function, Cut>) {"
DATA "    var a = -1e5; var b = 1e5; var ia = 0; var ib = 0;"
DATA "    for (var k = 0; k < 89; k++) {"
DATA "        let m = plane[k]; let v = dot(m.xyz, rd); let w = (m.w - dot(m.xyz, ro)) / v;"
DATA "        if (v < 0.0) { if (w > a) { a = w; ia = k; } } else if (w < b) { b = w; ib = k; }"
DATA "    }"
DATA "    *near = Cut(a, plane[ia].xyz); *far = Cut(b, plane[ib].xyz);"
DATA "}"
DATA "fn place(k: i32) -> vec4f {"
DATA "    switch (k) {"
DATA "        case 0: { return vec4f(0.0, 0.66, 0.0, 1.0); }"
DATA "        case 1: { return vec4f(-1.95, 0.46, 0.55, 0.70); }"
DATA "        case 2: { return vec4f(1.95, 0.46, 0.50, 0.70); }"
DATA "        case 3: { return vec4f(-1.10, 0.30, -1.35, 0.46); }"
DATA "        default: { return vec4f(1.20, 0.30, -1.30, 0.46); }"
DATA "    }"
DATA "}"
DATA "// what a stone swallows on the way through"
DATA "fn dye(k: i32) -> vec3f {"
DATA "    switch (k) {"
DATA "        case 0: { return vec3f(0.02, 0.012, 0.0); }"
DATA "        case 1: { return vec3f(0.10, 2.3, 1.75); }"
DATA "        case 2: { return vec3f(2.2, 0.85, 0.05); }"
DATA "        case 3: { return vec3f(1.9, 0.10, 1.15); }"
DATA "        default: { return vec3f(0.03, 0.42, 2.4); }"
DATA "    }"
DATA "}"
DATA "fn into(p: vec3f, k: i32, time: f32) -> vec3f { return tilt(turn(p, time * 0.22 + f32(k) * 1.3), 0.30 - 0.05 * f32(k)); }"
DATA "fn outof(p: vec3f, k: i32, time: f32) -> vec3f { return turn(tilt(p, -0.30 + 0.05 * f32(k)), -time * 0.22 - f32(k) * 1.3); }"
DATA "// the studio: soft boxes, strips and many small lamps against black"
DATA "fn studio(d: vec3f) -> vec3f {"
DATA "    var c = vec3f(0.012, 0.015, 0.026) + vec3f(0.035, 0.045, 0.08) * smoothstep(-0.1, 0.7, d.y);"
DATA "    let a = atan2(d.x, d.z);"
DATA "    c += vec3f(5.2, 5.0, 4.7) * smoothstep(0.03, 0.0, abs(d.y - 0.62) - 0.13) * smoothstep(0.05, 0.0, abs(a + 0.75) - 0.42);"
DATA "    c += vec3f(3.2, 3.8, 5.0) * smoothstep(0.03, 0.0, abs(d.y - 0.42) - 0.28) * smoothstep(0.03, 0.0, abs(a - 1.25) - 0.13);"
DATA "    c += vec3f(4.6, 3.3, 2.3) * smoothstep(0.03, 0.0, abs(d.y - 0.36) - 0.22) * smoothstep(0.03, 0.0, abs(a + 2.35) - 0.12);"
DATA "    c += vec3f(3.4, 3.4, 3.6) * smoothstep(0.02, 0.0, abs(d.y - 0.93) - 0.035);"
DATA "    let q = vec2f(a * 5.0, d.y * 9.0); let f = fract(q) - 0.5; let h = hash(floor(q) + 3.0);"
DATA "    if (d.y > 0.0) { c += step(0.68, h) * smoothstep(0.17, 0.10, length(f)) * mix(vec3f(7.0, 5.6, 4.0), vec3f(4.5, 6.0, 8.0), hash(floor(q) + 8.0)); }"
DATA "    return c;"
DATA "}"
DATA "fn ground(p: vec3f, rd: vec3f) -> vec3f {"
DATA "    let r = length(p.xz);"
DATA "    // coloured light the stones throw on the glass"
DATA "    var c = vec3f(0.006, 0.007, 0.012) + vec3f(0.020, 0.024, 0.045) * exp(-r * 0.35);"
DATA "    for (var k = 0; k < STONES; k++) {"
DATA "        let g = place(k); let v = p.xz - g.xz; let l = length(v) / g.w; let a = atan2(v.y, v.x);"
DATA "        let tone = exp(-dye(k) * 1.2);"
DATA "        let rays = pow(noise3(vec3f(cos(a) * 5.0, sin(a) * 5.0, l * 0.6 + f32(k) * 3.0)), 3.0) + 0.7 * pow(noise3(vec3f(cos(a) * 17.0, sin(a) * 17.0, l * 1.1 + f32(k))), 5.0);"
DATA "        c += tone * rays * exp(-pow(l - 0.8, 2.0) * 1.1) * 0.42;"
DATA "    }"
DATA "    return c;"
DATA "}"
DATA "struct Seen { t: f32, n: vec3f, k: i32 };"
DATA "fn first(ro: vec3f, rd: vec3f, time: f32) -> Seen {"
DATA "    var s = Seen(1e5, vec3f(0.0, 1.0, 0.0), -1);"
DATA "    for (var k = 0; k < STONES; k++) {"
DATA "        let g = place(k); let o = ro - g.xyz; let b = dot(o, rd);"
DATA "        if (b * b - dot(o, o) + g.w * g.w * 1.1 < 0.0) { continue; }"
DATA "        var near: Cut; var far: Cut;"
DATA "        gem(into(o / g.w, k, time), into(rd, k, time), &near, &far);"
DATA "        if (near.t > 0.0005 && near.t < far.t && near.t * g.w < s.t) { s = Seen(near.t * g.w, outof(near.n, k, time), k); }"
DATA "    }"
DATA "    return s;"
DATA "}"
DATA "fn outside(ro: vec3f, rd: vec3f, time: f32) -> vec3f {"
DATA "    if (rd.y > -0.001) { return studio(rd); }"
DATA "    let t = ro.y / -rd.y; let p = ro + rd * t;"
DATA "    let fres = 0.05 + 0.95 * pow(1.0 - max(-rd.y, 0.0), 5.0);"
DATA "    return ground(p, rd) + studio(vec3f(rd.x, -rd.y, rd.z)) * fres * 0.30;"
DATA "}"
DATA "fn fresnel(cosi: f32, eta: f32) -> f32 { let r0 = pow((1.0 - eta) / (1.0 + eta), 2.0); return r0 + (1.0 - r0) * pow(1.0 - clamp(cosi, 0.0, 1.0), 5.0); }"
DATA "// follow a ray inside stone k; five wavelengths, each bent a little differently"
DATA "fn inside(p: vec3f, rd: vec3f, n: vec3f, k: i32, time: f32, colours: i32) -> vec3f {"
DATA "    let g = place(k); let lp = into((p - g.xyz) / g.w, k, time); let ld = into(rd, k, time); let ln = into(n, k, time);"
DATA "    var sum = vec3f(0.0); var total = vec3f(0.0);"
DATA "    for (var j = 0; j < colours; j++) {"
DATA "        let x = (f32(j) + 0.5) / f32(colours);"
DATA "        let band = max(vec3f(0.0), 1.0 - abs(vec3f(x) - vec3f(0.12, 0.5, 0.88)) * vec3f(2.6)) + 0.02;"
DATA "        let ior = 2.32 + 0.20 * x;"
DATA "        var o = lp - ln * 0.0005; var d = refract(ld, ln, 1.0 / ior); var way = 0.0; var keep = 1.0; var c = vec3f(0.0);"
DATA "        for (var b = 0; b < 8; b++) {"
DATA "            var near: Cut; var far: Cut; gem(o, d, &near, &far);"
DATA "            way += far.t; o += d * far.t * 0.9998;"
DATA "            let e = refract(d, -far.n, ior);"
DATA "            let tint = exp(-dye(k) * way);"
DATA "            if (dot(e, e) > 0.01) {"
DATA "                let fr = fresnel(dot(e, far.n), ior);"
DATA "                let w = outof(e, k, time);"
DATA "                c += keep * (1.0 - fr) * tint * outside(p, w, time);"
DATA "                keep *= fr;"
DATA "            }"
DATA "            d = reflect(d, -far.n);"
DATA "            if (keep < 0.03) { break; }"
DATA "        }"
DATA "        sum += c * band; total += band;"
DATA "    }"
DATA "    return sum / total;"
DATA "}"
DATA "fn stone(ro: vec3f, rd: vec3f, s: Seen, time: f32, colours: i32) -> vec3f {"
DATA "    let p = ro + rd * s.t; let fr = fresnel(-dot(rd, s.n), 2.42);"
DATA "    return inside(p, rd, s.n, s.k, time, colours) * (1.0 - fr) * 1.25 + outside(p, reflect(rd, s.n), time) * fr * 1.3;"
DATA "}"
DATA "fn view(uv: vec2f, time: f32, look: vec2f) -> vec3f {"
DATA "    let a = 0.12 * sin(time * 0.13) + look.x + 3.14159; let e = 0.36 + look.y * 0.8;"
DATA "    let aim = vec3f(0.0, 0.42, 0.0); let ro = aim + vec3f(sin(a) * cos(e), sin(e), cos(a) * cos(e)) * 5.3;"
DATA "    let f = normalize(aim - ro); let s = normalize(cross(f, vec3f(0.0, 1.0, 0.0))); let u = cross(s, f);"
DATA "    let rd = normalize(f * 2.45 + s * uv.x + u * uv.y);"
DATA "    cutall();"
DATA "    var o = ro; var d = rd; var c = vec3f(0.0); var keep = 1.0; var mist = 0.0;"
DATA "    // the second time round is what the black glass mirrors"
DATA "    for (var k = 0; k < 2; k++) {"
DATA "        let h = first(o, d, time);"
DATA "        if (h.k >= 0) { c += stone(o, d, h, time, select(3, 6, k == 0)) * keep; break; }"
DATA "        if (d.y > -0.001) { c += studio(d) * keep * select(0.10, 0.25, k == 0); break; }"
DATA "        let p = o + d * (o.y / -d.y); c += ground(p, d);"
DATA "        keep = 0.10 + 0.90 * pow(1.0 - max(-d.y, 0.0), 4.0); mist = 1.0 - exp(-pow(length(p.xz) * 0.12, 2.0));"
DATA "        o = p; d.y = -d.y;"
DATA "    }"
DATA "    return mix(c, vec3f(0.006, 0.008, 0.016), mist);"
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
