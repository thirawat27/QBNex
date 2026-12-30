# QBNex BASIC for Visual Studio Code

Write, run and debug **QBasic, QuickBASIC, QB64 and QBNex** programs (`.bas`, `.bi`, `.bm`)
in VS Code. The extension is a thin front end over the real QBNex tools, so what you see in
the editor is exactly what the compiler does:

| Tool | What it gives the editor |
| --- | --- |
| `qb` (compiler) | Run, Compile, errors and warnings in the *Problems* panel |
| `qb-lsp` (language server) | live diagnostics, outline, navigation, rename, parameter help, hover, completion, formatting |
| `qb-dap` (debug adapter) | breakpoints, stepping, call stack, variables, watches |

![Highlighting and the outline of a QBasic program](https://github.com/thirawat27/QBNex/raw/HEAD/packaging/vscode/images/screenshots/editor.jpg)

## Contents

- [Quick start](#quick-start)
- [Features at a glance](#features-at-a-glance)
- [Running and compiling](#running-and-compiling)
- [Editing: language server and formatting](#editing-language-server-and-formatting)
- [Snippets](#snippets)
- [Debugging](#debugging)
- [Settings](#settings)
- [How the extension finds the tools](#how-the-extension-finds-the-tools)
- [Troubleshooting](#troubleshooting)
- [Links](#links)

## Quick start

1. **Install QBNex 3.x** from the [QBNex releases](https://github.com/thirawat27/QBNex/releases)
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

That is all: no `tasks.json` or `launch.json` is needed. *QBNex: Get Started with QBNex* in
the Command Palette shows the same steps inside VS Code.

## Features at a glance

- **Syntax highlighting** generated from the compiler's own keyword tables: every language
  keyword and every built-in statement and function, comments (`'`, `REM`, `#`),
  `$` metacommands and `'$INCLUDE`, line numbers, labels, `&H` / `&O` / `&B` literals,
  type suffixes, and SUB / FUNCTION / TYPE names.
- **Errors as you type**: syntax errors, unmatched blocks and missing include files are
  underlined while you edit, before you compile.
- **Navigation**: outline and breadcrumbs, go to definition and find references across the
  file and its `$INCLUDE`s, search of the SUBs, FUNCTIONs and TYPEs of the whole folder.
- **Rename** (F2) of a variable, SUB, TYPE, field or label in every file it is used in.
- **Parameter help** while you type a call, for your own procedures, the standard library
  and the built-in statements and functions.
- **Hover help and completion** for built-in keywords and the standard library, including
  the method style (`names.Add "x"` on a `DIM names AS List`).
- **Format on save** in the QBNex style: keyword case, block indentation, spacing.
- **One-key Run and Compile** with compiler errors in the *Problems* panel, also from the
  ▷ menu, the right-click menus and as VS Code tasks.
- **Status bar item** with the compiler's version and the state of the language server;
  click it for all QBNex commands.
- **Source-level debugger** with breakpoints, stepping, call stack, variables, arrays and
  TYPE fields.
- **Snippets** for the common blocks and the standard library.

![Errors as you type, with keyword help on hover](https://github.com/thirawat27/QBNex/raw/HEAD/packaging/vscode/images/screenshots/diagnostics.jpg)

## Running and compiling

| Command | Key | What it does |
| --- | --- | --- |
| `QBNex: Run BASIC Program` | Ctrl+F5, or the ▷ button in the editor title | Saves, compiles with `qb`, then starts the program in a terminal (like `qb run file.bas`). Running again first closes the last run's terminal. |
| `QBNex: Debug BASIC Program` | (F5 uses `launch.json` when there is one) | Saves, then debugs the program: see [Debugging](#debugging). |
| `QBNex: Compile BASIC Program` | Ctrl+Shift+B | Saves and runs `qb` with `qbnex.compileArgs`. The compiler output goes to the *QBNex* output panel, its errors and warnings to the *Problems* panel. *Cancel* in the notification stops the compiler. |
| `QBNex: New BASIC File` | | Opens a new, unsaved BASIC file (also in *File* → *New File...*). |
| `QBNex: Show QBNex Menu` | click *QBNex* in the status bar | A list of these commands, with the compiler's version and the state of the language server. |
| `QBNex: Show Compiler Output` | | Opens the *QBNex* output panel. |
| `QBNex: Restart Language Server` | | Restarts `qb-lsp`, for example after updating QBNex. |
| `QBNex: Get Started with QBNex` | | Opens the get-started page. |

Run, Debug and Compile are also in the menu of the ▷ button, in the right-click menu of the
editor, and in that of a `.bas` file in the Explorer. A file that has no name yet is saved
first.

All commands are in the Command Palette (Ctrl+Shift+P, type `QBNex`).

By default the executable is written next to the source file. To change where it goes or
to pass more compiler switches, set `qbnex.compileArgs`. Run starts the file named after
`-o` / `--output`. For example, to build into a `bin` folder and show warnings:

```jsonc
// user settings (Ctrl+Shift+P, "Preferences: Open User Settings (JSON)")
{
  "qbnex.compileArgs": [
    "${file}", "-w",
    "-o", "${workspaceFolder}/bin/${fileBasenameNoExtension}${exeExtension}"
  ]
}
```

`qb --help` lists every compiler switch. On macOS, `-o Name.app` builds an app bundle and
Run starts the program inside it.

When `$IMPORT` names a module of a package that is not installed (for example `tensor`
from `mlkit`), the error in the *Problems* panel has a quick fix (Ctrl+.) that runs
`qbit install` in a terminal, in the project folder. It needs a trusted workspace.

### Tasks

In a folder, *Terminal* → *Run Task...* → *qbnex* offers `compile` and `run` for the active
file. To fix the file, add switches or build before something else, write them in `tasks.json`:

```jsonc
// .vscode/tasks.json
{
  "version": "2.0.0",
  "tasks": [
    {
      "type": "qbnex",
      "task": "compile",
      "file": "src/game.bas",
      "args": ["-w"],
      "label": "Build the game",
      "group": { "kind": "build", "isDefault": true }
    }
  ]
}
```

| Option | Meaning |
| --- | --- |
| `task` | `compile`, or `run` to compile and then start the program in a terminal of its own. |
| `file` | The `.bas` file; a relative path starts at the workspace folder. Default: the active file. |
| `args` | More compiler switches, added after those of `qbnex.compileArgs`. |

Errors go to the *Problems* panel. While a BASIC file is active, Ctrl+Shift+B is
*Compile BASIC Program*, not the default build task.

## Editing: language server and formatting

The language server `qb-lsp` starts when you open a QBasic file and gives:

- **Diagnostics** as you type: syntax errors, unmatched blocks (`IF` without `END IF`,
  `FOR` without `NEXT`, ...), include files that are missing.
- **Outline**: SUB, FUNCTION, TYPE and its fields, CONST, labels, and line numbers that are
  jump targets (also in breadcrumbs and *Go to Symbol*, Ctrl+Shift+O).
- **Go to definition** (F12) and **find references** (Shift+F12) across the file and its
  `$INCLUDE`s.
- **Search in the whole folder** (Ctrl+T): SUBs, FUNCTIONs, TYPEs, CLASSes and CONSTs of
  every `.bas`, `.bi` and `.bm` file.
- **Rename** (F2): changes a name everywhere it means the same thing, in every program of the
  folder that includes the file, also in `$"{name}"`, and leaves comments and plain strings
  alone. It refuses, and says why, when the new name is taken or would change what the program does.
- **Parameter help** (Ctrl+Shift+Space): the parameters of the call you type, with the current
  one highlighted.
- **The same name highlighted** in the file, and **folding** of blocks, comments and
  `'#region` ... `'#endregion`.
- **Hover** help for built-in keywords and standard library procedures.
- **Completion**: after `names.` on a `DIM names AS List` it offers `Add`, `Count`, ...,
  and hover on `names.Add` shows the procedure it calls, `List_Add`.
- **Formatting** (Shift+Alt+F) through `qb-fmt`: keyword case, block indentation, spacing.

Rename, parameter help, the search in the whole folder, exact highlighting and exact folding
come from `qb-lsp` and need QBNex 2.7.0 or later; with an older one the rest keeps working.

Format on save is on by default for QBasic files. To turn it off:

```jsonc
{
  "[qbasic]": { "editor.formatOnSave": false }
}
```

Its messages are in the *QBNex Language Server* output panel. To work without the
language server, set `"qbnex.lsp.enabled": false`; highlighting, snippets, Run, Compile
and debugging keep working.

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

## Debugging

![Debugging: breakpoints, call stack and arrays](https://github.com/thirawat27/QBNex/raw/HEAD/packaging/vscode/images/screenshots/debug.jpg)

Press **F5** in a `.bas` file. The extension compiles the program with `qb` and runs it
under `qb-dap` on the qb-exec VM (JIT off). You get:

- breakpoints by line in the launched program and the files it `$INCLUDE`s;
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

The compiler, its arguments and the two tool paths choose what runs on your computer, so
they are read from your user settings (or those of a remote machine) only: a workspace's
`.vscode/settings.json` cannot set them.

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

The same tools run from the command line on every system: `qb fmt file.bas`, `qb lsp`,
`qb dap`.

## Requirements

- VS Code 1.91 or later, or an editor built on it that installs from Open VSX
  (VSCodium, Cursor, Windsurf, ...).
- QBNex 3.x (2.x works too). QBNex 1.x has no language server and no debugger.

## Troubleshooting

| Problem | What to do |
| --- | --- |
| *compile failed (see the QBNex output)* | Open the *QBNex* output panel (View → Output) for the compiler's message; the errors are also in *Problems*. |
| `qb` is not found | Open a new terminal and run `qb --version`. If it fails, reinstall QBNex or set `qbnex.compilerPath` to the full path. After installing, restart VS Code so it sees the new `PATH`. |
| An old compiler runs (`qb --version` shows 1.x) | Another `qb` comes first on `PATH`. Set `qbnex.compilerPath` to the 3.x `qb` (on Windows the `qb.exe` itself). |
| No errors underlined, no hover | The language server did not start: see the *QBNex Language Server* output panel, check `qbnex.lsp.path`, then run *QBNex: Restart Language Server*. The item in the status bar tells its state. |
| *... was not written by this compile* | `qbnex.compileArgs` writes the executable elsewhere than Run expects: keep one `-o <file>` in it. |
| The program waits for input while debugging | Give the configuration an `input` file. |

## Links

- [QBNex on GitHub](https://github.com/thirawat27/QBNex): the compiler, documentation and
  standard library
- [Releases](https://github.com/thirawat27/QBNex/releases)
- [Report a problem](https://github.com/thirawat27/QBNex/issues)
- [Changelog](https://github.com/thirawat27/QBNex/blob/main/packaging/vscode/CHANGELOG.md)
