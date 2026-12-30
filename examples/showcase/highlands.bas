' Highlands: a flight over mountains, a lake and drifting clouds. There is no
' model and no picture file: a WGSL shader (_SHADER) makes the land out of
' noise and marches a ray through it for every pixel, while the BASIC program
' flies the camera and moves the sun.
' How it works: a cube is drawn around the camera with _DRAW3D, so every pixel
' runs the shader once with the direction of its view ray.
' Keys: Left/Right = turn, Up/Down = height, T = time of day, Space = pause,
' A = automatic flight, Esc = quit.
CONST PI = 3.14159265
CONST SW = 960, SH = 540

SCREEN _NEWIMAGE(SW, SH, 32)
_TITLE "QBNex highlands"
IF _GPU3D = 0 THEN
    COLOR _RGB32(255, 200, 140)
    _PRINTSTRING (SW \ 2 - 160, SH \ 2), "No GPU adapter: the landscape needs one."
    SLEEP
    SYSTEM
END IF

RESTORE land
DO
    READ l$
    IF l$ = "~" THEN EXIT DO
    src$ = src$ + l$ + CHR$(10)
LOOP
land& = _SHADER(src$)
IF land& = -1 THEN
    PRINT "shader error: "; _SHADERERROR$
    SLEEP
    SYSTEM
END IF
dome& = _MESHCUBE(1)
_MESHSHADER dome&, land&
_CAMERARANGE 0.1, 100

x = 0: z = 0: heading = 0.35: high = 2.6: day = 0.16: auto% = -1: paused% = 0
DO
    _LIMIT 60
    k$ = UCASE$(INKEY$)
    IF k$ = " " THEN paused% = NOT paused%
    IF k$ = "A" THEN auto% = NOT auto%
    IF k$ = "T" THEN day = day + 0.08
    IF _KEYDOWN(19200) THEN turn = turn - 0.0012: auto% = 0
    IF _KEYDOWN(19712) THEN turn = turn + 0.0012: auto% = 0
    IF _KEYDOWN(18432) THEN high = high + 0.02
    IF _KEYDOWN(20480) AND high > 1.6 THEN high = high - 0.02
    IF paused% = 0 THEN
        time = time + 1 / 60
        turn = turn * 0.94
        heading = heading + turn
        IF auto% THEN heading = 0.35 + 0.5 * SIN(time * 0.11): day = 0.16 + 0.1 * SIN(time * 0.07)
        x = x + SIN(heading) * 0.028: z = z + COS(heading) * 0.028
    END IF
    bank = turn * 6
    IF auto% THEN bank = 0.09 * COS(time * 0.11)

    ' the sun runs from one horizon to the other while "day" goes from 0 to 1
    a = (day - INT(day)) * PI
    _CAMERA (0, 0, 0) TO (0, 0, 1), 60
    _SHADERPARAM land&, 0, x: _SHADERPARAM land&, 1, high + 0.25 * SIN(time * 0.23): _SHADERPARAM land&, 2, z
    _SHADERPARAM land&, 3, time
    _SHADERPARAM land&, 4, heading: _SHADERPARAM land&, 5, -0.13: _SHADERPARAM land&, 6, bank
    _SHADERPARAM land&, 8, COS(a) * 0.55: _SHADERPARAM land&, 9, SIN(a): _SHADERPARAM land&, 10, COS(a)
    _CLEAR3D 0
    _DRAW3D dome&, 0, 0, 0, 0, 0, 0, 20, 20, 20
    _DISPLAY
LOOP UNTIL k$ = CHR$(27)
SYSTEM

' ---- the land (WGSL) -----------------------------------------------------------
' params: 0-2 eye, 3 time, 4 heading, 5 pitch, 6 bank, 8-10 towards the sun
land:
DATA "const WATER = 0.62;"
DATA "const FARAWAY = 60.0;"
DATA ""
DATA "fn hash(p: vec2f) -> f32 {"
DATA "    let q = fract(p * vec2f(0.1031, 0.1030) + 0.37);"
DATA "    let r = q + dot(q, q.yx + 33.33);"
DATA "    return fract((r.x + r.y) * r.x * 7.13);"
DATA "}"
DATA "// smooth noise with its slope: x = value, yz = slope"
DATA "fn noise(p: vec2f) -> vec3f {"
DATA "    let i = floor(p); let f = p - i;"
DATA "    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);"
DATA "    let du = 30.0 * f * f * (f * (f - 2.0) + 1.0);"
DATA "    let a = hash(i); let b = hash(i + vec2f(1.0, 0.0));"
DATA "    let c = hash(i + vec2f(0.0, 1.0)); let d = hash(i + vec2f(1.0, 1.0));"
DATA "    let k = a - b - c + d;"
DATA "    return vec3f(a + (b - a) * u.x + (c - a) * u.y + k * u.x * u.y,"
DATA "                 du * (vec2f(b - a, c - a) + k * u.yx));"
DATA "}"
DATA "// mountains: octaves of noise, weaker where the ground is already steep"
DATA "fn height(p: vec2f, octaves: i32) -> f32 {"
DATA "    var q = p * 0.42; var h = 0.0; var amp = 1.0; var slope = vec2f(0.0);"
DATA "    for (var i = 0; i < octaves; i++) {"
DATA "        let n = noise(q);"
DATA "        slope += n.yz;"
DATA "        h += amp * n.x / (1.0 + dot(slope, slope));"
DATA "        amp *= 0.5;"
DATA "        q = vec2f(1.6 * q.x - 1.2 * q.y, 1.2 * q.x + 1.6 * q.y);"
DATA "    }"
DATA "    let wide = noise(p * 0.11 + 4.7).x;"
DATA "    return h * (0.55 + 1.75 * wide * wide) + wide * 0.5 - 0.1;"
DATA "}"
DATA "fn normal(p: vec2f, t: f32) -> vec3f {"
DATA "    let e = max(0.0012 * t, 0.002);"
DATA "    return normalize(vec3f(height(p - vec2f(e, 0.0), 10) - height(p + vec2f(e, 0.0), 10), 2.0 * e,"
DATA "                           height(p - vec2f(0.0, e), 10) - height(p + vec2f(0.0, e), 10)));"
DATA "}"
DATA "// distance along the ray to the land, or -1"
DATA "fn march(ro: vec3f, rd: vec3f, start: f32) -> f32 {"
DATA "    var t = start; var before = start;"
DATA "    for (var i = 0; i < 150; i++) {"
DATA "        let p = ro + rd * t;"
DATA "        if (p.y > 3.4 && rd.y > 0.0) { return -1.0; }"
DATA "        let d = p.y - height(p.xz, 6);"
DATA "        if (d < 0.0015 * t) {"
DATA "            var a = before; var b = t;"
DATA "            for (var j = 0; j < 5; j++) {"
DATA "                let m = 0.5 * (a + b); let q = ro + rd * m;"
DATA "                if (q.y - height(q.xz, 7) < 0.0015 * m) { b = m; } else { a = m; }"
DATA "            }"
DATA "            return b;"
DATA "        }"
DATA "        before = t;"
DATA "        t += max(d * 0.42, 0.004 * t);"
DATA "        if (t > FARAWAY) { return -1.0; }"
DATA "    }"
DATA "    return t;"
DATA "}"
DATA "fn shadow(ro: vec3f, rd: vec3f) -> f32 {"
DATA "    var k = 1.0; var t = 0.05;"
DATA "    for (var i = 0; i < 28; i++) {"
DATA "        let p = ro + rd * t;"
DATA "        let d = p.y - height(p.xz, 5);"
DATA "        k = min(k, 14.0 * d / t);"
DATA "        if (k < 0.01 || p.y > 3.4) { break; }"
DATA "        t += clamp(d, 0.04, 0.5);"
DATA "    }"
DATA "    return clamp(k, 0.0, 1.0);"
DATA "}"
DATA "fn sky(rd: vec3f, sun: vec3f, time: f32, ro: vec3f) -> vec3f {"
DATA "    let up = max(rd.y, 0.0);"
DATA "    let low = clamp(1.0 - sun.y * 1.7, 0.0, 1.0);"
DATA "    let s = max(dot(rd, sun), 0.0);"
DATA "    var c = mix(vec3f(0.62, 0.74, 0.88), vec3f(0.12, 0.29, 0.58), pow(up, 0.45));"
DATA "    c = mix(c, mix(vec3f(1.0, 0.58, 0.30), vec3f(0.17, 0.22, 0.45), pow(up, 0.38)), low * 0.9);"
DATA "    c += vec3f(1.0, 0.62, 0.32) * (0.32 * pow(s, 7.0) + 0.45 * pow(s, 60.0)) * (0.35 + low);"
DATA "    c += vec3f(1.0, 0.85, 0.65) * 6.0 * smoothstep(0.99955, 0.9998, s);"
DATA "    if (rd.y > 0.015) {"
DATA "        let q = (ro.xz + rd.xz * (7.0 - ro.y) / rd.y) * 0.16 + vec2f(time * 0.012, 0.0);"
DATA "        var n = 0.0; var a = 0.5; var w = q;"
DATA "        for (var i = 0; i < 5; i++) { n += a * noise(w).x; w = w * 2.03 + 11.3; a *= 0.5; }"
DATA "        let k = smoothstep(0.46, 0.78, n) * smoothstep(0.015, 0.2, rd.y);"
DATA "        let lit = mix(vec3f(0.95, 0.96, 1.0), vec3f(1.0, 0.70, 0.50), low) * (0.75 + 0.55 * pow(s, 4.0));"
DATA "        c = mix(c, lit, k * 0.8);"
DATA "    }"
DATA "    return c;"
DATA "}"
DATA "fn ground(p: vec3f, t: f32, rd: vec3f, sun: vec3f) -> vec3f {"
DATA "    let n = normal(p.xz, t);"
DATA "    let low = clamp(1.0 - sun.y * 1.7, 0.0, 1.0);"
DATA "    let patches = noise(p.xz * 9.0).x; let fine = noise(p.xz * 60.0).x;"
DATA "    var c = mix(vec3f(0.17, 0.14, 0.12), vec3f(0.30, 0.25, 0.21), patches * 0.6 + fine * 0.4);"
DATA "    let grass = smoothstep(0.62, 0.84, n.y + 0.10 * (patches - 0.5)) * smoothstep(1.75, 1.15, p.y + 0.3 * patches);"
DATA "    c = mix(c, mix(vec3f(0.10, 0.17, 0.045), vec3f(0.22, 0.23, 0.07), patches) * (0.75 + 0.5 * fine), grass);"
DATA "    let snow = smoothstep(1.35, 1.75, p.y + 0.35 * patches) * smoothstep(0.42, 0.68, n.y);"
DATA "    c = mix(c, vec3f(0.78, 0.82, 0.90), snow);"
DATA "    c = mix(vec3f(0.34, 0.29, 0.20), c, smoothstep(0.0, 0.05, p.y - WATER));"
DATA "    let sh = shadow(p + n * 0.01, sun);"
DATA "    let dif = max(dot(n, sun), 0.0) * sh;"
DATA "    let warm = mix(vec3f(1.0, 0.94, 0.84), vec3f(1.0, 0.60, 0.33), low) * 3.1;"
DATA "    let cool = mix(vec3f(0.42, 0.55, 0.75), vec3f(0.36, 0.38, 0.58), low);"
DATA "    let back = max(dot(n, normalize(vec3f(-sun.x, 0.0, -sun.z))), 0.0);"
DATA "    return c * (warm * dif + cool * (0.35 + 0.45 * n.y) + warm * 0.07 * back);"
DATA "}"
DATA "fn haze(c: vec3f, t: f32, rd: vec3f, sun: vec3f) -> vec3f {"
DATA "    let low = clamp(1.0 - sun.y * 1.7, 0.0, 1.0);"
DATA "    let s = pow(max(dot(rd, sun), 0.0), 5.0);"
DATA "    let air = mix(mix(vec3f(0.55, 0.67, 0.82), vec3f(0.58, 0.50, 0.58), low), vec3f(1.0, 0.68, 0.42), s * (0.35 + 0.55 * low));"
DATA "    return mix(c, air, 1.0 - exp(-pow(t * 0.030, 1.7)));"
DATA "}"
DATA "fn scene(ro: vec3f, rd: vec3f, sun: vec3f, time: f32) -> vec3f {"
DATA "    let t = march(ro, rd, 0.05);"
DATA "    var tw = -1.0;"
DATA "    if (rd.y < 0.0) { tw = (WATER - ro.y) / rd.y; }"
DATA "    if (tw > 0.0 && tw < FARAWAY && (t < 0.0 || tw < t)) {"
DATA "        let p = ro + rd * tw;"
DATA "        let calm = 1.0 / (1.0 + tw * 0.35);"
DATA "        let w = noise(p.xz * vec2f(26.0, 14.0) + time * vec2f(0.9, 0.5)).yz + noise(p.xz * 47.0 - time * 1.1).yz * 0.5;"
DATA "        let n = normalize(vec3f(w.x * 0.030 * calm, 1.0, w.y * 0.030 * calm));"
DATA "        let rr = reflect(rd, n);"
DATA "        let up = normalize(vec3f(rr.x, max(rr.y, 0.01), rr.z));"
DATA "        var c = sky(up, sun, time, p);"
DATA "        let tr = march(p + vec3f(0.0, 0.01, 0.0), up, 0.03);"
DATA "        if (tr > 0.0) { c = haze(ground(p + up * tr, tw + tr, up, sun), tr, up, sun); }"
DATA "        let fres = 0.03 + 0.97 * pow(1.0 - max(dot(-rd, n), 0.0), 5.0);"
DATA "        let depth = clamp((WATER - height(p.xz, 6)) * 4.0, 0.0, 1.0);"
DATA "        let deep = mix(vec3f(0.12, 0.17, 0.13), vec3f(0.015, 0.06, 0.09), depth);"
DATA "        c = mix(deep, c, clamp(fres + 0.12, 0.0, 1.0));"
DATA "        c += vec3f(1.0, 0.75, 0.5) * pow(max(dot(rr, sun), 0.0), 260.0) * 2.2;"
DATA "        return haze(c, tw, rd, sun);"
DATA "    }"
DATA "    if (t > 0.0) { return haze(ground(ro + rd * t, t, rd, sun), t, rd, sun); }"
DATA "    return haze(sky(rd, sun, time, ro), select(0.0, 26.0 * exp(-rd.y * 22.0), rd.y > -0.2), rd, sun);"
DATA "}"
DATA "fn shade(i: ShadeIn) -> vec4<f32> {"
DATA "    let v = normalize(i.world);"
DATA "    let a = i.params[1]; var ro = i.params[0].xyz; let time = i.params[0].w;"
DATA "    // never below the ground"
DATA "    ro.y = max(ro.y, max(height(ro.xz, 5), WATER) + 0.45);"
DATA "    // the camera looks along +z; turn the ray by bank, pitch and heading"
DATA "    let b = vec3f(-v.x * cos(a.z) - v.y * sin(a.z), v.y * cos(a.z) - v.x * sin(a.z), v.z);"
DATA "    let c = vec3f(b.x, b.y * cos(a.y) + b.z * sin(a.y), b.z * cos(a.y) - b.y * sin(a.y));"
DATA "    let rd = vec3f(c.x * cos(a.x) + c.z * sin(a.x), c.y, c.z * cos(a.x) - c.x * sin(a.x));"
DATA "    var col = scene(ro, rd, normalize(i.params[2].xyz), time);"
DATA "    col *= 0.7; col = col * (2.51 * col + 0.03) / (col * (2.43 * col + 0.59) + 0.14);"
DATA "    col = pow(clamp(col, vec3f(0.0), vec3f(1.0)), vec3f(0.4545)); col = mix(col, col * col * (3.0 - 2.0 * col), 0.45);"
DATA "    return vec4f(mix(col, col * col * (3.0 - 2.0 * col), 0.35), 1.0);"
DATA "}"
DATA "~"
