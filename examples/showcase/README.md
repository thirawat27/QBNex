# QBNex showcase programs

The programs behind the pictures in the main [README](../../README.md#showcase--ตัวอย่างผลงาน).
Each is a single `.bas` file with no dependencies. Compile one and run it:

```bash
qb examples/showcase/starfighter.bas -o starfighter
```

| File | What it shows | Keys |
| --- | --- | --- |
| [`raytrace.bas`](raytrace.bas) | Ray tracer: spheres, shadows, reflections, anti-aliasing | any key closes |
| [`raytrace_gpu.bas`](raytrace_gpu.bas) | Animated ray tracer on the GPU: six scenes (bouncing spheres, glass, Newton's cradle, coloured lamps, double helix, sphere wave) traced live by a WGSL `_SHADER`, with reflections, refraction, soft shadows and 4x anti-aliasing; the scene name and frame rate are in the window title | 1-6/N = scene, A = tour, Q = anti-aliasing, Space = pause, Esc |
| [`starfighter.bas`](starfighter.bas) | Playable shooter with sprites, particles and sound | Left/Right, Space, Esc |
| [`dashboard.bas`](dashboard.bas) | Sales dashboard: KPI cards, bar chart, trend line, donut | any key closes |
| [`textui.bas`](textui.bas) | DOS-style text application with windows and a dialog | any key closes |
| [`surface3d.bas`](surface3d.bas) | Shaded 3D surface plot of z = sin(r)/r | any key closes |
| [`mandelbrot.bas`](mandelbrot.bas) | Smooth-coloured Mandelbrot zoom | any key closes |
| [`fractal_tree.bas`](fractal_tree.bas) | Recursive fractal tree at sunset | any key closes |
| [`life.bas`](life.bas) | Conway's Game of Life, coloured by cell age | Space = new world, other keys close |
| [`physics3d.bas`](physics3d.bas) | Five physics scenes on the GPU: pendulum wave, orbits under gravity, colliding balls, wave interference, Lorenz attractor; no text on the picture (the scene name is in the window title) | 1-5/N = scene, A = tour, Esc |
| [`shapes3d.bas`](shapes3d.bas) | Six spinning 3D shapes (infinity, trefoil and torus knots, Moebius strip, Klein bottle, seashell) on the GPU (`_DRAW3D`) or with `_MAPTRIANGLE` 3D | 1-6/N = shape, M = renderer, A = tour, Esc |
| [`solarsystem.bas`](solarsystem.bas) | The solar system on the GPU: the Sun, eight planets with procedural textures and real orbital periods, starting near today's positions, six moons, the rings of Saturn and Uranus, a turning star sky. By [Gokipp](https://github.com/Gokipp) | mouse/arrows = camera, wheel/PgUp/PgDn = zoom, 1-8/0 = follow, +/- = speed, H = help, Esc |
| [`torus3d.bas`](torus3d.bas) | The classic QBasic TORUS demo as a real 3D mesh, with the palette cycling and tile borders done by a WGSL `_SHADER`. By [Gokipp](https://github.com/Gokipp) | menu: arrows, Enter; torus: arrows = tilt, +/- = spin, B = border, Esc |
| [`sort3d.bas`](sort3d.bas) | The QuickBASIC SORTDEMO (six algorithms, timing and sound) with lit 3D bars on a floor. By [Gokipp](https://github.com/Gokipp) | I B H E S Q = sort, T = sound, < > = speed, Esc |
| [`dreamcore.bas`](dreamcore.bas) | DREAMCORE: a 15-minute walk through 50 dream scenes in 11 places at 1920x1080, raymarched by a WGSL `_SHADER` with shadows, ambient occlusion and reflections; every scene ends in a doorway to the next, with a music box lullaby, place sounds, a soft robotic voice with subtitles and scare events. [`dreamcore_v1.bas`](dreamcore_v1.bas) is the first version | Esc |

ไฟล์ `.bas` ทุกไฟล์คอมไพล์และรันได้ทันทีด้วย `qb` ลองแก้ค่าในโค้ด (สี มุมกล้อง จำนวนวัตถุ) แล้วคอมไพล์ใหม่เพื่อดูผลได้เลย
