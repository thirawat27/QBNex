<div align="center">
  <img src="assets/icons/linux/QBNex.png" alt="QBNex Logo" width="256" height="256">
  
  # QBNex
  
  **Modern QBasic/QuickBASIC Compiler**
  
  > **QBNex is a modern QBasic compiler built to keep the QuickBASIC/QBasic spirit alive.** It stays true to classic BASIC compatibility, so existing ideas and code patterns still feel familiar, while adding a Rust runtime, a standard library, editor tools, and standalone executables for Windows, Linux, and macOS.
  
</div>

---

## Showcase / ตัวอย่างผลงาน

<p align="center">
  <a href="assets/showcase/showcase.mp4"><img src="assets/showcase/showcase.webp" alt="The showcase programs, one after the other" width="800"></a><br>
  <a href="assets/showcase/showcase.mp4">Watch the video with sound</a> / <a href="assets/showcase/showcase.mp4">ดูวิดีโอพร้อมเสียง</a>
</p>

The video and every picture below are the frames the programs in
[`examples/showcase`](examples/showcase) drew, compiled unchanged with `qb`. The music of the
video is made by one of them too. (The pictures that build up slowly are shown faster.)
Try them yourself:

วิดีโอและทุกภาพด้านล่างคือเฟรมที่โปรแกรมใน [`examples/showcase`](examples/showcase) วาดขึ้นเอง
คอมไพล์ด้วย `qb` โดยไม่แก้อะไร แม้แต่เพลงในวิดีโอก็สร้างจากโปรแกรมในชุดนี้
(ภาพที่ค่อยๆ สะสมจะแสดงเร็วกว่าจริง) ลองรันเองได้เลย:

```bash
qb examples/showcase/neoncity.bas -o neoncity
```

**Straight from the QBasic years / กลิ่นอายยุค QBasic**

The kind of program you typed in from a magazine, written with `SCREEN 0`, `9`, `12` and `13`, `PLAY`,
`PCOPY`, `PALETTE` and `RANDOM` files. The games play by themselves until you press a key.

โปรแกรมแบบที่คุ้นตาในยุคนั้น เขียนด้วยคำสั่ง QBasic เดิม เกมจะเล่นเองจนกว่าจะกดปุ่ม

<table>
  <tr>
    <td width="50%"><img src="assets/showcase/skyline.png" alt="Two gorillas on the roofs of a city, one of them hit by a banana"></td>
    <td width="50%"><img src="assets/showcase/ledger.png" alt="A blue text screen with the income and expenses of a shop"></td>
  </tr>
  <tr>
    <td valign="top"><b>Skyline duel</b> (<a href="examples/showcase/skyline.bas">skyline.bas</a>)<br>Two gorillas throw bananas over the roofs, and the wind joins in. Type the angle and the speed, as in 1991. <code>SCREEN 9</code>, page flipping and music with <code>PLAY</code>.</td>
    <td valign="top"><b>Shop ledger</b> (<a href="examples/showcase/ledger.bas">ledger.bas</a>)<br>The accounts program every small business had somebody write: money in, money out, the balance, forms and a report with charts, all in the text screen. The entries are records of a <code>TYPE</code> in a <code>RANDOM</code> file.</td>
  </tr>
  <tr>
    <td width="50%"><img src="assets/showcase/blocks.png" alt="A falling blocks puzzle with bevelled blocks in sixteen colours"></td>
    <td width="50%"><img src="assets/showcase/bricks.png" alt="A wall of bricks in rainbow colours above a bat and a ball"></td>
  </tr>
  <tr>
    <td valign="top"><b>Falling blocks</b> (<a href="examples/showcase/blocks.bas">blocks.bas</a>)<br>The puzzle that emptied offices, in the sixteen colours of <code>SCREEN 12</code>. The computer waits for four rows at once.</td>
    <td valign="top"><b>Brick wall</b> (<a href="examples/showcase/bricks.bas">bricks.bas</a>)<br>Bat, ball and a wall to knock down, in <code>SCREEN 13</code> with its 256 colours set by <code>PALETTE</code>. Play with the mouse or the arrows.</td>
  </tr>
</table>

**What it can do today / สิ่งที่ทำได้ในวันนี้**

<table>
  <tr>
    <td width="50%"><img src="assets/showcase/blackhole.png" alt="A black hole with a glowing disc of gas bent around it"></td>
    <td width="50%"><img src="assets/showcase/neoncity.png" alt="A wet city street at night with neon signs and flying cars"></td>
  </tr>
  <tr>
    <td valign="top"><b>Black hole</b> (<a href="examples/showcase/blackhole.bas">blackhole.bas</a>)<br>Light bends around the hole, so the far side of the glowing disc is seen above and below it. Nothing is faked: a WGSL shader (<code>_SHADER</code>) follows every ray step by step through curved space.</td>
    <td valign="top"><b>Neon city</b> (<a href="examples/showcase/neoncity.bas">neoncity.bas</a>)<br>Rain, signs, flying cars and a street that mirrors them all. Every tower and every window comes from a few lines of arithmetic, not from a model or a picture file.</td>
  </tr>
  <tr>
    <td width="50%"><img src="assets/showcase/ocean.png" alt="A sailing ship on the open sea at sunset"></td>
    <td width="50%"><img src="assets/showcase/aurora.png" alt="Green and violet northern lights over a frozen lake"></td>
  </tr>
  <tr>
    <td valign="top"><b>Open sea</b> (<a href="examples/showcase/ocean.bas">ocean.bas</a>)<br>Thirty layers of rolling swell, foam, clouds and a low sun, with a sailing ship that rides the waves.</td>
    <td valign="top"><b>Northern lights</b> (<a href="examples/showcase/aurora.bas">aurora.bas</a>)<br>Curtains of light over snowy peaks, and all of it once more in the cracked ice of the lake.</td>
  </tr>
  <tr>
    <td width="50%"><img src="assets/showcase/jewels.png" alt="Five cut gems on black glass"></td>
    <td width="50%"><img src="assets/showcase/clockwork.png" alt="Brass wheels of a watch behind a blue dial"></td>
  </tr>
  <tr>
    <td valign="top"><b>Jewels</b> (<a href="examples/showcase/jewels.bas">jewels.bas</a>)<br>Five cut stones on black glass. Every ray is bent, split into colours and reflected inside the stone up to eight times, as in a real brilliant. The shader takes some seconds to start.</td>
    <td valign="top"><b>Clockwork</b> (<a href="examples/showcase/clockwork.bas">clockwork.bas</a>)<br>The wheels of a watch in brass, gold and steel. The teeth really mesh, and the hands show the time of the computer.</td>
  </tr>
  <tr>
    <td width="50%"><img src="assets/showcase/mandelbulb.png" alt="A three-dimensional fractal in rose and copper"></td>
    <td width="50%"><img src="assets/showcase/cathedral.png" alt="A golden hall full of square holes, over a floor of water"></td>
  </tr>
  <tr>
    <td valign="top"><b>Mandelbulb</b> (<a href="examples/showcase/mandelbulb.bas">mandelbulb.bas</a>)<br>The Mandelbrot formula in three dimensions: a shape with detail at every size, and light that shines out of its deepest folds.</td>
    <td valign="top"><b>The endless cathedral</b> (<a href="examples/showcase/cathedral.bas">cathedral.bas</a>)<br>A cube with square holes, smaller holes in what is left, and so on: the Menger sponge, repeated for ever. Lamps, shadows, fog and a floor of water make halls of it that nobody has modelled.</td>
  </tr>
  <tr>
    <td width="50%"><img src="assets/showcase/starstorm.png" alt="A space shooter: a boss fires spirals of coloured shots"></td>
    <td width="50%"><img src="assets/showcase/isocity.png" alt="An island town seen from above at dusk"></td>
  </tr>
  <tr>
    <td valign="top"><b>Star storm</b> (<a href="examples/showcase/starstorm.bas">starstorm.bas</a>)<br>A space shooter in the “bullet storm” style, with a boss of three moods and up to 1,500 shots in the air. It plays by itself until you press an arrow key.</td>
    <td valign="top"><b>Little city</b> (<a href="examples/showcase/isocity.bas">isocity.bas</a>)<br>An island town at dusk. Every house, tower and tree is drawn by the program, and the cars keep to their lanes. Pick a tool, click a square and build.</td>
  </tr>
  <tr>
    <td width="50%"><img src="assets/showcase/studio.png" alt="A music workstation with tracks, notes, meters and a mixer"></td>
    <td width="50%"><img src="assets/showcase/delver.png" alt="A dungeon drawn with coloured characters and lit by lava"></td>
  </tr>
  <tr>
    <td valign="top"><b>Studio</b> (<a href="examples/showcase/studio.bas">studio.bas</a>)<br>A small music workstation. The song is synthesised sample by sample for <code>_SNDRAW</code>, and every meter, wave and note shows what is being heard. It is the music of the video above.</td>
    <td valign="top"><b>Delver</b> (<a href="examples/showcase/delver.bas">delver.bas</a>)<br>A dungeon crawler drawn with nothing but the 256 characters of 1981. Torches, lava and crystals throw coloured light that walls really stop. It explores by itself until you take over.</td>
  </tr>
  <tr>
    <td width="50%"><img src="assets/showcase/flame.png" alt="A fractal flame of fine white, gold and blue veils"></td>
    <td width="50%"><img src="assets/showcase/attractor.png" alt="A sphere of fine violet and gold threads"></td>
  </tr>
  <tr>
    <td valign="top"><b>Fractal flame</b> (<a href="examples/showcase/flame.bas">flame.bas</a>)<br>One point jumps about by a few random rules, hundreds of millions of times; the picture is only the count of where it landed. All of it runs on the processor, in plain BASIC.</td>
    <td valign="top"><b>Strange attractors</b> (<a href="examples/showcase/attractor.bas">attractor.bas</a>)<br>Three short equations push a point through space for ever, and it never comes back to the same place. Five of them to look at, from any side.</td>
  </tr>
  <tr>
    <td width="50%"><img src="assets/showcase/nebula.png" alt="A cloud of violet and gold light, like a nebula"></td>
    <td width="50%"><img src="assets/showcase/silk.png" alt="Thousands of shining threads that flow like cloth"></td>
  </tr>
  <tr>
    <td valign="top"><b>Nebula</b> (<a href="examples/showcase/nebula.bas">nebula.bas</a>)<br>The Mandelbrot set from the other side (the “Buddhabrot”): points that escape leave a trace of everywhere they went. Short, middle and long journeys expose the three colours.</td>
    <td valign="top"><b>Silk</b> (<a href="examples/showcase/silk.bas">silk.bas</a>)<br>Tens of thousands of threads follow an invisible wind. Each is faint; where many run side by side they shine like cloth.</td>
  </tr>
</table>

**By the community / ผลงานจากชุมชน**

These three were written by [**Gokipp**](https://github.com/Gokipp). Thank you! /
สามโปรแกรมนี้เขียนโดย [**Gokipp**](https://github.com/Gokipp) ขอบคุณมากครับ

<table>
  <tr>
    <td width="50%"><img src="assets/showcase/solarsystem.png" alt="The solar system in 3D: the Sun, the orbits and all eight planets"></td>
    <td width="50%"><img src="assets/showcase/torus3d.png" alt="A torus of coloured tiles in 3D"></td>
  </tr>
  <tr>
    <td valign="top"><b>Solar system</b> (<a href="examples/showcase/solarsystem.bas">solarsystem.bas</a>, by <a href="https://github.com/Gokipp">Gokipp</a>)<br>The Sun and eight planets with procedural textures and real orbital periods, starting near where they are today, six moons, the rings of Saturn and Uranus and a turning star sky. Follow a planet with 1-8 for its facts.</td>
    <td valign="top"><b>Classic demos in real 3D</b> (<a href="examples/showcase/torus3d.bas">torus3d.bas</a>, by <a href="https://github.com/Gokipp">Gokipp</a>)<br>The QBasic TORUS demo as a 3D mesh with the same menu. The palette cycling and tile borders are a small WGSL shader (<code>_SHADER</code>, <code>_SHADERPARAM</code>).</td>
  </tr>
  <tr>
    <td width="50%"><img src="assets/showcase/sort3d.png" alt="Forty 3D bars sorted by Shell sort"></td>
  </tr>
  <tr>
    <td valign="top"><b>Sorting algorithms</b> (<a href="examples/showcase/sort3d.bas">sort3d.bas</a>, by <a href="https://github.com/Gokipp">Gokipp</a>)<br>The QuickBASIC SORTDEMO with lit 3D bars on a floor: insertion, bubble, heap, exchange, shell and quick sort, with the original menu, timing and sound.</td>
  </tr>
</table>

**What people use QBNex for / ใช้ QBNex ทำอะไรได้บ้าง**

- **Run old QBasic and QuickBASIC code today**: build a standalone executable for Windows, Linux or macOS from a program written in 1991, with no DOSBox.
- **Teaching programming**: the language is small and readable, and graphics are one line away (`SCREEN`, `LINE`, `CIRCLE`), so students see results at once.
- **Retro and indie games**: keyboard, mouse and gamepad input, sprites, images, fonts, sound files and music, with a JIT fast enough for real-time loops.
- **Tools, reports and automation**: files, JSON, regular expressions, ZIP, HTTP and TCP through the [standard library](docs/manual/en/stdlib.md), and `SHELL` for the rest.
- **Maths, science and art**: plots, simulations, fractals and generative pictures, with 64-bit and 80-bit floating point.

---

## Table of Contents

[About](#about) · [Features](#features) · [Installation](#installation) · [Quick Start](#quick-start) · [Documentation / เอกสาร](#documentation--เอกสาร) · [Contributing](#contributing) · [License](#license) · [Acknowledgments](#acknowledgments) · [Links](#links)

---

## About

**QBNex** is a modern QBasic/QuickBASIC compiler. It translates BASIC source code into QIR, a
text intermediate language, and packages it with a Rust runner into a standalone executable for
Windows, Linux, and macOS. The runner executes QIR on a register VM and compiles hot loops to
native code with Cranelift.

It started as a refactor of QB64 into a command-line compiler without the IDE. The compiler is
self-hosting: it is written in QBNex BASIC (about 35,000 lines in `compiler/`) and compiles
itself. Graphics, windows, sound, fonts and images come from the Rust runtime.

---

## Features

- **Your old programs**: QBasic and QuickBASIC 4.5 code and the QB64 dialect, in CP437 or UTF-8 ([statements and functions](docs/manual/en/reference.md))
- **A newer BASIC when you want it**: `TRY`/`CATCH`, `FOR EACH`, `ENUM`, `$"Hello {name$}"`, optional parameters, classes and method calls ([language extensions](docs/manual/en/language.md))
- **Standalone executables**: one file to give away, or machine code with `--native` ([commands](docs/manual/en/commands.md))
- **Graphics and 3D**: every `SCREEN` mode, 32-bit images, TrueType fonts, models, lights and shaders, on the GPU or on the processor without one ([graphics and 3D](docs/manual/en/graphics-3d.md))
- **Sound**: `SOUND`, `PLAY`, sound files and a 4-voice synthesizer
- **Standard library**: lists and dictionaries, JSON, CSV, regular expressions, ZIP, hashes, HTTP, WebSockets, dates ([standard library](docs/manual/en/stdlib.md))
- **Packages**: AI, data frames, windows with controls, 2D games and SQL databases with `qbit install` ([packages](docs/manual/en/packages.md))
- **Tools**: formatter, language server, debugger and a [VS Code extension](docs/manual/en/vscode.md)
- **Runs in a browser**: `qb web game.bas` makes a web page of a program ([web build](docs/manual/en/web.md))

---

## Installation

For Windows 10 or newer (64-bit), Linux (x86_64 and ARM 64-bit) and macOS (Apple Silicon and Intel).
Nothing else has to be installed.

| System | How |
| --- | --- |
| Any | Download the installer (its name has `-setup`) or the archive for your system from [Releases](https://github.com/thirawat27/QBNex/releases/latest) |
| Windows, Scoop | `scoop bucket add thirawat27 https://github.com/thirawat27/scoop-bucket`<br>`scoop install thirawat27/qbnex` |
| macOS (Apple Silicon) and Linux (x86_64), Homebrew | `brew install thirawat27/tap/qbnex` |
| Docker | `docker run --rm -v "$(pwd)":/project ghcr.io/thirawat27/qbnex qb hello.bas -o hello` |

The installer needs no administrator rights. The installer and `qb` are not code-signed, so
SmartScreen or Gatekeeper may warn on the first run. Checksums, installer options, updating and
building from source: [Installation](docs/manual/en/installation.md) ([ไทย](docs/manual/th/installation.md)).

---

## Quick Start

**1. Create a BASIC program** (`hello.bas`):
```basic
PRINT "Hello, QBNex!"
PRINT "Welcome to modern BASIC programming!"

FOR i = 1 TO 5
    PRINT "Count: "; i
NEXT i

PRINT "Done!"
```

**2. Compile it:**
```bash
qb hello.bas
```

The compiler can be run as either `qb` or `qbnex`. Without `-o` the executable goes next to
the source file; use `-o` to put it somewhere else.

`qb run hello.bas` compiles and runs the program in one step. The programs in `examples` are
there to try too: `qb run examples/showcase/starstorm.bas`.

**3. Run the executable:**
```bash
# Windows
hello.exe

# Linux/macOS
./hello
```

Something does not work? See [Messages and troubleshooting](docs/manual/en/troubleshooting.md).

---

## Documentation / เอกสาร

The user manual, in English and Thai. / คู่มือผู้ใช้ ทั้งภาษาอังกฤษและภาษาไทย
Online / อ่านออนไลน์: <https://github.com/thirawat27/QBNex/tree/main/docs/manual>

| English | ภาษาไทย |
| --- | --- |
| [Installation](docs/manual/en/installation.md) | [การติดตั้ง](docs/manual/th/installation.md) |
| [Commands: compile, fmt, lsp, dap](docs/manual/en/commands.md) | [คำสั่ง: คอมไพล์, fmt, lsp, dap](docs/manual/th/commands.md) |
| [Language extensions (available and planned)](docs/manual/en/language.md) | [ส่วนขยายของภาษา (ใช้ได้แล้วและวางแผนไว้)](docs/manual/th/language.md) |
| [Statements and functions](docs/manual/en/reference.md) | [คำสั่งและฟังก์ชัน](docs/manual/th/reference.md) |
| [Code examples](docs/manual/en/examples.md) | [ตัวอย่างโค้ด](docs/manual/th/examples.md) |
| [Standard library: collections, json, url, regex, http, ...](docs/manual/en/stdlib.md) | [ไลบรารีมาตรฐาน: collections, json, url, regex, http, ...](docs/manual/th/stdlib.md) |
| [Packages and qbit](docs/manual/en/packages.md) | [Package และ qbit](docs/manual/th/packages.md) |
| [Helping test the AI library](docs/manual/en/ai-testing.md) | [ช่วยทดสอบไลบรารี AI](docs/manual/th/ai-testing.md) |
| [Graphics and 3D](docs/manual/en/graphics-3d.md) | [กราฟิกและ 3 มิติ](docs/manual/th/graphics-3d.md) |
| [Web (WebAssembly) build](docs/manual/en/web.md) | [รันบนเว็บ (WebAssembly)](docs/manual/th/web.md) |
| [VS Code, formatter, language server, debugger](docs/manual/en/vscode.md) | [VS Code, formatter, language server, debugger](docs/manual/th/vscode.md) |
| [Docker](docs/manual/en/docker.md) | [Docker](docs/manual/th/docker.md) |
| [Messages and troubleshooting](docs/manual/en/troubleshooting.md) | [ข้อความจากคอมไพเลอร์และการแก้ปัญหา](docs/manual/th/troubleshooting.md) |
| [Differences from QB64 and QBasic](docs/manual/en/differences.md) | [ความแตกต่างจาก QB64 และ QBasic](docs/manual/th/differences.md) |
| [Limitations and differences from QB64](docs/manual/en/limitations.md) | [ข้อจำกัดและความต่างจาก QB64](docs/manual/th/limitations.md) |

For developers of QBNex / สำหรับผู้พัฒนา QBNex: [CONTRIBUTING.md](CONTRIBUTING.md) (building, testing,
project structure, releases), [`docs/dev`](docs/dev/README.md) (compilation pipeline, QIR format,
deviations from QB64, 3D API). Release history: [CHANGELOG.md](CHANGELOG.md).

---

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) for the build, the required
checks and the pull request process; contributions are accepted under the
[Contributor License Agreement](CLA.md).

- Report bugs and suggest features through GitHub Issues
- Improve documentation and examples (English and Thai)
- Add conformance cases and tests
- Fix bugs and improve performance of the compiler or runtime

For security vulnerabilities, read [SECURITY.md](SECURITY.md); **do not** open a public issue.

---

## License

Copyright (C) 2026 Thirawat Sinlapasomsak. QBNex is licensed under the **GNU General Public License, version 3 or later** ([LICENSE](LICENSE)), with the **QBNex Compiled Program Exception** ([LICENSE-EXCEPTION.txt](LICENSE-EXCEPTION.txt)).

- **Your programs are yours.** A program you compile with QBNex carries a copy of the QBNex runtime; the exception lets you license and sell that program under any terms, without publishing its source.
- **QBNex stays free.** Anyone may use, study, change and share QBNex. Whoever distributes a changed compiler or runtime must release its source under the same license.
- **Commercial license.** To ship a changed compiler or runtime without releasing its source, ask the copyright holder for a separate license.
- **Name and logo.** "QBNex" and the logo are not covered by the license; forks use a name of their own. See [TRADEMARKS.md](TRADEMARKS.md).
- **Contributions** are accepted under the [Contributor License Agreement](CLA.md).

QBNex is based on QB64; the parts that come from it keep their MIT license ([licenses/QB64.txt](licenses/QB64.txt)). Versions released before this change remain available under the MIT license. The licenses of the other components are in [licenses/COPYING.TXT](licenses/COPYING.TXT) and [licenses/THIRD_PARTY.TXT](licenses/THIRD_PARTY.TXT). See [NOTICE.txt](NOTICE.txt).

---

## Acknowledgments

- **QBasic/QuickBASIC** - The original BASIC implementation by Microsoft that inspired this project
- **QB64** - Modern QBasic compiler that served as the foundation for QBNex
- **FreeGLUT, miniaudio, FreeType, STB Image, GLEW** - The libraries the QB64 runtime was built on; the QBNex runtime now uses Rust crates instead (winit, softbuffer, cpal, Symphonia, skrifa, png, zune-jpeg, wgpu, Cranelift and more, see `licenses/THIRD_PARTY.TXT`)
- **[Gokipp](https://github.com/Gokipp)** - Wrote the showcase programs `solarsystem.bas`, `torus3d.bas` and `sort3d.bas`, and reported bugs in the compiler and the runtime
- **Contributors** - Everyone who has contributed code, documentation, or feedback to this project

---

## Links

- **Repository**: [https://github.com/thirawat27/QBNex](https://github.com/thirawat27/QBNex)
- **Issues**: [https://github.com/thirawat27/QBNex/issues](https://github.com/thirawat27/QBNex/issues)
- **Changelog**: [CHANGELOG.md](CHANGELOG.md)
- **Security Policy**: [SECURITY.md](SECURITY.md)
- **Contributing Guide**: [CONTRIBUTING.md](CONTRIBUTING.md)

---

<div align="center">
  <strong>Built with ❤️</strong>
  <br>
  <p>Created by <a href="https://github.com/thirawat27">thirawat27</a></p>
</div>
