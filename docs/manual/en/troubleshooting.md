# Messages and troubleshooting

[Manual index](../README.md) · [ภาษาไทย](../th/troubleshooting.md)

## Common problems

### "cargo was not found" during setup

Install Rust from https://rustup.rs and run the setup
script again, or point `QBNEX_QB_EXEC` at a prebuilt `qb-exec`.

### "Cannot locate source file"

Check the path. The compiler resolves a relative source path
against the current folder; when in doubt, give an absolute path.

### The executable is not where I expected

Without `-o` it goes next to the source file. Use
`-o path` to choose.

### `QIR: unsupported: line N: ...`

The statement is one of the few the QIR back end does not
compile yet; see [limitations](limitations.md#statements-that-are-not-supported-or-behave-differently).

### A console program waits at "Press any key to continue"

In an interactive console a program
that ends with `END` waits for a key, as in QBasic; with stdin or stdout redirected (or
`QBNEX_NO_ERROR_DIALOG=1`) it does not. End it with `SYSTEM` to never wait.

### A runtime error opens a dialog in CI

Set `QBNEX_NO_ERROR_DIALOG=1`.

### Antivirus flags a compiled program

Every compiled program is a new, unsigned executable
with data appended. Exclude the QBNex folder or your output folder from scanning.

### `permission denied: ./myprogram` (Linux/macOS)

`chmod +x myprogram`.

### No window or no sound

On Linux check that the ALSA and X11/Wayland libraries are installed;
in Docker see [Docker](docker.md#graphics-programs). Without a GPU the processor draws 3D and `_GPU3D` returns 0;
`SUB _GL` needs an OpenGL driver (`QB_GL=off` disables it).

### Import problems

The form is `'$IMPORT:'module'` (apostrophe, `$IMPORT:`, the name in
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

### Sound test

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

### Reporting bugs

Include the platform, `qb --version`, a minimal program, the expected and the
actual behaviour, and the complete compiler output (`qb file.bas -w -m`). The QIR of the last
build is in `target/qb-temp/program.qir`. Security problems: see [SECURITY.md](../../../SECURITY.md).

## Messages of the compiler

### Build screen

In colour the logo shades from periwinkle through sky blue and mint to light
green; the progress bar is redrawn in place:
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

### A compile error

The detailed form, which is the default (`qb C:\work\app.bas -m`):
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

### Runtime errors

An unhandled runtime error in an interactive console shows the classic
"Unhandled Error #n ... Continue?" dialog. With redirected output or `QBNEX_NO_ERROR_DIALOG=1` it
prints one line to stderr and the program ends with exit code 1. An error in an `$INCLUDE` file
names that file and line.
