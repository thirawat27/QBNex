# QBNex showcase programs

The programs behind the pictures in the main [README](../../README.md#showcase--ตัวอย่างผลงาน).
Each is a single `.bas` file with no dependencies. Compile one and run it:

```bash
qb examples/showcase/neonrush.bas -o neonrush
```

| File | What it shows | Keys |
| --- | --- | --- |
| [`highlands.bas`](highlands.bas) | A flight over mountains, lakes and clouds, made from noise by a WGSL `_SHADER` | Left/Right = turn, Up/Down = height, T = time of day, Space = pause, Esc |
| [`voxels.bas`](voxels.bas) | An island of blocks: land from noise, painted textures, `_MESH*` and `_DRAW3D` | WASD = fly, mouse/arrows = look, Q/E = down/up, T = time of day, N = new island, Esc |
| [`physics3d.bas`](physics3d.bas) | Three simulations on the GPU: silk over a ball, 240 dominoes, 60 double pendulums | 1-3/N = scene, R = again, A = tour, Esc |
| [`neonrush.bas`](neonrush.bas) | Arcade racer with hills, bends and traffic; drives itself until a key is pressed | Left/Right = steer, Up = gas, Down = brake, Space = turbo, Esc |
| [`dungeon.bas`](dungeon.bas) | First-person maze (ray casting) with textured walls, floor and ceiling and torches | arrows/WASD = walk, M = map, Esc |
| [`galaxy.bas`](galaxy.bas) | Two galaxies of 24,000 stars collide | mouse = turn, wheel = zoom, Space = again, Esc |
| [`pathtracer.bas`](pathtracer.bas) | Path tracer on the processor: soft shadows, glass, bleeding colours | Space = again, Esc |
| [`fluid.bas`](fluid.bas) | Fluid simulation: coloured ink in water | drag = stir, C = clear, Esc |
| [`garden.bas`](garden.bas) | Plants grown from rewriting rules, fireflies and a pond | Space = grow again, Esc |
| [`fractals.bas`](fractals.bas) | Mandelbrot and Julia sets in double precision | wheel = zoom, drag = move, J = Julia set, C = colours, A = dive, Esc |
| [`opsboard.bas`](opsboard.bas) | Live dashboard: gauges, chart, heat map, ring chart, log | Space = cause an incident, Esc |
| [`qbcalc.bas`](qbcalc.bas) | Spreadsheet in text mode with formulas | arrows, Enter = edit, Del = empty, F5 = sort, F9 = save, F10 = load, Esc |
| [`demo.bas`](demo.bas) | Megademo of six parts with a synthesised tune; `WAV=file` on the command line writes the tune to a file | 1-6 = part, M = music, Esc |
| [`solarsystem.bas`](solarsystem.bas) | The solar system on the GPU: the Sun, eight planets with procedural textures and real orbital periods, starting near today's positions, six moons, the rings of Saturn and Uranus, a turning star sky. By [Gokipp](https://github.com/Gokipp) | mouse/arrows = camera, wheel/PgUp/PgDn = zoom, 1-8/0 = follow, +/- = speed, H = help, Esc |
| [`torus3d.bas`](torus3d.bas) | The classic QBasic TORUS demo as a real 3D mesh, with the palette cycling and tile borders done by a WGSL `_SHADER`. By [Gokipp](https://github.com/Gokipp) | menu: arrows, Enter; torus: arrows = tilt, +/- = spin, B = border, Esc |
| [`sort3d.bas`](sort3d.bas) | The QuickBASIC SORTDEMO (six algorithms, timing and sound) with lit 3D bars on a floor. By [Gokipp](https://github.com/Gokipp) | I B H E S Q = sort, T = sound, < > = speed, Esc |

ไฟล์ `.bas` ทุกไฟล์คอมไพล์และรันได้ทันทีด้วย `qb` ลองแก้ค่าในโค้ด (สี มุมกล้อง จำนวนวัตถุ) แล้วคอมไพล์ใหม่เพื่อดูผลได้เลย
