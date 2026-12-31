<div align="center">
  <img src="assets/icons/linux/QBNex.png" alt="QBNex Logo" width="256" height="256">
  
  # QBNex
  
  **Modern QBasic/QuickBASIC Compiler**
  
  > **QBNex is a modern QBasic compiler built to keep the QuickBASIC/QBasic spirit alive.** It stays true to classic BASIC compatibility, so existing ideas and code patterns still feel familiar, while adding a Rust runtime, a standard library, editor tools, and standalone executables for Windows, Linux, and macOS.
  
</div>

---

## Showcase / ตัวอย่างผลงาน

<p align="center">
  <a href="assets/showcase/showcase.mp4"><img src="assets/showcase/showcase.gif" alt="The showcase programs, one after the other" width="800"></a><br>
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
- **Tools, reports and automation**: files, JSON, regular expressions, ZIP, HTTP and TCP through the [standard library](#standard-library), and `SHELL` for the rest.
- **Maths, science and art**: plots, simulations, fractals and generative pictures, with 64-bit and 80-bit floating point.

---

## Documentation / เอกสาร

The user manual is in [`docs/manual`](docs/manual/README.md), in English and Thai.
คู่มือผู้ใช้อยู่ที่ [`docs/manual`](docs/manual/README.md) มีทั้งภาษาอังกฤษและภาษาไทย

| English | ภาษาไทย |
| --- | --- |
| [Installation](docs/manual/en/installation.md) | [การติดตั้ง](docs/manual/th/installation.md) |
| [Commands: compile, fmt, lsp, dap](docs/manual/en/commands.md) | [คำสั่ง: คอมไพล์, fmt, lsp, dap](docs/manual/th/commands.md) |
| [Language extensions (available and planned)](docs/manual/en/language.md) | [ส่วนขยายของภาษา (ใช้ได้แล้วและวางแผนไว้)](docs/manual/th/language.md) |
| [Standard library: collections, json, url, regex, http, ...](docs/manual/en/stdlib.md) | [ไลบรารีมาตรฐาน: collections, json, url, regex, http, ...](docs/manual/th/stdlib.md) |
| [Packages and qbit](docs/manual/en/packages.md) | [Package และ qbit](docs/manual/th/packages.md) |
| [Helping test the AI library](docs/manual/en/ai-testing.md) | [ช่วยทดสอบไลบรารี AI](docs/manual/th/ai-testing.md) |
| [Graphics and 3D](docs/manual/en/graphics-3d.md) | [กราฟิกและ 3 มิติ](docs/manual/th/graphics-3d.md) |
| [Web (WebAssembly) build](docs/manual/en/web.md) | [รันบนเว็บ (WebAssembly)](docs/manual/th/web.md) |
| [VS Code, formatter, language server, debugger](docs/manual/en/vscode.md) | [VS Code, formatter, language server, debugger](docs/manual/th/vscode.md) |
| [Differences from QB64 and QBasic](docs/manual/en/differences.md) | [ความแตกต่างจาก QB64 และ QBasic](docs/manual/th/differences.md) |
| [Limitations and differences from QB64](docs/manual/en/limitations.md) | [ข้อจำกัดและความต่างจาก QB64](docs/manual/th/limitations.md) |

Where this README and the manual disagree, the manual is the current one.

Developer reference (QIR format, deviations from QB64, `DECLARE LIBRARY` and `_FLOAT`,
3D API design): [`docs/dev`](docs/dev/README.md). Building, testing and contributing:
[CONTRIBUTING.md](CONTRIBUTING.md). Release history: [CHANGELOG.md](CHANGELOG.md).
เอกสารอ้างอิงสำหรับนักพัฒนาอยู่ที่ [`docs/dev`](docs/dev/README.md) และวิธี build/ทดสอบ/ร่วมพัฒนาอยู่ใน
[CONTRIBUTING.md](CONTRIBUTING.md)

---

## Table of Contents

- [Showcase / ตัวอย่างผลงาน](#showcase--ตัวอย่างผลงาน)
- [Documentation / เอกสาร](#documentation--เอกสาร)
- [About](#about)
- [Features](#features)
- [System Requirements](#system-requirements)
- [Installation](#installation)
  - [Release Packages and Installer](#release-packages-and-installer)
  - [Scoop (Windows)](#scoop-windows)
  - [Homebrew (macOS and Linux)](#homebrew-macos-and-linux)
  - [Build from Source](#build-from-source)
  - [Docker](#docker)
- [Packages](#packages)
- [Quick Start](#quick-start)
- [Usage Guide](#usage-guide)
  - [Basic Compilation](#basic-compilation)
  - [Compiler Flags Reference](#compiler-flags-reference)
  - [Compiler Settings](#compiler-settings)
  - [Environment Variables](#environment-variables)
- [Language Extensions](#language-extensions)
- [Standard Library](#standard-library)
  - [Importing Modules](#importing-modules)
  - [Working with Modules](#working-with-modules)
  - [Collection Libraries](#collection-libraries)
  - [String Libraries](#string-libraries)
  - [I/O Libraries](#io-libraries)
  - [System Libraries](#system-libraries)
  - [Math \& Error Handling](#math--error-handling)
  - [OOP Support](#oop-support)
- [Developer Tools](#developer-tools)
- [Docker Guide](#docker-guide)
- [Compilation Pipeline](#compilation-pipeline)
- [Diagnostics](#diagnostics)
- [Testing \& Verification](#testing--verification)
- [Troubleshooting](#troubleshooting)
- [Code Examples](#code-examples)
- [Supported QBasic Commands](#supported-qbasic-commands)
- [Development](#development)
  - [Project Structure](#project-structure)
  - [Adding New Features](#adding-new-features)
  - [Continuous Integration and Releases](#continuous-integration-and-releases)
- [Contributing](#contributing)
- [License](#license)
- [Acknowledgments](#acknowledgments)
- [Links](#links)

---

## About

**QBNex** is a modern QBasic/QuickBASIC compiler. It translates BASIC source code into QIR, a
text intermediate language, and packages it with a Rust runner into a standalone executable for
Windows, Linux, and macOS. It started as a refactor of QB64 into a CLI-driven compiler without the
IDE. The runner and runtime are Rust
crates (`crates/`), the QIR runs on a register VM, and hot loops are compiled to native code with
Cranelift.

**Version**: run `qb --version`; see [CHANGELOG.md](CHANGELOG.md)

The compiler is self-hosting: it is written in QBNex BASIC (about 35,000 lines in `compiler/`) and
compiles itself. Graphics, windowing, sound, fonts and images come from the Rust runtime (winit,
softbuffer, cpal, skrifa, and wgpu for the optional GPU path); no OpenGL, FreeGLUT, FreeType or
miniaudio library is linked. `SUB _GL` gets its OpenGL context through the Rust glutin crate (on macOS from CGL).

Repository: https://github.com/thirawat27/QBNex

---

## Features

- **Language**
  - QBasic / QuickBASIC 4.5 programs and the QB64 dialect (`_` keywords, `$` metacommands, `_UNSIGNED`, `_INTEGER64`, `_FLOAT`, `_MEM`, `DECLARE LIBRARY`)
  - `DEF FN` (single-line and multi-line), `CHAIN` with `COMMON`, event traps (`ON TIMER`, `ON KEY`, `ON STRIG`, `ON PLAY`, `ON ERROR`), `LPRINT`
  - QBNex extensions: `_IIF`, `_ANDALSO`/`_ORELSE`, `$"...{expr}..."` interpolation, `FOR EACH`, `ENUM`, `TRY`/`CATCH`/`FINALLY`, `OPTIONAL` parameters, `_CONTINUE`, `$ASSERTS`/`_ASSERT`, CLASS (with `'$IMPORT:'qbnex'`), method syntax on TYPE values (`x.Add "a"` calls `T_Add x, "a"`)
  - Planned: `x += 1`, array literals, `_THROW`, string helpers such as `_SPLIT`; see [docs/manual/en/language.md](docs/manual/en/language.md#planned)
  - Source files in CP437 (as QBasic saved them) or UTF-8
  - Extended data types: `_BIT`, `_BYTE`, `_INTEGER64`, `_FLOAT` (exact software 80-bit), `_OFFSET`, and the `_UNSIGNED` forms

- **Execution**
  - Self-hosting compiler written in QBNex BASIC
  - BASIC is translated to QIR and run by a Rust VM with a Cranelift JIT for hot code
  - Standalone executables (runner + program)
  - Native executables (`qb game.bas --native`, after `qb update --native-kit`)
  - Windows x64, Linux and macOS

- **Graphics, window and sound**
  - All QBasic `SCREEN` modes (0-13) and QB64 32-bit images; `PSET`, `LINE`, `CIRCLE`, `PAINT`, `DRAW`, `GET`/`PUT`, `_PUTIMAGE`, `_LOADIMAGE` (PNG, JPEG, BMP, PCX, ...), TrueType fonts
  - `_MAPTRIANGLE` 3D with a depth buffer, batched on the GPU when there is one (software renderer otherwise)
  - High-level 3D on the GPU (wgpu: Vulkan, OpenGL, DX12, Metal), or on the processor without one: `_LOADMODEL`, `_MESH*`, `_CAMERA`, `_LIGHT`, `_DRAW3D`, WGSL shaders with `_SHADER`
  - QB64 `SUB _GL` with an OpenGL context on the program window (`_GLRENDER`)
  - ALT+ENTER full screen (`_ALLOWFULLSCREEN`)
  - `SOUND`, `PLAY`, `BEEP` with QBasic's `MF`/`MB` music modes, `_SND*` sound files, 4-voice synthesis (`_VOICE`, `_ADSR`, `_WAVE`)
  - Audio through cpal: WASAPI (Windows), CoreAudio (macOS), ALSA (Linux); a silent device when there is no speaker

- **Files, network and system**
  - Sequential, random and binary files; `FIELD`, `LSET`/`RSET`; `KILL`, `NAME`, `FILES`, `MKDIR`/`CHDIR`/`RMDIR`; `BLOAD`/`BSAVE`
  - TCP/IP with `_OPENHOST`, `_OPENCLIENT`, `_OPENCONNECTION`
  - `PEEK`/`POKE`/`DEF SEG` over an emulated 1 MB memory, `CALL ABSOLUTE` and `CALL INTERRUPT` (16-bit x86 emulator, INT 33h mouse)
  - `SHELL`, `CHAIN`, `RUN`, `COMMAND$`, `ENVIRON$`

- **Standard library** (`'$IMPORT:'module'`, or `'$IMPORT:'qbnex'` for all): `collections` (`List`, `Dict`, `Set`), `strings`, `json`, `url`, `path`, `csv`, `math`, `sys`, `result`, OOP, and the Rust-backed `regex`, `hash`, `zip`, `http`, `ws` (WebSocket), `utf8` and `datetime`; one `LastError` for every module

- **Tools**
  - Formatter (`qbnex fmt`), language server (`qbnex lsp`), debugger (`qbnex dap`), VS Code extension (`packaging/vscode`)
  - Package manager `qbit` for AI, data frame, GUI, 2D game and database packages
  - Self-update (`qb update`)
  - Browser build of the QIR runner (WebAssembly)
  - One-file installer `qbnex-setup` for Windows, Linux and macOS

---

## System Requirements

The compiler is written in BASIC, translated to
QIR (`bootstrap/qbnex.qir`) and run by the Rust runner `qb-exec`; every compiled program
is a copy of that runner with its own QIR appended.

- **Using a release:** nothing else. The release bundle and the installer contain the compiler and the prebuilt runner.
- **Building from source:** the Rust toolchain (`cargo`, from https://rustup.rs). `rust-toolchain.toml` pins Rust 1.101.0.
- **Windows:** Windows 10 or newer, 64-bit. Excluding the QBNex folder from antivirus scanning helps (every compiled program is a new executable).
- **macOS:** CoreAudio and Cocoa come with macOS. Tested mostly in CI (arm64); 3.0.0 was also tried by hand on macOS 26 (Apple Silicon).
- **Linux:** xkbcommon and X11 development packages and `pkg-config` to build, plus a system linker (the `gcc` package). Tested in CI only.

Window, graphics, audio, fonts, images and compression are Rust crates of the runtime
(see `licenses/THIRD_PARTY.TXT`).

---

## Installation

### Release Packages and Installer

Tagged releases publish `qbnex_<tag>_win-x64.zip`, `qbnex_<tag>_lnx.tar.gz` (Linux x86_64),
`qbnex_<tag>_lnx-arm64.tar.gz` (Linux on ARM 64-bit), `qbnex_<tag>_osx.tar.gz` (Mac with Apple Silicon),
`qbnex_<tag>_osx-x64.tar.gz` (Mac with an Intel processor) and `qbnex_<tag>_osx-universal.tar.gz` (any Mac:
both processors in each executable, so the programs it builds run on both). Extract to a folder you can write to. Each release also lists the
checksums of its files in `SHA256SUMS.txt`: `sha256sum -c SHA256SUMS.txt --ignore-missing`.

Or download the one-file installer for your system (`qbnex_<tag>_win-x64-setup.exe`,
`qbnex_<tag>_lnx-setup`, `qbnex_<tag>_lnx-arm64-setup`, `qbnex_<tag>_osx-setup`, `qbnex_<tag>_osx-x64-setup`,
`qbnex_<tag>_osx-universal-setup`) and run it. It installs for the current
user without administrator rights: on Windows into `%LOCALAPPDATA%\Programs\QBNex`, added
to your PATH, the Start menu and "Apps & features"; on Linux/macOS into
`~/.local/share/qbnex` with `qb` and `qbnex` linked in `~/.local/bin`.

| Option | Meaning |
| --- | --- |
| `--yes`, `-y` (`/S`, `/SILENT`, `/VERYSILENT`) | Install without asking |
| `--dir <folder>` (`/DIR=<folder>`) | Install folder |
| `--no-path`, `--no-menu` | Leave PATH alone, add no menu entry |
| `--desktop`, `--associate` | Desktop shortcut, "Compile with QBNex" for `.bas` files |
| `--console` | Ask in the terminal instead of a window |
| `--gui` | Show the setup window even when not started from a terminal or a file manager |
| `--uninstall` | Run from the install folder: remove what was installed |

On macOS and Linux make the downloaded installer executable first: `chmod +x <file>`. The
installer and `qb` are not code-signed: SmartScreen may warn on the first run, and macOS
Gatekeeper blocks a file downloaded with a browser until you allow it
(`xattr -d com.apple.quarantine <file>`). Details: [installation manual](docs/manual/en/installation.md).

### Scoop (Windows)

```powershell
scoop bucket add thirawat27 https://github.com/thirawat27/scoop-bucket
scoop install thirawat27/qbnex
```

This puts `qb`, `qbnex`, `qbit`, `qb-fmt`, `qb-lsp` and `qb-dap` on your PATH. Update with
`scoop update qbnex`: the bucket follows each new release on its own, so there is nothing to
re-add.

### Homebrew (macOS and Linux)

```sh
brew install thirawat27/tap/qbnex
```

If Homebrew refuses because the tap is not trusted, run
`brew tap thirawat27/tap && brew trust --formula thirawat27/tap/qbnex` and install again.

This is for Apple Silicon macOS and x86_64 Linux. It puts `qb`, `qbnex`, `qbit`, `qb-fmt`, `qb-lsp` and
`qb-dap` on your PATH. Update with `brew upgrade qbnex`: the tap follows each new release on
its own.

### Build from Source

```bash
git clone https://github.com/thirawat27/QBNex.git
cd QBNex
scripts\setup_win.cmd          # Windows
sh scripts/setup_lnx.sh        # Linux
sh scripts/setup_osx.command   # macOS
```

Linux packages:

```bash
sudo apt-get install gcc libxkbcommon-dev libx11-dev pkg-config  # Debian/Ubuntu
sudo dnf install gcc libxkbcommon-devel libX11-devel pkgconf-pkg-config  # Fedora/RHEL
sudo pacman -S gcc libxkbcommon libx11 pkgconf  # Arch Linux
```

The setup script:
1. Builds the runner `qb-exec` with cargo into `crates/engine/exec/bin/<os>/`, and packs it
   behind the launcher `qb-stub` (`qb-exec.pack`, and `qb-exec-lite.pack` without the GPU
   feature for console programs)
2. Packs `bootstrap/qbnex.qir` into it, giving a stage-0 compiler (`qb-stage0`)
3. Lets stage 0 compile `compiler/qbnex.bas` into `qb` / `qb.exe` in the project root
   (run it as `qb` or `qbnex`) and runs a smoke test
4. Builds the package manager `qbit` next to `qb`, and installs the packages `mlkit` and
   `dataframe` when it can

Setup variables: `QBNEX_QB_EXEC` (use a prebuilt `qb-exec`), `QBNEX_RUST_TARGET`,
`QBNEX_BOOTSTRAP`, `QBNEX_QIR_PACK=ir|native`, `QBNEX_STAGE1_ARGS`, `QBNEX_SKIP_SELFHOST=1`,
`QBNEX_KEEP_STAGE0=1`, `QBNEX_SKIP_PACKAGES=1` (do not install the packages), `QBNEX_GPU=0` (runner without the GPU feature), `QBNEX_PACK=0` (no
packed runners), `QBNEX_CI=1` (Windows: no pause at the end). On macOS,
`QBNEX_RUST_TARGET=x86_64-apple-darwin` builds for Intel Macs and
`QBNEX_RUST_TARGET=universal2-apple-darwin` builds universal executables (Apple Silicon and Intel,
joined with `lipo`).

The developer tools are separate Rust programs:

```bash
cargo build --release -p qb-fmt -p qb-lsp -p qb-dap
```

`scripts/selfhost_fixpoint.cmd` (or `.sh`) checks that the compiler rebuilds itself to
the same QIR and that `bootstrap/qbnex.qir` is up to date. `scripts/reset.cmd` removes
the compiler's build folders, its settings and `qb.exe`.

### Docker

Each release publishes an image for x86_64 and ARM 64-bit:

```bash
docker run --rm -v "$(pwd)":/project ghcr.io/thirawat27/qbnex qb yourfile.bas -o yourfile
```

To build the image from source instead: `docker build -f docker/Dockerfile -t qbnex .`

See the [Docker Guide](#docker-guide) below.

---

## Packages

`qbit`, the package manager, comes with the release bundles, the installer and the Docker
image, next to `qb`. The AI modules (`mlkit`), data frames (`dataframe`), windows with
controls (`formkit`), 2D games (`arcadebox`) and SQL databases (`tuplewood`) are packages:

```text
qbit install mlkit dataframe
```

A program then imports them like the standard library (`'$IMPORT:'tensor'`). A project
can pin its versions in `qbnex.toml` and `qbnex.lock`. Commands, the registry and how to
publish a package: [packages manual](docs/manual/en/packages.md)
([ไทย](docs/manual/th/packages.md)).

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

---

## Usage Guide

### Basic Compilation

```bash
# Compile to an executable (hello.exe or ./hello)
qb hello.bas

# Choose the output file
qb hello.bas -o myprogram.exe

# Compile, then run the program (arguments after -- go to COMMAND$)
qb run hello.bas
qb run hello.bas -- input.txt

# Show warnings too
qb hello.bas -w

# Show compiler version and help
qb --version
qb --help
```

**Command pattern:**
```bash
qb <source.bas> [switches]
qb run <source.bas> [switches] [-- program arguments]
qb web <source.bas> [options]
qb update
qb fmt|lsp|dap [tool options]
```

Exit code 0 means the program compiled (with `run` or `--run`, the exit code is the program's).
`qb web` packs a program to run in a browser and `qb update` installs the newest release.
`qb fmt`, `qb lsp` and `qb dap` start the formatter, the language server and the debug adapter.
One-letter switches can be run together (`-wq` is `-w -q`). A mistyped switch or file name gets
a "Did you mean" with the closest one, and a build shows an Options line with the switches it
took and a "Run it" line with the command that starts the program.

### Compiler Flags Reference

| Flag | Aliases | Description | Example |
|------|---------|-------------|---------|
| `-h` | `--help`, `/?` | Show the help screen | `qb -h` |
| `-v` | `--version` | Show the compiler version (one line) | `qb -v` |
| `-i` | `--info`, `--about` | Show project information: folders, settings file, platform, license, links | `qb -i` |
| `-g` | `--examples` | Show common command lines with what each does | `qb -g` |
| `run <file>` | - | Compile, then run the program (same as `--run`) | `qb run file.bas` |
| `-o <file>` | `--output` | Output file; a name ending in `.qir` writes the QIR text (for qb-web) | `qb file.bas -o myapp.exe` |
| `--emit-ir` | - | Write the QIR text instead of an executable | `qb file.bas --emit-ir -o file.qir` |
| `--native` | - | Link an ordinary executable of machine code (once before: `qb update --native-kit`) | `qb file.bas --native` |
| `--desktop-file` | - | Linux: also write `<name>.desktop` (and the `$EXEICON` icon as `<name>.png`) next to the program | `qb file.bas --desktop-file` |
| `--run` | - | Run the program after a successful build; qb exits with the program's exit code | `qb file.bas --run` |
| `-- <args>` | - | Arguments for the program (`COMMAND$`); the program runs after the build | `qb run file.bas -- a b` |
| `-w` | `--warnings` | Show warnings, and a warning count at the end | `qb file.bas -w` |
| `-Werror` | `--warnings-as-errors`, `--werror` | Treat warnings as blocking diagnostics | `qb file.bas --warnings-as-errors` |
| `-q` | `--quiet` | Quiet mode: no banner or progress (warnings and errors are still shown) | `qb file.bas -q` |
| `-m` | `--no-color` | No colours in the compiler output (also when `NO_COLOR` is set) | `qb file.bas -m` |
| `-k` | `--compact-errors` | Compact diagnostics (detailed ones are the default) | `qb file.bas -k` |
| `-d` | `--verbose-errors` | Detailed diagnostics (the default) plus two source lines before and after each one | `qb file.bas -d` |
| `-e` | `--explicit` | `OPTION _EXPLICIT` for this compilation | `qb file.bas -e` |
| `-s[:setting[=true/false]]` | - | Show or change compiler settings | `qb -s:ignorewarnings=true` |

Detailed diagnostics (`cause`, `example` and related notes) are shown by default:

```bash
qb myprogram.bas                    # detailed diagnostics
qb myprogram.bas -w                 # also warnings
qb myprogram.bas --compact-errors   # headline and source snippet only
qb myprogram.bas -w -o myapp.exe    # warnings and a custom output name
qb myprogram.bas -e -q              # OPTION _EXPLICIT, quiet
```

### Compiler Settings

`qb -s` reads and writes `target/qb-config.ini` in the QBNex folder:

| Setting | `-s` switch | Default | Description |
|---------|-------------|---------|-------------|
| `DebugInfo` | `-s:debuginfo=true/false` | `false` | Accepted for old scripts; no effect |
| `IgnoreWarnings` | `-s:ignorewarnings=true/false` | `false` | Hide warnings even with `-w` or `-Werror` |
| `CheckUpdates` | `-s:checkupdates=true/false` | `true` | Look for a newer release three times a day and say so |

```bash
qb -s                          # show the settings
qb -s:ignorewarnings           # show one setting
qb -s:ignorewarnings=true      # change it
```

```ini
[COMPILER SETTINGS]
IgnoreWarnings=False
CheckUpdates=True
DebugInfo=False 'Managed by qbnex -s
```

### Environment Variables

| Variable | Effect |
| --- | --- |
| `QBNEX_NO_ERROR_DIALOG=1` | Runtime errors go to stderr with exit code 1 instead of the "Unhandled Error" dialog (set it in scripts and CI); without it the dialog is also skipped when stdout or stderr is redirected |
| `QB_JIT=off` / `eager` / `<n>` | No JIT, compile at once, or after n loop iterations |
| `QB_JIT_THREADS=<n>`, `QB_JIT_STATS=1` | JIT compiler threads; JIT statistics on stderr |
| `QB_PROFILE=<file>` | Write the hottest functions and lines to a file at the end |
| `QB_GPU=off` / `vulkan`, `opengl`, `dx12`, `metal` / `verbose` | Never use the GPU (window and 3D fall back to software) / use this graphics interface only / log the choice |
| `QB_GPU_FALLBACK=1` | Use only the software adapter (for example WARP on Windows) |
| `QB_EXEC_DISASM=1` | Print the bytecode the runner made from the QIR on stderr |
| `QBNEX_NATIVE_KIT=<dir>` | Native kit folder used by `qb-exec build --native-link` instead of `native/` next to the runner |
| `QBNEX_INPUT_SCRIPT=<file>` | Feed keyboard, mouse and window events from a script (tests) |
| `QBNEX_FB_CAPTURE=<file>` | Append the display page to the file at each `_DISPLAY` and at the end (conformance tests) |
| `QB_GL=off` | No OpenGL context: `SUB _GL` is not run |
| `QB_AUDIO_DEVICE=null` / `none` | Silent device that keeps time / no audio |
| `QBNEX_LPRINT=<file>` | `LPRINT` appends to a text file |
| `QBNEX_HEADLESS=1` | Graphics programs run without a window (tests) |
| `NO_COLOR` | Compiler output without colours, like `-m` |

---

## Language Extensions

QBNex adds these to QBasic. Existing programs are unaffected: the new words start with `_` or are only recognised where QBasic would have reported a syntax error. Examples with output: [docs/manual/en/language.md](docs/manual/en/language.md).

| Feature | Example | Notes |
| --- | --- | --- |
| `_IIF` | `PRINT _IIF(n > 1, "items", "item")` | Only the chosen value is evaluated. Both values are strings or both are numbers. |
| `_ANDALSO`, `_ORELSE` | `IF i <= UBOUND(a) _ANDALSO a(i) > 0 THEN` | Short-circuit logic, result -1 or 0. |
| String interpolation | `PRINT $"Hello {name$ + "!"}, you are {age%}"` | Numbers are formatted like `LTRIM$(STR$(x))` (`_TOSTR$`). Expressions may contain string literals. `{{` and `}}` are literal braces. |
| `FOR EACH` | `FOR EACH v IN grid()` ... `NEXT` | Every element, first index outermost (any number of dimensions); `v` is a copy of the element. |
| `ENUM` | `ENUM Color` / `Red, Green = 5, Blue` / `END ENUM` | Members become integer `CONST`s, counting up from 0 or from the last `= value`. |
| `TRY` / `CATCH` / `FINALLY` | see below | Built on `ON ERROR`; `CATCH e` stores the error number in `e`. Without `CATCH`, the error is raised again after `FINALLY`. |
| `OPTIONAL` parameters | `SUB Greet (who$, OPTIONAL greeting$ = "Hello")` | Trailing arguments may be left out; the default is any expression valid at the call site. |
| `_CONTINUE` | `IF i MOD 2 = 0 THEN _CONTINUE` | Next iteration of the innermost `FOR`, `DO` or `WHILE`. |
| `$ASSERTS` + `_ASSERT` | `_ASSERT total >= 0, "negative total"` | Checked only when `$ASSERTS` is present. |
| CLASS | `CLASS Dog` ... `END CLASS` | With `'$IMPORT:'qbnex'`; rewritten into TYPEs and procedures (see [OOP Support](#oop-support)). |
| Method syntax | `names.Add "Ann"`, `PRINT names.Count` | On a variable, parameter, array element or field of a TYPE `T` that has no field of that name, `x.Name(args)` calls `T_Name(x, args)` and the statement `x.Name args` calls `T_Name x, args`. Works for your own TYPEs; CLASS methods come first. |

```basic
TRY
    OPEN "data.txt" FOR INPUT AS #1
    LINE INPUT #1, first$
CATCH e
    PRINT "could not read data.txt, error"; e
FINALLY
    CLOSE
END TRY
```

`TRY`, `CATCH`, `FINALLY`, `END TRY`, `ENUM` and `END ENUM` may share a line with other statements (`TRY: x = 1 / d: CATCH e: PRINT e: END TRY`). TRY also works in `$INCLUDE` and `$IMPORT` files.

Planned (not in the compiler yet; the editor tools may already know the words): `x += 1` and the other
augmented assignments, `# comment` lines, `IMPORT module` without the `'$IMPORT:` form,
`FUNCTION name (...) AS type`, array literals, `_THROW`, `_SPLIT`/`_JOIN$`/`_REPLACE$` and the UTF-8
string helpers, built-in `_LIST`/`_DICT`, CLASS virtual dispatch.

---

## Standard Library

The modules are BASIC files in `compiler/stdlib/` with short names in the style of Python and
JavaScript (`List`, `Dict`, `Json_Parse`, `Str_Trim`). `regex`, `hash`, `zip`, `http`, `ws`, `utf8`
and `datetime` call Rust code linked into every runner (`crates/runtime/ext`); they are not in the web
build. Every module reports a failed call through one `LastError` (`""` after a call that worked).
Reference: [docs/manual/en/stdlib.md](docs/manual/en/stdlib.md).

### Importing Modules

The only import form the compiler accepts is the `'$IMPORT:'module'` metacommand. Module names are
flat (`'$IMPORT:'collections'`) and `'$IMPORT:'qbnex'` imports every module. A module may also be
imported on its own, before or after `qbnex`; it is loaded once.

<!-- docs-test: define qbnex -->
```basic
' Import syntax
'$IMPORT:'qbnex'
'$IMPORT:'json'
'$IMPORT:'url'
```

```basic
' Import individual modules
'$IMPORT:'sys'
'$IMPORT:'path'
'$IMPORT:'strings'
'$IMPORT:'collections'
'$IMPORT:'math'
```

The `IMPORT module` form below is **planned** and does not compile yet:

<!-- docs-test: compile-error -->
```basic
' Planned syntax (does not compile yet)
IMPORT qbnex
IMPORT json
IMPORT url
```

An import line may appear anywhere in the main file: each module's declarations are placed
before the program and its procedures after it.

```basic
' Import the whole standard library
'$IMPORT:'qbnex'

' Now you can use List, Dict, Set, Url, Result, Json_*, Str_*, etc.
DIM myList AS List
myList.Add "Hello"
```

```basic
SUB Main ()
    PRINT Sys_Platform
    PRINT Path_Join("root", "demo.txt")
END SUB

'$IMPORT:'sys'
'$IMPORT:'path'
```

```basic
'$IMPORT:'qbnex'

CLASS Dog
    Name AS STRING * 32
    
    CONSTRUCTOR (petName AS STRING)
        ME.Name = petName
    END CONSTRUCTOR
END CLASS
```

| Module | Import | Contents |
|--------|--------|----------|
| All | `'$IMPORT:'qbnex'` | Every module below in one import, plus CLASS support (`compiler/stdlib/qbnex.bas`) |
| Core | `'$IMPORT:'core'` | `LastError`; every other module imports it |
| Collections | `'$IMPORT:'collections'` | `List`, `Dict` and `Set` of strings: `l.Add`, `l.Get(i)`, `l.Join`, `d.Set`, `d.Get(key$)`, `s.Has`, ... |
| Strings | `'$IMPORT:'strings'` | `Str_Has`, `Str_Replace`, `Str_Trim`, `Str_PadLeft`, `Str_Repeat`, ... |
| JSON | `'$IMPORT:'json'` | RFC 8259 JSON: `Json_Parse`, `Json_Str(root, "users[0].name")`, `Json_Object`, `Json_SetStr`, `Json_Stringify`, ... |
| URL | `'$IMPORT:'url'` | `Url` TYPE (`u.Parse`, `u.Query`, `u.SetQuery`, `u.Format`), `Url_Encode`, `Url_Decode`, `Url_Resolve`, ... |
| Paths, CSV | `path`, `csv` | `Path_Join`, `Path_Base`, `Path_Dir`, `Path_Ext`, ...; `Csv_Row`, `Csv_Parse` (a row is a `List`) |
| System | `sys` | `Sys_Platform`, `Sys_Env`, `Sys_Home`, `Sys_ArgCount`, `Sys_Arg` |
| Math, results | `math`, `result` | `Math_Clamp`, `Math_Radians`, ...; the `Result` TYPE |
| Rust-backed | `regex`, `hash`, `zip`, `http`, `ws`, `utf8`, `datetime` | `Regex_Find`, `Hash_Sha256`, `Base64_Encode`, `Zip_Read`, `Http_Get`, `Ws_Connect`, `Utf8_Len`, `Date_Now`, ... (not in the web build) |
| Native plumbing | `ext` | Shared code of the Rust-backed modules |
| OOP | `oop.class`, `oop.interface` | Class registry used by CLASS |

The library TYPEs take [method syntax](#language-extensions): `l.Add "a"` is the call
`List_Add l, "a"` and `l.Count` is `List_Count(l)`. Both forms work.

### Working with Modules

**Example: Using Collections**
```basic
'$IMPORT:'qbnex'

SUB Demo_Collections ()
    DIM modules AS List
    DIM features AS Set
    DIM history AS List
    DIM report AS List

    ' Add items
    modules.Add "collections"
    modules.Add "strings"
    modules.Add "sys"

    features.Add "OOP"
    features.Add "Collections"
    features.Add "OOP"

    history.Add "init"
    history.Add "ready"

    ' Build report
    report.Add "Loaded modules:"
    report.Add "  " + modules.Join(", ")
    report.Add "First module: " + modules.Get(0)
    report.Add "Set members: " + features.Join(" | ")
    report.Add "Latest step: " + history.Pop

    PRINT report.Join(CHR$(10))
END SUB
```

**Example: Using System Modules**
```basic
SUB Demo_System ()
    PRINT "Platform: "; Sys_Platform
    PRINT "64-bit: "; Sys_Is64Bit
    PRINT "Home: "; Sys_Home
    PRINT "Joined path: "; Path_Join(Sys_Home, "qbnex", "demo", "output.txt")
    PRINT "File name: "; Path_Base("src/stdlib/demo.bas")
    PRINT "Arg count: "; Sys_ArgCount
    PRINT "Date ISO: "; Date_Iso(Date_Now)
END SUB

'$IMPORT:'sys'
'$IMPORT:'path'
'$IMPORT:'datetime'
```

**Example: Using I/O Modules**
```basic
SUB Demo_Data ()
    DIM metadata AS Dict
    DIM outcome AS Result
    DIM o AS INTEGER

    metadata.Set "name", "QBNex"
    metadata.Set "layer", "stdlib"

    PRINT "Dict count: "; metadata.Count
    PRINT "Dict name: "; metadata.Get("name")

    o = Json_Object
    FOR i = 0 TO metadata.Count - 1
        Json_SetStr o, metadata.Key(i), metadata.Value(i)
    NEXT i
    Json_SetStr o, "status", "ok"
    PRINT "JSON sample: "; Json_Stringify(o)
    Json_Free o

    outcome.Ok "stable"
    PRINT "Result failed: "; outcome.Failed
    PRINT "Result value: "; outcome.Value
END SUB

'$IMPORT:'qbnex'
```


### Collection Libraries

The examples below start with `'$IMPORT:'qbnex'` (or `'$IMPORT:'collections'`). All collections hold
strings; store a number as `STR$(n)` and read it back with `VAL`. A new variable is ready to use (no
Init call). A copy (`b = a`) is the same collection, as in Python. `Free` gives the memory back
early; otherwise it lasts until the program ends.

#### List (`collections`)
Dynamic array, like a Python list. Indexes start at 0; a negative index counts from the end
(`-1` is the last item). With `Pop$` it is also a stack, and with `Pop$(0)` a queue.

- `l.Add item$` · `l.Insert index&, item$` · `l.Set index&, item$` · `l.RemoveAt index&` · `l.Remove item$`
- `l.Get(index&)` (`""` outside the list) · `l.Pop` / `l.Pop(index&)` · `l.Count`
- `l.IndexOf(item$)` (`-1` when missing) · `l.Has(item$)`
- `l.Join(sep$)` (default `", "`) · `l.Split text$, sep$` (default `","`)
- `l.Sort` (`l.Sort -1` descending) · `l.Reverse` · `l.Clear` · `l.Free`

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
DIM fruits AS List
fruits.Add "Cherry"
fruits.Add "Apple"
fruits.Add "Banana"
fruits.Sort

PRINT "Items:"; fruits.Count
PRINT "All: "; fruits.Join(", ")
PRINT "Last: "; fruits.Get(-1)
' Output: Items: 3
' Output: All: Apple, Banana, Cherry
' Output: Last: Cherry

DIM history AS List                 ' a stack
history.Add "init": history.Add "registry": history.Add "ready"
PRINT "Latest: "; history.Pop
' Output: Latest: ready

DIM loadOrder AS List               ' a queue
loadOrder.Add "core": loadOrder.Add "collections"
PRINT "Next: "; loadOrder.Pop(0)
' Output: Next: core
```

#### Set (`collections`)
Set of unique strings, backed by a `List`: lookups are a linear search and the insertion order is kept.

- `s.Add item$` (a duplicate is ignored) · `s.Remove item$` · `s.Clear` · `s.Free`
- `s.Has(item$)` · `s.Count` · `s.Join(sep$)`

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
DIM features AS Set
features.Add "OOP"
features.Add "Collections"
features.Add "OOP"  ' Duplicate, ignored

PRINT "Members: "; features.Join(" | ")
PRINT "Count:"; features.Count
' Output: Members: OOP | Collections
' Output: Count: 2
```

#### Dictionary (`collections`)
`Dict`: key-value store with string keys, like a Python dict; keys keep the order they were added in.

- `d.Set key$, value$` · `d.Remove key$` · `d.Clear` · `d.Free`
- `d.Get(key$)` (`""` when missing) or `d.Get(key$, fallback$)` · `d.Has(key$)` · `d.Count`
- `d.Key(index&)` · `d.Value(index&)` (0-based, in insertion order)

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
DIM metadata AS Dict
metadata.Set "name", "QBNex"
metadata.Set "layer", "stdlib"
metadata.Set "kind", "compiler"

PRINT "Name: "; metadata.Get("name")
PRINT "Owner: "; metadata.Get("owner", "nobody")
PRINT "Count:"; metadata.Count
' Output: Name: QBNex
' Output: Owner: nobody
' Output: Count: 3
```

### String Libraries

#### Text Utilities (`strings`)

Like Python's str methods. Splitting a text into parts and joining them are `l.Split` and
`l.Join` of a `List`; to build a long text, add the pieces to a `List` and `Join$` them.

- `Str_Has(text$, part$)` · `Str_StartsWith(text$, prefix$)` · `Str_EndsWith(text$, suffix$)`
- `Str_Replace(text$, find$, replacement$)` (every match) · `Str_Trim(text$)` (spaces, tabs and line breaks)
- `Str_PadLeft(text$, size&, fill$)` · `Str_PadRight(text$, size&, fill$)` · `Str_Repeat(text$, count&)`

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
PRINT Str_PadRight("QBNex", 10, ".")
' Output: QBNex.....

PRINT Str_PadLeft("123", 8, "0")
' Output: 00000123

PRINT Str_Replace("a-b-c", "-", "+")
' Output: a+b+c
```

#### Regular Expressions (`regex`)

Like Python's re, with Rust regex syntax (`\d \w \s`, classes, groups, `(?<name>...)`, `(?i)`; no
backreferences or look-around). Positions are 1-based bytes like `INSTR`. A bad pattern gives `0` or
`""` and `LastError` says why.

- `Regex_Test(pattern$, text$)` · `Regex_Find(pattern$, text$[, start&])`, then `Regex_Group(n)` and `Regex_Pos`
- `Regex_Replace(pattern$, text$, replacement$[, firstOnly&])` (`$1`, `${name}`)
- `Regex_Split pattern$, text$, parts` · `Regex_FindAll pattern$, text$, found` (into a `List`)

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
m$ = Regex_Find("(\w+)@(\w+)", "mail ann@example now")
PRINT m$; " user="; Regex_Group(1); " at"; Regex_Pos
' Output: ann@example user=ann at 6

DIM found AS List
Regex_FindAll "\d+", "1 apple, 22 pears, 333 plums", found
PRINT found.Join(" ")
' Output: 1 22 333
```

#### UTF-8 Text (`utf8`)

BASIC strings are bytes; these functions treat them as UTF-8 text, character by character.

- `Utf8_Len(text$)` · `Utf8_Mid(text$, start&[, count&])` · `Utf8_Left` · `Utf8_Right`
- `Utf8_Upper` · `Utf8_Lower` · `Utf8_Normalize(text$[, "NFC"|"NFD"|"NFKC"|"NFKD"])` · `Utf8_IsValid`
- `Utf8_Asc(text$[, index&])` · `Utf8_Chr(codePoint&)` · `Utf8_FromCp437` · `Utf8_ToCp437`

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
s$ = "สวัสดี"
PRINT Utf8_Len(s$); LEN(s$)
' Output:  6  18

PRINT Utf8_Upper("straße")
' Output: STRASSE
```

### I/O Libraries

#### Path Utilities (`path`)

Like Python's os.path. `/` and `\` are both accepted; results use the separator of the computer.

- `Path_Join(a$, b$[, c$, d$])` · `Path_Normalize(path$)` · `Path_Sep`
- `Path_Base(path$)` · `Path_Dir(path$)` · `Path_Ext(path$)` · `Path_Stem(path$)` · `Path_Exists(path$)`

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
PRINT Path_Join("src", "stdlib", "demo.bas")
' Output: src/stdlib/demo.bas (on Windows: src\stdlib\demo.bas)

PRINT Path_Base("src/stdlib/demo.bas")
' Output: demo.bas

PRINT Path_Ext("src/stdlib/demo.bas")
' Output: .bas
```

#### CSV (`csv`)

One CSV row (RFC 4180) to and from a `List`, like Python's csv module.

- `Csv_Row(row[, sep$])`: the fields of a `List` as one line; a field that holds the separator, a quote or a line break is quoted
- `Csv_Parse row, text$[, sep$]`: the fields of a line back in the `List`

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
DIM row AS List
row.Add "Alice": row.Add "100": row.Add "a,b"
PRINT Csv_Row(row)
' Output: Alice,100,"a,b"

Csv_Parse row, "name,score,status"
PRINT row.Count; row.Get(2)
' Output:  3 status
```

#### JSON (`json`)

RFC 8259 JSON, like Python's json. A value is a handle (a `LONG`, 0 = none). Values are read
with a path of names and 0-based indexes: `"user.tags.0"` or `"items[2].id"`. Objects keep the
order of their members.

- `Json_Parse(text$)` (0 on error: `LastError`, `Json_ErrorPos`) · `Json_Free v` · `Json_FreeAll`
- `Json_Str(v, path$)` (`""` when missing) · `Json_Num` · `Json_Bool` · `Json_Type` (`"object"`, `"array"`, ...) · `Json_Has` · `Json_Count` · `Json_Key(v, index[, path$])` · `Json_Get`
- `Json_Object` · `Json_Array` · `Json_SetStr o, key$, text$` (also `Json_SetNum`, `Json_SetBool`, `Json_SetNull`, `Json_Set o, key$, value`) · `Json_Remove o, key$`
- `Json_PushStr a, text$` (also `Json_PushNum`, `Json_PushBool`, `Json_Push a, value`)
- `Json_Stringify(v)` · `Json_Stringify(v, indent)` (pretty-printed)

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
DIM root AS INTEGER, o AS INTEGER, tags AS INTEGER
text$ = Str_Replace("{'name': 'QBNex', 'tags': ['basic', 'rust']}", "'", CHR$(34))
root = Json_Parse(text$)
PRINT Json_Str(root, "name"); " "; Json_Str(root, "tags[1]"); Json_Count(root, "tags")
' Output: QBNex rust 2

o = Json_Object
Json_SetStr o, "name", "QBNex"
Json_SetNum o, "stars", 5
tags = Json_Array: Json_PushStr tags, "basic": Json_Set o, "tags", tags
PRINT Json_Stringify(o)
' Output: {"name":"QBNex","stars":5,"tags":["basic"]}
```

#### URL (`url`)

Like JavaScript's URL object and Python's urllib.parse (RFC 3986). The `Url` TYPE has the fields
`href`, `protocol`, `username`, `password`, `hostname`, `port` (a `LONG`), `pathname`, `search`,
`hash`, `host` and `origin`.

- `u.Parse text$` · `u.Format` · `u.Query(key$)` (decoded) · `u.SetQuery key$, value$`
- `Url_Encode(text$)` · `Url_Decode(text$)` · `Url_Resolve(base$, relative$)`
- `Url_ToPath(fileUrl$)` · `Url_FromPath(path$)`

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
DIM u AS Url
u.Parse "https://Example.com:8080/a/b.txt?q=1&s=a+b#top"
PRINT u.hostname; u.port; u.pathname
' Output: example.com 8080 /a/b.txt

PRINT u.Query("s")
' Output: a b

PRINT Url_Resolve("http://a/b/c/d", "../g")
' Output: http://a/b/g
```

#### Hashes, ZIP, HTTP and WebSockets (`hash`, `zip`, `http`, `ws`)

- `Hash_Sha256(s$)` · `Hash_Sha512` · `Hash_Sha1` · `Hash_Md5` (lower-case hex) · `Hash_Crc32(s$)`
- `Base64_Encode(s$[, urlSafe&])` · `Base64_Decode(b$)` · `Hex_Encode(s$)` · `Hex_Decode(h$)`
- `Zip_List archive$, names` (a `List`) · `Zip_Read(archive$, member$)` · `Zip_Extract archive$, folder$`
- `z& = Zip_Create(archive$)` · `Zip_Write z&, member$, text$` · `Zip_AddFile z&, member$, file$` · `Zip_AddFolder z&, member$` · `Zip_Close z&`
- `Http_Get(url$[, timeoutMs&])` · `Http_Post(url$, body$[, contentType$])` · `Http_Request(method$, url$, body$, headers$)` return the body; `Http_Status` (-1 when no answer came back, see `LastError`) · `Http_Header(name$)` · `Http_Headers`
- `c& = Ws_Connect(url$[, headers$])` for `ws://` and `wss://` · `Ws_Send c&, text$` · `Ws_SendBinary` · `Ws_Receive(c&)` (`""` at once when nothing came) · `Ws_Wait(c&, ms)` · `Ws_Open(c&)` · `Ws_CloseCode` · `Ws_Close c&`

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
PRINT Hash_Sha256("abc")
' Output: ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad

PRINT Base64_Encode("hello"); " "; Hex_Encode("AZ")
' Output: aGVsbG8= 415a

z& = Zip_Create("demo.zip")
Zip_Write z&, "hello.txt", "hello"
Zip_Close z&
PRINT Zip_Read("demo.zip", "hello.txt")
' Output: hello
```

<!-- docs-test: skip needs the network -->
```basic
page$ = Http_Get("https://example.com/")
IF Http_Status <> 200 THEN PRINT "failed:"; Http_Status; LastError ELSE PRINT LEN(page$); "bytes"
PRINT Http_Header("content-type")
```

### System Libraries

#### Environment (`sys`)

The computer and the command line, like Python's sys and os.environ.

- `Sys_Platform`: `"windows"`, `"linux"`, `"macos"` or `"unknown"`
- `Sys_Is64Bit` (-1 or 0) · `Sys_Home`
- `Sys_Env(name$)` or `Sys_Env(name$, fallback$)` · `Sys_HasEnv(name$)`

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
PRINT "Platform: "; Sys_Platform
PRINT "64-bit: "; Sys_Is64Bit
PRINT "Home: "; Sys_Home
' Output (Linux):
' Platform: linux
' 64-bit: -1
' Home: /home/user
```

#### Arguments (`sys`)

- `Sys_ArgCount` · `Sys_Arg(index&)` or `Sys_Arg(index&, fallback$)`

Arguments count from 1 (`Sys_Arg` returns `fallback$`, default `""`, when there is no such argument); `Sys_Arg(0)` is the program itself.

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
PRINT "Argument count: "; Sys_ArgCount
FOR i = 1 TO Sys_ArgCount
    PRINT "Arg "; i; ": "; Sys_Arg(i)
NEXT i
```

#### DateTime (`datetime`)

A point in time is a `DOUBLE`: milliseconds since 1970-01-01 00:00:00 UTC, like JavaScript's
`Date.now()`. Every function works in UTC; give `-1` as the last (`local`) argument for the
computer's time zone. Invalid input gives NaN (`Date_IsValid(t#) = 0`) and sets `LastError`.

- `Date_Now` · `Date_Make(year&, month&, day&[, hour&, minute&, second&, ms&, local&])` (month 1 to 12)
- `Date_Parse(text$[, pattern$, local&])`: ISO 8601 / RFC 3339, or the strftime `pattern$`
- `Date_Iso(t#[, local&])` · `Date_Format(t#[, pattern$, local&])` (`%Y %m %d %H %M %S %A %B %z ...`)
- `Date_Year`, `Date_Month`, `Date_Day`, `Date_Hour`, `Date_Minute`, `Date_Second`, `Date_Millisecond`, `Date_Weekday` (0 = Sunday), `Date_YearDay`, `Date_IsoWeek`
- `Date_AddDays(t#, days#)` · `Date_DiffDays(a#, b#)` · `Date_Offset(t#)` (seconds the local zone is ahead of UTC)

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
t# = Date_Make(2024, 3, 5, 7, 8, 9)
PRINT "ISO: "; Date_Iso(t#)
PRINT "In 30 days: "; Date_Format(Date_AddDays(t#, 30), "%d/%m/%Y")
PRINT "Weekday:"; Date_Weekday(t#)
PRINT "Now: "; Date_Iso(Date_Now, -1)
' Output:
' ISO: 2024-03-05T07:08:09.000Z
' In 30 days: 04/04/2024
' Weekday: 2
' Now: 2026-04-13T19:30:00.000+07:00
```

### Math & Error Handling

#### Numeric Utilities (`math`)

- `Math_Min(a#, b#)` · `Math_Max(a#, b#)` · `Math_Clamp(x#, low#, high#)` · `Math_Lerp(a#, b#, t#)`
- `Math_Radians(degrees#)` · `Math_Degrees(radians#)` · `Math_Pi`

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
PRINT Math_Clamp(15#, 0#, 10#)
' Output: 10

PRINT Math_Clamp(5#, 0#, 10#)
' Output: 5
```

#### Result Type (`result`)
A value or an error, returned from your own SUBs instead of raising `ERROR`. Read the fields
`Failed` (-1 or 0), `Value`, `Message` and `Code` directly; the SUBs set them.

- `r.Ok [value$]` - Success with a value (clears an earlier error)
- `r.Fail message$[, code&]` - An error with a message and a code (default 1)
- `r.Context where$` - Puts `where: ` in front of the message of an error, to say where it happened

**Example:**
<!-- docs-test: prepend qbnex -->
```basic
DIM outcome AS Result
DIM startup AS Result

outcome.Ok "stable"
IF NOT outcome.Failed THEN PRINT "Success: "; outcome.Value
' Output: Success: stable

LoadSettings startup
IF startup.Failed THEN
    startup.Context "while starting application"
    PRINT "Error"; startup.Code; startup.Message
END IF
' Output: Error 53 while starting application: settings.json is missing

SUB LoadSettings (r AS Result)
    IF _FILEEXISTS("settings.json") = 0 THEN r.Fail "settings.json is missing", 53: EXIT SUB
    r.Ok "loaded"
END SUB
```

### OOP Support

QBNex supports object-oriented programming with classes, inheritance, and interfaces.

**Class Declaration:**
```basic
'$IMPORT:'qbnex'

CLASS Animal
    Name AS STRING * 32
    Age AS INTEGER

    CONSTRUCTOR (petName AS STRING, petAge AS INTEGER)
        ME.Name = petName
        ME.Age = petAge
    END CONSTRUCTOR

    FUNCTION Describe$ ()
        Describe$ = RTRIM$(ME.Name) + " (age " + STR$(ME.Age) + ")"
    END FUNCTION
END CLASS
```

**Inheritance:**
<!-- docs-test: skip continues the CLASS Animal example above -->
```basic
CLASS Dog EXTENDS Animal
    Breed AS STRING * 32

    CONSTRUCTOR (petName AS STRING, petAge AS INTEGER, petBreed AS STRING)
        ME.Name = petName
        ME.Age = petAge
        ME.Breed = petBreed
    END CONSTRUCTOR

    FUNCTION Bark$ ()
        Bark$ = "Woof!"
    END FUNCTION
END CLASS
```

Constructors are not inherited: a derived class's `CONSTRUCTOR` sets the base fields itself.
Fields and methods of the base class are inherited.

**Using Classes:**

A `CONSTRUCTOR` becomes the SUB `__QBNEX_<Class>_CTOR (self AS <Class>, ...)`; call it with
the object as the first argument. A method call needs brackets, also without arguments.

<!-- docs-test: skip continues the CLASS example above -->
```basic
DIM pet AS Dog
__QBNEX_Dog_CTOR pet, "Buddy", 3, "Collie"

PRINT "Name: "; RTRIM$(pet.Name)
PRINT "Describe: "; pet.Describe$()
PRINT "Sound: "; pet.Bark$()
```

**Interfaces:**
<!-- docs-test: skip fragment of a CLASS header -->
```basic
IMPLEMENTS IPet
' Class implements IPet interface
' Can be checked with QBNEX_Implements&()
```

**Runtime OOP API:**
- `QBNEX_RegisterClass&(className$, baseClassID&)` - Register class
- `QBNEX_FindClass&(className$)` - Find class by name
- `QBNEX_RegisterMethod(classID, methodName$, slot)` - Register method
- `QBNEX_RegisterInterface(classID, interfaceName$)` - Register interface
- `QBNEX_ObjectInit(header, classID)` - Initialize object
- `QBNEX_ObjectClassName$(header)` - Get object class name
- `QBNEX_ObjectIs&(object, className$)` - Check inheritance
- `QBNEX_Implements&(classID, interfaceName$)` - Check interface
- `QBNEX_FindMethodSlot&(classID, methodName$)` - Find method slot

**Example:**
<!-- docs-test: skip continues the CLASS example above -->
```basic
DIM pet AS Dog
__QBNEX_Dog_CTOR pet, "Buddy", 3, "Collie"

PRINT "Class: "; QBNEX_ObjectClassName$(pet.Header)
PRINT "Is Animal: "; QBNEX_ObjectIs&(pet.Header, "Animal")
PRINT "Is Dog: "; QBNEX_ObjectIs&(pet.Header, "Dog")
PRINT "Has IPet: "; QBNEX_Implements&(pet.Header.ClassID, "IPet")
```


---

## Developer Tools

| Command | Program | What it does |
| --- | --- | --- |
| `qbnex fmt [options] [files]` | `qb-fmt` | Formatter: keyword case, block indentation, spacing. `-w` rewrites files, `--check` exits 1 when a file would change. Comments, strings, `DATA` and metacommands are never changed. |
| `qbnex lsp` | `qb-lsp` | Language server on stdin/stdout: diagnostics, outline, go to definition, references and rename across `$INCLUDE` files, symbols of the whole workspace, parameter help, highlights, folding, hover, completion, formatting. |
| `qbnex dap` | `qb-dap` | Debug adapter on stdin/stdout: compiles with `qb` and runs on the VM with breakpoints, stepping and variables. |
| VS Code extension | `packaging/vscode` | Syntax highlighting, the language server, the formatter and the debugger (F5). |
| `qb web file.bas [options]` | `qb-web-pack` | Packs a program into a page that runs in a browser; `-r` serves it and opens the browser. |
| `qb update` | `qb-update` | Finds, verifies and installs a newer release. |
| `qbit <command>` | `qbit` | Package manager: see [Packages](#packages). |
| `qb file.bas -o file.qir` | `crates/web` | QIR for the WebAssembly build of the runner, which runs programs in a browser. |

`qbnex fmt|lsp|dap` (and `qb.cmd fmt|lsp|dap` on Windows) finds the tools next to `qb`,
then in `target/release` or `target/debug` of the checkout, then on `PATH`. Build them with
`cargo build --release -p qb-fmt -p qb-lsp -p qb-dap`; release bundles include them.
Details: [commands](docs/manual/en/commands.md), [VS Code and tools](docs/manual/en/vscode.md),
[web build](docs/manual/en/web.md).

---

## Docker Guide

Each release publishes `ghcr.io/thirawat27/qbnex` for `linux/amd64` and `linux/arm64`, made
from the release's Linux downloads on Ubuntu 22.04. Tags: the version (`<major>.<minor>.<patch>`),
its minor and major line (`<major>.<minor>`, `<major>`) and `latest`. In the image `qb` and `qbnex` are on PATH, the work folder
is `/project`, and the container runs as the non-root user `qbnex` (uid 1000), so files it writes
into a mounted folder belong to uid 1000.

`docker/Dockerfile` builds a smaller image from source (Ubuntu 22.04 pinned by digest; Rust 1.101.0
from a checksum-verified rustup-init, plus the Linux build packages): the compiler, its standard
library and `qbit`, without the tools behind `qb fmt`, `lsp`, `dap`, `web` and `update`, and
without the example programs. The examples below use the
name `qbnex` for an image built that way; put `ghcr.io/thirawat27/qbnex` in its place to use the
published one.

```bash
# Build the image from source (the build context is the repository root)
docker build -f docker/Dockerfile -t qbnex .

# Compile a program in the current folder
docker run --rm -v "$(pwd)":/project qbnex qb yourfile.bas -o yourfile   # Linux/macOS
docker run --rm -v "${PWD}:/project" qbnex qb yourfile.bas -o yourfile   # PowerShell
docker run --rm -v "%cd%:/project" qbnex qb yourfile.bas -o yourfile     # cmd.exe

# Run the result inside the container
docker run --rm -v "$(pwd)":/project qbnex ./yourfile
```

Without `-o` the executable goes next to the source file under `/project`. Without arguments the
image prints `qb --help`.

**Docker Compose** (`docker/docker-compose.yml`) defines two services that mount the repository root
on `/project` and pass `DISPLAY` (they use the default bridge network: programs can connect out; publish a
port with `ports:` for a program that listens):

```bash
QBNEX_UID=$(id -u) QBNEX_GID=$(id -g) docker compose -f docker/docker-compose.yml build
docker compose -f docker/docker-compose.yml run --rm qbnex qb yourfile.bas -o yourfile
docker compose -f docker/docker-compose.yml run --rm qbnex-dev        # bash in the dev image
```

The `qbnex-dev` service uses `docker/Dockerfile.dev`: one stage that keeps the cargo build cache,
starts `bash`, and runs as a user with the uid/gid given by `QBNEX_UID` / `QBNEX_GID` (default 1000),
so files it writes into the repository belong to you.

**Graphics programs** need an X server on the host:

```bash
xhost +local:docker                                  # Linux
docker run --rm -e DISPLAY=$DISPLAY -v /tmp/.X11-unix:/tmp/.X11-unix \
    -v "$(pwd)":/project qbnex ./graphics
```

On macOS use XQuartz ("Allow connections from network clients", then `DISPLAY=host.docker.internal:0`);
on Windows an X server such as VcXsrv with access control disabled. Programs that only need the
screen contents can run without a window with `-e QBNEX_HEADLESS=1`.

**Network programs** (`_OPENHOST`, `_OPENCLIENT`): use `--network host` (Linux) or publish the
port with `-p 8080:8080`.

**Sound** is not passed into the container; programs run on the silent audio device there.

---

## Compilation Pipeline

```
┌─────────────────┐
│  BASIC Source   │  (yourfile.bas, UTF-8 or CP437)
└────────┬────────┘
         ▼
┌─────────────────┐
│   Pre-pass      │  $INCLUDE, $IF/$LET, '$IMPORT modules, DEF FN, CLASS lowering
└────────┬────────┘
         ▼
┌─────────────────┐
│  QIR emission   │  Translate BASIC to QIR (text IR, docs/dev/qir.md),
│                 │  written to target/qb-temp/program.qir
└────────┬────────┘
         ▼
┌─────────────────┐
│   Packaging     │  Launcher + packed runner qb-exec, then the QIR
│                 │  compressed (or a linked native executable with
│                 │  --native)
└────────┬────────┘
         ▼
┌─────────────────┐
│   Executable    │  yourfile.exe (Windows), ./yourfile (Linux/macOS)
│                 │  qb-exec runs the QIR on its VM and JIT
└─────────────────┘
```

**Pre-pass.** The compiler reads the source, inlines `$INCLUDE` files, evaluates `$IF`/`$LET`,
resolves `'$IMPORT` lines (module declarations go before the program, procedures after it, so
diagnostics still name the module file and line), rewrites `DEF FN` and CLASS into ordinary
procedures, and records variables, procedures and types.

<!-- docs-test: skip needs mylib.bas -->
```basic
'$IMPORT:'qbnex'
'$INCLUDE:'mylib.bas'

$LET DEBUG_MODE = 1
$IF DEBUG_MODE = 1 THEN
    PRINT "Debug mode enabled"
$END IF
```

**QIR emission.** Each statement is checked and lowered to QIR: typed registers, loads and stores
of variables, calls into the runtime (`rt PRINTS`, `rt SCREEN`, ...), labels and branches.
Procedures the program cannot reach (most of an imported module, as a rule) are checked but left
out of the QIR. The QIR
of the last build stays in `target/qb-temp/program.qir` in the QBNex folder (each running
compiler uses its own `target/qb-temp<N>` folder). A statement the QIR back end does not cover
stops the build with `QIR: unsupported: line N: ...`.

**Packaging and execution.** The output is the launcher `qb-stub` with the prebuilt runner
`qb-exec` packed behind it (`crates/engine/exec/bin/<os>/qb-exec.pack`, brotli), followed by the
QIR text as a zlib stream, its lengths (u64, little endian) and the tag `QBNEXIZ0` (layout:
`crates/engine/payload`). The launcher unpacks the runner once per runner build into the user's
cache folder (`%LOCALAPPDATA%\QBNex\runners`, `~/.cache/qbnex/runners`,
`~/Library/Caches/QBNex/runners`) and runs it from there in the program's own process: on Windows
the runner is a library that the launcher loads, on Linux and macOS it takes over the launcher's
process. The runner reads the payload from the program file, validates it,
lowers it to bytecode and runs it on a register VM; hot functions are compiled by the Cranelift
JIT (`QB_JIT`). The runtime (window, graphics, sound, files, network) is the Rust crate
`qb-runtime` with `qb-audio`, `qb-gpu` and `qb-ext`. On Windows a window program without
`$CONSOLE` is made a GUI executable, so no empty console opens next to its window; `$CONSOLE`
and `$CONSOLE:ONLY` programs stay console executables. With
`--native`, `qb` links an ordinary executable with the native kit instead.

**Sizes and speed.** A small program compiles quickly; compile time grows with the size of the
program. Every program carries the packed runner (with graphics, sound, network and the JIT)
plus its compressed QIR: on Windows x64 a hello world is about 4.8 MB and a window or 3D program
about 6.2 MB (a copy of the runner is 19.5 MB). A console program that uses no 3D gets the runner
built without the GPU back end (`qb-exec-lite.pack`). The program runs as fast as with a copy of
the runner. A small console program starts and ends in about 16 ms on the Windows development
machine; the first start after a new runner build unpacks it (a tenth of a second,
plus a virus scan of the new file). `QBNEX_PACK=0` at setup writes a copy of the runner instead.

---

## Diagnostics

**Build screen** (in colour the logo shades from periwinkle through sky blue and mint to light
green; the progress bar is redrawn in place):
```
   ██████╗ ██████╗ ███╗   ██╗███████╗██╗  ██╗
  ██╔═══██╗██╔══██╗████╗  ██║██╔════╝╚██╗██╔╝
  ██║   ██║██████╔╝██╔██╗ ██║█████╗   ╚███╔╝
  ██║▄▄ ██║██╔══██╗██║╚██╗██║██╔══╝   ██╔██╗
  ╚██████╔╝██████╔╝██║ ╚████║███████╗██╔╝ ██╗
   ╚══▀▀═╝ ╚═════╝ ╚═╝  ╚═══╝╚══════╝╚═╝  ╚═╝

  ⚡ QBNex Compiler v<version>  ·  BASIC → QIR → executable
  📄 Source  C:\work\hello.bas

  🔨 Building  ████████████████████████████████ 100%  12 lines

  ✅ Build complete: C:\work\hello.exe  (0.3 s)
```

With `-m` (or `NO_COLOR` set) the banner is drawn with letters and the rest prints in plain ASCII:
```
Preparing build files... [########################################] 100%

Build complete: hello.exe
```

**A compile error** (detailed form, the default; `qb C:\work\app.bas -m`):
```
[x] QBNex :: Error [E1106]  IF statement is missing THEN or GOTO
  [@] C:\work\app.bas(42,26)
  [#] source
    42 | IF score > 10 PRINT "win"
       |                          ^ add THEN here
  [>] next     Add THEN after the IF condition. If you intended a jump, use IF condition GOTO label.
  [::] flow    Legacy Frontend :: syntax validation -> file: C:\work\app.bas
  [.] detail   Expected IF expression THEN/GOTO
  [>>] while   IF SCORE > 10 PRINT "win"
  [!] cause    The compiler parsed an IF condition but never found THEN or GOTO to finish the statement.
  [+] example  IF score > 10 THEN PRINT "win"

[x] QBNex :: Build Halted   1  blocking diagnostic(s)
[::] QBNex :: Flow   fix the first blocking diagnostic first; later ones may be follow-on effects.
```

`-k` / `--compact-errors` hides the `[^] where`, `[.] detail`, `[>>] while`, `[!] cause` and
`[+] example` notes and the closing flow hint; `-d` / `--verbose-errors` adds the two source lines before and after the one quoted.

| Marker | Meaning |
|--------|---------|
| `[x]` | Error diagnostic |
| `[!!]` | Fatal diagnostic |
| `[~]` | Warning diagnostic |
| `[i]` | Informational diagnostic |
| `[@]` | File location (`file(line,column)`) |
| `[#]` | Source snippet |
| `[>]` | Next action / fix hint |
| `[::]` | Phase and flow summary |
| `[*]` | Active compiler configuration note |
| `[=]` | Repeated diagnostic or hidden duplicate summary |
| `[^]` | Detailed location context |
| `[.]` | Detailed note |
| `[>>]` | Detailed in-progress context |
| `[!]` | Cause note |
| `[+]` | Example or corrected form |
| `[ok]` | Build finished without blocking diagnostics |

**Runtime errors.** An unhandled runtime error in an interactive console shows the classic
"Unhandled Error #n ... Continue?" dialog. With redirected output or `QBNEX_NO_ERROR_DIALOG=1` it
prints one line to stderr and the program ends with exit code 1. An error in an `$INCLUDE` file
names that file and line.

---

## Testing & Verification

| Suite | Command | What it checks |
| --- | --- | --- |
| Rust unit and integration tests | `cargo test --workspace` (or `-p qb-runtime`, `-p qb-exec`, ...) | Runtime, VM, JIT, FFI, tools |
| Conformance | `cargo run --release -p qbnex-conformance` | Compiles every program in `tests/conformance/cases/` with the built `qb` and compares the output with the golden files |
| Smoke scripts | `tests\smoke\<name>_smoke.cmd` / `sh tests/smoke/<name>_smoke.sh` | CLI and compiler behaviour end to end |
| Documentation | `pwsh tests/docs/check_docs.ps1` | Compiles every BASIC block of this README and `docs/manual`, runs those with a shown output ([tests/docs/README.md](tests/docs/README.md)) |
| Self-host fixpoint | `scripts\selfhost_fixpoint.cmd` / `sh scripts/selfhost_fixpoint.sh` | The compiler rebuilds itself to the same QIR, equal to `bootstrap/qbnex.qir` |

Smoke scripts (run from the repository root after setup; each prints `[PASS]` or a `*_SMOKE_OK`
marker and exits non-zero on failure):

| Script | Covers |
| --- | --- |
| `cli_smoke` | `--help`, `--version`, unknown switches, output paths, `-q`, `-s`, `-x`, `-z`, warnings-as-errors |
| `cli_options_smoke` | Every `qb --help` command and option does what its line says and prints something of its own |
| `diagnostics_smoke` | Detailed and compact diagnostics, include-chain reporting |
| `warnings_smoke` | Warnings and `--warnings-as-errors` |
| `labels_smoke` | Label resolution, stale-output protection |
| `encoding_smoke` | UTF-16 and invalid UTF-8 rejection, BOM, CP437, empty source, spaced paths |
| `stdlib_smoke`, `stdlib_modules_smoke` | Standard library imports and includes, every module |
| `compiler_robustness_smoke` | Malformed input ends in a diagnostic, not an internal error |
| `audio_smoke` | `_VOICE`, `_ADSR`, `_WAVE`, `SOUND`, `PLAY` |
| `chain_smoke` | `CHAIN` with COMMON variables and arrays, also from a SUB |
| `window_smoke` (`.sh` only) | A program in a real X11 window under Xvfb; skipped without `xvfb-run` or `xdotool` |
| `pe_subsystem_smoke` (`.cmd` only) | Window programs (also with only a `SUB _GL`) become GUI executables; `$CONSOLE` programs and those that cannot reach a drawing statement are console executables |
| `benchmark_smoke` | Compile times of small, medium and large programs (manual, not in CI) |

Fixture programs live in `tests/fixtures/`. CI runs every smoke script except the benchmark.

```cmd
:: Windows: build, then the smoke scripts CI runs
set QBNEX_CI=1
scripts\setup_win.cmd
for %t in (cli cli_options diagnostics warnings labels encoding stdlib stdlib_modules compiler_robustness audio chain pe_subsystem) do tests\smoke\%t_smoke.cmd
```

```bash
# Linux/macOS
sh scripts/setup_lnx.sh
for t in cli cli_options diagnostics warnings labels encoding stdlib stdlib_modules compiler_robustness audio chain window; do
    sh "tests/smoke/${t}_smoke.sh" || break
done
```

**Writing a test program.** End with `SYSTEM <code>` so scripts see the result:

```basic
' test_basic.bas
DIM failures AS LONG

IF 2 + 2 <> 4 THEN failures = failures + 1
IF LEN("Hello") <> 5 THEN failures = failures + 1
IF LCASE$("HELLO") <> "hello" THEN failures = failures + 1

IF failures = 0 THEN
    PRINT "ALL_TESTS_PASSED"
    SYSTEM 0
ELSE
    PRINT "TEST_FAILURES: "; failures
    SYSTEM 1
END IF
```

```bash
qb test_basic.bas -o test_basic.exe
QBNEX_NO_ERROR_DIALOG=1 ./test_basic.exe
```

A change in behaviour gets a conformance case in `tests/conformance/cases/` (see CONTRIBUTING.md).

---

## Troubleshooting

**"cargo was not found" during setup.** Install Rust from https://rustup.rs and run the setup
script again, or point `QBNEX_QB_EXEC` at a prebuilt `qb-exec`.

**"Cannot locate source file".** Check the path. The compiler resolves a relative source path
against the current folder; when in doubt, give an absolute path.

**The executable is not where I expected.** Without `-o` it goes next to the source file. Use
`-o path` to choose.

**`QIR: unsupported: line N: ...`.** The statement is one of the few the QIR back end does not
compile yet; see [limitations](docs/manual/en/limitations.md#statements-that-are-not-supported-or-behave-differently).

**A console program waits at "Press any key to continue".** In an interactive console a program
that ends with `END` waits for a key, as in QBasic; with stdin or stdout redirected (or
`QBNEX_NO_ERROR_DIALOG=1`) it does not. End it with `SYSTEM` to never wait.

**A runtime error opens a dialog in CI.** Set `QBNEX_NO_ERROR_DIALOG=1`.

**Antivirus flags a compiled program.** Every compiled program is a new, unsigned executable
with data appended. Exclude the QBNex folder or your output folder from scanning.

**`permission denied: ./myprogram` (Linux/macOS).** `chmod +x myprogram`.

**No window or no sound.** On Linux check that the ALSA and X11/Wayland libraries are installed;
in Docker see the [Docker Guide](#docker-guide). Without a GPU the processor draws 3D and `_GPU3D` returns 0;
`SUB _GL` needs an OpenGL driver (`QB_GL=off` disables it).

**Import problems.** The form is `'$IMPORT:'module'` (apostrophe, `$IMPORT:`, the name in
single quotes). Modules are in `compiler/stdlib/`, one file per module (`collections.bas`,
`sys.bas`, ...); `oop.class` is `oop/class.bas`. Any module can be imported alone, or all of them
with `'$IMPORT:'qbnex'`.

<!-- docs-test: skip shows wrong syntax on purpose -->
```basic
' Correct syntax (note the quotes and colon)
'$IMPORT:'qbnex'
'$IMPORT:'collections'
'$IMPORT:'sys'

' Wrong syntax (common mistakes)
'$IMPORT: qbnex'          ' Missing quotes around module
'$IMPORT:qbnex'           ' Missing inner quotes
IMPORT:'qbnex'            ' Missing $ prefix
```

**Sound test.**
```basic
BEEP
SOUND 440, 18  ' 440 Hz for 1 second

_VOICE 1
_ADSR .01, .05, .7, .08
_WAVE "SINE"
SOUND 440, 6

_VOICE 2
_WAVE "CUSTOM:0,1,0,-1"
SOUND 660, 6

_VOICE 0  ' return to automatic 4-voice round-robin
_WAVE "PINK", 3
PLAY "MB T180 O3 L8 CEG"
```

**Reporting bugs.** Include the platform, `qb --version`, a minimal program, the expected and the
actual behaviour, and the complete compiler output (`qb file.bas -w -m`). The QIR of the last
build is in `target/qb-temp/program.qir`. Security problems: see [SECURITY.md](SECURITY.md).

---

## Code Examples

### Hello World

```basic
' hello.bas
PRINT "Hello, World!"
PRINT "Welcome to QBNex!"
```

```bash
qb hello.bas
```

### Variables and Math

```basic
' calc.bas
DIM a AS INTEGER
DIM b AS INTEGER
DIM result AS SINGLE

a = 10
b = 20

PRINT "Addition "; a; " + "; b; " = "; a + b
PRINT "Subtraction "; a; " - "; b; " = "; a - b
PRINT "Multiplication "; a; " * "; b; " = "; a * b
PRINT "Division "; a; " / "; b; " = "; a / b
PRINT "Modulo "; a; " MOD 3 = "; a MOD 3
PRINT "Power "; a; " ^ 2 = "; a ^ 2
PRINT "Square root SQR("; a; ") = "; SQR(a)
```

### Data Types

QBNex supports a comprehensive range of data types:

```basic
' types_demo.bas
DIM bitVar AS _BIT
DIM byteVar AS _BYTE
DIM intVar AS INTEGER
DIM longVar AS LONG
DIM int64Var AS _INTEGER64
DIM singleVar AS SINGLE
DIM doubleVar AS DOUBLE
DIM floatVar AS _FLOAT
DIM stringVar AS STRING * 20
DIM offsetVar AS _OFFSET

' Unsigned types
DIM uByte AS _UNSIGNED _BYTE
DIM uInt AS _UNSIGNED INTEGER
DIM uLong AS _UNSIGNED LONG
DIM uInt64 AS _UNSIGNED _INTEGER64

' Type conversion
DIM num AS INTEGER
num = CINT(VAL("123"))
PRINT "Converted: "; num
```

### Loops and Conditionals

```basic
' loop.bas
PRINT "Even and Odd Numbers (1-20)"
PRINT

FOR i = 1 TO 20
    IF i MOD 2 = 0 THEN
        PRINT i; " is even"
    ELSE
        PRINT i; " is odd"
    END IF
NEXT i

PRINT
PRINT "Countdown"
count = 10
DO WHILE count > 0
    PRINT count
    count = count - 1
LOOP
PRINT "Blast off!"
```

### Subroutines and Functions

```basic
' functions.bas
DECLARE SUB Greet (name$)
DECLARE FUNCTION Square# (x AS SINGLE)
DECLARE FUNCTION Factorial& (n AS INTEGER)

CALL Greet("Alice")
CALL Greet("Bob")

PRINT "Square of 5 "; Square(5)
PRINT "Square of 12.5 "; Square(12.5)
PRINT "Factorial of 5 "; Factorial(5)
PRINT "Factorial of 10 "; Factorial(10)

END

SUB Greet (name$)
    PRINT "Hello, "; name$; "!"
    PRINT "Welcome to QBNex!"
    PRINT
END SUB

FUNCTION Square# (x AS SINGLE)
    Square = x * x
END FUNCTION

FUNCTION Factorial& (n AS INTEGER)
    IF n <= 1 THEN
        Factorial = 1
    ELSE
        Factorial = n * Factorial(n - 1)
    END IF
END FUNCTION
```

### Arrays and Data Processing

```basic
' arrays.bas
OPTION BASE 1
DIM numbers(10) AS INTEGER
DIM total AS INTEGER
DIM average AS SINGLE

' Fill array
FOR i = 1 TO 10
    numbers(i) = i * 10
NEXT i

' Calculate sum
total = 0
FOR i = 1 TO 10
    total = total + numbers(i)
NEXT i

average = total / 10

PRINT "Numbers ";
FOR i = 1 TO 10
    PRINT numbers(i);
    IF i < 10 THEN PRINT ", ";
NEXT i
PRINT
PRINT "Total "; total
PRINT "Average "; average

' Dynamic arrays
REDIM dynamic(5) AS INTEGER
dynamic(1) = 100
REDIM _PRESERVE dynamic(10) AS INTEGER
PRINT "Dynamic array element "; dynamic(1)
```

### File I/O

```basic
' fileio.bas
DIM text$
DIM count AS INTEGER

' Write to file
OPEN "data.txt" FOR OUTPUT AS #1
PRINT #1, "Line 1 Hello"
PRINT #1, "Line 2 World"
PRINT #1, "Line 3 QBNex"
CLOSE #1

PRINT "File written successfully!"
PRINT

' Read from file
OPEN "data.txt" FOR INPUT AS #1
count = 0
WHILE NOT EOF(1)
    LINE INPUT #1, text$
    count = count + 1
    PRINT "Read line "; count; " "; text$
WEND
CLOSE #1

' Append to file
OPEN "data.txt" FOR APPEND AS #1
PRINT #1, "Line 4 Appended"
CLOSE #1

PRINT
PRINT "File operations completed!"

' Clean up
KILL "data.txt"
```

### User-Defined Types

```basic
' types.bas
TYPE Player
    Name AS STRING * 20
    Score AS LONG
    Health AS SINGLE
    Level AS INTEGER
END TYPE

DIM player1 AS Player
DIM player2 AS Player

player1.Name = "Alice"
player1.Score = 1500
player1.Health = 100.0
player1.Level = 5

player2.Name = "Bob"
player2.Score = 2300
player2.Health = 85.5
player2.Level = 7

PRINT "Player 1"
PRINT "  Name "; player1.Name
PRINT "  Score "; player1.Score
PRINT "  Health "; player1.Health
PRINT "  Level "; player1.Level
PRINT

PRINT "Player 2"
PRINT "  Name "; player2.Name
PRINT "  Score "; player2.Score
PRINT "  Health "; player2.Health
PRINT "  Level "; player2.Level
```

### Graphics Example

```basic
' graphics.bas
SCREEN 12  ' 640x480, 16 colors
COLOR 15, 1  ' White on blue

CLS
PRINT "QBNex Graphics Demo"
PRINT "Press any key to continue..."
SLEEP

' Draw shapes
LINE (50, 50)-(300, 200), 14, B  ' Yellow box
CIRCLE (400, 125), 75, 12  ' Red circle
LINE (100, 300)-(500, 400), 10, BF  ' Filled green rectangle

' Draw pattern
FOR i = 0 TO 639 STEP 20
    LINE (i, 0)-(639 - i, 479), 9
NEXT i

LOCATE 25, 1
PRINT "Graphics demo complete. Press any key..."
SLEEP

SCREEN 0  ' Return to text mode
```

---

## Supported QBasic Commands

The tables below list the classic QBasic statements and functions by category; QB64 `_` keywords are covered too (see the [manual](docs/manual/README.md)).

### Control Flow

| Command            | Description           | Example                              |
| ------------------ | --------------------- | ------------------------------------ |
| `IF...THEN...ELSE` | Conditional execution | `IF x > 0 THEN PRINT "Positive"`     |
| `ELSEIF`           | Additional condition  | `ELSEIF x < 0 THEN PRINT "Negative"` |
| `END IF`           | End conditional block | `END IF`                             |
| `SELECT CASE`      | Multi-way branch      | `SELECT CASE x`                      |
| `CASE`             | Case branch           | `CASE 1, 2, 3`                       |
| `CASE IS`          | Conditional case      | `CASE IS > 10`                       |
| `CASE TO`          | Range case            | `CASE 1 TO 10`                       |
| `END SELECT`       | End select block      | `END SELECT`                         |
| `FOR...TO...STEP`  | Counted loop          | `FOR i = 1 TO 10 STEP 2`             |
| `NEXT`             | End for loop          | `NEXT i`                             |
| `WHILE...WEND`     | While loop (legacy)   | `WHILE x < 10`                       |
| `DO...LOOP`        | Do loop               | `DO WHILE x < 10`                    |
| `DO WHILE`         | Do while condition    | `DO WHILE x < 10`                    |
| `DO UNTIL`         | Do until condition    | `DO UNTIL x >= 10`                   |
| `LOOP WHILE`       | Loop while condition  | `LOOP WHILE x < 10`                  |
| `LOOP UNTIL`       | Loop until condition  | `LOOP UNTIL x >= 10`                 |
| `EXIT FOR`         | Exit for loop         | `EXIT FOR`                           |
| `EXIT DO`          | Exit do loop          | `EXIT DO`                            |
| `GOTO`             | Jump to label         | `GOTO 100`                           |
| `GOSUB`            | Call subroutine       | `GOSUB 1000`                         |
| `RETURN`           | Return from gosub     | `RETURN`                             |
| `ON...GOTO`        | Computed goto         | `ON x GOTO 100, 200, 300`            |
| `ON...GOSUB`       | Computed gosub        | `ON x GOSUB 1000, 2000`              |
| `END`              | End program           | `END`                                |
| `STOP`             | Stop execution        | `STOP`                               |
| `SYSTEM`           | Exit to OS            | `SYSTEM`                             |

### Variables & Data Types

| Command           | Description              | Example                      |
| ----------------- | ------------------------ | ---------------------------- |
| `DIM`             | Declare variable/array   | `DIM x AS INTEGER`           |
| `REDIM`           | Redimension array        | `REDIM arr(20)`              |
| `REDIM _PRESERVE` | Redimension keeping data | `REDIM _PRESERVE arr(30)`    |
| `CONST`           | Declare constant         | `CONST MAX = 100`            |
| `LET`             | Assign value (optional)  | `LET x = 10`                 |
| `COMMON SHARED`   | Share across modules     | `COMMON SHARED x AS INTEGER` |
| `SHARED`          | Share in sub/function    | `SHARED x`                   |
| `STATIC`          | Static variable          | `STATIC count AS INTEGER`    |
| `TYPE...END TYPE` | User-defined type        | `TYPE Player`                |
| `DEFINT`          | Default integer          | `DEFINT A-Z`                 |
| `DEFSTR`          | Default string           | `DEFSTR S`                   |
| `DEFSNG`          | Default single           | `DEFSNG A`                   |
| `DEFDBL`          | Default double           | `DEFDBL D`                   |
| `DEFLNG`          | Default long             | `DEFLNG L`                   |
| `OPTION BASE`     | Array base index         | `OPTION BASE 1`              |
| `ERASE`           | Erase array              | `ERASE arr`                  |
| `SWAP`            | Swap two variables       | `SWAP a, b`                  |
| `CLEAR`           | Clear variables          | `CLEAR`                      |

### Input/Output

| Command       | Description           | Example                     |
| ------------- | --------------------- | --------------------------- |
| `PRINT`       | Print to screen       | `PRINT "Hello"`             |
| `PRINT USING` | Formatted print       | `PRINT USING "##.##"; x`    |
| `INPUT`       | Get user input        | `INPUT "Name ", name$`      |
| `LINE INPUT`  | Get line of input     | `LINE INPUT "Text ", text$` |
| `WRITE`       | Write comma-separated | `WRITE #1, a, b, c`         |
| `CLS`         | Clear screen          | `CLS`                       |
| `LOCATE`      | Position cursor       | `LOCATE 10, 20`             |
| `TAB`         | Tab to column         | `PRINT TAB(10); "Text"`     |
| `SPC`         | Print spaces          | `PRINT SPC(5); "Text"`      |
| `BEEP`        | Sound beep            | `BEEP`                      |
| `SLEEP`       | Pause execution       | `SLEEP 2`                   |
| `INKEY$`      | Get key press         | `k$ = INKEY$`               |

### String Functions

| Function  | Description       | Example                       |
| --------- | ----------------- | ----------------------------- |
| `LEFT$`   | Left substring    | `LEFT$("Hello", 2)` → "He"    |
| `RIGHT$`  | Right substring   | `RIGHT$("Hello", 2)` → "lo"   |
| `MID$`    | Middle substring  | `MID$("Hello", 2, 3)` → "ell" |
| `LEN`     | String length     | `LEN("Hello")` → 5            |
| `INSTR`   | Find substring    | `INSTR("Hello", "ll")` → 3    |
| `LCASE$`  | Lowercase         | `LCASE$("HELLO")` → "hello"   |
| `UCASE$`  | Uppercase         | `UCASE$("hello")` → "HELLO"   |
| `LTRIM$`  | Trim left spaces  | `LTRIM$("  Hi")` → "Hi"       |
| `RTRIM$`  | Trim right spaces | `RTRIM$("Hi  ")` → "Hi"       |
| `_TRIM$`  | Trim both sides   | `_TRIM$("  Hi  ")` → "Hi"     |
| `STR$`    | Number to string  | `STR$(123)` → " 123"          |
| `VAL`     | String to number  | `VAL("123")` → 123            |
| `CHR$`    | ASCII to char     | `CHR$(65)` → "A"              |
| `ASC`     | Char to ASCII     | `ASC("A")` → 65               |
| `SPACE$`  | Create spaces     | `SPACE$(5)` → " "             |
| `STRING$` | Repeat character  | `STRING$(3, "*")` → "\*\*\*"  |
| `HEX$`    | Number to hex     | `HEX$(255)` → "FF"            |
| `OCT$`    | Number to octal   | `OCT$(8)` → "10"              |

### Math Functions

| Function    | Description          | Example            |
| ----------- | -------------------- | ------------------ |
| `ABS`       | Absolute value       | `ABS(-5)` → 5      |
| `SGN`       | Sign (-1, 0, 1)      | `SGN(-5)` → -1     |
| `SIN`       | Sine                 | `SIN(1.57)` → 1.0  |
| `COS`       | Cosine               | `COS(0)` → 1.0     |
| `TAN`       | Tangent              | `TAN(0.785)` → 1.0 |
| `ATN`       | Arctangent           | `ATN(1)` → 0.785   |
| `EXP`       | Exponential          | `EXP(1)` → 2.718   |
| `LOG`       | Natural logarithm    | `LOG(2.718)` → 1.0 |
| `SQR`       | Square root          | `SQR(16)` → 4      |
| `INT`       | Integer part (floor) | `INT(3.7)` → 3     |
| `FIX`       | Truncate decimal     | `FIX(-3.7)` → -3   |
| `RND`       | Random number        | `RND` → 0.0-1.0    |
| `RANDOMIZE` | Seed random          | `RANDOMIZE TIMER`  |
| `MOD`       | Modulo               | `10 MOD 3` → 1     |
| `^`         | Power                | `2 ^ 3` → 8        |
| `\`         | Integer division     | `10 \ 3` → 3       |

### Type Conversion

| Function | Description        | Example             |
| -------- | ------------------ | ------------------- |
| `CINT`   | Convert to integer | `CINT(3.7)` → 4     |
| `CLNG`   | Convert to long    | `CLNG(3.7)` → 4     |
| `CSNG`   | Convert to single  | `CSNG(3)` → 3.0     |
| `CDBL`   | Convert to double  | `CDBL(3)` → 3.0     |
| `MKI$`   | Integer to string  | `MKI$(100)`         |
| `MKL$`   | Long to string     | `MKL$(100000)`      |
| `MKS$`   | Single to string   | `MKS$(value)`       |
| `MKD$`   | Double to string   | `MKD$(value)`       |
| `CVI`    | String to integer  | `CVI(s$)`           |
| `CVL`    | String to long     | `CVL(s$)`           |
| `CVS`    | String to single   | `CVS(s$)`           |
| `CVD`    | String to double   | `CVD(s$)`           |

### Array Operations

| Command          | Description         | Example                  |
| ---------------- | ------------------- | ------------------------ |
| `DIM arr(n)`     | Declare array       | `DIM arr(10) AS INTEGER` |
| `REDIM`          | Resize array        | `REDIM arr(20)`          |
| `REDIM _PRESERVE` | Resize keeping data | `REDIM _PRESERVE arr(30)` |
| `LBOUND`         | Lower bound         | `LBOUND(arr)` → 0 or 1   |
| `UBOUND`         | Upper bound         | `UBOUND(arr)` → 10       |
| `ERASE`          | Erase array         | `ERASE arr`              |
| `OPTION BASE`    | Set array base      | `OPTION BASE 1`          |

### File I/O

| Command        | Description            | Example                            |
| -------------- | ---------------------- | ---------------------------------- |
| `OPEN`         | Open file              | `OPEN "file.txt" FOR OUTPUT AS #1` |
| `CLOSE`        | Close file             | `CLOSE #1`                         |
| `PRINT #`      | Write to file          | `PRINT #1, "Data"`                 |
| `WRITE #`      | Write formatted        | `WRITE #1, a, b, c`                |
| `INPUT #`      | Read from file         | `INPUT #1, x`                      |
| `LINE INPUT #` | Read line              | `LINE INPUT #1, line$`             |
| `INPUT$`       | Read n characters      | `INPUT$(10, #1)`                   |
| `EOF`          | End of file            | `EOF(1)`                           |
| `LOF`          | Length of file         | `LOF(1)`                           |
| `LOC`          | Current position       | `LOC(1)`                           |
| `SEEK`         | Set file position      | `SEEK #1, 100`                     |
| `FREEFILE`     | Get free file number   | `f = FREEFILE`                     |
| `GET`          | Read record            | `GET #1, , record`                 |
| `PUT`          | Write record           | `PUT #1, , record`                 |
| `FIELD`        | Define record fields   | `FIELD #1, 10 AS name$`            |
| `LSET`         | Left-justify in field  | `LSET name$ = "John"`              |
| `RSET`         | Right-justify in field | `RSET name$ = "John"`              |
| `KILL`         | Delete file            | `KILL "file.txt"`                  |
| `NAME...AS`    | Rename file            | `NAME "old.txt" AS "new.txt"`      |
| `FILES`        | List files             | `FILES "*.bas"`                    |
| `CHDIR`        | Change directory       | `CHDIR "C:\DATA"`                   |
| `MKDIR`        | Make directory         | `MKDIR "NEWDIR"`                   |
| `RMDIR`        | Remove directory       | `RMDIR "OLDDIR"`                   |

### Graphics & Sound

| Command          | Description      | Example                      |
| ---------------- | ---------------- | ---------------------------- |
| `SCREEN`         | Set screen mode  | `SCREEN 12`                  |
| `COLOR`          | Set colors       | `COLOR 15, 1`                |
| `CLS`            | Clear screen     | `CLS`                        |
| `LOCATE`         | Position cursor  | `LOCATE 10, 20`              |
| `PSET`           | Set pixel        | `PSET (100, 100), 15`        |
| `PRESET`         | Reset pixel      | `PRESET (100, 100)`          |
| `LINE`           | Draw line        | `LINE (0, 0)-(100, 100), 15` |
| `CIRCLE`         | Draw circle      | `CIRCLE (160, 100), 50, 14`  |
| `PAINT`          | Fill area        | `PAINT (160, 100), 9, 14`    |
| `DRAW`           | Draw with macro  | `DRAW "U50 R50 D50 L50"`     |
| `VIEW`           | Set viewport     | `VIEW (0, 0)-(320, 200)`     |
| `WINDOW`         | Set coordinates  | `WINDOW (-10, -10)-(10, 10)` |
| `PMAP`           | Map coordinates  | `PMAP(x, 0)`                 |
| `POINT`          | Get pixel color  | `POINT(100, 100)`            |
| `PALETTE`        | Set palette      | `PALETTE 1, 63`              |
| `WIDTH`          | Set screen width | `WIDTH 80, 25`               |
| `GET (graphics)` | Capture image    | `GET (0, 0)-(10, 10), arr`   |
| `PUT (graphics)` | Display image    | `PUT (50, 50), arr, PSET`    |
| `SOUND`          | Play sound       | `SOUND 440, 18`              |
| `PLAY`           | Play music       | `PLAY "MFT180 O3 C E G"`     |
| `BEEP`           | System beep      | `BEEP`                       |

### System & Memory

| Command/Function | Description            | Example                     |
| ---------------- | ---------------------- | --------------------------- |
| `TIMER`          | Seconds since midnight | `t = TIMER`                 |
| `DATE$`          | Current date           | `d$ = DATE$`                |
| `TIME$`          | Current time           | `t$ = TIME$`                |
| `COMMAND$`       | Command-line args      | `cmd$ = COMMAND$`           |
| `ENVIRON$`       | Environment variable   | `ENVIRON$("PATH")`          |
| `FRE`            | Free memory (returns fixed values) | `FRE("")`                   |
| `CSRLIN`         | Current row            | `r = CSRLIN`                |
| `POS`            | Current column         | `c = POS(0)`                |
| `PEEK`           | Read memory byte       | `PEEK(&H417)`               |
| `POKE`           | Write memory byte      | `POKE &H417, 0`             |
| `DEF SEG`        | Set memory segment     | `DEF SEG = &HA000`          |
| `VARPTR`         | Variable pointer       | `VARPTR(x)`                 |
| `VARSEG`         | Variable segment       | `VARSEG(x)`                 |
| `SADD`           | String address         | `SADD(s$)`                  |
| `VARPTR$`        | Pointer as string      | `VARPTR$(x)`                |
| `BLOAD`          | Load binary file       | `BLOAD "file.bin", 0`       |
| `BSAVE`          | Save binary file       | `BSAVE "file.bin", 0, 1000` |
| `SHELL`          | Execute command        | `SHELL "DIR"`               |
| `CHAIN`          | Chain to program       | `CHAIN "prog2.bas"`         |
| `CALL`           | Call subroutine        | `CALL MySub(x, y)`          |
| `CALL ABSOLUTE`  | Call machine code      | `CALL ABSOLUTE(addr)`       |

### Error Handling

| Command                | Description         | Example                      |
| ---------------------- | ------------------- | ---------------------------- |
| `ON ERROR GOTO`        | Set error handler   | `ON ERROR GOTO ErrorHandler` |
| `ON ERROR RESUME NEXT` | Ignore errors       | `ON ERROR RESUME NEXT`       |
| `RESUME`               | Resume after error  | `RESUME`                     |
| `RESUME NEXT`          | Resume next line    | `RESUME NEXT`                |
| `RESUME <label>`       | Resume at label     | `RESUME Continue`            |
| `ERR`                  | Error number        | `IF ERR = 53 THEN...`        |
| `ERL`                  | Error line number   | `PRINT "Error at line"; ERL` |

### Advanced Features

| Command                   | Description            | Example                           |
| ------------------------- | ---------------------- | --------------------------------- |
| `SUB...END SUB`           | Define subroutine      | `SUB MySub(x)`                    |
| `FUNCTION...END FUNCTION` | Define function        | `FUNCTION Add(a, b)`              |
| `DECLARE SUB`             | Declare subroutine     | `DECLARE SUB MySub(x AS INTEGER)` |
| `DECLARE FUNCTION`        | Declare function       | `DECLARE FUNCTION Add#(a, b)`     |
| `DEF FN`                  | Define inline function | `DEF FNSquare(x) = x * x`         |
| `STATIC`                  | Static sub/function    | `SUB MySub STATIC`                |
| `SHARED`                  | Share variables        | `SHARED x, y`                     |
| `COMMON SHARED`           | Share across modules   | `COMMON SHARED x AS INTEGER`      |
| `DATA`                    | Define data            | `DATA 10, 20, 30`                 |
| `READ`                    | Read data              | `READ x, y, z`                    |
| `RESTORE`                 | Reset data pointer     | `RESTORE MyData`                  |
| `KEY`                     | Define function key (compiles, no effect; see [limitations](docs/manual/en/limitations.md)) | `KEY 1, "LIST" + CHR$(13)`        |
| `KEY ON/OFF`              | Enable/disable keys (compiles, no effect; see [limitations](docs/manual/en/limitations.md)) | `KEY ON`                          |
| `KEY LIST`                | List key definitions (compiles, no effect; see [limitations](docs/manual/en/limitations.md)) | `KEY LIST`                        |
| `ON TIMER`                | Timer event            | `ON TIMER(1) GOSUB TimerEvent`    |
| `TIMER ON/OFF`            | Enable/disable timer   | `TIMER ON`                        |
| `ON COM`                  | Serial port event (compiles, no effect; see [limitations](docs/manual/en/limitations.md)) | `ON COM(1) GOSUB ComEvent`        |
| `ON PEN`                  | Light pen event (compiles, no effect; see [limitations](docs/manual/en/limitations.md)) | `ON PEN GOSUB PenEvent`           |
| `ON STRIG`                | Joystick event         | `ON STRIG(1) GOSUB JoyEvent`      |
| `ON PLAY`                 | Music event            | `ON PLAY(1) GOSUB MusicEvent`     |
| `TRON`                    | Trace on (compiles, no effect; see [limitations](docs/manual/en/limitations.md)) | `TRON`                            |
| `TROFF`                   | Trace off (compiles, no effect; see [limitations](docs/manual/en/limitations.md)) | `TROFF`                           |
| `LPRINT`                  | Print to printer       | `LPRINT "Text"`                   |
| `LPOS`                    | Printer position       | `LPOS(1)`                         |
| `OUT`                     | Output to port         | `OUT &H3F8, 65`                   |
| `INP`                     | Input from port        | `INP(&H3F8)`                      |
| `WAIT`                    | Wait for port          | `WAIT &H3DA, 8`                   |
| `STICK`                   | Joystick position      | `STICK(0)`                        |
| `VIEW PRINT`              | Set text viewport      | `VIEW PRINT 1 TO 20`              |

### Logical Operators

| Operator | Description  | Example                   |
| -------- | ------------ | ------------------------- |
| `AND`    | Logical AND  | `IF x > 0 AND y > 0 THEN` |
| `OR`     | Logical OR   | `IF x = 1 OR y = 1 THEN`  |
| `NOT`    | Logical NOT  | `IF NOT flag THEN`        |
| `XOR`    | Exclusive OR | `result = a XOR b`        |
| `EQV`    | Equivalence  | `result = a EQV b`        |
| `IMP`    | Implication  | `result = a IMP b`        |

### Comparison Operators

| Operator | Description      | Example           |
| -------- | ---------------- | ----------------- |
| `=`      | Equal            | `IF x = 10 THEN`  |
| `<>`     | Not equal        | `IF x <> 10 THEN` |
| `<`      | Less than        | `IF x < 10 THEN`  |
| `>`      | Greater than     | `IF x > 10 THEN`  |
| `<=`     | Less or equal    | `IF x <= 10 THEN` |
| `>=`     | Greater or equal | `IF x >= 10 THEN` |

---

## Development

The compiler is BASIC and compiles itself:

1. **Bootstrap**: `bootstrap/qbnex.qir` (the compiler, already translated to QIR) is packed into the runner `qb-exec`, giving the stage-0 compiler `qb-stage0`
2. **Self-hosting**: stage 0 compiles `compiler/qbnex.bas` and its modules into `qb` / `qb.exe`; `scripts/selfhost_fixpoint.*` checks that the next generations produce the same QIR and that it equals `bootstrap/qbnex.qir` (the Windows build of the compiler, so only Windows compares against it)
3. **Code generation**: the compiler translates BASIC into QIR
4. **Packaging**: the output is the runner with the program's QIR appended
5. **Runtime**: `qb-exec` runs the QIR with the Rust runtime crates

`compiler/qbnex.bas` is the main orchestrator; most of the compiler lives in
`compiler/utilities/` (QIR emission in `ir_*.bas`, CLI in `cli.bas`, shared state in
`state.bas`). Rebuild steps, required checks and code conventions: [CONTRIBUTING.md](CONTRIBUTING.md).

### Project Structure

```
QBNex/
├── .github/
│   ├── scripts/                # Release bundle, release-notes and repository bot helpers
│   ├── workflows/              # ci.yml, release.yml, docs.yml, extension.yml,
│   │                           #   extension-publish.yml, docker.yml, bot.yml
│   └── dependabot.yml
├── assets/                     # Logo, platform icons, showcase screenshots
├── bootstrap/
│   └── qbnex.qir               # The compiler in QIR (input of the setup scripts)
├── compiler/                   # QBNex compiler source (BASIC)
│   ├── qbnex.bas               # Main orchestrator entry point
│   ├── global/                 # Version, constants, settings
│   ├── includes/               # Shared include files
│   ├── passes/                 # First pass, reset and finish of a pass
│   ├── statements/             # Statements of the main pass, by group
│   ├── stdlib/                 # Standard library modules, one file each (core, collections,
│   │                           #   strings, json, url, path, csv, math, sys, result, regex,
│   │                           #   hash, zip, http, ws, utf8, datetime, ext; qbnex.bas imports
│   │                           #   them all; oop/ for CLASS)
│   ├── subs_functions/         # Built-in statement and function table
│   ├── support/                # $COLOR tables, SUB _GL keyword table
│   └── utilities/              # Compiler modules (QIR emission, CLI, imports, DEF FN, ...)
├── crates/                     # Rust crates (Cargo workspace)
│   ├── compat/                 # Stand-ins for sctk-adwaita and accesskit_unix, which the window
│   │                           #   libraries ask for by name; they hand over QBNex's forks
│   ├── compiler/ir/            # qb-ir: QIR types, text parser/printer, validator, builtin table
│   ├── compiler/syntax/        # qb-syntax: lexer and keyword tables for the tools
│   ├── engine/exec/            # qb-exec: runner for compiled QIR programs (VM, loader; bin/<os>/qb-exec)
│   ├── engine/exec-dll/        # The runner as a library, which the launcher loads on Windows
│   ├── engine/payload/         # qb-payload: layout of a compiled program (payload forms, packed runner)
│   ├── engine/stub/            # qb-stub: launcher in front of every program; qb-pack packs the runner
│   ├── engine/jit/             # qb-jit: Cranelift JIT tier
│   ├── engine/link/            # qb-link: linker/loader for native program code (Cranelift object
│   │                           #   -> loadable image; rust-lld toolchain)
│   ├── engine/native/          # qb-native: runtime library linked into native executables
│   ├── engine/ffi/             # qb-ffi: DECLARE LIBRARY calls into shared libraries
│   ├── runtime/core/           # qb-runtime: window, graphics, console, files, network, memory, 3D scene
│   ├── runtime/audio/          # qb-audio: audio engine (SOUND, PLAY, _SND*)
│   ├── runtime/float80/        # qb-float80: software 80-bit _FLOAT
│   ├── runtime/gpu/            # qb-gpu: optional wgpu presentation and 3D renderer
│   ├── runtime/scene/          # qb-scene: 3D models, lights, camera; renderer on the processor
│   ├── runtime/ext/            # qb-ext: Rust side of the regex, hash, zip, http, ws, utf8 and datetime modules
│   ├── tools/fmt/              # qb-fmt: formatter (qbnex fmt)
│   ├── tools/lsp/              # qb-lsp: language server (qbnex lsp)
│   ├── tools/dap/              # qb-dap: debug adapter (qbnex dap)
│   ├── tools/web-pack/         # qb-web-pack: packs a program for the browser (qbnex web)
│   ├── tools/update/           # qb-update: checks for and installs a newer release (qbnex update)
│   ├── tools/net/              # qb-net: checked downloads shared by qbit and qb-update
│   ├── tools/paint/            # Colours of the tools' screens
│   ├── tools/setup/            # qb-setup: the one-file installer qbnex-setup
│   ├── tools/qbit/             # qb-qbit: the package manager qbit (packages such as
│   │                           #   mlkit and arcadebox live in their own repositories)
│   └── web/                    # qb-web: WebAssembly build of the runner
├── docker/                     # Dockerfile, Dockerfile.dev, docker-compose.yml
├── docs/
│   ├── manual/                 # User manual (en, th)
│   ├── dev/                    # Developer reference (QIR, deviations, FFI, 3D API)
│   └── superpowers/plans/      # Design plans of finished work
├── examples/                   # showcase/ (graphics) and stdlib/ (standard library) programs
├── licenses/                   # License texts of QB64 and the third-party components
├── packaging/
│   └── vscode/                 # VS Code extension
├── registry/                   # README, CONTRIBUTING and bot workflows of thirawat27/qbit-registry
├── scripts/                    # setup_win.cmd, setup_lnx.sh, setup_osx.command, selfhost_fixpoint.*,
│                               # native-kit.*, qir_pack.ps1, release.*, reset.cmd,
│                               # qbnex-launcher.sh, corpus_check.ps1, third_party_licenses.py, bench/
├── tests/
│   ├── conformance/            # qbnex-conformance runner + cases/ with golden outputs
│   ├── corpus-local/           # Your own BASIC programs (ignored by git)
│   ├── data/                   # Fonts and images used by tests
│   ├── docs/                   # check_docs.ps1: compiles the BASIC examples of the docs
│   ├── fixtures/               # Programs used by the smoke scripts
│   └── smoke/                  # Smoke and benchmark scripts (*.cmd / *.sh)
├── Cargo.toml                  # Cargo workspace (holds the release version)
├── rust-toolchain.toml         # Pinned Rust version (also used by CI)
├── qb.cmd, qbnex.cmd           # Windows launchers (compiler + fmt/lsp/dap/web/update subcommands)
├── README.md, CHANGELOG.md, CONTRIBUTING.md, SECURITY.md
├── LICENSE, LICENSE-EXCEPTION.txt, NOTICE.txt, TRADEMARKS.md, CLA.md
└── .dockerignore, .gitattributes, .gitignore

# Generated by setup and builds (not source, ignored by git)
# - target/ (cargo output, target/qb-temp*, target/qb-config.ini)
# - qb, qb.exe, qbnex, qb-stage0(.exe)
# - crates/engine/exec/bin/ (the prebuilt runner and the native kit)
# - dist/ (release bundles)
```

### Adding New Features

- **Built-in statements and functions**: `compiler/subs_functions/` (one file per subject), the QIR builtin table in `crates/compiler/ir/src/builtins.rs`, the implementation in `crates/engine/exec/src/rt/` and the runtime crates; the keyword list for the tools in `crates/compiler/syntax`
- **Compiler core**: `compiler/qbnex.bas`, `compiler/passes/`, `compiler/statements/` and `compiler/utilities/` (QIR format: `docs/dev/qir.md`)
- **VM / JIT**: `crates/engine/exec/src/vm.rs` and `vm/`, native code in `crates/engine/jit`
- **Runtime**: `crates/runtime/core`, `crates/runtime/audio`, `crates/runtime/gpu`, `crates/runtime/scene`, `crates/runtime/ext`
- **Editor tools**: `crates/tools/fmt`, `crates/tools/lsp`, `crates/tools/dap`, and `packaging/vscode`
- **Behaviour changes**: a conformance case in `tests/conformance/cases`; an intentional difference from QB64 gets an entry in `docs/dev/deviations.md`; user-visible changes go into `docs/manual` (en and th) and [CHANGELOG.md](CHANGELOG.md)

### Continuous Integration and Releases

- **`ci.yml`** (pushes and pull requests to `main`, and weekly for the audit): dependency audit, build, clippy, the third-party license list, Rust tests, smoke scripts, conformance, GPU tests, self-host fixpoint, the portable bundle, the one-file installer and native executables on Linux (x64 and arm64), macOS arm64 and Windows x64 (native executables not on Linux arm64), and the WebAssembly build with its tests. A commit message containing `ci-skip` skips the push jobs. Actions are pinned to commit SHAs and run with read-only permissions.
- **`release.yml`** (tags `v*` and manual dispatch): checks that the tagged commit is on `main`, runs the Rust tests, smoke scripts, conformance, examples and self-host fixpoint, builds and packages `qbnex_<tag>_win-x64.zip`, `qbnex_<tag>_lnx.tar.gz`, `qbnex_<tag>_lnx-arm64.tar.gz`, `qbnex_<tag>_osx.tar.gz`, `qbnex_<tag>_osx-x64.tar.gz`, `qbnex_<tag>_osx-universal.tar.gz`, the matching `-setup` installers and the x86_64 AppImage, tests the installers, signs `qb-fmt`, `qb-lsp`, `qb-dap`, `qb-web-pack`, `qb-update` and `qbit` (and notarizes them on macOS) when signing secrets are set, publishes a GitHub Release with `SHA256SUMS.txt`, and then has `docker.yml` publish `ghcr.io/thirawat27/qbnex` (amd64 and arm64) from the Linux bundles.
- **`docs.yml`** (pushes and pull requests that change `README.md`, `docs/`, `tests/docs/`, or the compiler and the runtime: `compiler/`, `bootstrap/`, `crates/compiler/`, `crates/engine/`, `crates/runtime/`): runs `tests/docs/check_docs.ps1`, so every BASIC block of the README and the manual still compiles and prints what it shows. `ci.yml` skips pushes that only change prose.
- **`extension.yml`** (changes to `packaging/vscode/` or `crates/compiler/syntax/`): `npm ci`, `npm audit`, `npm test` of the VS Code extension, and a check that `syntaxes/qbasic.tmLanguage.json` is what `npm run grammar` generates.
- **`extension-publish.yml`** (tags `extension-v*`): tests and packages the VS Code extension once and publishes that `.vsix` to the Visual Studio Marketplace and Open VSX (secrets `VSCE_PAT`, `OVSX_PAT`; see `packaging/vscode/PUBLISHING.md`). It makes no GitHub Release, so `qb update` keeps finding the compiler releases.
- **`docker.yml`** (changes to `docker/`): validates `docker/docker-compose.yml`, builds `docker/Dockerfile`, runs `qb --version` and `qbit --version` in the image and compiles and runs a hello program as the image's user (uid 1000).

There are no 32-bit Windows builds.

The tag must match `version` in `[workspace.package]` of `Cargo.toml` and point at a commit of `main` (the release fails otherwise); a tag with a suffix such as `v<version>-preview.<n>` is published as a pre-release. The release notes are the CHANGELOG section of that exact version, else the section of the version without its suffix (`[<version>]`); without either the release stops.

`<version>` below is `[workspace.package] version` in `Cargo.toml`:

```bash
git tag v<version>
git push origin v<version>
```

Or let the release script do all of it: double-click `scripts/release.bat` on Windows or `scripts/release.command` on macOS, or run `sh scripts/release.sh` on Linux (all three run `scripts/release.ps1`; Linux and macOS need PowerShell 7, `pwsh`, and say how to install it when it is missing). It asks for the new QBNex version and/or VS Code extension version, writes it everywhere it is kept (`Cargo.toml`, `Cargo.lock`, `compiler/global/version.bas`, `compiler/qbnex.bas`, `bootstrap/qbnex.qir`, the extension's `package.json` and `package-lock.json`), moves the `[Unreleased]` notes of the changelog to the new version, commits, tags `v<version>` and `extension-v<version>`, and pushes main and the tags together. `-DryRun` shows what it would do; `-NoPush` stops before the push.

```bash
scripts\release.bat
scripts\release.bat -QBNex <version> -Extension <version> -DryRun
```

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
