# Web (WebAssembly) build

[Manual index](../README.md) · [ภาษาไทย](../th/web.md)

Status: **Preview**. QBNex programs can run in a browser: the QIR runner
(QIR -> bytecode -> VM, no JIT) is built for `wasm32-unknown-unknown` as
`qb_web.wasm`, and a small static page in `crates/web/www` runs `.qir` files.
Nothing is compiled in the browser. Details for developers:
[crates/web/README.md](../../../crates/web/README.md).

## Build

```bash
rustup target add wasm32-unknown-unknown        # once
cargo build -p qb-web --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/qb_web.wasm crates/web/www/
```

The module is about 4 MB.

## Get a program as QIR

```bash
qb game.bas -o game.qir          # or: qb game.bas --emit-ir
```

An output name ending in `.qir` (or `--emit-ir`) makes the compiler write the
program's QIR text instead of an executable. That text is what the page runs.

## Pack a program: `qb web`

```bash
qb web game.bas                  # folder game_web/ next to the source
qb web game.bas -s               # one file, game.html
qb web game.bas -r               # build, serve on localhost, open the browser
qb web game.bas -r -p 9000       # same, on port 9000
qb web game.bas -d levels        # add the folder levels/ to the program's files
```

`qb web` compiles the program to QIR (`--emit-ir`) and writes a page that runs
it. Nothing is compiled in the browser. By default the output is a folder,
`<name>_web/`, with `index.html`, the runtime (`qb_web.wasm`, `qbnex.js`,
`worker.js`, `player.js`), `prog.qir`, `qbnex.json` (the bundle: title, program,
data files, settings) and `files/` (the data files). Put the folder on any
static web host. `-s` writes one HTML file with the scripts, the program and the
wasm (as base64) inside; it opens from a file, and the worker is made from a
Blob URL.

| Switch | Long form | Meaning |
| --- | --- | --- |
| `-s` | `--single` | One HTML file instead of a folder. `-o name.html` means `-s` too |
| `-r` | `--run` | Serve the output on `http://127.0.0.1:<port>/` with the COOP/COEP headers that live keyboard and mouse need, and open the default browser. Ctrl+C stops it. No Node needed |
| `-p <n>` | `--port` | Port for `-r` (default 8080; the next free port when it is taken) |
| `-d <dir>` | `--data` | Add the files of a folder to the program's file system (repeatable). The folder name is kept: `-d levels` gives `levels/<file>`. `.` and the program's own folder add the files at the top. Without `-d` nothing is added |
| `-t <text>` | `--title` | Page title (default: the program's file name) |
| `-o <path>` | `--out` | Output folder, or an `.html` file |
| | `--no-persist` | Files the program writes last only until the page closes. By default the browser keeps them (IndexedDB) under the program's name |

Short switches combine: `-sr` is `-s -r`. These switches belong to `qb web`;
they are not the compiler's switches (`qb web` passes everything after `web` on
untouched).

`qb web` warns when the program opens a file with a literal name
(`OPEN "levels/l1.dat" FOR INPUT ...`) that is not in the bundle. It is a
best-effort check: names built at run time are not seen.

An install has the runtime in the `web` folder next to `qb`. In a checkout it
uses `crates/web/www` and
`target/wasm/wasm32-unknown-unknown/wasm-release/qb_web.wasm`
(or `.../release/`); see Build above.
## Run it

```bash
node crates/web/www/serve.mjs          # http://localhost:8080/
```

`serve.mjs` serves `www/` with the cross-origin isolation headers (COOP/COEP)
that live keyboard and mouse input need (the page shares a
`SharedArrayBuffer` with the worker). It sends `qb_web.wasm` from `www/`, or
else from `target/wasm/wasm32-unknown-unknown/release/` (a build with
`CARGO_TARGET_DIR=target/wasm`). Any other static server works when
`qb_web.wasm` is in `www/`; without the headers programs still run, and
INPUT reads only the prepared answers.

The page has a list of examples (`hello`: text, COLOR, BEEP; `graphics`: a
SCREEN 13 animation; `guess`: an INPUT game with SOUND and PLAY), a box to open
or paste a `.qir` file, the screen canvas (click it to type), a box of prepared
answers for INPUT, and a console pane for `$CONSOLE` / `_DEST _CONSOLE` output.

- `worker.js` runs the program off the page thread: `_DELAY`, `_LIMIT` and
  `SLEEP` really wait, and frames stream to the canvas while it runs.
- `qbnex.js` loads a fresh instance per run.
- Text screens use the builtin 8x16 font; SCREEN 13, 32-bit and palette
  pages are drawn as pixels.

## What works / what does not

| QBasic | In the browser |
| --- | --- |
| PRINT, CLS, LOCATE, COLOR, SCREEN 0/13/32-bit graphics, `_DISPLAY` | Drawn by the runtime; frames are posted on `_DISPLAY`, `_LIMIT`, `_DELAY` and while the program polls input |
| INKEY$, `_KEYHIT`, `_KEYDOWN`, `_MOUSEINPUT`, `_MOUSEX`, `_MOUSEY`, `_MOUSEBUTTON`, `_MOUSEWHEEL` | Keyboard and mouse events of the canvas (needs the isolation headers) |
| INPUT, LINE INPUT | The prepared answers first, then live typing on the screen |
| SOUND, BEEP, PLAY, `_SND*` | Mixed at 44.1 kHz and played through WebAudio; only the `PLAY "MB"` queue limit applies |
| TIMER, `_DELAY`, `_LIMIT`, `SLEEP n` | The page's clock |
| Files, SHELL, TCP, HTTP | Not available: they raise ordinary QBasic errors (OPEN gives error 75 or 53), which `ON ERROR` can trap |
| JIT | Not available (the VM only) |

Unsupported statements end in QBasic errors, not crashes. Tests:
`node crates/web/tests/run.mjs [path/to/qb_web.wasm]` (headless, in Node) and
`cargo test -p qb-web`.
