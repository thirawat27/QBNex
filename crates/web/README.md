# qb-web — QBNex programs in a browser

`qb-web` is the QBNex VM (`qb-exec`, no JIT) compiled to WebAssembly. Nothing is
compiled in the browser: you compile a program once with `qb prog.bas -o prog.qir`
(or `--emit-ir`), and the page runs the resulting QIR.

## 1. Build the wasm module

Needs Rust with the `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`).

```
CARGO_TARGET_DIR=target/wasm cargo build -p qb-web --profile wasm-release --target wasm32-unknown-unknown
wasm-opt -O3 --enable-bulk-memory --enable-simd target/wasm/wasm32-unknown-unknown/wasm-release/qb_web.wasm -o qb_web.wasm   # optional
```

The `wasm-release` profile (root `Cargo.toml`) is `release` with fat LTO, which
the native binaries skip. The module lands in
`target/wasm/wasm32-unknown-unknown/wasm-release/qb_web.wasm`, where `serve.mjs`,
the tests and `qb web` look for it; `CARGO_TARGET_DIR=target/wasm` keeps it apart
from the native build. `wasm-opt` (Binaryen) is optional: run it when it is
installed and copy its output into `www/`. A plain `--release` build works too
(`target/wasm/wasm32-unknown-unknown/release/`). On a machine short of memory,
also set `CARGO_BUILD_JOBS=1` and pass
`--config 'profile.wasm-release.package.qb-exec.codegen-units=16'`.

## 2. Compile a program to QIR

```
qb prog.bas -o prog.qir
```

A `.qir` output name (or `--emit-ir`) makes the compiler write the program's
QIR text instead of an executable. That text is what the page runs.
`www/examples/*.qir` and `tests/fixtures/*.qir` (in this crate) were made this way
from the `.bas` files next to them.

## 3. Serve the page

```
node crates/web/www/serve.mjs          # http://localhost:8080/
```

`serve.mjs` serves `www/`. It sends `qb_web.wasm` from `www/` if a copy is
there, otherwise from `target/wasm/wasm32-unknown-unknown/wasm-release/`
(then `release/`).
It also sends the cross-origin isolation headers. With them, `InputLink`
(`qbnex.js`) passes keys and the mouse to the worker through a
`SharedArrayBuffer`. Without them it posts messages, and the worker suspends the
program while it waits (JavaScript Promise Integration, `CAN_SUSPEND`) so that it
hears them.

Any static server works if you copy `qb_web.wasm` into `www/`. Without the
headers and in a browser that cannot suspend, programs still run, and INPUT uses
the prepared answers box.

The page has these parts:

- **Examples:**
  - `hello`: text, COLOR, BEEP
  - `graphics`: a SCREEN 13 animation with `_DISPLAY`, `_LIMIT` and INKEY$ to stop
  - `guess`: an INPUT number game with SOUND and PLAY
- **Program box:** open a `.qir` file or paste one.
- **Screen:** a canvas. Click it to type.
- **Prepared answers:** INPUT reads these first, then waits for typing.
- **Console pane:** `$CONSOLE` / `_DEST _CONSOLE` output.
- **Files pane:** the files the program wrote. The next run starts with them,
  until the page closes.

## Files in `www/`

| File | Role |
|---|---|
| `qb_web.wasm` | the VM (built as above) |
| `qbnex.js` | loader: `compileWasm` (streaming, once per page), `QBNex.load`, `run(qir, stdin, { files })`, `fsPut` / `fsChanged` / `fsGet`; works in a worker and in Node |
| `worker.js` | runs a program off the page thread; posts frames, console text, sound and written files |
| `player.js` | `<qbnex-player>` and `QBNexPlayer`: runs a `qbnex.json` bundle on a page (see below) |
| `template.html` | the page `qb web` writes: one `<qbnex-player>`, placeholders `{{TITLE}}` and `{{BUNDLE}}` |
| `index.html`, `serve.mjs`, `examples/` | the playground and its server; not shipped with programs |

## Embedding a program: `player.js`

```html
<qbnex-player src="qbnex.json"></qbnex-player>
<script type="module" src="player.js"></script>
```

The bundle format (`qbnex.json`) is in `docs/dev/web-update-setup.md`; `qb web`
writes it. The player:

- compiles `qb_web.wasm` once per page (`compileStreaming`, with a fallback for
  servers that do not send `application/wasm`) and hands the module to a worker;
- shows a start screen: the click it takes also unlocks sound and gives the
  canvas the keyboard focus (`autostart` skips it);
- puts the bundle's `files` into the program's file system, and over them the
  files kept from earlier visits;
- keeps what the program writes in IndexedDB under the bundle's `persist` key:
  every 3 seconds while it runs and when it ends (a file the program kills stays
  killed);
- scales the canvas to the element in whole steps (sharp pixels) unless
  `screen.smooth` is set;
- shows runtime errors (number, message, line) with a button to run again, and
  dispatches `ready`, `start`, `exit` and `error` events on the element.

Without `src` the element reads `<script type="application/json" id="qbnex-bundle">`:
the bundle itself, or a JSON string with its URL. Live keyboard and mouse need a
cross-origin isolated page (`qb web -r` and `serve.mjs` send the headers) or a
browser that can suspend a program (`CAN_SUSPEND`); without either the program
still runs, and INPUT reads `input.stdin` of the bundle.

## File system

Each run has its own file system in memory (`qb_runtime::vfs`). OPEN, CLOSE,
GET, PUT, SEEK, INPUT #, LINE INPUT #, PRINT #, WRITE #, EOF, LOF, LOC, KILL,
NAME, MKDIR, RMDIR, CHDIR, FILES, `_FILEEXISTS`, `_DIREXISTS`, `_CWD$`, BLOAD,
BSAVE and `_LOADIMAGE` use it, with the error numbers the desktop gives on
Windows (53 file not found, 76 path not found, 75 access error, 58 file already
exists, 70 for OPEN of a folder, ...). Names behave as on Windows: `\` and `/`
both separate folders, letter case is kept but not compared, and a drive
letter is ignored. The program starts in the root folder, `/`.

The page side (`qbnex.js`):

| Export | Use |
|---|---|
| `qb_web_fs_put(path, data)` | a file (or, for a path ending in `/`, an empty folder) before the run |
| `qb_web_fs_changed()` | the paths written, made, renamed or removed since the last call, one per line |
| `qb_web_fs_get(path)` | a file's bytes, or -1 when it is gone |

## What runs where

| QBasic | Browser |
|---|---|
| PRINT, CLS, LOCATE, COLOR, SCREEN 0/13 and the other graphics | drawn on qb-runtime surfaces; the worker posts frames on `_DISPLAY`, `_LIMIT`, `_DELAY` and while the program polls input |
| `_DRAW3D` and the other high-level 3D statements | qb-scene's renderer on the processor; no `_SHADER` (`_GPU3D` is 0) |
| INKEY$, `_KEYHIT`, `_KEYDOWN` | keyboard events of the canvas, translated by qb-runtime's keymap (same codes as the desktop window) |
| `_MOUSEINPUT`, `_MOUSEX/_MOUSEY`, `_MOUSEBUTTON`, `_MOUSEWHEEL` | mouse events of the canvas, in screen pixels |
| INPUT, LINE INPUT | prepared answers first, then live typing on the screen (Backspace, Enter) |
| SOUND, BEEP, PLAY, `_SND*` | qb-audio's mixer at 44.1 kHz; the worker hands PCM to WebAudio |
| TIMER, `_DELAY`, `_LIMIT`, SLEEP n | the page's clock; the worker really waits |
| OPEN, GET/PUT, INPUT #, KILL, MKDIR, FILES and the other file statements | the run's in-memory file system (above) |
| SHELL, TCP/HTTP | QBasic errors (no processes or network in the browser build) |

## Tests

```
node crates/web/tests/run.mjs [path/to/qb_web.wasm]
```

These are headless checks in Node. They cover the text screen, COLOR/LOCATE
pixels, INPUT, SCREEN 13 pixels, TIMER and `_DELAY`, scripted keyboard and
mouse events, live-typed LINE INPUT, SOUND/PLAY PCM, and the three examples.
They also run the file statements against the output the same program gives on
Windows (`fixtures/files.bas`), and test the player's bundle reading and file
keeping (a program that counts its runs in a file, three runs in a row).
`cargo test -p qb-web` adds unit tests of the screen renderer, and
`cargo test -p qb-runtime vfs` the file system's own tests.

```
node crates/web/tests/bench.mjs [qb_web.wasm] [qbnex.js]
```

measures the module's size (raw, gzip, brotli), compile time, the time to the
first frame and the frame rate of `examples/graphics` with the clock off.
