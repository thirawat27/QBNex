# VS Code, formatter, language server, debugger

[Manual index](../README.md) · [ภาษาไทย](../th/vscode.md)

## VS Code extension (Available)

The extension lives in `packaging/vscode`. Build and install it:

```bash
cd packaging/vscode
npm install
npx vsce package                      # qbnex-<version>.vsix
code --install-extension qbnex-<version>.vsix
```

It needs `qb` (or set `qbnex.compilerPath`) and, for the language features,
`qb-lsp` and `qb-dap` (`cargo build --release -p qb-lsp -p qb-dap`, then put
them on `PATH`, set `qbnex.lsp.path` / `qbnex.dap.path`, or bundle them with
`npm run bundle-server` before packaging). A bundled package is for one
platform: package it with `npx vsce package --target win32-x64` (or
`linux-x64`, `darwin-arm64`, ...).

| Feature | How |
| --- | --- |
| Highlighting | TextMate grammar from the same keyword tables the tools use (all built-ins of the compiler). |
| Snippets | `if`, `for`, `do`, `select`, `sub`, `function`, `type`, `openin`, `onerror`, `gameloop`, `include`, ... (21). |
| Diagnostics | As you type: syntax and block errors (`FOR` without `NEXT`...), missing `$INCLUDE` files. |
| Outline, go to definition, find references | SUB, FUNCTION, TYPE and fields, CLASS with its fields and methods, CONST, labels, line numbers; across `$INCLUDE` files. |
| Rename (F2) | A variable, SUB, FUNCTION, TYPE, field, method, CONST or label in every program of the folder that uses it, also in `$"{name}"`; comments and other strings stay. Refused, with the reason, when the new name is taken or would change what the program does. |
| Search in the whole folder (Ctrl+T) | SUB, FUNCTION, TYPE, CLASS and CONST of every `.bas`, `.bi` and `.bm` file. |
| Parameter help | While you type a call: your own procedures, the standard library, built-in statements and functions. |
| Highlights, folding | The same name in the file; blocks, comments and `'#region` ... `'#endregion`. |
| Hover, completion | Keywords with syntax, standard library procedures with their module, your own symbols; after `x.` the members of the TYPE or CLASS of `x` (and of its base classes), after `ME.` those of the class. |
| Format on save | On by default for QBasic files (`"[qbasic]": {"editor.formatOnSave": false}` to turn it off). |
| `QBNex: Run BASIC Program` (Ctrl+F5, play button) | Save, compile with `qb`, run in a terminal. |
| `QBNex: Compile BASIC Program` (Ctrl+Shift+B) | Compile; output in the *QBNex* panel. The executable goes next to the source by default; `qbnex.compileArgs` changes the arguments. *Cancel* in the notification stops the compiler. |
| `QBNex: Restart Language Server` | Restart `qb-lsp` (`qbnex.lsp.enabled: false` does not start it at all). |
| Debug (F5, or `QBNex: Debug BASIC Program`) | See below. |
| Menus | Run, Debug and Compile are in the play button's menu, and in the right-click menu of the editor and of a `.bas` file in the Explorer. |
| Status bar | The compiler's version and the state of the language server; click it for all commands. |
| Tasks | Type `qbnex` with `"task": "compile"` or `"run"`, and optionally `file` and `args` (more compiler switches), in `tasks.json`. |
| `QBNex: Get Started with QBNex` | A page from installing the compiler to debugging a first program. |

`qbnex.compilerPath`, `qbnex.compileArgs`, `qbnex.lsp.path` and `qbnex.dap.path` are read
from the user settings only: a workspace's `.vscode/settings.json` cannot choose what runs.

## Debugger

Press F5 on a `.bas` file (no `launch.json` needed). `qb-dap` compiles the
program with `qb`, runs it on the qb-exec VM (JIT off) and gives you:

- breakpoints by line in the program and the files it `$INCLUDE`s (a line without a statement moves
  to the next one), pause, continue, step over / into / out (per statement);
- the call stack of SUB/FUNCTION frames;
- variables of each frame and globals: numbers, strings, arrays (up to 1000
  elements shown), TYPE fields, expandable;
- watch and hover expressions: `name`, `name.field`, `name(i, j)`;
- program output in the Debug Console. A program that prints faster than the
  editor reads waits for it.

Stop also ends a compile that is still running. *Run Without Debugging* runs the
program the same way, without breakpoints, and ends it with the session.

`launch.json` options: `program`, `qir` (a QIR file instead of compiling),
`compiler`, `cwd`, `args` (the program's `COMMAND$`), `stopOnEntry`, `input` (a file the program reads as
standard input).

Limits: without `input`, INPUT sees end of file; GOSUB does
not add stack frames; watch expressions are variable paths only.

## Other editors

`qbnex lsp` and `qbnex dap` speak the standard protocols on stdin/stdout.
Example for Neovim (nvim-lspconfig style):

```lua
vim.lsp.config('qbnex', { cmd = { 'qbnex', 'lsp' }, filetypes = { 'basic', 'qbasic' } })
vim.lsp.enable('qbnex')
```

The formatter also works on its own: `qbnex fmt -w file.bas`
(see [commands](commands.md#qbnex-fmt-formatter)).
