# Changelog

## Unreleased

- Rename (F2) through `qb-lsp`, with the scopes of parameters and locals; each
  use keeps its type suffix.
- Folding of every block and each of its parts, `' #region`, and comment runs.
- Signature help for the program's procedures, the standard library and the
  built-ins; parameter-name inlay hints; call counts over SUBs and FUNCTIONs;
  faded SUBs and FUNCTIONs that nothing calls; highlighting of a name's uses;
  Go to Symbol in Workspace.
- 34 more snippets (program templates, loop and IF forms, input, graphics,
  files, math helpers), each checked to compile with `qb`. The `sub`,
  `function` and `dimshared` snippets no longer default to `Name`, which is a
  keyword.
- `QBNex: Renumber Lines` and `QBNex: Remove Unused Line Numbers`: jumps follow
  the new numbers, and numbers a jump uses are kept.
- `QBNex: Show Code Statistics`, with SUB / FUNCTION / code line counts in the
  status bar.
- The QBNex TODOs view in the Explorer.
- Ctrl+click on an `$INCLUDE` file name opens it.
- `QBNex: Show ASCII Chart (CP437)` and `QBNex: Insert CHR$() Code`.
- The `qbnex` task type (*Run Task → qbnex: Build current file*) and the
  `$qbnex`, `$qbnex-warning` and `$qbnex-lint` problem matchers.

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
