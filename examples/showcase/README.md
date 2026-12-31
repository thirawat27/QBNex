# QBNex showcase programs

The programs behind the pictures in the main [README](../../README.md#showcase--ตัวอย่างผลงาน).
Each is a single `.bas` file with no dependencies. Compile one and run it:

```bash
qb examples/showcase/starstorm.bas -o starstorm
```

| File | What it shows | Keys |
| --- | --- | --- |
| [`blackhole.bas`](blackhole.bas) | A black hole: a WGSL `_SHADER` follows every ray of light through curved space | arrows = look around, Space = pause, P = fine picture, Esc |
| [`neoncity.bas`](neoncity.bas) | A wet street at night with signs, rain and flying cars, on the GPU | arrows = look around, Space = pause, P = fine picture, Esc |
| [`ocean.bas`](ocean.bas) | Waves, clouds and a sailing ship at sunset, on the GPU | arrows = look around, Space = pause, P = fine picture, Esc |
| [`aurora.bas`](aurora.bas) | Northern lights and their reflection in a frozen lake, on the GPU | arrows = look around, Space = pause, P = fine picture, Esc |
| [`jewels.bas`](jewels.bas) | Five cut stones that bend, split and reflect the light, on the GPU | arrows = look around, Space = pause, P = fine picture, Esc |
| [`clockwork.bas`](clockwork.bas) | The wheels of a watch; the hands show the time of the computer. On the GPU | arrows = look around, Space = pause, P = fine picture, Esc |
| [`mandelbulb.bas`](mandelbulb.bas) | The Mandelbrot formula in three dimensions, on the GPU | arrows = look around, Space = pause, P = fine picture, Esc |
| [`cathedral.bas`](cathedral.bas) | Halls inside an endless Menger sponge, on the GPU | arrows = look around, Space = pause, P = fine picture, Esc |
| [`starstorm.bas`](starstorm.bas) | Space shooter with up to 1,500 shots at once; plays by itself until a key is pressed | arrows = fly, Space = bomb, Esc |
| [`isocity.bas`](isocity.bas) | An island town to build with the mouse, by day and by night | click = build, Space = grow a new town, N = day or night, Esc |
| [`studio.bas`](studio.bas) | Music workstation with a synthesised song of six tracks; `WAV=file` on the command line writes the song to a file | Space = stop and go, 1-6 = mute a track, Up/Down = tempo, Esc |
| [`delver.bas`](delver.bas) | Dungeon crawler in CP437 characters with coloured light | arrows = walk and fight, Space = new dungeon, A = by itself, Esc |
| [`flame.bas`](flame.bas) | Fractal flames, on the processor | Space = next flame, S = random, Esc |
| [`attractor.bas`](attractor.bas) | Five strange attractors, on the processor | Space/1-5 = next one, arrows = turn, Esc |
| [`nebula.bas`](nebula.bas) | The “Buddhabrot”, on the processor | Space = begin again, Esc |
| [`silk.bas`](silk.bas) | Tens of thousands of threads in the wind, on the processor | Space = another wind, Esc |
| [`skyline.bas`](skyline.bas) | Two gorillas throw bananas over a city, in `SCREEN 9`; plays by itself until a key is pressed | digits, Enter = angle and speed, Esc |
| [`ledger.bas`](ledger.bas) | The accounts of a shop in the text screen, with forms, a report and a `RANDOM` file; the name of the file can stand on the command line | arrows/PgUp/PgDn/Home/End = move, F2 = new, Enter = change, Del = delete, F3 = report, F5 = save, Esc |
| [`blocks.bas`](blocks.bas) | Falling blocks in `SCREEN 12`; plays by itself until a key is pressed | Left/Right = move, Up = turn, Down = faster, Space = drop, P = pause, Esc |
| [`bricks.bas`](bricks.bas) | Bat, ball and bricks in `SCREEN 13`; plays by itself until you move | mouse or Left/Right = the bat, Space or click = serve, Esc |
| [`solarsystem.bas`](solarsystem.bas) | The solar system on the GPU: the Sun, eight planets with procedural textures and real orbital periods, starting near today's positions, six moons, the rings of Saturn and Uranus, a turning star sky. By [Gokipp](https://github.com/Gokipp) | mouse/arrows = camera, wheel/PgUp/PgDn = zoom, 1-8/0 = follow, +/- = speed, H = help, Esc |
| [`torus3d.bas`](torus3d.bas) | The classic QBasic TORUS demo as a real 3D mesh, with the palette cycling and tile borders done by a WGSL `_SHADER`. By [Gokipp](https://github.com/Gokipp) | menu: arrows, Enter; torus: arrows = tilt, +/- = spin, B = border, Esc |
| [`sort3d.bas`](sort3d.bas) | The QuickBASIC SORTDEMO (six algorithms, timing and sound) with lit 3D bars on a floor. By [Gokipp](https://github.com/Gokipp) | I B H E S Q = sort, T = sound, < > = speed, Esc |

`solarsystem.bas`, `torus3d.bas` and `sort3d.bas` were written by [Gokipp](https://github.com/Gokipp).

The programs marked "on the GPU" need a graphics card. `photo 12` on their command line shows
the moment 12 seconds in, in the fine quality of the pictures in the README (`solarsystem.bas`
and `torus3d.bas` do not have this). They work hard: a laptop card draws 24 to 53 pictures a second.

ไฟล์ `.bas` ทุกไฟล์คอมไพล์และรันได้ทันทีด้วย `qb` ลองแก้ค่าในโค้ด (สี มุมกล้อง จำนวนวัตถุ) แล้วคอมไพล์ใหม่เพื่อดูผลได้เลย
