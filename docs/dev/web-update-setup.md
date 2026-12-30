# Web build, `qb update` and the setup window

This is the shared contract for four pieces of work that run at the same time.
Each piece owns its own files. The interfaces between pieces are fixed below.
Change an interface only in this file, and tell the owners of the other pieces.

Decisions made by the owner on 2026-12-05:

- `qb web prog.bas` writes a folder by default. `-s` writes one HTML file. Short switches come first and each letter stands for its word (s = single, r = run, p = port, d = data, t = title, o = out).
- The browser build reads and writes files, and it does so in the first release of this work.
- `qb update` downloads the installer, checks it against `SHA256SUMS.txt`, and installs it.
- `qb` checks for a new version at most three times a day. A setting turns the check off.
- The setup window gets a better look and a smoother flow.

## Pieces and owners

| Piece | Owns | Depends on |
| --- | --- | --- |
| W: web runtime | `crates/web/**`, the wasm parts of `crates/engine/exec` and `crates/runtime/core` file I/O | nothing |
| P: `qb web` packer and release | new crate `crates/tools/web-pack` (`qb-web-pack`), `compiler/utilities/cli.bas` (the `web` subcommand only), `.github/workflows/*`, `.github/scripts/portable_bundle.*`, `scripts/setup_*` | W's file names below |
| U: `qb update` | new crate `crates/tools/update` (`qb-update`), `compiler/utilities/cli.bas` (the `update` subcommand and the daily notice only) | nothing |
| S: setup window | `crates/tools/setup/src/gui.rs`, `text.rs`, setup assets | nothing |

P and U both edit `cli.bas`, in different subroutines. Whoever merges second resolves the conflict.

## W: web runtime

### Files the runtime ships (in `crates/web/www/`)

| File | Role |
| --- | --- |
| `qb_web.wasm` | The VM. Built with the `wasm-release` profile, then `wasm-opt -O3` if it is installed. |
| `qbnex.js` | Core loader (`QBNex.load`, `run`). It works in a worker and in Node. |
| `worker.js` | Runs a program off the page thread. |
| `player.js` | `<qbnex-player>` web component and `QBNexPlayer` class for pages that embed a program. |
| `template.html` | The page `qb web` writes. It contains one `<qbnex-player>` and these placeholders: `{{TITLE}}`, `{{BUNDLE}}`. |
| `index.html` | Demo and playground page. It is not shipped to user programs. |

`qb web` copies `qb_web.wasm`, `qbnex.js`, `worker.js`, `player.js` and `template.html`.
Keep those names stable.

### Program bundle (`qbnex.json`)

`qb web` writes this file. `player.js` reads it.

```json
{
  "format": 1,
  "qbnex": "3.x.x version that made it",
  "title": "Program title",
  "program": "prog.qir",
  "files": [ { "path": "DATA/LEVEL1.DAT", "url": "files/DATA/LEVEL1.DAT", "size": 1234 } ],
  "persist": "prog",
  "screen": { "scale": "auto", "smooth": false },
  "input": { "stdin": "" }
}
```

- `files` are loaded into the virtual file system before the program starts, at `path`
  (relative to the program's start folder, `/` or `\`). A `path` that ends with `/` is
  an empty folder and needs no `url` or `data`. In `-s` (single-file) output, each entry has
  `"data": "<base64>"` and no `url`. In that case the bundle also holds the QIR text
  inline under the top-level key `"qir"` (`program` may stay as the file name; the
  player also accepts `"program": { "qir": "..." }`). The player also takes the wasm
  module as base64 under an optional top-level key `"wasm"`; `qb web` does not need it
  (its fetch shim serves `qb_web.wasm`).
- `persist`: the key for the program's saved files in the browser (IndexedDB).
  `null` means writes last only until the page closes.
- `format` other than 1 is refused by the player. Unknown keys are ignored, so later
  versions can add keys.

### The page (`template.html`)

```html
<qbnex-player src="{{BUNDLE}}"></qbnex-player>
<script type="module" src="player.js"></script>
```

- `{{TITLE}}`: the title, HTML-escaped.
- `{{BUNDLE}}`: the bundle's URL: `qbnex.json` in a folder, a
  `data:application/json;base64,...` URL in `-s` output (that bundle has the
  inline `"qir"` and every file's `"data"`). The player `fetch()`es it. Relative file
  URLs are resolved against the bundle's URL; a `data:` bundle has none.
- `-s`: the packer inlines `player.js` and `qbnex.js` and puts a shim first
  that patches `fetch` for `qb_web.wasm`, `Worker` for `worker.js`, and the worker's
  `fetch`. So `player.js` and `worker.js` load the runtime by exactly the relative names
  `qb_web.wasm` and `worker.js` (never a URL computed from `import.meta.url`), and import
  `qbnex.js` with the quoted specifier `'./qbnex.js'`.
- `index.html` of the output is rendered from `template.html`; `template.html` itself is
  not copied.
- `<qbnex-player>` attributes: `src`, `wasm` (URL of `qb_web.wasm`, default
  `qb_web.wasm`), `autostart`. Without `src` the player reads
  `<script type="application/json" id="qbnex-bundle">` (the bundle, or a JSON string
  with its URL).
- Bundle `files[].path` keeps the `--data` folder name as its first part
  (`levels/l1.dat`); `url`s are percent-encoded. `persist` is the program file name in
  lower case with every non-alphanumeric character turned into `-`, or `null`.

### File system in the browser

- There is one in-memory file system per run, inside the wasm module. OPEN, GET, PUT,
  INPUT #, PRINT #, LINE INPUT #, EOF, LOF, SEEK, KILL, NAME, MKDIR, RMDIR, CHDIR,
  FILES, `_FILEEXISTS`, `_DIREXISTS` all work on it, with the same QBasic error
  numbers as on the desktop.
- Seeding: `player.js` passes the bundle files in before `run`.
- Saving: when the program ends, and every few seconds while it runs, `player.js`
  reads the files that changed and stores them under the `persist` key. At the next
  start they are loaded over the bundle files.
- Host exports that the page uses (strings and data are pointer/length pairs from
  `qb_web_alloc`; results are in the buffer at `qb_web_buf()`):
  - `qb_web_fs_put(path, path_len, data, data_len) -> i32`: 0, or -1 when the name is
    refused. A path ending with `/` makes an empty folder. Seeded files are not
    reported as changed.
  - `qb_web_fs_changed() -> usize`: the paths written, made, renamed or removed since
    the last call, LF-separated (a folder ends with `/`).
  - `qb_web_fs_get(path, path_len) -> i32`: the file's length (bytes in the buffer),
    0 for an existing folder path, -1 when it is gone.

  `qbnex.js` wraps them as `qb.fsPut(path, bytes)`, `qb.fsChanged()`, `qb.fsGet(path)`
  and `qb.fsChanges()` (`[{ path, data | null }]`), and `qb.run(qir, stdin, { files })`
  seeds `files` before the run.
- Names behave as on Windows: `\` and `/`, letter case kept but not compared, a drive
  letter ignored. The program starts in `/`.
- Saved files are kept in the IndexedDB database `qbnex`, store `files`, one record
  per file under the key `[persist, lower-case path]`, value `{ path, data }`
  (`data: null` = the program removed it, which hides a bundle file of that name).

### Performance work (measure before and after; report the numbers)

- Add the `wasm-release` profile: `lto = "fat"`, `opt-level = 3`, `codegen-units = 1`,
  `panic = "abort"`. Native builds keep `lto = false`.
- Run `wasm-opt -O3 --enable-bulk-memory --enable-simd` when it is available.
- Use `WebAssembly.compileStreaming` with a fallback. Compile the module once per page.
- Sleep in the worker with `Atomics.wait` on a SharedArrayBuffer when the page is
  isolated. Fall back to the busy wait only when it is not.
- Send a frame only when the screen changed. Avoid the second RGBA copy.
- Measure startup time to the first frame, wasm size (raw and gzip/brotli), and the
  frame rate of `www/examples/graphics`.

### Tests

`node crates/web/tests/run.mjs` covers the file system: seed, read, write, persist and
reload, and the error numbers. CI runs it (P adds the CI step). It takes the wasm path
as its first argument; without one it uses
`target/wasm/wasm32-unknown-unknown/wasm-release/qb_web.wasm`, else `.../release/`.
`node crates/web/tests/bench.mjs` prints the size, startup and frame-rate numbers.

## P: `qb web` packer and release

```
qb web prog.bas                 folder prog_web/
qb web prog.bas -s              single HTML file prog.html   (also: -o name.html)
qb web prog.bas -r              build, serve on localhost, open the browser
qb web prog.bas -r -p 9000      same, on port 9000
qb web prog.bas -d assets       add the folder assets/ to the program's files (repeatable)
```

Short switches are the main form. The long forms are `--single`, `--run`, `--port`,
`--data`, `--title` (`-t`), `--no-persist`, and `--out` (`-o`). Short switches can be
combined, for example `-sr`. An `-o` name that ends in `.html` means `-s`, the same way a
`.qir` name means `--emit-ir` for the compiler. `-r` together with `-s` serves the single file.

- It runs the compiler with `--emit-ir`. It never compiles in the browser.
- It finds the runtime files in this order:
  1. `<install>/web/` next to `qb`
  2. `crates/web/www/` together with `target/wasm/wasm32-unknown-unknown/wasm-release/` in a checkout
- Output: `outdir/` (default `<prog>_web/`) containing `index.html` (from `template.html`),
  the runtime files, `prog.qir`, `qbnex.json` and `files/`. With `-s` the output
  is one HTML file with the scripts and the bundle inline. The wasm is base64 in that file.
- `-r` serves the output on 127.0.0.1 with COOP/COEP headers and opens the default
  browser. It is written in Rust and does not need Node. Ctrl+C stops it. The default port
  is 8080. If that port is taken, it uses the next free one.
- `-d <dir>` adds a folder to `files`. Without `-d`, the packer adds nothing.
  It warns when the program opens a file name that is a string literal and the file is
  missing from the bundle.
- Release: build `qb_web.wasm` once on Linux, and put it with the other runtime files in
  every bundle under `web/`. CI builds the wasm and runs `crates/web/tests/run.mjs`.
- `qb web` goes through `RunToolSubcommand`, the same way as `fmt`, `lsp` and `dap`. The
  launchers `qbnex.cmd` and `scripts/qbnex-launcher.sh` learn the `web` subcommand.

## U: `qb update`

```
qb update            check, then download, verify and install the newest release
qb update --check    print the installed and the newest version; exit 0 = up to date, 10 = update available
qb update --version 3.x.x | --yes | --pre
```

- Source: `https://api.github.com/repos/thirawat27/QBNex/releases/latest`, and
  `/releases` for `--pre`. Send a generic User-Agent `qbnex-update/<version>`. Send no user data.
- Asset: `qbnex_v<ver>_<suffix>-setup[.exe]`. The suffixes are the ones in `release.yml`
  (`win-x64`, `lnx`, `osx`, ...). Verify the asset's SHA-256 against `SHA256SUMS.txt` from
  the same release, and that list against its Ed25519 signature `SHA256SUMS.txt.sig`
  (`qb_net::sign`; required from 2.3.0 on). Stop on a mismatch.
- Install: run the installer with `--yes --dir <current install folder>`, after `qb` has
  exited (Windows cannot replace a running exe). The installer already keeps the previous
  version and brings it back if the install fails.
- Package managers: when the install path is under Scoop (`scoop\apps`) or Homebrew
  (`Cellar`), do not run the installer. Ask, then run `scoop update qbnex` (in a new window once
  `qb` has exited) or `brew upgrade qbnex`. An AppImage is replaced by the release's AppImage.
- HTTP: `ureq` with rustls and the qb-net TLS provider (`crates/tools/net/src/tls`, also used by `crates/runtime/ext`),
  so there is no C or C++.
- Update notice: after a successful compile, `qb` reads the cache file
  `<install>/target/update-check.txt`. The file holds the time of the last check and the
  newest version. If a newer version is known, `qb` prints one line. If the cache is older
  than 8 hours, `qb` starts `qb-update --refresh` in the background, detached, and does
  not wait for it. The notice is skipped when any of these is true: `--quiet`, the `CI`
  variable is set, output is not a terminal, or the setting `checkupdates` is `false`
  (`qb -s:checkupdates=false`).

## S: setup window

- egui (`eframe`) stays. It must work the same on Windows, Linux and macOS.
- Goals: a clear visual hierarchy, a progress view that shows each step, readable
  error and rollback messages, and a finish page with next steps (`qb --version`,
  `qb web`, open the examples). It must work with the keyboard and screen readers
  (accesskit). It supports light and dark themes, and high DPI.
- The installer size must not grow by more than about 200 KB. Fonts or images that are
  added count toward that.
- The engine (`engine.rs`) and the command-line installer are not changed.
