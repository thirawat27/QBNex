# Changelog

## Unreleased

- Colors for what a `CLASS` has since QBNex 3.2.0: `METHOD`, `PROPERTY GET` and
  `PROPERTY SET`, `STATIC` methods, `CONSTRUCTOR`, `ME`, `SUPER`, `NEW` and
  `NOTHING`, also in `DIM d AS NEW Dog(...)`.
- The lines inside a `PROPERTY`, a `STATIC METHOD`, a `STATIC SUB` and a
  `STATIC FUNCTION` are indented as you type.

## 1.3.2

- Security: `minimatch` 11.0.31 (GHSA-p9q2-3w37-w9wr), which the language client uses.
- The page of the extension says that it is for QBNex 3.x (2.x works too).
- Run and Debug find the program when `-O` or `--OUTPUT` is written in capitals
  in the compiler arguments, as `qb` takes them.

## 1.3.1

- Security: when no compiler is installed, the extension no longer starts a
  `qb.exe` that lies in the opened folder, also in one that is not trusted.

## 1.3.0

- New in the status bar: the compiler's version and the state of the language
  server. Click it for a menu of all QBNex commands.
- Run, Debug and Compile are together in the menu of the ▷ button, in the
  right-click menu of the editor and in that of a `.bas` file in the Explorer.
  The new command *Debug BASIC Program* needs no `launch.json`.
- *Get Started with QBNex*: a page that goes from installing the compiler to
  debugging a first program. *New BASIC File* is in *File* → *New File...* too.
- VS Code tasks of the type `qbnex` (`compile`, `run`) for `tasks.json`.
- Run, Debug and Compile of a file without a name ask for one instead of
  stopping with an error.
- The language server starts with the first BASIC file, not with the
  get-started page or a task.
- With QBNex 2.7.0 or later: rename (F2) in every file that uses the name,
  parameter help while typing a call, search of procedures and types in the whole
  folder (Ctrl+T), highlighting of the same name, and folding by the structure
  of the program, with `'#region`. Find references covers every program of the
  folder that includes the file.
- `METHOD` and `CONSTRUCTOR` of a `CLASS` are blocks: they are indented and
  formatted as such, and are no longer reported as mistakes. The outline shows a
  class with its fields and methods; completion, hover, go to definition and
  find references know the members of an object, of `ME` and of the base class.
- Words that are not reserved (`try`, `enum`, `catch`, `finally`, `in`, `each`,
  `optional`, `library`, ...) can be names of variables without false errors.
- The branches of `$IF ... $ELSE ... $END IF` can each hold the first or the last
  line of a block without a false "without END" error.
- `AS LONG x, y` in a `TYPE` declares fields in the outline and in completion.
- Find references no longer takes minutes in a program of thousands of
  procedures.
- Hover and completion show the syntax the compiler takes, and no longer offer
  words that it does not know (`_THROW`, `_LIST`, `_DICT`, `_SPLIT`, ...).
- Indenting while typing and folding work in every supported editor: older ones
  dropped the rules. They know `METHOD`, `CONSTRUCTOR` and `DEF FN` too.
- `qbnex.compilerPath`, `qbnex.compileArgs`, `qbnex.lsp.path` and `qbnex.dap.path`
  are read from your user settings only. A trusted workspace could still set
  them, although 1.1.0 said otherwise: move them from `.vscode/settings.json` to
  the user settings.
- A compile can be cancelled, and stops when the window closes. Starting another
  one of a file that still compiles says so.
- Debugging: a program with an infinite or NaN value stops at breakpoints
  instead of hanging the session; endless output no longer fills the memory;
  Stop works while the program still compiles; watching `a(1)` finds the array
  when a variable has the same name; a program run without debugging ends with
  the session; "stop on entry" stops in the program itself, not in a module it
  includes.

## 1.2.0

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
