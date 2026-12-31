# The `qb` / `qbnex` commands

[Manual index](../README.md) · [ภาษาไทย](../th/commands.md)

`qb` and `qbnex` are the same compiler, and both run the developer tools
(`qb fmt`, `qb lsp`, `qb dap`, `qb web`, `qb update`).

## Compile

```bash
qb hello.bas                  # hello.exe on Windows, ./hello elsewhere
qb hello.bas -o tools/hi.exe  # choose the output file
qb hello.bas -w               # also show warnings
qb run hello.bas              # compile, then run the program
qb run hello.bas -- a b       # ... with COMMAND$ = "a b"
qb hello.bas -wq              # one-letter switches together: -w -q
```

A mistyped switch or file name gets a "Did you mean" with the closest one, and
`qb help` or `qb install` names the command that does it. The
build screen shows an Options line with the switches it took, and after the
build a "Run it" line with the command that starts the program.

Without `-o` the executable goes next to the source file. A relative source
path is resolved against the current folder.

| Switch | Meaning |
| --- | --- |
| `<file>` | Source file (UTF-8, or CP437 bytes as QBasic saved them). |
| `-o <file>` | Output executable. On macOS a name ending in `.app` makes an app bundle. A name ending in `.qir` writes the program's QIR text instead (what [qb-web](../../../crates/web/README.md) runs). |
| `--emit-ir` | Write the QIR text instead of an executable (`-o x.exe` becomes `x.qir`). |
| `--native` | Link the program to an ordinary executable of machine code (see [Native executables](#native-executables---native)). |
| `--desktop-file` | Linux: also write `<name>.desktop` (and the `$EXEICON` icon as `<name>.png`) next to the program. |
| `run <file>`, `--run` | Run the program after a successful build, from the current folder; qb exits with the program's exit code. What qb itself prints (banner, diagnostics, "Running", "Program ended") goes to stderr, so `qb run app.bas > out.txt` keeps the program's output alone. |
| `-- <args>` | Arguments for the program (`COMMAND$`); the program runs after the build. |
| `--output`, `--quiet`, `--warnings`, `--no-color`, `--explicit`, `--werror` | Long spellings of `-o`, `-q`, `-w`, `-m`, `-e`, `-Werror`. |
| `-w` | Show warnings, and a warning count at the end (without `-w` the build says how many it did not show). |
| `-Werror`, `--warnings-as-errors` | Treat warnings as errors (exit code 1). |
| `-q` | Quiet: no banner or progress (warnings and errors are still shown). |
| `-m` | No colours in the compiler output. |
| `-k`, `--compact-errors` | Short diagnostics (detailed ones are the default). |
| `-d`, `--verbose-errors` | Detailed diagnostics plus the two source lines before and after each one. |
| `-e` | `OPTION _EXPLICIT` for this compilation. |
| `-s[:setting=true/false]` | Show or change compiler settings (`ignorewarnings`; `checkupdates`, on by default, see [`qbnex update`](#qbnex-update-new-releases); `debuginfo` is kept but has no effect). `-s` alone lists them with the settings file. |
| `-h`, `--help` · `-v`, `--version` · `-i`, `--info`, `--about` · `-g`, `--examples` | Help; the version (one line); project information (folders, settings file, platform, license); examples with what each does. The Windows-style `/?`, `/help` and `/version` work too. |

Exit code 0 means the program compiled (with `--run`, the exit code is the
program's). Diagnostics name the file, line and
column and quote the source line.

### Compiler settings

`qb -s` reads and writes `target/qb-config.ini` in the QBNex folder:

| Setting | `-s` switch | Default | Meaning |
| --- | --- | --- | --- |
| `DebugInfo` | `-s:debuginfo=true/false` | `false` | Accepted for old scripts; no effect. |
| `IgnoreWarnings` | `-s:ignorewarnings=true/false` | `false` | Hide warnings even with `-w` or `-Werror`. |
| `CheckUpdates` | `-s:checkupdates=true/false` | `true` | Look for a newer release three times a day and say so. |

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

## Run

Run the executable you built: `hello.exe` or `./hello`.

- An unhandled runtime error in an interactive console shows the classic
  "Unhandled Error #n ... Continue?" dialog. When output is redirected, or
  `QBNEX_NO_ERROR_DIALOG=1` is set, it prints one line to stderr instead and
  the program ends with exit code 1. Scripts and CI should set the variable.
- `qb run file.bas` (run on the VM without writing an executable) is
  **Planned**.

## How a program is built

The compiler writes QIR (the QBNex intermediate representation,
`docs/dev/qir.md`) and appends it, compressed, to the launcher with the
prebuilt Rust runner packed behind it (`crates/engine/exec/bin/<os>/qb-exec.pack`;
a copy of `qb-exec` when setup made no packed runner). No linker runs. The
launcher unpacks the runner once into the user's cache folder and starts it.
The runner lowers QIR to bytecode, runs it on a register VM and
compiles hot loops to native code with Cranelift
(`QB_JIT=off|eager|<threshold>`). `$JIT:OFF` in a program keeps it in the
interpreter (unless `QB_JIT` is set): for short or string-heavy programs, such as
`qb` itself, compiling to machine code costs more time and memory than it saves.
A statement the QIR back end does not
cover yet stops the build with `QIR: unsupported: line N: ...`.

## Native executables: `--native`

```bash
qb update --native-kit             # once: get the linker and the runtime library
qb game.bas --native               # link game (game.exe on Windows)
```

`--native` compiles the program to machine code and links it with the runtime
into an ordinary executable: nothing is appended to it, no runner is unpacked
into the cache folder, and nothing is compiled when it starts. It works for
console programs and for programs with a window, and gives the same output as the
default kind at about the same speed. The file is larger (about 24 MB against
5 to 8 MB). What it needs on each system is in
[limitations](limitations.md#two-kinds-of-executable).

`qb update --native-kit` downloads the native kit of the installed version
(about 100 MB) from the GitHub release, checks it like the installer, and puts it
in `crates/engine/exec/bin/<os>/native/` of the QBNex folder. A kit belongs to one
version: after `qb update`, run it again. Without a kit, or when linking fails,
`--native` stops with a message and exit code 1.

## `qbnex fmt`: formatter

```bash
qbnex fmt file.bas                 # print the formatted file
qbnex fmt -w *.bas                 # rewrite files in place
qbnex fmt --check src/*.bas        # exit 1 and list files that would change
type file.bas | qbnex fmt          # stdin to stdout (Windows; `cat` elsewhere)
```

Options: `--keyword-case upper|lower|preserve` (default `upper`),
`--indent N` (default 4), `--tabs`, `--line-ending auto|lf|crlf`.

The formatter changes keyword case, indentation of blocks (CASE one level
inside SELECT; line numbers and labels in column 0) and spacing. It never
changes comments, strings, `DATA` items, metacommands or the names in
`DECLARE LIBRARY`, keeps the file's encoding (CP437 stays CP437), and
formatting twice gives the same result. On Windows `qb.cmd fmt` works too.

## `qbnex lsp`: language server

Starts the Language Server Protocol server on stdin/stdout, for editors
other than VS Code (Neovim, Helix, Emacs, Sublime LSP...). Configure the
editor to run `qbnex lsp` (or `qb-lsp`) for `.bas`, `.bi`, `.bm` files.
Features: diagnostics, outline, go to definition, references and rename across
`$INCLUDE` files, symbols of the whole workspace, parameter help, highlights,
folding, hover help for keywords and standard library procedures, completion,
formatting. See [VS Code and tools](vscode.md).

## `qbnex dap`: debugger

Starts the Debug Adapter Protocol server on stdin/stdout. Editors start it
for you (VS Code: F5). It compiles the program with `qb` and runs it on
the VM with breakpoints, stepping and variable views. See
[VS Code and tools](vscode.md#debugger).

## `qb web`: pack a program for the browser

```bash
qb web game.bas [-s] [-r [-p <port>]] [-d <dir>]... [-t <title>] [-o <out>] [--no-persist]
```

Compiles the program to QIR and writes a page (a folder, or one HTML file with
`-s`) that runs it in a browser. `-r` serves the result on 127.0.0.1 and opens
the browser. `qb web --help` lists the switches; the details are in
[Web build](web.md#pack-a-program-qb-web).

## `qbnex update`: new releases

```
qbnex update                  look for a newer release, then download, verify and install it
qbnex update --check          print the installed and the newest version; exit code 0 = up to date, 10 = update available
qbnex update --yes            do not ask before installing
qbnex update --version 3.x.x  install that release instead of the newest
qbnex update --pre            also consider pre-releases
qbnex update --native-kit     get what qb --native needs, for the installed version
```

`qb update` reads the release list of the GitHub project (it sends only a generic
`qbnex-update/<version>` User-Agent, nothing about you or your machine), downloads the
installer for your system, and checks its SHA-256 against the release's `SHA256SUMS.txt`,
and that list against its Ed25519 signature `SHA256SUMS.txt.sig`. It stops, and installs
nothing, when the checksum differs or is missing, or when a release from 2.3.0 on has no
valid signature. The installer
then runs in the background with `--yes --dir <your install folder>` after `qb` has
exited; what it says is written to a log file whose path is printed. The installer keeps
the previous version and puts it back if the update fails.

An install under Scoop or Homebrew is updated by that package manager: `qb update` asks,
then runs `scoop update qbnex` (in a window of its own once `qb` has exited) or
`brew upgrade qbnex`. An AppImage is replaced by the release's AppImage. A source checkout or an unpacked archive is not
replaced; `qb update` says so.

After a successful build in a terminal, `qb` reads the result of the last
check (`target/update-check.txt` in the install folder) and prints one line when a newer
release exists. When that file is eight hours old (so at most three checks a day), `qb` starts `qb-update --refresh` in the
background and does not wait for it. No line and no check happen with `-q`, when the
`CI` variable is set, when the output is not a terminal, or after
`qb -s:checkupdates=false` (`qb -s:checkupdates=true` turns it back on).

## Environment variables

| Variable | Effect |
| --- | --- |
| `QBNEX_NO_ERROR_DIALOG=1` | Runtime errors go to stderr, exit code 1, no dialog; `END` also does not wait with "Press any key to continue". Without it the dialog is still skipped when stdout or stderr is redirected. |
| `QB_JIT=off` / `eager` / `<n>` | QIR runner: no JIT, compile at once, or after n loop iterations. |
| `QB_GPU=off` / `vulkan`, `opengl`, `dx12`, `metal` / `verbose` | Never use the GPU (the window and 3D fall back to software, `_GPU3D` returns 0) / use this graphics interface only / log the choice. Commas join words: `opengl,verbose`. |
| `QBNEX_HEADLESS` | Run graphics programs without a window (tests). |
| `QB_JIT_THREADS=<n>` | Number of threads the JIT compiles with (default: up to 8, fewer on a CPU with fewer threads and for a small program). |
| `QB_JIT_STATS=1` | Print JIT statistics, including compile times, on stderr. |
| `QB_EXEC_TIMING=1` | Print how long each start-up step took (reading the program, parsing, checking and lowering the QIR, running) on stderr. |
| `QB_PROFILE=<file>` | Write the hottest functions and source lines (a line of an `$INCLUDE` file with the file's name), with call counts and inclusive time, to the file when the program ends (a sample every millisecond; use it with `QB_JIT=off`). |
| `QB_EXEC_DISASM=1` | Print the bytecode the runner made from the QIR on stderr. |
| `QB_GPU_FALLBACK=1` | The program uses only the software adapter, for example WARP on Windows (offscreen rendering, and the window when that adapter can present to it). |
| `QBNEX_NATIVE_KIT=<dir>` | Native kit folder used by `qb-exec build --native-link` instead of `native/` next to the runner. `qb --native` uses it too. |
| `QBNEX_INPUT_SCRIPT=<file>` | Feed keyboard, mouse and window events from a script (tests; one command per line: `wait 100`, `key a`, `type Hi`, `click 1`, `close`, `snapshot`, `pixel x y`, ...; the full list is at the top of `crates/runtime/core/src/script.rs`). |
| `QBNEX_FB_CAPTURE=<file>` | Append the display page to the file at each `_DISPLAY` and at the end (conformance tests). |
| `QB_AUDIO_DEVICE=null` / `none` | Silent audio device that keeps real time / no audio at all (tests). |
| `QBNEX_LPRINT=<file>` | `LPRINT` and `_PRINTIMAGE` append to this text file instead of printing. |
| `QB_GL=off` | Never create an OpenGL context: `SUB _GL` is not run. |
| `NO_COLOR` | Any value: the compiler prints without colours, like `-m`. Output to a pipe, a file or a CI log is uncoloured anyway. |
