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

## Run it

```bash
node crates/web/www/serve.mjs          # http://localhost:8080/
```

`serve.mjs` serves `www/` with the cross-origin isolation headers (COOP/COEP)
that live keyboard and mouse input need (the page shares a
`SharedArrayBuffer` with the worker). It sends `qb_web.wasm` from `www/`, or
else from `target/wasm/wasm32-unknown-unknown/wasm-release/` (or `release/`).
Any other static server works when `qb_web.wasm` is in `www/`; without the headers programs still run, and
INPUT reads only the prepared answers.

The page has a list of examples (`hello`: text, COLOR, BEEP; `graphics`: a
SCREEN 13 animation; `guess`: an INPUT game with SOUND and PLAY), a box to open
or paste a `.qir` file, the screen canvas (click it to type), a box of prepared
answers for INPUT, a console pane for `$CONSOLE` / `_DEST _CONSOLE` output,
and a list of the files the program wrote (the next run starts with them).

- `worker.js` runs the program off the page thread: `_DELAY`, `_LIMIT` and
  `SLEEP` really wait, and frames stream to the canvas while it runs.
- `qbnex.js` compiles the module once per page (streaming while it downloads)
  and makes a fresh instance per run.
- A sleeping program does not use the CPU when the page is cross-origin
  isolated (the worker waits with `Atomics.wait`); a frame that shows the same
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
  saved games and high scores survive a reload;
- scales the screen to the page in whole steps, so pixels stay sharp;
- shows a runtime error with its number, message and line, and a button to
  run the program again.

Serve the folder with the cross-origin isolation headers for live keyboard and
mouse (`qb web --serve` does); without them the program runs, and INPUT reads
the answers given in the bundle.

## What works / what does not

| QBasic | In the browser |
| --- | --- |
| PRINT, CLS, LOCATE, COLOR, SCREEN 0/13/32-bit graphics, `_DISPLAY` | Drawn by the runtime; frames are posted on `_DISPLAY`, `_LIMIT`, `_DELAY` and while the program polls input |
| INKEY$, `_KEYHIT`, `_KEYDOWN`, `_MOUSEINPUT`, `_MOUSEX`, `_MOUSEY`, `_MOUSEBUTTON`, `_MOUSEWHEEL` | Keyboard and mouse events of the canvas (needs the isolation headers) |
| INPUT, LINE INPUT | The prepared answers first, then live typing on the screen |
| SOUND, BEEP, PLAY, `_SND*` | Mixed at 44.1 kHz and played through WebAudio; only the `PLAY "MB"` queue limit applies |
| TIMER, `_DELAY`, `_LIMIT`, `SLEEP n` | The page's clock |
| OPEN, GET, PUT, INPUT #, PRINT #, LINE INPUT #, EOF, LOF, SEEK, KILL, NAME, MKDIR, RMDIR, CHDIR, FILES, `_FILEEXISTS`, `_DIREXISTS` | A file system in memory, one per run, with the desktop's error numbers. `player.js` fills it with the program's data files and keeps what the program writes in the browser (see below) |
| SHELL, TCP, HTTP | Not available: they raise ordinary QBasic errors, which `ON ERROR` can trap |
| JIT | Not available (the VM only) |

Unsupported statements end in QBasic errors, not crashes. Tests:
`node crates/web/tests/run.mjs [path/to/qb_web.wasm]` (headless, in Node; it
also checks the file statements against the desktop's output) and
`cargo test -p qb-web`.
