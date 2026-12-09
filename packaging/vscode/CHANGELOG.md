# Changelog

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
