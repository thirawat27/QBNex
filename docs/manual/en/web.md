# Web (WebAssembly) build

[Manual index](../README.md) · [ภาษาไทย](../th/web.md)

QBNex programs run in a browser: the QIR runner (QIR -> bytecode -> VM, no
JIT) is built for `wasm32-unknown-unknown` as `qb_web.wasm`. `player.js` runs
a compiled program on any page, and a playground page in `crates/web/www` runs
`.qir` files. Nothing is compiled in the browser. Details for developers:
[crates/web/README.md](../../../crates/web/README.md).

## Build

```bash
rustup target add wasm32-unknown-unknown        # once
CARGO_TARGET_DIR=target/wasm cargo build -p qb-web --profile wasm-release --target wasm32-unknown-unknown
```

The module is `target/wasm/wasm32-unknown-unknown/wasm-release/qb_web.wasm`:
about 4 MB, 1.4 MB with gzip and 1 MB with brotli, which a server sends. The
`wasm-release` profile adds fat LTO. When Binaryen's `wasm-opt` is installed,
`wasm-opt -O3 --enable-bulk-memory --enable-simd` shrinks it further (optional).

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
| `-r` | `--run` | Serve the output on `http://127.0.0.1:<port>/` with the COOP/COEP headers (see [Live keyboard and mouse](#live-keyboard-and-mouse)), and open the default browser. Ctrl+C stops it. No Node needed |
| `-p <n>` | `--port` | Port for `-r` (default 8080; the next free port when it is taken) |
| `-d <dir>` | `--data` | Add the files of a folder to the program's file system (repeatable). The folder name is kept: `-d levels` gives `levels/<file>`. `.` and the program's own folder add the files at the top. Files and folders in it whose name starts with `.` (`.git`, `.env`) are left out. The folder may not be in the output's own `files/`, which every run empties. Without `-d` nothing is added |
| `-t <text>` | `--title` | Page title (default: the program's file name) |
| `-o <path>` | `--out` | Output folder, or an `.html` file. Without it, `-s` writes `<program>.html` and does not replace a file of that name that `qb web` did not make |
| | `--no-persist` | Files the program writes last only until the page closes. By default the browser keeps them (IndexedDB) under the program's name; a name with anything but letters, digits and `-` in it also gets a short code (`my game` and `my_game` keep their own files) |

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

`serve.mjs` serves `www/` with the cross-origin isolation headers (COOP/COEP). It sends `qb_web.wasm` from `www/`, or
else from `target/wasm/wasm32-unknown-unknown/wasm-release/` (or `release/`).
Any other static server works when `qb_web.wasm` is in `www/`.

The page has a list of examples (`hello`: text, COLOR, BEEP; `graphics`: a
SCREEN 13 animation; `guess`: an INPUT game with SOUND and PLAY), a box to open
or paste a `.qir` file, the screen canvas (click it to type), a box of prepared
answers for INPUT, a console pane for `$CONSOLE` / `_DEST _CONSOLE` output,
and a list of the files the program wrote (the next run starts with them).

- `worker.js` runs the program off the page thread: `_DELAY`, `_LIMIT` and
  `SLEEP` really wait, and frames stream to the canvas while it runs.
- `qbnex.js` compiles the module once per page (streaming while it downloads)
  and makes a fresh instance per run.
- A sleeping program does not use the CPU; a frame that shows the same
  screen as the last one is not sent again.
- Text screens use the builtin 8x16 font; SCREEN 13, 32-bit and palette
  pages are drawn as pixels.

## Put a program on a web page

```html
<qbnex-player src="qbnex.json"></qbnex-player>
<script type="module" src="player.js"></script>
```

`qbnex.json` names the program's `.qir` file and its data files (`qb web`
writes it, together with a page made from `www/template.html`). The player
shows a start screen; the click on it turns on sound and gives the screen the
keyboard. It then:

- loads the data files into the program's file system, so `OPEN "LEVEL1.DAT"`
  finds them;
- keeps the files the program writes in the browser (IndexedDB), every few
  seconds and when the program ends, and loads them again at the next visit:
  saved games and high scores survive a reload. When the browser cannot keep
  them (no space left, for example), the bar under the screen says so and the
  next save tries again;
- scales the screen to the page in whole steps, so pixels stay sharp;
- shows a runtime error with its number, message and line, and a button to
  run the program again.

A program with a console only (`$CONSOLE:ONLY`) gets the keyboard on its text, where
Ctrl+C with a selection copies. Taking the player off the page stops its program.

## Live keyboard and mouse

A program gets keys and the mouse while it runs in either of two cases:

- The browser can suspend a WebAssembly program (JavaScript Promise Integration):
  Chrome and Edge since version 137. The page may then come from any host, with no
  special headers, or be a single file (`-s`) opened from the disk.
- The page is cross-origin isolated: its server sends the headers
  `Cross-Origin-Opener-Policy: same-origin` and
  `Cross-Origin-Embedder-Policy: require-corp`. `qb web -r` and `serve.mjs` do. This
  works in every current browser. Send them when your visitors use Firefox or Safari
  versions without the first way.

With neither, the program still runs, and INPUT reads the answers given in the
bundle; the bar under the screen says so.

## What works / what does not

| QBasic | In the browser |
| --- | --- |
| PRINT, CLS, LOCATE, COLOR, SCREEN 0/13/32-bit graphics, `_DISPLAY` | Drawn by the runtime; frames are posted on `_DISPLAY`, `_LIMIT`, `_DELAY` and while the program polls input |
| `_DRAW3D`, `_MESH*`, `_LOADMODEL`, `_CAMERA`, `_LIGHT` | The same picture as on the desktop, drawn by the processor. A `_SHADER` is not used: `_GPU3D` returns 0 |
| INKEY$, `_KEYHIT`, `_KEYDOWN`, `_MOUSEINPUT`, `_MOUSEX`, `_MOUSEY`, `_MOUSEBUTTON`, `_MOUSEWHEEL` | Keyboard and mouse events of the canvas (see [Live keyboard and mouse](#live-keyboard-and-mouse)) |
| INPUT, LINE INPUT | The prepared answers first, then live typing on the screen |
| SOUND, BEEP, PLAY, `_SND*` | Mixed at 44.1 kHz and played through WebAudio; only the `PLAY "MB"` queue limit applies |
| TIMER, `_DELAY`, `_LIMIT`, `SLEEP n` | The page's clock |
| OPEN, GET, PUT, INPUT #, PRINT #, LINE INPUT #, EOF, LOF, SEEK, KILL, NAME, MKDIR, RMDIR, CHDIR, FILES, `_FILEEXISTS`, `_DIREXISTS` | A file system in memory, one per run, with the desktop's error numbers. `player.js` fills it with the program's data files and keeps what the program writes in the browser (see below) |
| SHELL, TCP, HTTP | Not available: they raise ordinary QBasic errors, which `ON ERROR` can trap |
| JIT | Not available (the VM only) |

Unsupported statements end in QBasic errors, not crashes. Tests:
`node crates/web/tests/run.mjs [path/to/qb_web.wasm]` (headless, in Node; it
also checks the file statements against the desktop's output) and
`cargo test -p qb-web`. `node crates/web/tests/browser.mjs <qb_web.wasm> <qb-web-pack>`
plays a program in Chrome.
