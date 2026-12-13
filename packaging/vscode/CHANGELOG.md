# Changelog

## Unreleased

- In an untrusted workspace, Run, debugging and installing packages wait until
  you trust the workspace: they execute its code. A `launch.json` there could
  also pick the compiler the debugger starts.
- Compile and Run of the same file no longer start two compilers that write the
  same program; a second one waits for nothing and does not start.
- A compile clears only the problems of its own file: compiling another file
  no longer empties the Problems panel of the first.
- A language server that fails to start is cleaned up, so restarting it does not
  leave a second one behind.

## 1.1.1

- When the compiler says a module is in a package that is not installed, the
  error has a quick fix (Ctrl+.) that runs `qbit install` in a terminal, in the
  project folder (the nearest `qbnex.toml`) or the file's folder. qbit is the
  one next to the compiler, else the one on PATH. It does not run in an
  untrusted workspace.
- On macOS, `QBNex: Run` with `-o Name.app` in `qbnex.compileArgs` runs the
  program inside the app bundle (`Name.app/Contents/MacOS/Name`) instead of
  saying the program "was not written by this compile".
- Pressing Run again while the file still compiles no longer starts a second
  compile and loses track of the first program's terminal.
- The qbit quick fix is offered only on files on disk, and a second use in
  one project shows the install that still runs instead of starting another.

## 1.1.0

- The publisher is `thirawat27`: the extension id is `thirawat27.qbnex`.
- `qbnex.compileArgs` can be set per machine only, like the tool paths, so a
  workspace cannot choose what the compiler is run with.
- Changing a setting while the language server starts no longer leaves two
  servers running, and an error while finding a tool is reported instead of
  stopping the command.
- The README is written for people who use the extension: a first program,
  every command and key, the snippets, `settings.json` and `launch.json`
  examples, how the tools are found, and troubleshooting.

## 1.0.0

First release on the Visual Studio Marketplace and Open VSX.

- Syntax highlighting for QBasic, QuickBASIC, QB64 and QBNex (`.bas`, `.bi`, `.bm`),
  generated from the keyword tables of the QBNex compiler.
- Snippets for the common blocks and the QBNex standard library.
- `qb-lsp` language server: errors as you type, outline, go to definition,
  find references, hover help, completion and format on save.
- `qb-dap` debugger: breakpoints, stepping, call stack, variables, arrays,
  TYPE fields and watch expressions; no `launch.json` needed.
- `QBNex: Run` (Ctrl+F5) and `QBNex: Compile` (Ctrl+Shift+B), with compiler
  errors in the Problems panel.
- Works in restricted mode: in an untrusted workspace the tool paths come only
  from your user settings.
