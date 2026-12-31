# Compilation pipeline

[Developer reference](README.md)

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

## Pre-pass

The compiler reads the source, inlines `$INCLUDE` files, evaluates `$IF`/`$LET`,
resolves `'$IMPORT` lines (module declarations go before the program, procedures after it, so
diagnostics still name the module file and line), rewrites `DEF FN` and CLASS into ordinary
procedures (`classes.bas`; `class_objects.bas` lowers `NEW`, `SUPER` and the like, and
`ir_objects.bas` emits the references), and records variables, procedures and types.

<!-- docs-test: skip needs mylib.bas -->
```basic
'$IMPORT:'qbnex'
'$INCLUDE:'mylib.bas'

$LET DEBUG_MODE = 1
$IF DEBUG_MODE = 1 THEN
    PRINT "Debug mode enabled"
$END IF
```

## QIR emission

Each statement is checked and lowered to QIR: typed registers, loads and stores
of variables, calls into the runtime (`rt PRINTS`, `rt SCREEN`, ...), labels and branches.
Procedures the program cannot reach (most of an imported module, as a rule) are checked but left
out of the QIR. The QIR
of the last build stays in `target/qb-temp/program.qir` in the QBNex folder (each running
compiler uses its own `target/qb-temp<N>` folder). A statement the QIR back end does not cover
stops the build with `QIR: unsupported: line N: ...`.

## Packaging and execution

The output is the launcher `qb-stub` with the prebuilt runner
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

## Sizes and speed

A small program compiles quickly; compile time grows with the size of the
program. Every program carries the packed runner (with graphics, sound, network and the JIT)
plus its compressed QIR: on Windows x64 a hello world is about 4.8 MB and a window or 3D program
about 6.2 MB (a copy of the runner is 19.5 MB). A console program that uses no 3D gets the runner
built without the GPU back end (`qb-exec-lite.pack`). The program runs as fast as with a copy of
the runner. A small console program starts and ends in about 16 ms on the Windows development
machine; the first start after a new runner build unpacks it (a tenth of a second,
plus a virus scan of the new file). `QBNEX_PACK=0` at setup writes a copy of the runner instead.

## How the compiler builds itself

The compiler is BASIC and compiles itself:

1. **Bootstrap**: `bootstrap/qbnex.qir` (the compiler, already translated to QIR) is packed into the runner `qb-exec`, giving the stage-0 compiler `qb-stage0`
2. **Self-hosting**: stage 0 compiles `compiler/qbnex.bas` and its modules into `qb` / `qb.exe`; `scripts/selfhost_fixpoint.*` checks that the next generations produce the same QIR and that it equals `bootstrap/qbnex.qir` (the Windows build of the compiler, so only Windows compares against it)
3. **Code generation**: the compiler translates BASIC into QIR
4. **Packaging**: the output is the runner with the program's QIR appended
5. **Runtime**: `qb-exec` runs the QIR with the Rust runtime crates

`compiler/qbnex.bas` is the main orchestrator; most of the compiler lives in
`compiler/utilities/` (QIR emission in `ir_*.bas`, CLI in `cli.bas`, shared state in
`state.bas`).
Rebuild steps, required checks and code conventions: [CONTRIBUTING.md](../../CONTRIBUTING.md).
