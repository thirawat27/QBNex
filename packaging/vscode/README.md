# QBNex BASIC for Visual Studio Code

Write, run and debug **QBasic, QuickBASIC, QB64 and QBNex** programs (`.bas`, `.bi`, `.bm`)
in VS Code. The extension is a thin front end over the real QBNex tools, so what you see in
the editor is exactly what the compiler does:

| Tool | What it gives the editor |
| --- | --- |
| `qb` (compiler) | Run, Compile, errors and warnings in the *Problems* panel |
| `qb-lsp` (language server) | live diagnostics, outline, go to definition, references, rename, hover, completion, signature help, inlay hints, call counts, folding, formatting |
| `qb-dap` (debug adapter) | breakpoints, stepping, call stack, variables, watches |

![Highlighting and the outline of a QBasic program](https://github.com/thirawat27/QBNex/raw/HEAD/packaging/vscode/images/screenshots/editor.jpg)

## Contents

- [Quick start](#quick-start)
- [Features at a glance](#features-at-a-glance)
- [Running and compiling](#running-and-compiling)
- [Editing: language server and formatting](#editing-language-server-and-formatting)
- [Editor tools](#editor-tools)
- [Snippets](#snippets)
- [Debugging](#debugging)
- [Settings](#settings)
- [How the extension finds the tools](#how-the-extension-finds-the-tools)
- [Troubleshooting](#troubleshooting)
- [Links](#links)

## Quick start

1. **Install QBNex 2.x** from the [QBNex releases](https://github.com/thirawat27/QBNex/releases)
   (Windows, Linux and macOS). The installer puts `qb` on `PATH`; the release bundle also
   holds `qb-lsp` and `qb-dap`. Check it in a new terminal:

   ```
   qb --version
   ```

2. **Install this extension** from the Visual Studio Marketplace or Open VSX, then open a
   folder with a `.bas` file (or create `hello.bas`):

   ```basic
   $CONSOLE:ONLY
   INPUT "What is your name"; name$
   PRINT "Hello, "; name$; "!"
   ```

3. **Press Ctrl+F5** to run it, **F5** to debug it, **Ctrl+Shift+B** to only compile it.

That is all: no `tasks.json` or `launch.json` is needed.

## Features at a glance

- **Syntax highlighting** generated from the compiler's own keyword tables: every language
  keyword and every built-in statement and function, comments (`'`, `REM`, `#`),
  `$` metacommands and `'$INCLUDE`, line numbers, labels, `&H` / `&O` / `&B` literals,
  type suffixes, and SUB / FUNCTION / TYPE names.
- **Errors as you type**: syntax errors, unmatched blocks and missing include files are
  underlined while you edit, before you compile.
- **Navigation**: outline and breadcrumbs, go to definition, find references and rename (F2)
  across the file and its `$INCLUDE`s; Ctrl+click an `$INCLUDE` to open the file.
- **Hover help and completion** for built-in keywords and the standard library, including
  the method style (`names.Add "x"` on a `DIM names AS List`).
- **Format on save** in the QBNex style: keyword case, block indentation, spacing.
- **One-key Run and Compile** with compiler errors in the *Problems* panel.
- **Source-level debugger** with breakpoints, stepping, call stack, variables, arrays and
  TYPE fields.
- **Snippets** for the common blocks and the standard library.
- **Editor tools**: renumber or remove line numbers (jumps follow), code statistics, a
  TODO view, and a CP437 character chart that inserts `CHR$(n)`.

![Errors as you type, with keyword help on hover](https://github.com/thirawat27/QBNex/raw/HEAD/packaging/vscode/images/screenshots/diagnostics.jpg)

## Running and compiling

| Command | Key | What it does |
| --- | --- | --- |
| `QBNex: Run` | Ctrl+F5, or the ▷ button in the editor title | Saves, compiles with `qb`, then starts the program in a terminal (like `qb run file.bas`). Running again first closes the last run's terminal. |
| `QBNex: Compile` | Ctrl+Shift+B | Saves and runs `qb` with `qbnex.compileArgs`. The compiler output goes to the *QBNex* output panel, its errors and warnings to the *Problems* panel. |
| `QBNex: Restart Language Server` | | Restarts `qb-lsp`, for example after updating QBNex. |

All commands are in the Command Palette (Ctrl+Shift+P, type `QBNex`).

By default the executable is written next to the source file. To change where it goes or
to pass more compiler switches, set `qbnex.compileArgs`. Run starts the file named after
`-o` / `--output`. For example, to build into a `bin` folder and show warnings:

```jsonc
// .vscode/settings.json
{
  "qbnex.compileArgs": [
    "${file}", "-w",
    "-o", "${workspaceFolder}/bin/${fileBasenameNoExtension}${exeExtension}"
  ]
}
```

`qb --help` lists every compiler switch.

### Build tasks

*Terminal → Run Task* offers **qbnex: Build current file**: `qb` with `qbnex.compileArgs`, its
messages in the task terminal and the *Problems* panel. To pin the file or add switches, put a
task in `.vscode/tasks.json`:

```jsonc
{
  "version": "2.0.0",
  "tasks": [
    {
      "type": "qbnex",
      "file": "src/game.bas",
      "args": ["-w"],
      "group": { "kind": "build", "isDefault": true },
      "label": "Build game"
    }
  ]
}
```

For your own shell tasks that run `qb`, the problem matchers `$qbnex` (errors),
`$qbnex-warning` and `$qbnex-lint` (`-w` warnings) read its messages; give `qb` the `-q`
switch so no progress bar is mixed in.

## Editing: language server and formatting

The language server `qb-lsp` starts when you open a QBasic file and gives:

- **Diagnostics** as you type: syntax errors, unmatched blocks (`IF` without `END IF`,
  `FOR` without `NEXT`, ...), include files that are missing.
- **Outline**: SUB, FUNCTION, TYPE and its fields, CONST, labels, and line numbers that are
  jump targets (also in breadcrumbs and *Go to Symbol*, Ctrl+Shift+O).
- **Go to definition** (F12) and **find references** (Shift+F12) across the file and its
  `$INCLUDE`s.
- **Rename** (F2) of a SUB, FUNCTION, TYPE, field, CONST, label or variable. A parameter or
  local changes only inside its procedure, a program-wide name skips procedures where a
  local of the same name hides it, and each use keeps its type suffix (`n%`, `n`).
  Built-in names, method calls (`x.Add`) and line numbers are not renamed.
- **Folding** of every block (IF, FOR, DO, WHILE, SELECT CASE, SUB, FUNCTION, TYPE, ...), each
  part on its own (`IF` to `ELSE`, `ELSE` to `END IF`), `' #region` ... `' #endregion`, and
  runs of comment lines.
- **Signature help** while you type the arguments of a SUB or FUNCTION of the program, a
  standard library procedure or a built-in (`LOCATE 3, ` shows `column%`; `_RGB32` shows
  both of its forms).
- **Parameter names** as inlay hints before the arguments of the program's own procedures
  and library procedures with two or more parameters (not when the argument already has
  the name). Turn them off with `"editor.inlayHints.enabled"` in `"[qbasic]"`.
- **Call counts** above each SUB and FUNCTION; click one to list the calls. A SUB or
  FUNCTION of a `.bas` file that nothing calls is shown faded.
- **Highlighting** of the uses of the name under the cursor (with the scopes rename uses),
  and **Go to Symbol in Workspace** (Ctrl+T) over the open files and the workspace's sources.
- **Hover** help for built-in keywords and standard library procedures.
- **Completion**: after `names.` on a `DIM names AS List` it offers `Add`, `Count`, ...,
  and hover on `names.Add` shows the procedure it calls, `List_Add`.
- **Formatting** (Shift+Alt+F) through `qb-fmt`: keyword case, block indentation, spacing.

Format on save is on by default for QBasic files. To turn it off:

```jsonc
{
  "[qbasic]": { "editor.formatOnSave": false }
}
```

Its messages are in the *QBNex Language Server* output panel. To work without the
language server, set `"qbnex.lsp.enabled": false`; highlighting, snippets, Run, Compile
and debugging keep working.

## Editor tools

| Command | What it does |
| --- | --- |
| `QBNex: Renumber Lines` | Gives the numbered lines new numbers (it asks for the start and step, offering `qbnex.lineNumbers.start` and `.step`) and changes every `GOTO`, `GOSUB`, `THEN`, `ELSE`, `RESTORE`, `RESUME`, `RETURN` and `RUN` to match. Lines without a number keep having none; `ON ERROR GOTO 0` stays. |
| `QBNex: Remove Unused Line Numbers` | Removes the line numbers nothing jumps to; the ones a jump uses stay, so the program runs the same. |
| `QBNex: Show Code Statistics` | Lines (code, comments, blank), SUBs, FUNCTIONs, TYPEs, line numbers and `$INCLUDE`s of the file. The status bar shows the SUB, FUNCTION and code line counts (`qbnex.codeStats.statusBar`); click it for the rest. |
| `QBNex: Show ASCII Chart (CP437)` | The 256 characters as `PRINT CHR$(n)` shows them; click one to insert `CHR$(n)` at the cursor. |
| `QBNex: Insert CHR$() Code` | The same from a list you can type in (`219`, `&HDB`). |

The **QBNex TODOs** view in the Explorer lists `TODO`, `FIXME`, `BUG`, `HACK` and `NOTE`
comments (in capitals, after `'` or `REM`) of the workspace's `.bas`, `.bi` and `.bm` files;
click one to go there.

## Snippets

Type the prefix and press Tab.

| Prefix | Inserts |
| --- | --- |
| `if`, `ifelse` | `IF ... END IF`, `IF ... ELSE ... END IF` |
| `for` | `FOR ... NEXT` |
| `do`, `dowhile`, `while` | `DO ... LOOP UNTIL/WHILE`, `DO WHILE ... LOOP`, `WHILE ... WEND` |
| `select` | `SELECT CASE` with `CASE ELSE` |
| `sub`, `function`, `type` | procedure and TYPE blocks |
| `dimshared` | `DIM SHARED` |
| `openin`, `openout` | read a text file line by line, write a text file (`FREEFILE`, `OPEN`, `CLOSE`) |
| `onerror` | `ON ERROR GOTO` with a handler that prints `ERR` and `ERL` |
| `declib` | `DECLARE LIBRARY` block |
| `gameloop` | a 32-bit `_NEWIMAGE` screen and a frame loop with `_LIMIT` and `_DISPLAY`, Esc ends it |
| `include` | `'$INCLUDE:` |
| `import` | `'$IMPORT:` with a choice of standard library modules |
| `list`, `dict`, `json` | a `List`, a `Dict`, parsing JSON with the standard library |
| `newprogram`, `newgraphics`, `newclassic` | a console program with a main SUB, a 32-bit window, a classic `SCREEN 12` program |
| `forstep`, `forrev`, `ifelseif`, `selectrange` | FOR with STEP, FOR counting down, IF with ELSEIF, SELECT CASE with `IS` and `TO` |
| `doloopu`, `doloopw`, `dountil` | the other DO loop forms |
| `functiont`, `dataread` | a FUNCTION with typed parameters, DATA with a READ loop |
| `openappend`, `openbinary` | append to a text file, read a file's bytes |
| `keycheck`, `mousecheck`, `waitkey`, `yesno`, `menu`, `timerdelay`, `random` | keyboard (arrows, Esc), mouse, waiting for a key, a Y/N question, a numbered menu, a timed wait, a random whole number |
| `circlef`, `loadimage`, `doublebuffer`, `loadsound`, `loadfont`, `clipboard` | graphics, image, sound, font and clipboard helpers |
| `deg2rad`, `rad2deg`, `clamp`, `lerp`, `distance2d`, `bubblesort` | small math FUNCTIONs and an array sort |
| `$if` | `$IF WIN` ... `$ELSE` ... `$END IF` for code that differs per system |

## Debugging

![Debugging: breakpoints, call stack and arrays](https://github.com/thirawat27/QBNex/raw/HEAD/packaging/vscode/images/screenshots/debug.jpg)

Press **F5** in a `.bas` file. The extension compiles the program with `qb` and runs it
under `qb-dap` on the qb-exec VM (JIT off). You get:

- breakpoints by line in the launched file;
- continue, pause, step over / into / out (per statement);
- the call stack of SUB / FUNCTION frames;
- variables of each frame and the globals: numbers, strings, arrays (up to 1000 elements
  shown) and TYPE fields;
- watch and hover expressions: `name`, `name.field`, `name(i, j)`.

Program output goes to the Debug Console. A program that reads input needs an `input`
file (below); without it `INPUT` sees end of file.

To keep debug options, add a configuration (*Run and Debug* → *create a launch.json file*,
or *Add Configuration* → *QBNex: Debug program*):

```jsonc
// .vscode/launch.json
{
  "version": "0.2.0",
  "configurations": [
    {
      "type": "qbnex",
      "request": "launch",
      "name": "Debug QBNex program",
      "program": "${file}",
      "args": ["--verbose", "data.txt"],
      "input": "${workspaceFolder}/test-input.txt",
      "stopOnEntry": false
    }
  ]
}
```

| Option | Default | Meaning |
| --- | --- | --- |
| `program` | `${file}` | The `.bas` file to debug. |
| `qir` | | Use this QIR file instead of compiling the program. |
| `compiler` | `qbnex.compilerPath` | Compiler command used to produce the QIR. |
| `cwd` | the program's folder | Working directory of the program. |
| `args` | `[]` | Arguments the program gets (`COMMAND$`): a list of strings, or one string that is one argument. |
| `stopOnEntry` | `false` | Stop at the first statement. |
| `input` | | File the program reads as standard input (`INPUT`, `LINE INPUT`). |

## Settings

| Setting | Default | Meaning |
| --- | --- | --- |
| `qbnex.compilerPath` | `qb` | Compiler command or full path (`~` and the variables below are expanded). On Windows a `.cmd` front end is replaced by the `qb.exe` next to it. |
| `qbnex.compileArgs` | `["${file}", "-o", "${fileDirname}/${fileBasenameNoExtension}${exeExtension}"]` | Compiler arguments for Compile and Run; Run starts the `-o` file, else the executable next to the source. |
| `qbnex.lsp.enabled` | `true` | Start the language server. |
| `qbnex.lsp.path` | (empty) | Path of `qb-lsp`; empty means it is looked up (next section). |
| `qbnex.dap.path` | (empty) | Path of `qb-dap`; empty means it is looked up (next section). |
| `qbnex.lineNumbers.start` | `10` | First number *Renumber Lines* offers. |
| `qbnex.lineNumbers.step` | `10` | Step *Renumber Lines* offers. |
| `qbnex.codeStats.statusBar` | `true` | SUB, FUNCTION and code line counts in the status bar. |

Variables in `qbnex.compilerPath` and `qbnex.compileArgs`: `${file}`, `${fileDirname}`,
`${fileBasename}`, `${fileBasenameNoExtension}`, `${fileExtname}`, `${exeExtension}`
(`.exe` on Windows, empty elsewhere), `${workspaceFolder}`, `${userHome}`, `${env:NAME}`.

Example for a compiler that is not on `PATH`:

```jsonc
{
  "qbnex.compilerPath": "C:/QBNex/qb.exe",   // Linux / macOS: "~/qbnex/qb"
  "qbnex.lsp.path": "C:/QBNex/qb-lsp.exe"
}
```

## How the extension finds the tools

**Compiler**: `qbnex.compilerPath`, by default `qb` on `PATH` (`qbnex` works too). On
Windows `qb.cmd` / `qbnex.cmd` are front ends: the extension starts the `qb.exe` next to
them.

**`qb-lsp` and `qb-dap`**, first match wins:

1. `qbnex.lsp.path` / `qbnex.dap.path`, when set;
2. the copy bundled in the extension (platform packages);
3. `qb-lsp` / `qb-dap` on `PATH`;
4. the one in the compiler's folder (the install folder; on Linux and macOS the installer
   puts only `qb` and `qbnex` on `PATH`);
5. `qb lsp` / `qb dap` through the compiler.

In an untrusted workspace (restricted mode) the tool paths come only from your user
settings, never from the workspace's `.vscode/settings.json`.

The same tools run from the command line on every system: `qb fmt file.bas`, `qb lsp`,
`qb dap`.

## Requirements

- VS Code 1.91 or later, or an editor built on it that installs from Open VSX
  (VSCodium, Cursor, Windsurf, ...).
- QBNex 2.x. QBNex 1.x has no language server and no debugger.

## Troubleshooting

| Problem | What to do |
| --- | --- |
| *compile failed (see the QBNex output)* | Open the *QBNex* output panel (View → Output) for the compiler's message; the errors are also in *Problems*. |
| `qb` is not found | Open a new terminal and run `qb --version`. If it fails, reinstall QBNex or set `qbnex.compilerPath` to the full path. After installing, restart VS Code so it sees the new `PATH`. |
| An old compiler runs (`qb --version` shows 1.x) | Another `qb` comes first on `PATH`. Set `qbnex.compilerPath` to the 2.x `qb` (on Windows the `qb.exe` itself). |
| No errors underlined, no hover | The language server did not start: see the *QBNex Language Server* output panel, check `qbnex.lsp.path`, then run *QBNex: Restart Language Server*. |
| *... was not written by this compile* | `qbnex.compileArgs` writes the executable elsewhere than Run expects: keep one `-o <file>` in it. |
| The program waits for input while debugging | Give the configuration an `input` file. |

## Links

- [QBNex on GitHub](https://github.com/thirawat27/QBNex): the compiler, documentation and
  standard library
- [Releases](https://github.com/thirawat27/QBNex/releases)
- [Report a problem](https://github.com/thirawat27/QBNex/issues)
- [Changelog](https://github.com/thirawat27/QBNex/blob/main/packaging/vscode/CHANGELOG.md)
