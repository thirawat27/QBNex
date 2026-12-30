# Limitations and differences from QB64

[Manual index](../README.md) · [ภาษาไทย](../th/limitations.md)

QBNex compiles BASIC to QIR and runs it with the Rust runner `qb-exec`.
This page lists what that means for programs written for QB64. Each item was checked
against the code. Intentional changes and fixed QB64 bugs are on
[Differences from QB64 and QBasic](differences.md).

## Building QBNex and building programs

- **Building QBNex needs the Rust toolchain.** `scripts/setup_win.cmd`
  (and `setup_lnx.sh`, `setup_osx.command`) build the runner with `cargo`
  and stop with "cargo was not found" otherwise. Setting
  `QBNEX_QB_EXEC` to a prebuilt `qb-exec` skips that step.
- **Building BASIC programs needs nothing else.** A built QBNex (or the
  release bundle) compiles programs without Rust installed: the compiler
  copies the prebuilt packed runner (or the runner) from
  `crates/engine/exec/bin/<os>/` and appends the program.
- `qb fmt`, `qb lsp` and `qb dap` run the tools `qb-fmt`, `qb-lsp` and
  `qb-dap`. The release bundles include them; when QBNex is built from
  source, build them with `cargo` first.
- **Release files are not code-signed**, except `qb-fmt`, `qb-lsp`,
  `qb-dap`, `qb-web-pack`, `qb-update` and `qbit` when the release was built with a signing certificate. `qb`, the
  installers and compiled programs carry data appended to the executable,
  which a signature would break, so SmartScreen and Gatekeeper may warn on
  first run.
- **macOS is tested mostly in CI** (arm64, the `macos-latest` runner: build,
  tests, smoke tests, conformance, self-host fixpoint). QBNex 3.0.0 was also
  tried by hand on macOS 26 (Apple Silicon). Intel Macs are not tested by hand.

## Two kinds of executable

| Kind | What it is | Status |
| --- | --- | --- |
| Runner + QIR (default) | The launcher with `qb-exec` packed behind it and the program's QIR appended (compressed). At start the launcher starts the runner from the user's cache folder, which runs the program on the VM and compiles hot code with Cranelift (JIT). | Available |
| Native (`--native`) | The program compiled ahead of time and linked with the runtime by `rust-lld` into an ordinary executable. See [commands](commands.md#native-executables---native). | Available |

Native executables:

- The compiler needs the native kit: `qb update --native-kit` gets it. (In a
  source checkout, build it with `scripts/native-kit.ps1` or `native-kit.sh`; see
  [installation](installation.md).)
- Linking uses files of the system. Linux: the development files of the system
  library (`libc6-dev` on Debian and Ubuntu, `glibc-devel` on Fedora). macOS: the
  Xcode command line tools (`xcode-select --install`). Windows: nothing. The
  finished program needs none of them.
- There is no kit for Windows on ARM.
- They still contain the VM and Cranelift. The machine code uses the
  baseline instruction set of the architecture, so it runs on older CPUs
  too; only the JIT uses the extensions of the CPU it runs on.
- CI links and runs the whole conformance suite this way on Windows x64,
  Linux x64 and macOS arm64.

Both kinds run at about the same speed. On Windows x64 a hello world of the
default kind is about 4.8 MB (the whole runtime: graphics, sound, network, JIT,
packed compressed) and starts in under 0.1 s.

## DECLARE LIBRARY

Calls go from the runner straight to machine code through `crates/engine/ffi`
(Win64, SysV x86-64 and AArch64 calling conventions). Nothing is compiled
or linked into the program, so:

- **Source files and header files cannot be used.** QB64 compiled a
  header file (`name.h`) or source file next to `DECLARE LIBRARY "name"`
  into the program; QBNex cannot.
- **Static libraries cannot be used** (`.a`, `.lib`, `.o`): there is no
  linker step.
- **Shared libraries are loaded by name.** `DECLARE LIBRARY "name"` and
  `DECLARE DYNAMIC LIBRARY "name"` load the shared library when one of
  its functions is first called (in the VM, the JIT and native `.exe`
  alike). The name is looked for as in QB64:
  - Windows: `name.dll` next to the path given in the name, in
    `System32`, then on the normal DLL search path;
  - Linux: `libname.so` (or `libname.so.version` for
    `"name:version"`) next to the path, in `/usr/lib64` and `/usr/lib`;
  - macOS: `libname.dylib` the same way.

  A name without a path is looked for in the program's own folder (the
  folder of the executable; for `qb-exec prog.qir` the folder of
  `prog.qir`), then in the system folders: on Windows `System32`, the
  Windows folder and the folders of `PATH`; on Linux `/usr/lib64`,
  `/usr/lib` and the `ld.so` search path; on macOS `/usr/lib`,
  `DYLD_FALLBACK_LIBRARY_PATH` and `/usr/local/lib`. Unlike QB64, it is
  never looked for in the current directory, so a file of that name in
  the folder the program is started from (a download or shared folder)
  cannot be loaded instead. A library in the source folder is named
  `"./name"`; a path such as `"lib/name"` is relative to the source folder
  when the library is there, else to the current directory, as in QB64.

  This is for the libraries a program declares. The ones QBNex itself uses for
  windows, graphics and sound on Windows (`d3d12.dll`, `vulkan-1.dll`,
  `opengl32.dll`, `winmm.dll` and others) always come from `System32`: a copy
  next to the program is not used.

  On Windows the compiler stops with `LIBRARY "name" not found` (`DYNAMIC
  LIBRARY "name" not found` for `DECLARE DYNAMIC LIBRARY`, with the folder it looked in) when the `.dll`
  is in none of the places the runner searches: the written path, the
  folder the program is written to (the folder of `-o`), `System32`, the
  Windows folder and `PATH`. A `.dll` only in the compiler's current
  folder does not count, since the runner would not load it from there.
  The check sees the program's folder at compile time, so a `.dll` that
  must sit next to the program has to be there when you compile. On
  Linux and macOS the compiler accepts either declaration, because the
  system loader finds libraries the compiler cannot see (the `ld.so`
  cache, macOS libraries kept only in the dyld cache); a missing library
  shows up as error 453 at the first call.
- **Where functions are found.** A declared function is looked up, in
  this order, in the runner (the native functions of the standard
  library modules), in the library named in its `DECLARE LIBRARY` block, in the
  program itself, and in the system libraries:
  - Windows: ucrtbase, msvcrt, kernel32, user32, gdi32, advapi32,
    shell32, ole32, oleaut32, comdlg32, winmm, ws2_32 and ntdll;
  - Linux: libc, libm, libdl and libpthread;
  - macOS: libSystem.

  A function that is not found raises error 453 when it is first called.
- **Types.** Integers of every size, SINGLE, DOUBLE, `_OFFSET`, strings
  (passed as a pointer to their bytes) and BYREF arguments (passed as an
  address) work. `_FLOAT` arguments and results are the C `long double`
  of the platform: the x87 80-bit value on x86-64 Linux and macOS, IEEE
  quad precision (converted exactly, rounded on the way back) on AArch64
  Linux, and `double` on Windows (the MSVC and system DLL convention) and
  on Apple AArch64, where `long double` is `double`. QB64 on Windows is
  built with MinGW, whose `long double` is the 80-bit value passed by
  reference: for such a DLL declare the parameter BYREF `AS _FLOAT`
  (its address is passed); a MinGW `long double` result cannot be
  received.
- **Variable arguments.** A last parameter `...` of a `DECLARE LIBRARY`
  FUNCTION (a QBNex extension) declares a C varargs function such as
  `FUNCTION sprintf& (BYVAL buf AS _OFFSET, fmt AS STRING, ...)`. The
  values after the declared ones are passed by value with the C default
  promotions: `_BYTE` and `INTEGER` become `LONG` (`int`), SINGLE becomes
  DOUBLE, `_FLOAT` stays `long double`, a string is a pointer to its
  bytes (add `CHR$(0)` for `%s`). The varargs rules of each ABI are
  followed (Win64 copies floats to the integer registers, Apple AArch64
  puts every variable argument on the stack, Windows on ARM passes
  variable floats in integer registers). Call a variadic function you
  only need for its effect as a FUNCTION and ignore the result.
- **Callbacks.** `_OFFSET(name)` of a SUB or FUNCTION of the program (a
  QBNex extension; QB64 rejects it) is a C function pointer that runs it,
  for library code such as `qsort`. The C caller passes each parameter
  by value in its C type (`_OFFSET` for a pointer, a STRING parameter
  receives a NUL-terminated `char *`); a FUNCTION result goes back the
  same way. Array, user type and `STRING * n` parameters are a compile
  error. The
  procedure can only run while a library call of the program is in
  progress, on the program's thread: a call from another thread or after
  that library call has returned is not run (the library gets 0) and the
  program stops with error 5 at its next library call. An error or END
  inside the callback takes effect when the library call returns. At
  most 1024 different procedures can be passed this way.

## CALL ABSOLUTE

`CALL ABSOLUTE` runs the machine code in an emulator of a 16-bit x86 in
real mode. It runs the whole 8086 integer instruction set and the common
186 and 386 forms (the 32-bit operand and address prefixes, `PUSHA`,
`ENTER`, `IMUL` with an immediate, `MOVZX`, near conditional jumps, `FS`
and `GS`). x87 instructions stop with error 86, and so does a routine that
runs more than 500 million instructions. `IN` and `OUT` reach the ports
below.

`CALL ABSOLUTE`, `CALL INTERRUPT` and `CALL INTERRUPTX` answer these
interrupts:

| Interrupt | Functions |
| --- | --- |
| `INT 21h` | 01, 02, 06, 07, 08, 09, 0B, 2A, 2C, 30, 4C |
| `INT 10h` | 00, 02, 03, 09, 0A, 0E, 0F |
| `INT 16h` | 00-02, 10-12 |
| `INT 20h` | end the program |
| `INT 33h` | 0 (reset), 3 (position and buttons) |

For other interrupts and functions the output registers get the input
registers.

## PEEK, POKE and DEF SEG

Conventional memory is 1 MB plus 64 KB. These areas behave as on a PC:

| Address | Contents |
| --- | --- |
| `&H417`, `&H418`, `&H496` | keyboard shift flags |
| `&H41A`, `&H41C`, `&H41E`... | keyboard buffer (head, tail, keys) |
| `&HA0000` | SCREEN 13 pixels (320x200) |
| `&HB8000` | SCREEN 0 text pages (character, attribute) |
| `&H449`, `&H44A`, `&H484` | video mode, screen columns, screen rows - 1 |
| `&H46C` | timer tick (18.2 per second since midnight) |

Other BIOS bytes read 0 unless the program POKEs them.

BASIC variables do not live in conventional memory. `VARPTR` copies a
variable there; a POKE into that copy changes an array element, but not
a scalar variable. When the variable is gone (its SUB returned, its array was
erased or redimensioned), PEEK reads the last value it had.

## INP, OUT and WAIT

| Port | INP | OUT |
| --- | --- | --- |
| `&H3C7` | - | DAC read index |
| `&H3C8` | - | DAC write index |
| `&H3C9` | palette R, G, B of the read index | palette R, G, B (6-bit values) |
| `&H3DA` | bit 3 set once per 60 Hz frame (retrace) | - |
| `&H60` | keyboard scan codes | - |
| `&H40`-`&H43` | timer counters (latched, low then high byte) | timer mode and counters |
| `&H61` | speaker gate and enable bits | speaker on and off (plays the tone of timer 2) |
| `&H201` | joystick axes (one-shot timing from `STICK`) and buttons (from `STRIG`) | starts the one-shot timing |

Every other port reads 0, and OUT to it does nothing.
`WAIT` polls INP: `WAIT &H3DA, 8` waits for the next frame; on other ports
it returns at once. Without a game controller `STICK` returns 128 and `STRIG` 0.

## _FLOAT

`_FLOAT` is an 80-bit x87 extended float computed in software, bit for bit
equal to the x87 unit. `EXP`, `LOG` and `^` with a non-integer exponent
use the x87 unit on x86/x86-64. On other CPUs they use a software version
that gives the same result as the x87 unit on 97 to 98% of inputs and is
otherwise at most 1 unit in the last place off. The rest cannot match
every x86 CPU, since Intel and AMD round those inputs differently. Code using `_FLOAT` is JIT-compiled, but each `_FLOAT`
operation is still a call to the software routines, so it runs much slower
than SINGLE and DOUBLE code.

## Statements that are not supported, or behave differently

`_MEM` of an array of variable-length STRINGs, or of one of its elements, stops
the build with a compile error, as in QB64: its elements are not stored together
(`_MEM` of one STRING variable works, see below).

Every other statement and function the compiler knows is compiled (checked by
compiling a one-line program for each keyword; forms with optional arguments
were not all tried).

A program can have at most 510 `TYPE`s; one more stops the build with
`Too many TYPEs (a program can have 510)`.

Compiled, but different:

- A program that uses no screen, window, mouse or key-state keyword (`SCREEN`,
  `LINE`, `LOCATE`, `_KEYHIT`, `_TITLE`, `_DEVICES`, ...) is built as a console
  program, as if it began with `$CONSOLE:ONLY`. Only what the program can reach
  counts, not the procedures of a module or package that it never calls. A program
  with a `SUB _GL` always gets a window. With `$CONSOLE` a program has its
  window and a console; on Windows a program with a window and no `$CONSOLE`
  opens no console window.
- `STICK`, `STRIG` and the `_DEVICES` functions read game controllers in a fixed
  layout (19 buttons, 8 axes), whatever order the driver reports. Device 1 is
  the keyboard, with one button per scan code (`_BUTTON(scancode + 1)`).
- `PEN`, `COM(n)` and `UEVENT` with `ON`/`OFF`/`STOP`, and `ON PEN`, `ON COM(n)`
  and `ON UEVENT GOSUB`, compile and do nothing: there is no light pen, serial
  or user event. `PEN(n)` is 0.
- `FRE` returns fixed sizes: 16777216 for `FRE(-1)` and `SETMEM(n)`, 30000 for
  `FRE(-2)`, 60000 for anything else. `TRON` and `TROFF` do nothing.
  `FILEATTR(n, 2)` returns a number that stands for the open file, not a DOS
  handle. `IOCTL` and `IOCTL$` are an illegal function call (error 5) on an open
  file, and so is `WIDTH #n, columns` always.
- `KEY ON`, `KEY OFF`, `KEY LIST` and `KEY n, text$` compile and do nothing:
  there is no function-key line and no soft keys. `KEY(n) ON|OFF|STOP` works.
- `PUT #` and `GET #` of a whole array of variable-length strings (QB64 rejects
  it) take the elements one after another, each as `PUT #`/`GET #` of that one
  string would: `PUT` writes its characters (in a RANDOM file one record each,
  with its length), `GET` reads as many characters as the element holds (in a
  RANDOM file, the length its record gives). Only the first element goes to the
  position given.
- `LSET` and `RSET` of a TYPE variable take a TYPE variable after `=` (QBasic's
  `LSET record1 = record2`; QB64 rejects both): the bytes of the source, cut to
  the size of the target or padded with spaces, left aligned by `LSET` and right
  aligned by `RSET`. A TYPE with a variable-length STRING field is a compile
  error.
- Off Windows, `_CONSOLETITLE` and `_CONSOLECURSOR` send the terminal's own
  escape sequences, `_WINDOWHANDLE` is the X11 window id, the Wayland
  `wl_surface` or the macOS `NSView`, and `_CAPSLOCK`, `_NUMLOCK` and
  `_SCROLLLOCK` are read and set through X11 or the Linux text console, and
  on macOS through IOKit (a Mac has no Scroll Lock). `_CONSOLE ON|OFF` does
  nothing there, because the terminal always belongs to the shell, and
  `_CONSOLEFONT` stops with error 73, because a program cannot set a
  terminal's font. `_CONSOLEINPUT` and `_CINP` read keys from the terminal
  (a terminal sends no key releases or mouse events, so `_CONSOLEINPUT` never
  returns 2). On Linux `_SCREENIMAGE`, `_SCREENCLICK` and
  `_SCREENPRINT` use the X server when there is one (X11 or XWayland, with libX11
  and libXtst; under Wayland they then see and reach only XWayland windows).
  Without one, on Wayland, they go through the desktop portal
  (`xdg-desktop-portal` Screenshot and RemoteDesktop): the desktop asks once
  whether to allow it, and clicks are placed on the one screen chosen then.
  Without either, `_SCREENIMAGE` gives a blank image and the other two do nothing. Off Windows `_DIR$` gives the
  XDG folders (`~/.config/user-dirs.dirs`) on Linux and the usual home folders on
  macOS.
- `_PRINTSTRING STEP(x, y)` moves on from the position of the last
  `_PRINTSTRING` (QB64 reads `STEP` and then ignores it).
- `_MOUSEPIPECLOSE` removes the pipe (QB64 leaves it in place).
- `TIME$ = ...` and `DATE$ = ...` set a clock of the program only: TIME$,
  DATE$ and TIMER then count on from the set time, but the system clock is not
  changed (QBasic set the DOS clock; QB64 ignores the statement). A badly formed
  value is an illegal function call.
- A `_MEM` block over a variable ends with the storage of that variable: when its
  SUB or FUNCTION returns, and at every `REDIM` (also `_PRESERVE`) or `ERASE` of a
  dynamic array. `_MEMEXISTS` is then 0, and `_MEMGET`, `_MEMPUT` and the others stop
  with error 308. A block made with an address (`_MEM(offset, size)`) is not checked.
- `_MEM(a$)` of a variable-length STRING is allowed (QB64 rejects it): a block
  over the string's current characters (SIZE = `LEN(a$)`, ELEMENTSIZE 1), valid
  until the string is assigned again, like `_OFFSET(a$)`. `_MEMFILL` of a value
  that is not a variable without `AS type` uses the value's own type
  (integer arithmetic such as `x% * 2` is an `_INTEGER64`).
- `SUB _GL` needs an OpenGL context (WGL, EGL/GLX or CGL; headless runs use an
  offscreen one): without one (no driver, `QB_GL=off`) it is not run and the
  runner says so on stderr. On macOS the context is always offscreen (OpenGL 2.1)
  and has the size of the screen page, not of the window: a larger window shows
  the picture scaled. `_glGetString` returns an `_OFFSET`
  (QB64: a STRING).
- `LPRINT` prints pages of 60 lines: on Windows as an image of 8x16
  characters on the default printer, on Linux and macOS through `lp`.
  `QBNEX_LPRINT=<file>` appends the text to a file instead. Without a printer
  the page is dropped.
- `SOUND`, `BEEP` and `PLAY` follow QBasic's music modes: in `MF` (the
  default) the statement returns once its notes have played; after
  `PLAY "MB"` it returns at once and the notes play in the background, but a
  statement waits while more than 32 notes (the QBasic music buffer) or 10
  seconds of sound per voice are queued.
  QB64 never waited. A window close during a wait ends the program at once.
  In the browser build only the `MB` limit applies.
- Without an output device, sound plays on a silent device that keeps real
  time, so `PLAY(n)`, `ON PLAY(n) GOSUB` and the waits above behave as with
  speakers (`QB_AUDIO_DEVICE=null` selects it on purpose).
  `QB_AUDIO_DEVICE=none` starts no audio at all, for tests: sound statements
  do nothing and never wait, and `ON PLAY(n)` never fires.
- `RUN file$` and `CHAIN` replace the program on Linux and macOS. Windows cannot
  replace a running program: this one closes its files, stops its sound, hides
  its window and waits in the background for the other program, then ends with
  that program's exit code. Each program opens its own window.
- `$EXEICON` and `$VERSIONINFO` go into a Windows executable: Explorer shows the
  icon, and the Details tab of its properties shows the version information.
  On macOS they go into an app bundle when the output is named `-o name.app`
  (an `Info.plist` and an `.icns` icon); on Linux `--desktop-file` writes
  `name.desktop` and `name.png` next to the program. Otherwise Linux and macOS
  executables have no place for either: both change nothing there, and a missing
  icon file is only an error with `--desktop-file`.
- `ON TIMER(n) sub argument` and the other `ON` events with an argument take
  the argument's value when the `ON` statement runs, not when the event fires.
  `$CHECKING:OFF` is accepted and changes nothing; the checks stay on.
- Sounds opened without `"STREAM"` are decoded into memory and limited to
  4 hours / 4 GiB of samples (a longer file fails to open: use `"STREAM"`);
  images are limited to 2^28 pixels (16384 x 16384) for PNG, JPEG, GIF, PCX
  and run-length TGA.

## Programs that time themselves with loops

Some old programs measure the speed of the PC with an empty loop and then wait by
counting loop iterations, or scale their waits by that speed. They were written for
PCs about a thousand times slower and break the same way under QBasic on a fast PC
and under QB64: a loop of 1000 iterations takes no measurable time (dividing by it
fails or gives 0), and a pause scaled by the loop count can last hours. Such programs
compile and run; change their delay code to wait on the clock, for example
`t# = TIMER(.001): DO: LOOP UNTIL TIMER(.001) - t# >= .05`.

## Known defects

No open defects are known. Deviations from QB64 and their tests are tracked
in [`docs/dev/deviations.md`](../../dev/deviations.md).
