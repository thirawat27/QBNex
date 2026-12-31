# Changelog

All notable changes to QBNex will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [3.2.0] - 2026-12-31

### Added

- CLASS works as in JavaScript and Python: `NEW Dog(...)`, `NOTHING`, methods that a derived class replaces also when its base class calls them, `SUPER.Name` and `SUPER(...)`, `PROPERTY GET` and `PROPERTY SET`, `STATIC` fields and methods, `a IS Dog`, `a.Clone`, `DIM d AS NEW Dog(...)`, calls one after the other (`a.Add(1).Add(2)`), and classes with fields of their own class (lists and trees). The memory of an object is freed with the last reference to it. See [CLASS](docs/manual/en/language.md) in the manual.
- `FUNCTION name (...) AS type`, also for a FUNCTION that gives an object of a CLASS.
- The editor knows `PROPERTY` and `STATIC` members, what follows `SUPER.` and the name of a class, and variables declared with `AS NEW`.

### Changed

- **A variable of a CLASS is a reference.** `b = a` makes both name the same object; it copied the fields. Write `b = a.Clone` for a copy. `DIM d AS Dog` is ready to use as before, and a plain `TYPE` is copied as before. `GET`, `PUT`, `_MEM`, `VARPTR` and `COMMON` do not take an object any more.
- A method that a derived class has too is called for its objects everywhere, also from a method of the base class.
- Large programs compile a little faster (the compiler itself by about 5%).
- The conformance runner runs up to four cases at a time (`--jobs <n>`): the suite takes one minute instead of three.
- New showcase again: twenty programs in `examples/showcase` replace the thirteen of 3.1.0, with new pictures, and a video and its music made by them. Four of them look and work as in the QBasic years: `skyline.bas`, `ledger.bas`, `blocks.bas` and `bricks.bas`. `solarsystem.bas`, `torus3d.bas` and `sort3d.bas` by [Gokipp](https://github.com/Gokipp) stay as they are.
- The README is a short front page. The statement tables, code examples, Docker guide, compiler messages and troubleshooting are pages of the manual now, in English and Thai, and what is for developers is in `CONTRIBUTING.md` and `docs/dev`. Its moving picture is a WebP with 30 frames a second, sharper and smaller than the GIF.

### Fixed

- An object of a derived CLASS keeps its class and knows its base classes: `QBNEX_ObjectIs&` was 0 for a base class no object had been made of, and calling an inherited method first turned the object into one of the base class.
- A derived CLASS without a `CONSTRUCTOR` has the one of its base class; `pet.Constructor "Rex", 3` did not compile.
- What the module declares after a SUB, in the main file or an included one, works as in front of it: `DIM SHARED`, `CONST`, `COMMON` and `OPTION` stopped the build there with "Statement cannot be placed between SUB/FUNCTIONs" or "'g' is not defined".
- `DEFINT`, `DEFSTR`, `_DEFINE`... after a SUB are for the module code after them too; it silently used SINGLE variables.
- A SUB can use a `TYPE`, `CONST` or `CLASS` that the module declares after it, also for its parameters and result.
- `RESTORE label` finds its `DATA` in a program whose CLASS comes after a SUB.
- A method with `OPTIONAL` parameters gets their defaults inside `$"{...}"` too.
- A message about an argument of a method no longer counts the object as the first one.
- Classes in a module of a package work as in the program itself. `NEW Num` that only the package used stopped the build with "Unregistered SUB/FUNCTION encountered", and `SUB` or `FUNCTION` members and methods named `Sub` or `Function` with "CLASS without END CLASS" or "Expected element-name AS type".
- In a SUB of an imported module, `$"{n}"` with a parameter or local variable was 0 or empty without a message, `FOR EACH` did not compile, and neither did a variable with the name of its type (`DIM num AS Num`).
- The parameters and variables of a method in an imported module no longer clash with a SUB of the program that has the same name.
- A program with a CLASS can have a SUB or FUNCTION named `t`, `o`, `p` or `n`.
- In a program with a CLASS, a parameter named `new` that is not the first one (`old AS LONG, new AS LONG`) no longer stops the build.
- `qb fmt` and the editor take `Sub = 5` in a method named `Sub` for what it is, not for the start of a SUB.

## [3.1.0] - 2026-12-31

### Added

- OpenGL for the GPU: hardware images, `_DRAW3D`, `_MESH*`, `_SHADER` and 3D `_MAPTRIANGLE` run through OpenGL on a computer whose graphics card has no Vulkan or Direct3D 12 driver; it drew in software. `QB_GPU=opengl`, `vulkan`, `dx12` or `metal` picks one, and `QB_GPU=verbose` says which one is used (`QB_GPU=opengl,verbose` does both).
- New showcase: thirteen programs in `examples/showcase`, with pictures and a video made only of the frames they draw. The programs by contributors stay as they are.
- `qb game.bas --native` links the program to an ordinary executable of machine code, also when it has a window. `qb update --native-kit` gets what it needs, once for each version. A native kit that is only there no longer changes what `qb` builds: say `--native`.
- Web: keyboard and mouse work while a program runs from any web host, and from a single file (`qb web game.bas -s`), in Chrome and Edge 137 or newer. The page needed two special headers from its server, which many hosts cannot send. Browsers without this still need them.
- High-level 3D (`_DRAW3D`, `_MESH*`, `_LOADMODEL`, `_CAMERA`, `_LIGHT`) is drawn on every computer and in a browser: without a graphics card the processor draws the same picture. It drew nothing. A `_SHADER` still needs a graphics card, and `_GPU3D` is 0 without one, as before.

### Changed

- Drawing in memory is faster, with the same pixels as before: a filled box with transparency about 7 times, `_PUTIMAGE` of an opaque picture 13 times, of a transparent or a scaled one about 2 times, text with the built-in fonts (`PRINT`, `_PRINTSTRING`) 2 to 3 times, `PAINT` 2 to 3 times, a horizontal `LINE` 8 times or more.
- A program that draws with many different transparencies, such as a fade, takes up to 16 MB less memory: colors are mixed without the tables QB64 used.
- `STR$` of a `SINGLE` or `DOUBLE` is 3 times as fast, and `VAL` of an ordinary number is 6 times as fast, with the same results.

### Fixed

- A native library of a package that cannot be read, or cannot be written next to the program, stops the build with a message. The build went on, and the program got an empty library.
- An array whose bounds are constants with an operator (`CONST N = 5: DIM a(N + 1)`) is a static array, as with a plain number: `ERASE` clears it and keeps its size, and it can be used before its `DIM` runs. After `ERASE`, using it was error 9.
- `RESTORE label` reads the `DATA` after its label also when both stand after a `SUB` or `FUNCTION`. It read the first `DATA` that follows the first `SUB`, without a message.
- `Json_Stringify` writes every number so that it reads back as the same number; about one in ten thousand came back as its neighbour. `Json_Parse` no longer keeps the text it read in memory.
- `Json_Get` and the other JSON readers find a member whose name has a `.`, `[` or `]` in it (`"example.com"`).
- `Path_Dir` of a path with doubled separators ends without one: `Path_Dir("a//b")` is `a`, it was `a/`.
- `Utf8_Mid` with a start below 1 counts the characters before the first one, as `MID$` does.
- `Date_Iso` writes a year before 0 in a form `Date_Parse` reads back, and `%s` in `Date_Format` gives the right second for a time before 1970.
- `Sys_HasEnv` is true for a variable that is set to an empty value, and `Sys_Env` returns the empty value.
- Line breaks and tabs in the text of a URL are left out; a line break in the query started another parameter.
- `Date_Parse` uses a UTC offset also where the pattern leaves out the hour, and in the last hours of the year 9999; it dropped the offset. A time before 1970 with less than a millisecond is rounded down like every other time.
- A streamed request (an AI chat) to a server that stops reading ends with a timeout; with several megabytes to send it waited for ever.
- A downloaded model repository holds no files of an earlier, unfinished download that the current version does not have.
- `qbit install` and `qbit update` find the versions that fit in more cases: a requirement of a version that is replaced on the way was reported as a conflict.
- `qbit` killed while it installs a version again keeps the installed copy; the next command deleted it.
- `GET` and `PUT` with a computed record or position of -1 are error 63 (Bad record number), as with every other number below 1; they read or wrote at the current place.
- A `PUT` after a `GET` of a last record that the end of the file cuts short writes a record of its own. It wrote into the middle of the short one.
- `CASE ELSE` of a `SELECT EVERYCASE` in a loop runs again when no `CASE` matches this time; one match switched it off for the rest of the loop.
- A tab counts as a blank everywhere in a program: in the fields and methods of a `CLASS`, in `TRY` and `SELECT EVERYCASE`, in front of `DATA` after a `SUB` and of `$IF`, `$ELSE` and `$END IF`, after `THEN`, and in a `DEF FN`. Such lines were errors, some of them internal ones.
- A `FOR` loop that keeps the value a variable had a turn before (`x = prev: prev = a(i)`) gives the right result for every number of turns; machine code took the value from before the loop now and then.
- A program that a `CHAIN` starts gets the `COMMON` values of that `CHAIN` only, not also those of one before it that failed.
- An image that gets the number of a freed one starts without the 3D depth of the old one, whichever statement freed it.
- `VIEW PRINT` and `PRINT` on an image lower than one row of its font write nothing outside the image, and a tab in a font with `UNICODE` text no longer takes the characters after it along.
- A picture that is changed and drawn again and again on a hardware image no longer fills the memory.
- On Linux and macOS a console program writes no color codes into a file or a pipe, and a `--native` program whose reader ends (`prog | head`) ends too, as others do.
- `bot.Add` while the AI waits for the result of a tool, and an empty answer in the conversation, no longer make the service refuse the next question.
- A WebSocket message that comes together with the end of the connection is read; it was lost.
- `Http_*`: `https://host` and `https://host:443` are the same server, so a redirect between them keeps its headers.
- `CONST` finds the names next to `AND`, `OR`, `XOR`, `EQV`, `IMP` and `MOD`, and among the arguments of a function: `CONST c = ABS(a AND b)`, `CONST g = _RGB32(a, b, d)`.
- `FOR i = (a = b) TO 5`: an `=` after the first one compares. It was an error.
- A whole array used as a value (`x = a()`), `UBOUND(, 1)` and a `DECLARE LIBRARY` without `END DECLARE` are reported with a message and their line.
- `$EXEICON` with a relative name is next to the source also on Linux and macOS, so `--desktop-file` and an app bundle get the icon. An empty file of that name was left in the QBNex folder.
- A `CLASS` with hundreds of methods and a statement continued with `_` over thousands of lines compile many times faster; the time grew with the square of their number.
- Two copies of a program that start for the first time together no longer take away each other's runner.
- 3D models: a glTF file without a scene keeps its child nodes in place, and one that needs an extension QBNex does not read (compressed meshes) fails to load with `_LOADMODEL` instead of showing something wrong.
- Web player: the console text stays when a program stops with a failure, sound starts after a click or a key in any part of the player, a player removed while it loads does not start, and the wheel of a touchpad counts notches as a mouse does.
- Debugger: a breakpoint on a line with a call stops once, not again after the call returns.
- `qb-fmt` and the editor read `1E` and `1E+` as a number, as the compiler does.
- `qb fmt` keeps `DATA_` with its items on the next line; the space it put in made the program read other data. In a `TYPE` or `CLASS` it reads a field called `next`, `do` or `case` as a name.
- `qbit pack` refuses two files whose names differ in letter case only, which `qbit install` refused later, and `qbit` refuses a package called like a Windows device (`aux`, `con`).
- `qbit info` shows its colors; it showed their codes.
- Installer: the last page says so when the folder of the `qb` command is not on `PATH`, and shows a command that PowerShell runs when the folder has a space in it.
- The AppImage keeps the compiler's settings from one version to the next.
- VS Code: `-O` and `--Output` in the compiler arguments name the program too, as `-o` does.
- Web player: a new run and a stopped program end the sound that still waited, files that do not fit end the run with a message, and many Backspaces in the console text take no time.
- `qb web` leaves the page of an earlier `qb web -s` out of the bundle.
- `OPTION _EXPLICIT` followed by other statements on its line (`OPTION _EXPLICIT: DIM a AS LONG: PRINT a`) runs them once; they ran twice.
- `$IMPORT:'json'` compiles in a program with `OPTION _EXPLICIT`, and so does `RUN label`.
- `RUN` with a string constant (`CONST menu = "menu": RUN menu`) starts that program.
- `CONST` works out a whole number above 18446744073709551615 as a floating-point one (`CONST p = 2 ^ 70`); it became the largest number of 64 bits. A minus before a power after `AND`, `OR`, `NOT` or `MOD` counts as it does at run time: `CONST m = 30 AND -3 ^ 2` is 22, not 8.
- A negative `&H`, `&O` or `&B` number before `^` is one value: `&HFFFE ^ 2` is 4, not -4.
- `- - x ^ 2`, `$NOPREFIX` with `ARCSEC`, `ARCCSC` and `ARCCOT` in a `CONST`, `FOR EACH v IN a( )`, code after an `END SUB` that has a line number, and `DATA` with the word `THEN` or a bracket inside `TRY` were errors.
- An array of more than 64 dimensions, `NEXT i,` and extra text after `OPTION` are reported; the compiler stopped with an internal error, or accepted them.
- A program with thousands of variables of a `TYPE` compiles many times faster: 4,000 of them take 3 seconds instead of 41.
- `CLNG` gives a `LONG` wherever it stands: `HEX$(CLNG(70000))` was `1170`, and `SQR` and `EXP` of it were wrong or an overflow.
- `LOF`, `LOC` and `SEEK()` are 64 bits wide also inside `HEX$`, `_IIF` and the like, for files of 2 GB and more.
- `_PALETTECOLOR` in a `LONG` is the same number as `_RGB32` gives, so the two compare equal.
- `LEN(a())` of a whole array is the bytes of all its elements, `_MEMELEMENT(x)` and `_MEMSOUND(handle)` compile, and so does `LOCK #1, TO 3`.
- `PRINT` takes `_ANDALSO` and `_ORELSE` next to a text: `PRINT a$ = "x" _ORELSE a$ = "y"`.
- `SCREEN(row, column)` reads the text of a 32-bit image, also after the background color has changed; every character was 219.
- A failed `_ASSERT` is error 315 (or 314 without a message) and says so. It was reported as error 5, "Illegal function call".
- The compiler stopped with an internal error, without a message about the program, when a line with an error had a text like `"C:\data\500\log.txt"` in it, and for ever when the line had more than 32,767 characters.
- Errors of the compiler have their number again (`[E1005]`; it was `[E0000]`), `Fatal` is left to those that end the build at once, and a file in UTF-16 gets the advice for it.
- `--warnings-as-errors` shows the line of an included file that an unused variable is in, not the last line compiled.
- `$EXEICON` on Linux and macOS takes the image with the most colors of the largest size, and the next one when that one cannot be converted.
- Web: the single file of `qb web -s` runs when it is opened from the disk in Chrome. It stopped with "worker: could not start".

### Security

- An Impulse Tracker or ScreamTracker file (`.it`, `.s3m`) of a few kilobytes that claims gigabytes of samples or patterns is refused by `_SNDOPEN`; it could use up the memory and end the program.
- `Http_Post` refuses a content type with a line break in it: it could add headers of its own to the request.
- `qbit update` in a project refuses a package whose file changed in the registry while its version stayed the same, and says so; `qbit update <name>` accepts it. It installed the changed file without a word.
- Keys in headers such as `api-key`, `X-Auth-Token`, `X-Auth-Key`, `Ocp-Apim-Subscription-Key` and `PRIVATE-TOKEN` are not sent on when a server redirects to another server, as with `Authorization` and `X-Api-Key`.
- The error text of an AI chat never shows a part of the API key, also when a long answer of the service is cut in the middle of it.
- The installer, `qb update` and `qbnex-setup --uninstall` start the programs of Windows by their full path.
- A WebSocket server that sends a flood of empty pings no longer keeps the program busy.
- `zbus` 6.11.0 (RUSTSEC-2026-0740) and, in the VS Code extension, `minimatch` 11.0.31 (GHSA-p9q2-3w37-w9wr).

## [3.0.2] - 2026-12-29

### Changed

- Rust 1.101.0 builds QBNex, and the Rust crates are updated.
- `_MEMFILL` with a value wider than a byte is about ten times as fast: 500 MB of a `LONG` take 0.03 instead of 0.35 seconds.

### Fixed

- A question to an AI model that fails while tool calls wait for their results leaves the calls and the results given so far as they were; they were lost, and the conversation could not go on.
- Downloading a model repository again after it stopped halfway never mixes files of two versions of the repository: files that changed since are downloaded again, and all come from the same commit.
- A mirrored 3D model (a negative scale in `_DRAWMESH`, or in a glTF file) is lit from the right side.
- `_MAPTRIANGLE` in 3D from an image whose memory the program writes with `_MEMPUT` shows what was written last. It could show the picture of before.
- `LOCK #1, 5 TO 4` is error 5 on Windows as on Linux and macOS; it locked nothing or the wrong bytes without a word.
- Linux and macOS: Ctrl+C ends a console program that waits in `SLEEP`. It only ended the `SLEEP`.
- Linux and macOS: `CSRLIN` and `POS(0)` in a console program keep the keys typed for `INKEY$`; they were lost.
- Browser: `_SNDOPEN` and `_SNDPLAYFILE` play the files of the program. No sound file could be opened.
- Browser: sound stays in time after a long computation or when the page is clicked late. Every later sound came as much too late.
- Thai and other UTF-8 text on a text page stays on its line when it fits: `PRINT` measured its bytes, three for a Thai letter. `_PRINTWIDTH` of a text page, and `TAB`, `,` and `POS` in the console, count characters too.
- `_PRINTWIDTH` in a font opened with `"MONOSPACE,UNICODE"` gives the width of the text; it was four times as wide, and `PRINT` began a new line too early.
- A program with many thousand lines of `a$(i) = a$(i) + ...` or `t = t + a(i) * b` in one procedure starts at once; 20,000 such lines took 40 seconds before the program began.
- A `_FLOAT` that held a whole number and then takes an `_UNSIGNED _INTEGER64` in the same loop keeps the second value in native code.
- Editor and formatter: an `$ELSE` inside more than 256 nested `$IF` blocks no longer upsets the blocks around it.
- `INP(&H61)` bit 5 follows timer 2 when its reload value is 0, which counts 65536 ticks.
- Graphics `GET` and `PUT` work with an array of 2 GB or more.
- `DEF FN` sees every variable, constant and `ENUM` member of the program by its own name and type, also when it is declared as `DIM AS type a, b`, after a `:`, or in an included file; some of them were read as 0 or reported as undefined. `DEF FNx#` can set its result as `FNx = value`, and a function from an included file can no longer change the argument of a `DEF FN`.
- `CONST` accepts numbers with an exponent together with a function or `_PI` (`CONST c = SQR(1E6)`); the compiler reported an invalid expression or an internal error.
- `PRINT #n, item; USING format; value` and the same with `LPRINT` compile, as they do on the screen.
- `TRY` inside a loop written `WHILE(condition)`, or with `IF(condition) GOTO label` in its body, handles and leaves errors as with a space before the bracket. `FOR EACH` works over arrays declared as `DIM AS type a(1, 1)`.
- An inherited `CLASS` method sees fields declared as `AS LONG a, b` or several to a line; they were 0. A method with a type symbol can set its result without it (`Total = 5` in `METHOD Total&`).
- `Json_Parse` reads a number whose exponent starts with many zeros (`1e0000000001`) as its value, not as the largest number.
- `Path_Ext` gives no extension for `..` and `..name`, and `Path_Stem` keeps their dots.
- A `Url` can be parsed from one of its own fields (`u.Parse u.pathname`); the field was emptied first.
- `WIDTH` refuses a number of columns or rows that is far too large with error 5; `WIDTH 536870992` counted as 80 columns.
- `CALL ABSOLUTE` machine code: `LEA` with a 32-bit address keeps all its 32 bits, and `RCL` by one bit sets the overflow flag as the processor does.
- A program that uses a DLL or shared library with threads of its own (`DECLARE LIBRARY`, the `mlkit` package) no longer crashes now and then as it ends: the library stays loaded until the process is gone.

### Security

- The release workflow that `qbit new` writes unpacks only the qbit zip whose checksum it checked. Another zip in the same release was unpacked too. A package made before has the old workflow: copy the new one from a fresh `qbit new`.
- A package version that the registry changed after `qbnex.lock` was written is refused by `qbit install <other package>` and `qbit update <other package>` too, not only by `qbit install`. Those took the new contents and wrote their checksum into the lock.

## [3.0.1] - 2026-12-28

### Changed

- macOS: `SUB _GL` draws at the size of the screen page instead of the window's, and a larger window shows the picture scaled.

### Fixed

- `$IMPORT` of a module or package that can draw (`dataframe` has charts) no longer turns a console program into one with a window: only statements that the program can reach count, not those in procedures it never calls. `PRINT` went to a window and standard output stayed empty.
- A program whose only drawing is `SUB _GL` gets a window. It was built as a console program, which never called `SUB _GL`.
- macOS: `SUB _GL` shows the software screen behind its output, and `glBegin`, matrices and the rest of OpenGL 1 work. The context had the core profile, where only `glClear` and the like did anything.
- macOS: `SUB _GL` runs without a visible window (`$SCREENHIDE`, `QBNEX_HEADLESS=1`).
- Native executables (preview) on macOS and Linux: the native kit holds the LLVM library that `rust-lld` loads. Linking failed outside of `cargo`, and the program was written with the runner instead.
- The manual says how to allow the installer on macOS, that it needs `chmod +x`, and what to do when Homebrew does not trust the tap.

### Security

- Linux: `zbus` 6.9.0, where a message with an unknown header field no longer cuts a program off from D-Bus (RUSTSEC-2026-0724).

## [3.0.0] - 2026-12-26

### Added

- Conformance: `--fb-optional` checks only the output of a case that draws and has no `.fb` file, for packages whose windows show the fonts of the system. Without it such a case still fails.

### Changed

- **Breaking**: JSON handles, counts and indexes are `LONG`, and up to 16,777,215 values exist at a time instead of 32,767. `Json_Parse%`, `Json_Get%`, `Json_Count%`, `Json_Object%` and `Json_Array%` are now `Json_Parse&`, ...: code that writes them with `%` no longer compiles; remove the `%` (this works with older versions too). Keep handles in a `LONG` or a variable without a type.
- JSON stays fast in large documents: objects with many members, reading two arrays in turn or backwards, and replacing or removing members no longer walk through the ones before.
- `ASC(s$, i) = ...` and `MID$(s$, i, n) = ...` whose value calls a function, `_SHL` or `_SHR` change the string where it is: a loop over 200,000 characters takes 0.02 seconds instead of 0.7 to 1.4.
- `_MESHCOLOR` on a mesh that has been drawn changes only its colour. The model was built again each time, 50 to 115 milliseconds for a large one.
- `_PUTIMAGE` of a small part of a large 32-bit picture compares only that part, not the whole picture, with what the screen has of it.
- TCP connections send each `PUT` at once. A small one after another waited until the other side had acknowledged the first.
- `.png` images load in about half the time.
- `qb fmt` refuses UTF-16 and binary files instead of writing something that cannot be read again.
- Mistakes in blocks are errors of the compiler: `END TRY` and `END ENUM` without their block (they ended the program without a word), a second `CATCH` or `FINALLY`, `CATCH` after `FINALLY`, and `ELSE` or `ELSEIF` inside a `FOR`, `DO` or `SELECT CASE` that is still open. So are a text as the value of an `ENUM` member and `OPTIONAL a =` without a default. A whole array (`a()`) passed for a single value is named with its line.

### Fixed

- `REDIM _PRESERVE a(9), b(9)` in a module resizes both arrays of another module; the second one stayed as it was.
- A SUB whose parameters are all `OPTIONAL` works right before `ELSE`, and a FUNCTION of that kind before `=` in an expression.
- `obj.Method .5`: a number that starts with its point is an argument, and so are brackets that only begin one: `obj.Method (1 + 2) * 3`.
- Statements on the line that begins a `METHOD`, `SUB`, `FUNCTION` or `CONSTRUCTOR` of a `CLASS` are part of it; they were left out without a word. `END SUB`, `END FUNCTION`, `END METHOD` and `END TYPE` may stand at the end of a line that starts with other statements.
- Methods can be called on variables declared by a later statement of a line (`n = 1: DIM l AS List`) or by `COMMON`, and on the parameters of a one-line SUB.
- A `CLASS` function with a type symbol (`Label$`) can be called without it, and a class that inherits a method with `OPTIONAL` parameters compiles.
- `FOR EACH` over an array parameter walks the dimensions of the array that was passed, not those of an array of the module with the parameter's name.
- `$"..."` inside the braces of another `$"..."` compiles.
- `Result_Fail r, r.Value` keeps the message.
- `FOR` over an `_INTEGER64` ends at the largest and smallest value (it went on for ever), and one over an `_UNSIGNED _INTEGER64` reaches limits of 2^63 and more (it did not run). An empty loop with such a counter takes 0.4 nanoseconds more per turn.
- `_OPENHOST` on Windows lets up to 4,096 clients wait to be taken with `_OPENCONNECTION`; with 128 waiting, the next ones were refused.
- `ME` alone is the object inside a `CLASS`, so it can be passed to a SUB or FUNCTION: `Show ME`.
- A program whose native code called into the interpreter and stopped there could, very rarely, end with an access violation.
- An array declared without its dimensions (`DIM a()`) can be passed to a parameter that got its number of dimensions from another array.
- A half transparent 3D mesh, and a half transparent `_CLEAR3D` colour, came out too dark over the picture.
- A model download that goes on after an interruption starts again when the file has changed on the server, instead of joining the pieces of two versions.
- `qb dap`: a breakpoint on a line that jumps to its own start, or in a one-line procedure called again, stops every time.
- `qb fmt`: the name of an external function on the line after `_` keeps its case.
- `qb lsp`: a line with thousands of nested interpolated strings no longer ends the server.
- `qbit remove` asks the version in use whether it needs the package, not a newer pre-release.

### Security

- VS Code extension: when no compiler is installed, the extension no longer starts a `qb.exe` that lies in the opened folder, also in one that is not trusted.

## [2.7.0] - 2026-12-24

### Added

- `qb lsp`: rename in every program of the workspace that uses the name (refused, with the reason, when the program would change), parameter help while typing a call, symbols of the whole workspace, highlights of the name under the cursor, and folding by the structure of the program, with `'#region`.
- VS Code extension: a status bar item with the compiler's version and the state of the language server, Run, Debug and Compile in one menu and in the right-click menus, a get-started page, and tasks of the type `qbnex`.

### Changed

- The compiler is smaller: about 3,600 lines that nothing used any more are gone (the layout text of the old editor, the `$DEBUG` watch code, unused flags), and its longest procedures (expressions, function and SUB calls, source lines, `CONST` values, `DIM`, `CLASS`, `TRY`) are split into named parts. A program with `$DEBUG` no longer carries the watch code; the warning that `$DEBUG` is not supported stays.
- `qb web`: files and folders whose name starts with `.` (`.git`, `.env`) are left out of `--data`. A program whose name holds spaces, punctuation or Thai letters keeps its saved files in the browser under a key of its own (`my game` and `my_game` shared one); files saved by an earlier page of such a program are not carried over.
- `qbit`: a package installed from a folder or zip of this computer is no longer replaced by a registry package of the same name; `qbit install <name>` switches to the registry's. The other way round, a project whose lock says registry no longer gets a copy that another project installed from a folder. A package version with build metadata (`1.0.0+2`) is refused.
- `qbit new` refuses names a package cannot use (Windows device names, modules of the standard library), and `qbit pack` refuses files `qbit install` would refuse.
- Conformance: a case that draws and has no `.fb` file fails. `corpus_check.ps1`, `check_docs.ps1` and `stdlib_modules_smoke` fail when they find nothing to check.
- Releases run the smoke tests, the examples and the self-host check before anything is packaged, and CI checks that `licenses/THIRD_PARTY.TXT` matches `Cargo.lock`.
- `DEF FN` takes its arguments by value, as in QBasic: a parameter changed in the definition leaves the caller's variable alone.
- `EXIT CASE` leaves `SELECT CASE`, and goes to the next `CASE` in `SELECT EVERYCASE`; it did nothing after a plain `CASE`.
- `$IF VERSION` compares number by number, so 2.10 is after 2.9. A comment may follow a metacommand; other text after `$ELSE` is an error (its branch was left out without a word).
- Module `http`: a request with a body, or with a method other than `GET` and `HEAD`, is no longer sent on to another server or turned into a `GET` there: the program gets the 3xx answer and its `Location`. (A `POST` answered with 301 or 302, and any request answered with 303, still goes on as `GET`.)
- `PUT` to a RANDOM or BINARY file writes at once, so a record locked by another file number or program gives error 70 at that `PUT`; the error came at the next one, whose record was lost. Many small `PUT`s are slower for it (4 to 5 microseconds each); files opened with `LOCK READ WRITE` are still buffered.
- Windows: QBNex and the programs it builds no longer need the Visual C++ redistributable (`VCRUNTIME140.dll`).
- VS Code extension: the compiler, its arguments and the tool paths are read from the user settings only, not from a folder's `.vscode/settings.json`; a compile can be cancelled.
- `HEX$` of a 64-bit expression with the value -1 gives `FFFFFFFFFFFFFFFF` instead of an empty string.
- `CINT`, `CLNG`, `CSNG`, `CDBL` and `HEX$`, `OCT$`, `_BIN$` of a floating-point value raise error 6 when the value does not fit, instead of giving a wrong number.
- Clearer messages for a wrong number of SUB arguments, an unknown SUB in `CALL`, reversed `DIM` bounds and several inputs that ended in an internal error.
- `PAINT` with a tile on a 32-bit page is error 5 instead of damaging the picture.
- Rust 1.100.1 builds QBNex, and the Rust crates are updated.

### Fixed

- `qb lsp`: find references covers every program of the workspace that includes the file. A file included through `..` is the one open in the editor, not a second one, and names in `$"{name}"` count while the letters of `DEFINT A-Z` do not. `DIM` and `REDIM` of an array in a procedure mean the shared array of that name when there is one, as they do for the compiler, and a variable with the name of its TYPE or CLASS (`DIM ball AS Ball`) is told from the type.
- `$NOPREFIX`: commands written without their `_` work in full. `MEMPUT`, `MEMGET`, `MEMFILL`, `MEMCOPY` and `MEMFREE` were left out of the program without a word, and `IIF`, `TOSTR$`, `CWD$`, `MEMNEW` and others did not compile. The `_gl` names may keep their `_` too.
- A second value after `NOT` or a minus sign (`x = NOT 5 6`) is an error; the first one was dropped.
- An error at the end of a program is no longer reported with a line of a file of QBNex itself (`while END SUB`).
- `qbit --offline` never downloads, also for a project's lock, and says so; `qbit self check` and `qbit self update` refuse it.
- `qbit`: a damaged package in the store is installed again instead of stopping every command, a changed `index.txt` is noticed, and `qbit self update` started through a symbolic link replaces the program, not the link.
- `qbit registry`: a release file at an unexpected address stops only its own package, not the whole refresh.
- `qb web -s` without `-o` does not overwrite an HTML file that `qb web` did not make, and a data folder (or the program) inside the output's `files` folder is refused instead of deleted.
- `qbnex-setup`: closed input counts as no, an upgrade that leaves `PATH` alone says so, and an uninstall also removes `update-check.txt`.
- `qb update`: the AppImage download uses its own temporary file and is written to disk before it replaces the old one. Two first starts of an AppImage at once no longer delete each other's copy.
- `setup_win.cmd` stops when a build tool crashes instead of going on, `selfhost_fixpoint` no longer compares the output of an older build, and `native-kit.sh` shows the compiler's error when the build fails.
- Code after the first SUB can leave out `OPTIONAL` arguments of procedures declared later, those of `$IMPORT` modules too.
- `DEF FN` works several to a line, across `_`, and with `END DEF` on the same line; a missing `END DEF` is reported instead of swallowing the rest of the program.
- `TRY` ends when its body is left with `THEN 100`, `ON n GOTO` or `RETURN` (it went on catching every later error); an error in the condition of a one-line `IF` goes to `CATCH` before `THEN` runs; an error in `CATCH` or `FINALLY` reaches the outer `TRY`.
- Lines left out by `$IF` are ignored completely, also by `$IMPORT`, `TRY`, `ENUM`, `CLASS` and `DEF FN`.
- Included files may start with a UTF-8 byte order mark, end with Ctrl-Z, use CR line ends or be empty; UTF-16 and binary ones get a clear error.
- Methods of a `CLASS` can be called without brackets, `ENUM` members may be separated by colons, `CONST` and `TYPE` keep their names after a label on the same line, and `$"..."` in `DATA` and `REM` stays text.
- An unclosed `SUB`, `FUNCTION` or `$IF` is reported where it begins, `LOOP` without `DO` and `CLASS` without its import say so, and `$ERROR` shows its text as written.
- `qb` accepts source names that start with `-` or contain a point (`qb v1.2`).
- WebSocket messages sent just before a program ends are delivered; sending much to a server that answers meanwhile no longer stalls. At most 256 MB wait to be sent: `LastError` says when a message is not taken. `Ws_Connect`'s timeout covers the whole opening, and the client checks the upgrade answer, close codes and UTF-8 text as the standard asks.
- `Json`: a full value store, or a value added to the wrong kind of container, sets `LastError`; a copy is made whole or not at all.
- `Path_Dir("C:\a.txt")` is `C:\`, `Path_Join` works on a bare network share, `Url` keeps a password without a user name, and a redirect address with `..` or UTF-8 text works.
- `Regex`: an empty match no longer falls inside a UTF-8 character, which cut Thai text in pieces.
- `Zip`: a damaged member leaves no file behind and is named in the error; empty, `..` and duplicate member names are refused with a clear message.
- `Datetime`: 9999-12-31 works in UTC, minutes or seconds read without an hour are kept, and `Date_Year`, `Date_Offset` and the like set `LastError`.
- Model downloads check the range and size the server gives, so a wrong or short answer is never used as the file.
- `_LOADIMAGE` returns -1 for a picture without pixels or with a side over 65535; it ended the program in the 256-colour modes. A crafted GIF no longer keeps it busy for seconds.
- `CLS 2`, and the comma and `TAB` with a proportional font, no longer write past an image lower than one row of text.
- `KILL` leaves a read-only file alone (error 75) on Windows. `MKDIR`, `RMDIR` and `NAME` report a missing folder as error 76; `NAME` of a file in use is error 75.
- After a write the system refused, `SEEK` and the next write are where the file really is (Windows).
- `INPUT$` returns every byte of a file that starts with a UTF-8 byte order mark, and a file with only the mark is at its end. `INPUT #` and `READ` use every digit of a long number.
- `LINE INPUT #` and `INPUT #` from a pipe no longer lose the first character of each line after the first.
- `SHELL _HIDE` and `SHELL _DONTWAIT` run commands with `>`, `<`, `|` and `&` on Windows.
- Linux and macOS: `OPEN ... FOR OUTPUT` of a file locked by another program no longer empties it, and a folder no longer opens as a file.
- A `_MEM` block of a variable, array or string ends with its storage (`ERASE`, `REDIM`, leaving the SUB, a new string value): using it afterwards is error 308 instead of access to freed memory.
- `GET` after `ERASE` or `REDIM` of an array used in `FIELD` no longer writes to freed memory; `REDIM _PRESERVE` keeps the link.
- The strings in variables of a `TYPE` or `CLASS` are given back when the variable or array goes (the end of a SUB or FUNCTION, `ERASE`, `REDIM`). They stayed in memory until the program ended, so one that ran for long used more and more.
- An element of a string array passed to a SUB keeps its text when the SUB enlarges the array with `REDIM _PRESERVE`; it read as an empty string.
- `TIMER`, `KEY`, `STRIG` and `PLAY` traps fire again after their handler is left with `RESUME label`, also when the error happened in a callback; `RUN` switches every trap off.
- `PRINT USING` writes every digit of 64-bit integers and no longer crashes on a field of more than 65535 digits. `INPUT` accepts the largest and smallest `_INTEGER64` and `_UNSIGNED _INTEGER64`.
- `_SECH`, `_CSCH`, `_COTH`, `_ARCSEC` and `_ARCCSC` return the correct values and report arguments outside their domain.
- `PEEK` at the `VARPTR` address of a variable that no longer exists reads its last bytes instead of crashing, and `VARPTR` of a `TYPE` variable shows all its fields. `SADD` of a growing string no longer uses up the string space, and `SADD`, `VARPTR` and `VARPTR$` in the arguments of `CALL ABSOLUTE` are not overwritten.
- A program that ends inside a procedure with an array parameter ends with its own exit code instead of crashing.
- A `DECLARE LIBRARY` procedure can no longer change a string literal or `CONST` passed to it.
- The debugger shows an erased array as "not dimensioned".
- A `FOR` loop with an `INTEGER` or `LONG` counter and a limit near the ends of `_INTEGER64` no longer ends too early.
- A natively linked program that ends with a zip archive still open completes it, as other programs do.
- Windows: when the runner cannot be kept in the user's cache folder, the copies earlier runs left in `%TEMP%` are removed.
- QIR: the bits of a float constant (`0x...`) no longer accept a sign.
- Editor tools: `METHOD` and `CONSTRUCTOR` of a `CLASS` are blocks for the formatter and the language server; the outline, completion, hover, go to definition and find references know the members of a class, of `ME` and of its base class.
- Editor tools: `try`, `enum`, `catch`, `finally`, `in`, `each`, `optional` and other words that are not reserved can be names; `qb-fmt` no longer changes their case or the indentation after them. A `TYPE` may be named like a command (`TYPE point`). The branches of `$IF ... $ELSE` may each open or close a block.
- Editor tools: hover and completion show the syntax the compiler takes and no longer offer words it does not know. Find references no longer takes minutes in a program of thousands of procedures.
- Debugger: a program with an infinite or NaN value stops at breakpoints instead of hanging the session; output is bounded; Stop works during the compile; `a(1)` finds the array when a variable has the same name; a program run without debugging ends with the session; "stop on entry" stops in the program's own file.
- Web player: a program with a console only takes the keyboard and shows what is typed; a file that could not be saved is tried again and the page says so; keys and mouse buttons are released when the player loses the focus; removing the player from the page ends the program.
- `DIM` in a SUB of an array that is `DIM SHARED` with constant bounds raises error 10 instead of being skipped.
- A `STRING * n` passed to an `AS STRING` parameter, and any string a `DECLARE LIBRARY` function writes into, keeps what was written.
- An index with a function call in an argument is evaluated once.
- `CONST` expressions give the same value as at run time (precision, unsigned 64-bit values, type symbols, `&H`/`&O`/`&B`, signs, `SQR`, colour functions, constants of a SUB).
- Names with the type symbols `%&`, `~%&` and `` ~` `` are accepted, and TYPE fields with symbols such as `%%`.
- Array elements work in `$"{...}"`, `_TOSTR$`, `_IIF` and variadic arguments; `_IIF` has a type that holds both values.
- `COMMON v AS _OFFSET`, `SHARED v AS STRING * constant` and `BIT * n` under `$NOPREFIX` compile.
- 64-bit literals such as `-1~&&` no longer build a program that does not start; `_ROUND` keeps `_UNSIGNED _INTEGER64` values.
- `VAL` assigned to a `DOUBLE` is rounded once.
- Very long expressions compile faster (8,000 terms: 4.2 s to 1.1 s).
- `SCREEN 10` shows its display values, blinking ones included, in the window, `_PUTIMAGE` to 32-bit images, `_PRINTIMAGE`, `_ICON` and `_CLIPBOARDIMAGE`.
- Fixed a crash of `PUT` with an empty picture placed far outside the page.
- `VIEW` after `WINDOW` maps the window onto the new viewport and fills all of it.
- `_PRINTSTRING` with a Unicode font on a text screen reads its text as UTF-32.
- A page made after `WIDTH` no longer takes `VIEW` and `WINDOW` from a freed page.
- `_FREEIMAGE` refuses the console (error 5); it used to stop all console output.
- `ON PLAY`: a short note that ends while the program is in one long statement is an event too; it was lost.
- `ON PLAY`: notes that end while the handler is still running are an event once it returns. The event was lost, and music that the handler refills stopped for good when the handler or the computer was slow.
- Linux without a display: the message that `SUB _GL` is not run gives the real reason, not "EventLoop can't be recreated".
- `SUB _GL` is run in every start of a program: when the first frame came before the window was ready, the program ran without it ("no OpenGL context").
- Windows: a program with `SUB _GL` ends. After `SYSTEM`, or when its window was closed, it could stay without a window and keep one processor core busy.
- `SUB _GL` goes on after `_DISPLAY`, over the screen that `_DISPLAY` showed. It was not run any more and the picture in the window stood still.
- `_PUTIMAGE` and `_MAPTRIANGLE` cut colours to the range of the destination page.
- `CIRCLE` with a huge radius around the page no longer takes seconds to minutes.
- `_SHADER` reports bindings and overrides of its own however they are written, and accepts those words in comments.
- Pipelines of freed shaders are released.
- 3D `_MAPTRIANGLE` in small batches on the GPU keeps the depth buffer of the image.

### Security

- TLS 1.2 records over 16,384 bytes are refused, a failing random source of the system is an error of the connection instead of the end of the program, and AES-GCM keys are wiped from memory after use.
- Control characters in the error messages of the tools no longer reach the terminal.
- The release workflow of a new package (`qbit new`) verifies the signature of the QBNex release it uses and gives the GitHub token only to the steps that need it.
- The release signing key is never in a step that builds code of others, a release tag must point at a commit of `main`, and the Docker image is made only from a release whose checksum list is signed.
- `X-Api-Key`, `X-Goog-Api-Key` and `Host` are not sent on when a redirect leads to another server.
- Windows: the system libraries a program's runner is linked with are loaded from System32, not from the program's folder. So are the graphics and sound libraries it opens later (`d3d12.dll`, `vulkan-1.dll`, `opengl32.dll`, `winmm.dll` and others): a copy of one of them next to a program is no longer used. DLLs named by `DECLARE LIBRARY` are found as before.

## [2.6.2] - 2026-12-22

### Fixed

- A `_FLOAT` assigned to an `_UNSIGNED _INTEGER64` rounds to the nearest whole number, as a `DOUBLE` does and as every other integer type does: `5.5` is `6`. It was `5`.

## [2.6.1] - 2026-12-22

### Added

- `qb help`, `qb version`, `qb install` and the like, typed where the source file goes, are answered with the command that does it (`qb --help`, `qbit install`) instead of only a missing file, and `qb` in a folder without programs says how to start with the first one. The Windows, Linux and macOS packages hold the `examples` folder.
- A console program (`$CONSOLE:ONLY`) packed with `qb web` shows its output on the page; it was an empty screen.

### Changed

- The Rust crates are updated.
- `Regex_*` with a pattern used before no longer sets up new working memory for every call: a short `Regex_Test` took about 0.12 ms, now less than 0.001 ms.

### Fixed

- `TRY` catches an error that happens in a `SUB`, `FUNCTION` or `GOSUB` its body calls. The rest of the body went on after such an error, and `CATCH` ran only at its end. A `TRY` body with `SELECT CASE` after `:` compiles.
- `TRY`, `FOR EACH`, `$"..."`, `OPTIONAL` calls and method calls on other objects work inside the methods of a `CLASS`; they did not compile there. Array parameters of methods and a comment after `END METHOD` or `END CLASS` work, and an error in a method names its line.
- A statement continued with `_` works in methods, in main module code after a `SUB`, and in calls of procedures with `OPTIONAL` parameters.
- `FOR EACH` compiles under `OPTION _EXPLICIT`, after `THEN` or `ELSE` and after a line number, and takes the number of dimensions from the array of the procedure it is in, where another procedure has one of the same name.
- Calls that leave out `OPTIONAL` arguments work with `CALL name`, a line number in front, and `name (a$) + "x"`; a `TYPE` field or a `DATA` item with the name of such a procedure is left alone.
- `TRY`, `ENUM` and `CLASS` without their `END` are reported at the line that opens them, and `_BIT` in a `TYPE` with a message that says so. `IF without END IF` and the like name the line where the block begins, also in a program without a `SUB`.
- Main module code after a `SUB` compiles in a program with a `TYPE` written on one line (`TYPE P: x AS LONG: END TYPE`).
- `z = 3: DEF FNd (x) = x * z`: a `DEF FN` after another statement of its line is compiled.
- Native code: a variable set in every turn of a loop has the right value after an error in the loop is resumed; a `FUNCTION` that returns `_FLOAT` and a conversion of a floating-point number to `_UNSIGNED _INTEGER64` give the same result in a hot loop as before it.
- A negative `SINGLE` or `DOUBLE` assigned to an `_UNSIGNED _INTEGER64` wraps, as an integer and a `_FLOAT` do: `-6` is `18446744073709551610`. It was 0.
- `_NEWIMAGE(w, h, 0)` and `WIDTH` with more than 32,766 columns or rows stop with error 5. PRINT could write outside such a page.
- Module `json`: `Json_Stringify$` writes a number with 17 digits where 16 are not enough (`0.30000000000000004` was written as `0.3`). Module `csv`: a cell that ends like a separator of several characters begins is quoted. Module `url`: `Url_ToPath$("file://localhost/C:/x")` is `C:/x`.
- Module `http`: a `PUT` or `DELETE` that is redirected with 301 or 302 is repeated at the new address; it went on as `GET`.
- Module `ws`: a server that sends faster than the program receives is made to wait at 64 MB; the messages filled the memory. Module `zip`: an archive with an encrypted member can be listed.
- A 3D model file of a few hundred bytes can no longer ask for any amount of memory, and a mesh larger than the GPU takes is an error instead of the end of the program.
- Two programs that download the same model file no longer write over each other's part.
- `qbit` and `qb update` finish their work when what reads their output has gone (`qbit install x | head`), and an argument that is not valid Unicode is an error message. `qbit` installs a native package again when the copy in a shared store is for another system, and its update notice names the command that works for that copy.
- Two setups that run at once no longer undo each other's work, and an uninstall that cannot change `PATH` removes the rest and says so.
- `qb web -d .` leaves the page it wrote before out of the new one, which grew with every run.

## [2.6.0] - 2026-12-19

### Changed

- The compiler is fast on long lines and large programs. Changing one element of a line no longer copies the line, a constant and a `TYPE` are found by name through an index, and an expression is searched only for the operators it has. A line of 6,000 statements separated by `:` compiled in 20.4 s, now in 1.2 s; 6,000 `CONST`s in 6.0 s, now in 1.5 s.
- `s$ = s$ + ...` adds to the string where it is also when a part comes from your own `FUNCTION`, from `HEX$` or from an array element, and for `STATIC` strings. 200,000 appends of a function result took 4.7 s, now 16 ms.
- `REDIM _PRESERVE` of a one-dimensional array grows and shrinks in place, so a loop that makes an array one element larger each time no longer copies all of it each time (40,000 strings: 1.7 s, now in proportion to the count). `_INSTRREV` no longer copies the string it searches.
- Module `collections`: removing or inserting at the front of a `List` takes the same time however long the list is, a removal elsewhere moves the shorter side, and a long `List` that is searched often gets the hash index a `Dict` has. 40,000 removals from the front took 17 s, now 0.07 s. `Sort` is a merge sort. Module `url` encodes long text in proportion to its length.
- Procedures the program cannot reach are left out of it. A console program that uses `'$IMPORT:'qbnex'` is 77 KB smaller with the same runner and starts in about 17 ms instead of 24 ms.
- The Rust crates are updated. The packed runner is about 85 KB larger with them, and so is every program.

### Fixed

- A program with more than 510 `TYPE`s stops with `Too many TYPEs (a program can have 510)` instead of a message about a symbol that is not defined.

## [2.5.0] - 2026-12-18

### Changed

- The compiler starts and works faster. `qb` is kept as bytecode, so it no longer parses and lowers its own code at every start; programs with many `DATA` items or many procedures compile much faster than before. `qb.exe` is about 0.3 MB larger.
- A string passed to a `SUB` or `FUNCTION` is no longer copied on the way in and out.
- The compiler reads a source with fewer steps per character: the UTF-8 check passes plain ASCII four bytes at a time, a declaration line with tabs or runs of blanks is cleaned a word at a time, and string constants and `DATA` items are written as hex from a table. A program with much `DATA` compiles about 4% faster.
- On Windows a compiled program, `qb.exe` included, now starts as one process: setup packs the runner as a library (`qb-exec-dll`) that the launcher loads into the program's own process, instead of starting the runner beside it. A small console program started in about 31 ms, now about 19 ms; a compile of a small program saves the same. File sizes stay the same.
- `s$ = s$ + a$ + b$ ...` adds to the string where it is, for any number of parts, also on an array element, a `TYPE` field, a `BYREF` parameter and in programs that have a `TYPE`. Before, the whole string was copied for each part, so building a long string in a loop grew with the square of its length (100,000 appends to an array element: 1.2 s, now 3 ms).

## [2.4.1] - 2026-12-14

### Added

- The standard library module `ws`: a WebSocket client for `ws://` and `wss://` (RFC 6455), with TLS through rustls and the Mozilla root certificates as in `http`. `Ws_Connect(url$[, headers$[, timeoutMs]])` opens a connection, `Ws_Send` and `Ws_SendBinary` send, and `Ws_Receive` returns the next message or `""` at once, so a game, window or server loop never waits; `Ws_Wait(c, ms)` waits when a program wants to. Pings are answered and fragmented messages joined in the background. `Ws_Open`, `Ws_Connected`, `Ws_CloseCode`, `Ws_CloseReason` and `Ws_Close` follow the connection to its end. Not available in the web build.

## [2.4.0] - 2026-12-13

### Added

- Macs with an Intel processor: each release now has `qbnex_v<version>_osx-x64.tar.gz` and `qbnex_v<version>_osx-x64-setup`, built and tested on an Intel Mac. `qb update` on an Intel Mac takes those, and `qbit self update` takes `qbit-<version>-macos-x64.zip`.
- A universal macOS build, `qbnex_v<version>_osx-universal.tar.gz` and `qbnex_v<version>_osx-universal-setup`: every executable holds both the Apple Silicon and the Intel code, and so does every program it builds, so one program file runs on any Mac. Build one yourself with `QBNEX_RUST_TARGET=universal2-apple-darwin sh scripts/setup_osx.command`; `QBNEX_RUST_TARGET=x86_64-apple-darwin` builds for Intel Macs only.
- `qbit new --native` lists `macos-x64` among the platforms of a new package, and its release workflow builds the library on an Intel Mac too.

### Fixed

- A string passed to a `SUB` or `FUNCTION` keeps its text while the procedure runs. A procedure that read a `DIM SHARED` string it was also given (`show g$`) saw it empty, and `CALL p(x$, x$)` gave the second parameter `""` and emptied `x$` afterwards.
- `_MEMFREE` of one `_MEM(variable)` block frees that block only. The `_MEM` blocks of every other variable stopped with error 308, and a later `_MEMNEW` could be freed by them.
- After `WIDTH` gives a graphics page a new size, a `_MEMIMAGE` block of its old pixels is no longer valid (`_MEMEXISTS` 0, error 308) instead of writing into memory the page gave back.
- A loop whose `_MEMPUT`/`_MEMGET` offset falls from turn to turn checks every turn against the block in native code too; it could write outside the block.
- `CLOSE` reports a file whose last bytes could not be written (error 61 on a full disk, 75 when the drive is gone); the file was left short without an error. A program that ends with such a file open says so on stderr.
- A window keeps drawing after the graphics driver resets or the GPU is removed: it goes on with the software presenter instead of keeping its last picture.
- `TRY` blocks of procedures that `RESUME` with a label leaves end with them, so the main module's next `TRY` no longer takes back their error handler.
- `FILES` works in folders whose path is longer than 4096 characters on Windows.
- The language server and the debug adapter refuse a message without a `Content-Length` (or with two) instead of reading its body as headers.

### Changed

- A program that draws in a loop with `_DISPLAY` hands frames to its window faster: one wake-up of the window for all the frames that came while it was busy, instead of one message per frame.
- A window drawn without the GPU no longer makes the program wait while it scales its picture to the window, and scales it faster: only the black bars are cleared, and a picture of the window's size is copied row by row.
- A text screen with Thai, CJK or emoji characters is drawn with one look at its table of such characters per frame, instead of two for every cell.
- `CLS` on the Windows console clears it directly, in a fraction of a millisecond, instead of starting `cmd /c cls` (tens of milliseconds each time). `CLS , color` sets the background on Windows too.
- Hardware images keep at most 256 MB of graphics memory for images the processor drew: a software image put on a hardware screen every frame filled gigabytes.
- An event or an error handler under a deep recursion no longer copies every string passed down to the procedures twice.
- A streamed sound no longer allocates memory for each sample it plays.

### Security

- `qbit self update` installs only a qbit whose checksum list is signed by the QBNex release key. A release with an old tag could bring in an unsigned qbit. An old, unsigned qbit can still be installed on purpose with `--version`.
- `qb web` no longer runs a `qb` found in the current folder; it uses the one next to it or on the PATH, or `--qb`.

## [2.3.3] - 2026-12-10

### Fixed

- A program that uses `_IIF` and `FOR`, or `_ANDALSO`/`_ORELSE` and `SELECT CASE`, always starts. Some of them compiled and then stopped with `invalid program: QIR: main: label ~F5.E defined twice`.

## [2.3.2] - 2026-12-10

### Added

- Names of variables, procedures and types may have up to 100 characters, where they stopped at 40. A program may have any number of `CLASS`es (256 before) and any number of array parameters (a program with about a thousand that it did not call stopped the compiler).
- The GPU draws hardware images. `LINE`, `PSET`, `CIRCLE` and `_PUTIMAGE` on an image made with `_NEWIMAGE(w, h, 33)` or `_COPYIMAGE(image, 33)` are collected and drawn by the graphics card at `_DISPLAY`, once the image is put on a screen that is a hardware image too. A frame equal to the last one is not drawn again. Reading such an image, or drawing on it in another way (`POINT`, `PRINT`, `PAINT`, `_MEMIMAGE`), gives what it always gave. Without a GPU the processor draws the same picture. `_NEWIMAGE` did not take mode 33 before.

### Changed

- A program that imports a package compiles in about half the time: one with `formkit` in 1.4 seconds instead of 3.2, one with `ai` in 0.5 instead of 1.0. The compiler went through the whole program a second time for every package that has a procedure with an array parameter the program does not call, and once more for `OPTION _EXPLICIT`; it also searched a long list for every line of a package. The code it makes is the same.
- A call to a library function (`DECLARE LIBRARY`), which is what `dataframe` and `mlkit` are made of, is two to four times faster, and no longer takes a loop out of native code.
- Programs take much less memory:
  - A window no longer opens the graphics driver until the program makes a hardware image (or scaling its picture to a large window keeps the processor busy). An 800x600 window takes 14 MB of memory and no graphics memory, where it took 183 MB and 44 MB, and starts with a fifth of the processor time.
  - A window that the GPU does draw opens one graphics interface instead of two, with smaller tables and blocks that grow when needed. The `formkit` dashboard takes 180 MB and 34 MB of graphics memory instead of 271 and 68, and starts in about half the processor time.
  - Only the procedures that run often become machine code, with those they call, instead of the whole program at the first one. `formkit` programs start with a quarter of the processor time they took for this.
  - The table of blended colours is made for the alphas a program uses, 64 KB for each, instead of 16 MB for all of them.
  - What a program no longer uses goes back to the system while it runs: the room of a large string that was emptied, and that of a deep recursion. They were kept until the program ended.
- Procedures may call each other, or themselves, 1,000,000 deep (100,000 before) until error 7.
- A window whose picture did not change does nothing. A program that waits with `_LIMIT` in an unchanged window uses under 1% of a processor core instead of 3%.
- Machine code does more on its own, without going back to the runtime for each step:
  - All integer widths, signed and unsigned, `_SHL`/`_SHR`, `ASC` of a string variable, `LEN`, `SIN`, `COS`, `SQR`, `EXP` and other functions of numbers, `_RGB32`, `PSET`, `POINT`, `_MEMGET` and `_MEMPUT` in a loop. A sieve over a `_BYTE` array is 6 times faster, arithmetic on `_UNSIGNED LONG` 12 times, `_MEMPUT` 14 times, `PSET` 5 times.
  - Elements of an array are read without looking the array up each time.
  - A loop over neighbouring elements does 8 or 16 turns at once with the vector instructions of the processor: filling, copying and calculating with arrays, counting and adding up whole numbers, `IF` in the loop, `ASC` over a string, `PSET` and `_MEMPUT` along a line. Such loops are 2 to 20 times faster, and their results are the same to the last bit. Sums of floating-point numbers are still added one after the other, because they depend on the order.
  - Any other innermost loop that counts from one number to another is checked once before it starts, not in every turn: sums, columns of a table, `STEP n`, an element made from the one before. Multiplying matrices is twice as fast, and so is a sieve.
  - A procedure that calls others or itself is entered as machine code at its call: a recursive Fibonacci is 12 times faster.
- `MID$(s$, i) = v$` and `ASC(s$, i) = c` change the string in place. They copied the whole string each time, which made a loop over a long string two hundred times slower.
- `LINE INPUT #` is about 6 times faster and `PRINT #` twice as fast.
- `qbit --help` lists whole commands to type (`qbit self check`, `qbit install <name>`), grouped by what they are for, one to a line. It had `self update | check`, which read as if `qbit check` were a command. The commands of the registry's bot are in `qbit registry --help` only.

### Fixed

- The first image made after `SCREEN` switched to an image no longer gets the handle -1, which means that there is no image. A program that tests `handle < -1` before `_FREEIMAGE` kept that image, and `_FREEFONT` then failed with error 5 when the image used the font.
- The progress of a download in `qbit` and `qb update` stays on one line in a narrow window, where it used to leave a line behind at every percent. It goes away when the download is done.

## [2.3.1] - 2026-12-10

### Changed

- Linux programs no longer link ALSA or udev. Sound loads `libasound.so.2` when the program starts: without it the program still starts and runs silently, where before it did not start at all. Game controllers are read straight from `/dev/input`, with the same button and axis numbers as on Windows and macOS. Building QBNex on Linux no longer needs `libasound2-dev` or `libudev-dev`.
- `_LOADMODEL` reads glTF with QBNex's own reader. It reads the same files, now including sparse accessors, and gives a clear error for a damaged one.
- `qb update` and `qbit` connect with TLS 1.3 only. HTTP from BASIC programs still allows TLS 1.2, for older servers.
- `PSET`, `PRESET`, `POINT`, `LINE` and the `_RGB32`/`_RGBA32`/`_RED32`/`_GREEN32`/`_BLUE32`/`_ALPHA32` functions go into the runtime by a shorter path. A program that draws one pixel at a time runs about a quarter faster; `POINT` and `_RGB32` in a loop about a third faster.
- `qbit update` outside a project names the installed packages it cannot update: one the registry no longer has, and one installed from a folder or zip that is newer than the newest in the registry. Both stay installed, where before it said "Everything is up to date."
- `qbit search` says when the registry lists no packages yet, instead of "No package matches".

### Fixed

- An `$IMPORT` of a module whose package is not installed no longer adds "Metacommands must start with $" and "incorrect syntax" to the message; the hint says to run the `qbit install` it names. An unknown module name points to `qbit search`.
- A variable named like a statement or function of the language (`out = 1`, `name = ...`) says that the name is a keyword, instead of "already defined" with a hint to remove an earlier declaration that does not exist.
- Packages and the compiler agree on the project:
  - A relative `QBNEX_PACKAGES` is taken from the folder `qb` was started in, as `qbit` takes it; the compiler looked in the QBNex folder.
  - `qb ..\other\prog.bas` looks for `qbnex.lock` in the folders that hold the program, not in the folder `qb` was started in.
  - The search for `qbnex.lock` stops at the nearest `qbnex.toml`, as `qbit` does: a project without a lock yet no longer takes the lock of a project around it.
  - A module that two installed packages give stops the build and names both, instead of using whichever was read first.
  - A module missing from an installed package version says that version does not have it (`qbit update` gets a newer one), not that the package is not installed. A module not found while packages of `qbnex.lock` are not installed says to run `qbit install`.
  - Building names a file next to the program that a package library replaces, and a package library that cannot be read or written stops with a clear message instead of an internal error.
- `qbit`:
  - Two `qbit install` runs in one project at the same time no longer lose one package from `qbnex.toml` and `qbnex.lock`.
  - A version that was yanked after it was installed is no longer chosen over one that is not yanked. `qbit update` installs the version to use instead and names the `qbit remove` command that switches to it.
  - `qbit install geo` installs the registry's `geo` even beside a folder named `geo` (as `qbit new geo` leaves); `./geo` installs the folder.
  - `--offline` chooses among installed versions and downloads nothing.
  - Installing a pre-release to try it does not make it the version programs without a lock use, and `qbit update` leaves it alone.
  - `.DS_Store`, `Thumbs.db` and `desktop.ini` in an installed package no longer make it look changed.
  - A version released in the last minutes is found: when nothing fits, the registry is read again instead of from the copy saved for ten minutes.
  - When `install` or `update` fails partway, the packages already installed are still the current ones.
  - A lock written on one system for a package installed from a folder or zip no longer fails on another system.
  - A registry index written by a newer registry bot (new fields, new platforms) still reads.
  - The release workflow of `qbit new` checks the qbit it downloads against `SHA256SUMS.txt`, never replaces a zip the registry may list already, attaches the zips when the release is made, builds Linux libraries on Ubuntu 22.04 and builds for the systems QBNex runs on. A new package asks for QBNex 2.3 or later, the first with packages.
- `qbit self update` refuses a download whose program unpacks to more than 256 MiB.
- On Linux without a sound card (WSL, a server, a container) a program no longer prints eight lines of `ALSA lib ...` errors when it starts; it runs silently as before.

## [2.3.0] - 2026-12-09

### Added

- `QB_EXEC_TIMING=1` prints on stderr how long each start-up step of a program took: reading it, parsing the QIR, checking it, lowering it to bytecode, and running it. It shows where the time goes when `qb` or a large program starts slowly.

- Packages, installed with the new package manager `qbit` (a separate command next to `qb`, like pip or npm). A package is BASIC modules plus a native library per system; `$IMPORT` finds its modules after the standard library, and a program that imports one gets the package's library copied next to it when it is built.
  - `qbit install <name>[@range]`, `remove`, `list`, `update`, `search`, `info`, `init`, `pack` and `where`. Packages are kept once, version by version, in one store in the user's data folder (`%LOCALAPPDATA%\QBNex\packages`, `~/.local/share/qbnex/packages`, `~/Library/Application Support/QBNex/packages`; `QBNEX_PACKAGES` moves it), shared by every project. A project may pin versions with `qbnex.toml` and `qbnex.lock`; without them the newest installed version is used.
  - The registry is a GitHub repository: one index file per package, and the package files are the release assets of the package's own repository, checked against their SHA-256. A bot checks every new package and adds new releases to the index by itself.
  - `qbit new <name> [--native]` makes a new package with an example module, a README and a release workflow.
  - `qbit self update` and `qbit self check` update qbit itself, and qbit says once a day when a newer one is out.
  - Importing a module of a package that is not installed stops with the command that installs it (`qbit install mlkit`).
- Releases are signed: `SHA256SUMS.txt.sig` is an Ed25519 signature of the checksums. `qb update`, `qbit self update` and the registry bot check it and refuse an unsigned release newer than 2.3.0.
- Commands that worked on only some systems now work on Windows, Linux and macOS:
  - `SHELL` with no command opens your shell on Linux and macOS.
  - COM ports open on Linux (`COM1`–`COM32` are `/dev/ttyS*`, `COM33`–`COM64` `/dev/ttyUSB*`, then `/dev/ttyACM*`) and macOS (the `/dev/cu.*` devices in order).
  - `_CONSOLETITLE` and `_CONSOLECURSOR` work in Linux and macOS terminals.
  - `_CAPSLOCK`, `_NUMLOCK` and `_SCROLLLOCK` can be read and set on Linux (X11 and the text console) and macOS (which has no Scroll Lock).
  - `_DESKTOPWIDTH`, `_DESKTOPHEIGHT` and `_WINDOWHANDLE` work on Linux and macOS.
  - `_SCREENIMAGE`, `_SCREENCLICK` and `_SCREENPRINT` work on Linux Wayland desktops without an X server, through the desktop portal (the desktop asks once whether to allow it). Without a portal they behave as before.
- `CALL ABSOLUTE` runs the whole 8086 integer instruction set, with the common 186 and 386 forms, and `INT 21h`, `INT 10h`, `INT 16h`, `INT 20h` and `INT 33h` work from it as from `CALL INTERRUPT` and `CALL INTERRUPTX`. A routine that runs too long stops with an error instead of hanging.
- `PEEK` of the BIOS screen mode, screen size and tick count (`&H449`, `&H44A`, `&H484`, `&H46C`) works, and so do the timer ports (`&H40`–`&H43`), the speaker (`&H61`) and the joystick port (`&H201`).
- Up to 1024 FFI callbacks.
- `ON TIMER` and the other `ON` events with a SUB argument work inside a SUB or FUNCTION (the argument is taken when the `ON` statement runs), and `VARPTR$` takes a string expression.
- On macOS `-o name.app` builds an app bundle with an `Info.plist` from `$VERSIONINFO` and an icon converted from the `$EXEICON` file. On Linux `--desktop-file` writes `name.desktop` and `name.png` next to the program.
- `Path_Drive$` gives the drive letter or UNC share of a path.

### Changed

- The AI modules (`tensor`, `nn`, `ml`, `onnx`, `vision`, `llm`, `ai`) and `dataframe` left the compiler and became the packages `mlkit` and `dataframe` (`qbit install mlkit dataframe`), each in its own repository ([thirawat27/mlkit](https://github.com/thirawat27/mlkit), [thirawat27/dataframe](https://github.com/thirawat27/dataframe)) with its own releases, tests and examples. Programs that do not use them no longer carry them: the program runner no longer links the AI library. `dataframe` no longer needs `tensor`: it exchanges numbers as text (`DF_Values$`, `DF_FromValues`, `DF_ColumnValues$`, `DF_SetColumnValues`, `DF_WhereValues`), and `DF_ToTensor`, `DF_FromTensor`, `DF_Column`, `DF_SetColumn` and `DF_Where` moved to the new module `dfai` of the `mlkit` package.
- `qb` starts faster: loading the compiler before it compiles anything takes about 40% less time (about 52 ms instead of 86 ms on a 16-core laptop), so every `qb` command, `qb run` and the editor's Run and Compile finish sooner: compiling `hello.bas` takes about 124 ms instead of 165 ms, the larger examples 10 to 20% less than with 2.1.2. Large programs (QIR over 512 KB) start faster the same way:
  - the QIR text is parsed on several threads, cut at `func` lines (3 times faster for the compiler). An error is still reported with the same line and message as before.
  - the QIR check runs on several threads, in parts of about the same number of instructions.
  - when a thread cannot be started (no memory left for its stack), that part is done on the main thread instead of stopping the program.
  - lowering to bytecode no longer builds a string for every label and jump.
  - the parsed QIR is freed on another thread while the program starts.
- The compiler writes string constants and `DATA` items to the QIR without making a string for every byte, and splits `DATA` items a run of text at a time. The QIR it writes is the same as before.
- Programs run faster (the compiler compiling `compiler\qbnex.bas` uses about 5% less CPU time):
  - a SUB or FUNCTION with many variables sets them up in one step when it is called.
  - `LINE INPUT #` on a `BINARY` file takes a line from the bytes already read, without asking the system for the file's length on every line (about 4 times faster per line).
  - `_FILEEXISTS` and `_DIREXISTS` on Windows ask the system for the file's attributes instead of opening it (about 4 times faster). Links, long paths and device names (`NUL`, `COM1`) are checked as before.
  - `RTRIM$` and `_TRIM$` skip trailing spaces eight bytes at a time (a fixed-length string of 256 characters).
  - `SPACE$`, `MKI$`, `MKL$`, `ASC(s$, i) = c` and `MID$(s$, i[, n]) = r$` write their result into the destination's buffer instead of making a new string.
- `QB_PROFILE` names the `$INCLUDE` file and its line for a statement inside an included file (`utilities\parsing.bas line 1702`), instead of the line of the `$INCLUDE` in the main file.
- VS Code extension: the publisher is `thirawat27` (extension id `thirawat27.qbnex`). The README is longer and written for people who use the extension: a first program, every command and key, the snippets, `settings.json` and `launch.json` examples, how the tools are found, and troubleshooting. How to build and publish the extension moved to `PUBLISHING.md`, which is not shipped in the package.
- HTTPS uses QBNex's own pure-Rust TLS provider built on stable RustCrypto crates. The pre-release `rustls-rustcrypto` is gone, together with two of its bugs (a wrong traffic-secret kind and a crash on a short ChaCha20 record under TLS 1.2).
- `_FLOAT` `EXP`, `LOG` and `^` on processors other than x86 match the x87 unit more often: 97 to 98% of inputs, never more than one unit in the last place off.
- `qbit self update` leaves the update to Scoop, Homebrew, the AppImage or the installer when qbit came from one of them.
- `_CONSOLEFONT` on Linux and macOS stops with error 73 (feature unavailable), since a program cannot set a terminal's font.
- VS Code extension: `qbnex.compileArgs` can be set per machine only, not by a workspace.
- Standard library:
  - `csv` follows RFC 4180 (a quote starts a quoted field only at the start of a cell) and takes separators of more than one character.
  - `collections` finds keys through a hash index and refuses a handle used after `Free`.
  - `json` finds members through a hash, writes infinities as `null` and invalid UTF-8 as `�`.
  - `Path_Join2` joins like Python's `os.path.join`.
  - `Url_FromPath$` takes relative and UNC paths and percent-encodes non-ASCII characters, and `Url_ToPath$` takes `file://host/...`.

### Fixed

- Debugger: a large array no longer shows its elements twice in the Variables view, and one byte that is not UTF-8 in a program's output no longer garbles the Thai text around it in the Debug Console.
- Language server: Find All References keeps to the scope of a variable and to the member of a record type, as Go to Definition does; a long line with many errors no longer stalls it; internal helpers of the AI packages are gone from completion and hover.
- VS Code extension: changing a setting while the language server starts no longer leaves two servers running.
- Web player: "Try again" works after a failed load, and Ctrl+R and Ctrl+W reach the browser in the demo page.
- The AppImage (`QBNex.AppImage qbit ...`) and the Docker images have `qbit`, and the `qbit` download zips carry the license and third-party notices.
- Third-party notices include the Chromium license of the accessibility crates (`licenses/license_chromium.txt`).
- `CONST` folding of `_R2G` and `_G2R` used each other's factor, and `_D2R`, `_R2D` and `_D2G` were less precise than at run time; they now give the run-time value. `\` and `MOD` by a value that rounds to 0 are folded as at run time.
- `EXP` of a `_FLOAT` keeps the 80-bit precision.
- A `DIM`, `REDIM` or `COMMON` line split by tabs only (`DIM SHARED<tab>x<tab>AS<tab>T`) no longer hangs the compiler.
- Security: on Windows an argument with a quote in it can no longer slip `&`, `|`, `<` or `>` to `cmd.exe` when `qb` runs a program or tool.
- `-o` naming the source file in other letter case is refused on macOS too, as on Windows.
- `TIMER` stays right after weeks of running; it used to go wrong after about 49 days.
- A program waiting for a key no longer spins at full CPU after its terminal is closed, and Ctrl+Z then `fg` keeps key input working.
- A `SHELL` command killed by a signal no longer reports success.
- `FILES "folder/"` works on Windows.
- A huge image on the clipboard no longer crashes the program.
- `_CONNECTIONADDRESS` ignores replies that are not an address.
- Sound keeps playing after headphones are unplugged or the output device changes: QBNex moves to the new default device, or a silent one, at the next sound statement.
- A `PLAY` string asking for hours of sound fails with "Out of memory" instead of using up memory, and an `X`+`VARPTR$` string that expands without end fails with "Illegal function call".
- Streamed sounds no longer keep a thread after they finish, and opening one no longer reads the whole file to find its length.
- Writing a `_MEMSOUND` block with `_MEMFILL`, `_MEMCOPY` or the string forms of `_MEMPUT` and `_MEMGET` while it plays is safe.
- A 3D model with an absurdly large texture is refused instead of crashing, and a lost GPU device falls back to software drawing.
- A JIT failure falls back to the bytecode VM instead of stopping the program.
- Native images refuse writable data sections with a clear message.
- qbit: control characters in package text are refused, a registry entry cannot point outside the registry folder, `qbnex.lock` is checked and written safely, and checking the store is faster.
- Hugging Face references with `--` in the owner or repository name are refused, because they could share a cache folder.

## [2.2.0] - 2026-12-06

### Added

- AI standard library, close to the Python tools people know (see the stdlib manual):
  - `'$IMPORT:'tensor'`: n-dimensional arrays like NumPy, with broadcasting, reductions, slicing and autograd like PyTorch. Large matrix products, including those inside `Linear` and `Conv2d` layers, run on the graphics card through wgpu (Vulkan, Metal or DirectX 12; no CUDA install). Everything else runs on all CPU cores, and the CPU takes over when there is no GPU. Tensors load and save as `.npy`, `.safetensors` and `.csv`.
  - `'$IMPORT:'nn'`: neural networks with Linear, Conv2d, pooling, BatchNorm, LayerNorm, Dropout, Embedding and the common activations; MSE, L1, cross-entropy and BCE losses; SGD, momentum, Nesterov, Adam, AdamW and RMSprop. `NN_Fit` trains in mini-batches. Weights are saved in safetensors form with PyTorch's names and layouts.
  - `'$IMPORT:'ml'`: scikit-learn style linear and ridge regression, logistic regression, k-nearest neighbours, Gaussian naive Bayes, decision trees, random forests, k-means, PCA and scalers, with train/test split, cross validation, accuracy, precision, recall, F1, R², log loss, ROC AUC and confusion matrices.
  - `'$IMPORT:'vision'`: images as tensors, like OpenCV and torchvision. Load and save PNG, JPEG, BMP and PPM/PGM; resize, crop, rotate and flip; blur, Sobel, Canny, Otsu and adaptive threshold, morphology and connected components; drawing, augmentation, and the MNIST, CIFAR-10 and folder-per-class datasets. `Vision_Show` draws a tensor on the screen and `Vision_FromImage` reads one back.
  - `'$IMPORT:'dataframe'`: tables of named columns like pandas. Read and write CSV (quoted fields, missing values), filter and compute with expressions, sort, group by with aggregations, merge, concat, describe, value counts, fill or drop missing values, one-hot and label encoding, and conversion to and from tensors. Results match pandas on the same data.
  - `'$IMPORT:'onnx'`: runs models exported as ONNX from PyTorch, TensorFlow or scikit-learn: 156 operators of opsets 7 to 21 plus 8 of onnxruntime's `com.microsoft` ones, enough for MLPs, CNNs (incl. depthwise, grouped and 3-D convolutions), Transformer encoders, models with `If`/`Loop`/`Scan`, and int8/uint8 quantized models. Outputs match onnxruntime. Convolutions use the fast CPU and GPU paths, and on the GPU a whole model stays on the graphics card: YOLOv8n takes about 11 ms per 640x640 picture on a laptop RTX 4050 and about 40 ms on its CPU.
  - `'$IMPORT:'llm'`: language models like nanoGPT and Hugging Face transformers. Character and GPT-2 byte-level BPE tokenizers (the same token numbers as Python), GPT models from Transformer blocks with causal attention, training on a text, GPT-2 weights loaded from and saved to Hugging Face folders, and generation with temperature, top-k and top-p and a key/value cache.
  - Training on the GPU like PyTorch with CUDA: `Tensor_Device "gpu"` keeps tensors, models, gradients and optimizer state on the graphics card (NVIDIA, AMD or Intel through Vulkan, DirectX 12 or Metal; no CUDA install), with `Tensor_To`, `NN_To`, `Tensor_DeviceOf$`, `NN_DeviceOf$`, `Tensor_GPUMemory&&` and `Tensor_GPUEmptyCache`. Results match the CPU. Compiled GPU pipelines are cached on disk (`QBNEX_ML_GPU_CACHE`), and `QBNEX_ML_GPU_PROFILE=1` times every GPU kernel.
  - Recurrent layers like PyTorch's: `NN_RNN`, `NN_LSTM` and `NN_GRU` with several layers, both directions and dropout between layers, `NN_LastStep`, and the same names and layouts in safetensors files.
  - Object detection: `Vision_Letterbox`, `Vision_ScaleBoxes`, box format conversion, `Vision_IoU`, `Vision_NMS` and `Vision_BatchedNMS` (like torchvision), `Vision_DecodeYOLO` for YOLOv5, v8 and v11 outputs, `Vision_DrawBoxes` and `Vision_DrawText`, and the COCO class names. A YOLOv8n exported by ultralytics finds the same objects as ultralytics.
  - GPT-2 small loaded from Hugging Face's files gives the same scores and text as PyTorch; generation runs at about 66 tokens a second on a laptop CPU and 183 on its GPU, where the weights and the key/value cache stay on the graphics card.
  - Training runs at PyTorch's CPU speed or faster: a threaded packed matrix product (with a fused multiply-add kernel on x86-64 CPUs with AVX2), a fused layer norm, and optimizers that update every parameter in one pass on all cores. `Tensor_Device "auto"` only sends products that pay for the copy to the GPU.
  - Example programs in `examples/stdlib` (`ai_*.bas`), including GPU training, GPT-2 from Hugging Face and YOLO object detection.


## [2.1.2] - 2026-12-05

### Changed

- `qb update` asks `[Y/n]`: Enter alone installs the update (or runs the package manager's update command), and `n` or any other answer keeps the installed version. It used to ask `[y/N]`, so Enter alone did nothing. Closing the input (Ctrl+Z, Ctrl+D) still installs nothing, and without a terminal it still needs `--yes`.

### Fixed

- `qb update` on Windows installs the new version again. It found its install folder in the long `\\?\C:\...` form and handed that to the installer, which then failed to make the Start menu shortcuts ("The parameter is incorrect") and kept the old version. `qb update` now passes the folder in its usual `C:\...` form (`\\server\share\...` for a network folder).
- The installer takes an install folder in the `\\?\` form too (`--dir \\?\C:\...`, as `qb update` 2.1.0 and 2.1.1 pass it) and installs into the same folder in its usual form, so updating from 2.1.0 or 2.1.1 with `qb update` works. Linux and macOS were not affected.
- CI: the `qb lsp` URI test expects `/d:/` to stay a folder on Linux and macOS, as 2.1.1 reads it, and the conformance runner builds without an unused-variable warning on Windows.

## [2.1.1] - 2026-12-05

### Added

- Linux on ARM 64-bit (Raspberry Pi OS 64-bit, ARM servers): each release has `qbnex_v<version>_lnx-arm64.tar.gz` and `qbnex_v<version>_lnx-arm64-setup`, built and tested on an arm64 machine, and `qb update` installs them there. CI builds and tests Linux arm64 too.
- Docker image for each release: `docker run --rm -v "$(pwd)":/project ghcr.io/thirawat27/qbnex qb yourfile.bas -o yourfile`, for x86_64 and ARM 64-bit, tagged with the version, its minor and major line, and `latest`. It is made from the release's Linux downloads and checked to compile and run a program on each platform before it is pushed.
- `qb` with nothing to do shows a short welcome: what QBNex is, the four commands to start with (`qb hello.bas`, `qb run hello.bas`, `qb web game.bas`, `qb fmt -w hello.bas`) and where the rest is. It used to print the usage line only. It still exits with code 1.

### Changed

- Every screen of `qb` and of its tools (`qb fmt`, `qb web`, `qb update`, `qb lsp`, `qb dap`, `qbnex-setup`) uses the same colors, taken from the logo: headings in sky blue, versions and good news in green, and a command line shaded word by word, with `qb` in green, its commands and switches in periwinkle and the files and values they take in light blue. Errors are soft red, warnings yellow and notes gray everywhere, and the version is written `v<version>` on every screen. The tools color their output only on a terminal and not when `NO_COLOR` is set, as `qb` does.
- The AppImage's AppStream data lists four screenshots, led by one that shows a program, its build in a terminal and the window of the program it made.

### Fixed

- `ON ERROR GOTO 0` inside an error handler in a SUB or FUNCTION ends the handler as `RESUME` does, so the procedure's reference parameters are read back and a later handler sees their current values.
- A reference to an array element that the called procedure `ERASE`s is error 9 (Subscript out of range) instead of reading or writing a leftover element.
- `ENVIRON` keeps bytes that are not UTF-8 (`CHR$(233)`) as they are, so `ENVIRON$` reads back what was set.
- `_INFLATE$` without a size starts from a buffer near the likely size and doubles it, instead of clearing 10 MB for every call and inflating again in 10 MB steps; running out of memory is error 7.
- `CALL ABSOLUTE` reports the x86 opcodes `INC`, `DEC`, `CALL` and `JMP` of group `FF` as unsupported (error 86) instead of running them as `PUSH`.
- Console `COLOR` above 255 or below 0 is Illegal function call on Windows too, and `LOCATE` past row or column 32767 no longer wraps there.
- A file read that fails part way keeps the file position in step with what was read, so `LOC`, `EOF` and `SEEK` stay right after `ON ERROR RESUME NEXT` (Linux, macOS).
- `_SNDSETPOS` on a streamed sound of unknown length seeks instead of stopping the sound.
- `_HTTP` follows a relative redirect whose query holds a URL (`/login?next=https://...`), and drops the `Content-*` headers when a redirect turns the request into a GET without its body.
- The UTF-8 `MID` and `REGEX` start and count are no longer cut down on 32-bit targets (the web runtime).
- `qb lsp` does not read an `$INCLUDE` file over 16 MB, keeps `/a:/x` a path on Linux and macOS, and refuses a malformed `%` escape in a URI.
- On Windows the installer refuses an install folder whose name holds `;`, which the PATH would split in two.
- A program whose launcher could not use the cache folder no longer leaves a copy of the runner in the temporary folder on every run (Linux, macOS).
- A damaged program file is reported as damaged instead of crashing the launcher when its runner length is wrong.
- `licenses/THIRD_PARTY.TXT` lists the crates of `qb update` and `qb web` too, at the versions in `Cargo.lock`.
- CI: the CLI smoke test expects the new `Run qb --help for usage.` line; a release fails when `CHANGELOG.md` has no section for its tag instead of publishing another version's notes; `selfhost_fixpoint.sh` removes its intermediate compilers when it fails.

### Security

- `qb web -s -r` of a single HTML file serves that page only, not the rest of the source folder, and the server answers only requests addressed to `localhost`, `127.0.0.1` or `[::1]` (a web page cannot reach it through DNS rebinding).
- `qb update` creates its log as a new file of the user's own, so a link planted under its name in the shared temporary folder is never followed; its download folder is private from the moment it exists, and a redirect to plain HTTP is refused.

## [2.1.0] - 2026-12-05

### Added

- Install on Windows with Scoop: `scoop bucket add thirawat27 https://github.com/thirawat27/scoop-bucket`, then `scoop install thirawat27/qbnex`. The bucket follows each new release on its own, so `scoop update qbnex` is all it takes. It reads the `qbnex_v<version>_win-x64.zip` asset and `SHA256SUMS.txt`, so that asset name must not change.
- Install on macOS (Apple Silicon) and Linux (x86_64) with Homebrew: `brew install thirawat27/tap/qbnex`, updated with `brew upgrade qbnex`. The tap follows each new release on its own; it reads the `qbnex_v<version>_osx.tar.gz` and `qbnex_v<version>_lnx.tar.gz` assets, so those names must not change either.
- An AppImage for Linux (x86_64): `QBNex-<version>-x86_64.AppImage` on every release, built on the oldest supported Ubuntu LTS so it runs on older systems too. The image is read-only and QBNex writes its build files next to itself, so the first start of each version copies QBNex to `~/.cache/qbnex/appimage-<version>` and runs it from there (the copy of an older version is removed).
- `qb update` updates a copy the way it was installed: Homebrew's with `brew upgrade qbnex`, Scoop's with `scoop update qbnex` (in a window of its own once `qb` has exited, since Scoop refuses while QBNex runs), and an AppImage by downloading the new AppImage, checking it against `SHA256SUMS.txt` and putting it in place of the old file. It asks first unless given `--yes`.
- `$EXEICON` and `$VERSIONINFO` now take effect: a Windows executable gets the icon and the version details shown by Explorer and its Properties. `$EXEICON` rejects a file that is not an `.ico`, and each `$VERSIONINFO` number must fit in 16 bits. Linux and macOS executables have no place for either, so there the metacommands are accepted and change nothing. The window and taskbar icon of a running program is still the runner's.
- `examples/stdlib`: eleven console programs that use the standard library the way real programs do (word counts, a JSON inventory, a log scanner, a CSV report, a zip backup with checksums, a calendar, a settings loader, a weather client and a tour of every module).
- `_SCREENIMAGE`, `_SCREENCLICK` and `_SCREENPRINT` work on Linux under X11 (or XWayland), and `_SCREENIMAGE` works on macOS (it needs the Screen Recording permission). libX11 and libXtst are loaded when first used, so a program still starts without them; with no X server the old behaviour stays: a blank image and no input.

### Changed

- Numeric loops run much faster under the JIT. On the benchmarks in `crates/engine/exec/benches`, against 2.0.1:
  - a loop over the fields of a TYPE array (`p(i).x = p(i).x + p(i).vx`) went from about 480 ms to 35 ms;
  - the same over a 2-D TYPE array, from about 500 ms to 32 ms;
  - a 2-D `LONG` array, from about 245 ms to 65 ms.
- How the JIT got there:
  - It works out an element's address once per statement instead of at every use.
  - It keeps a statement's temporaries in registers instead of writing them to memory.
  - It tests the end of an INTEGER or LONG `FOR` loop in three instructions.
  - It turns `\` and `MOD` by a constant into a multiplication.
- `STR$` of an integer is about six times faster.
- Code that uses `_FLOAT` is now JIT-compiled: the `_FLOAT` arithmetic, compares and conversions call the software routines directly, and the rest of the loop runs as machine code.
- The compiler compiles itself in about 6.5 s instead of 8-9 s and needs half the memory (115 MB to 54 MB). The `$JIT:OFF` metacommand turns the JIT off for a program that runs once and briefly, as the compiler does.
- A running program shows under its own name in the Task Manager and in `ps` (`game.exe`, not `qb-exec-<id>`).
- A program waiting in an `INKEY$` or `_KEYHIT` loop no longer keeps a whole CPU core busy.
- On Windows, building a program that is still running no longer fails with "the file is in use": the running copy is renamed to `<name>.exe.old` and removed by the next build.

### Fixed

- `qb web -r` stopped serving as soon as nothing read its output any more (`qb web -r | head`, or a tool that closed the pipe once it had the address): the next line it printed failed and took the server down.
- On Linux, `DECLARE LIBRARY "z"` (or any library declared without a version) failed with error 453 on a system without the library's -dev package, which is what installs the unversioned `libz.so`. When that name is missing, the runner now loads the newest installed `libz.so.<N>`, looking in `LD_LIBRARY_PATH` and the standard and multiarch library folders.
- A program that imported a standard library module could not have its own SUB, FUNCTION or CONST named like a parameter or local variable inside the library: `FUNCTION count`, `SUB p` or `CONST q` stopped the build with "'count' is already defined" in a library file. The compiler now renames the parameters and locals of library procedures to `QBNexLib_<name>` as it reads them, so any name the library uses internally is free for your program. The `QBNexLib_` prefix is reserved: a program name that starts with it is an error. When a program name is also a public name of an imported module (`TYPE List`), the "Name already in use" error now names that module.
- The documentation tests read a program's output in the console code page instead of UTF-8, so the non-ASCII output of an example (the `utf8` module page) failed when the tests ran without a console.

## [2.0.1] - 2026-12-03

### Added

- `examples/showcase/dreamcore.bas`: DREAMCORE, a 15-minute walk through 50 dream scenes raymarched on the GPU by a WGSL `_SHADER`, with music, place sounds and a spoken voice. `dreamcore_v1.bas` keeps the first version.

### Fixed

- `-q` hid the warning count along with the build output, though `qb --help` says warnings are still shown; it now prints the count. `-wq` now ends with the "shown above" line.
- `-Werror` stopped at the first warning, so the others were never shown; it now lists every warning before it halts.
- The progress bar was drawn again after every warning and split the list; it is now cleared once warnings start.
- The QB64 switches `-c`, `-x`, `-p` and `-z` were accepted without a word; they now print a note (not under `-q`).
- `qb fmt --write` rewrote files and printed nothing; it now names each file as formatted or unchanged.
- `qb fmt` missed a `qb-fmt` built under `CARGO_TARGET_DIR` and ran an older installed one instead; it now looks there too.

### Security

- `curve25519-dalek` (used through `rustls-rustcrypto` for TLS) is updated to 5.1.0 for RUSTSEC-2026-0620, a scalar multiplication bug in its AVX-512 back end.
- Rust dependencies are updated to their latest compatible versions; this replaces `pin-project-lite` 0.2.18 and `sha2` 0.11.2, which were yanked.

## [2.0.0] - 2026-11-27

In QBNex 2.0, programs are compiled to QIR and run by a Rust runtime. Old
QBasic/QB64 programs compile and behave as before, except for the fixes listed
in `docs/manual/en/differences.md`. This entry collects every change made after
1.0.4.

The standard library has a new, short API in the style of Python and JavaScript, and
the compiler calls procedures with method syntax on TYPE values (`names.Add "x"`).
Programs that used the old module names or procedures must be changed (see Standard
library under Changed, and Removed).

Pre-releases from this section: `2.0.0-preview` (2026-11-13), `2.0.0-preview.2`
(2026-11-14), which adds the fixes of two audits of the compiler, runtime, tools and
installer, and CI checks of the GPU paths, a real window and the installer on Linux,
macOS and Windows, and `2.0.0-preview.3` (2026-11-15). A third audit added the fixes
marked so below and removed code nothing used (about 1,900 lines of the compiler and the
Rust crates); `2.0.0-preview.3` adds the items marked "In 2.0.0-preview.3".
`2.0.0-preview.4` (2026-11-16) adds the items marked "In 2.0.0-preview.4": GPU 3D in
the standard builds, faster 3D drawing and `qb --help` options that do what they say.
`2.0.0-preview.5` (2026-11-18) adds the items marked "In 2.0.0-preview.5": programs about a quarter of
their former size. `2.0.0` (2026-11-27) adds the items marked "Since 2.0.0-preview.5".

### Changed

#### Compiler and runtime

- The compiler emits QIR (the QBNex intermediate representation) instead of source code for an external compiler. A compiled program is the Rust runner `qb-exec` with the program's QIR appended: QIR is lowered to bytecode, run on a register VM, and hot loops are compiled to native code with Cranelift.
- The whole runtime (screen, graphics, fonts, images, sound, files, network, `_MEM`, `_FLOAT`, `DECLARE LIBRARY` calls) is Rust (`crates/runtime/core`, `qb-audio`, `qb-float80`, `qb-ffi`, `qb-gpu`); no OpenGL, FreeGLUT, FreeType, miniaudio or zlib is linked. Behaviour was checked against the old runtime with conformance and differential tests.
- Messages that named the old back end's compiler or its types now describe the QIR build: the array return type error is now "Unsupported array element type". `$EXEICON`, `$VERSIONINFO` and `$CHECKING:OFF` are accepted and have no effect (see the limitations page).
- Native executables (preview): with the native kit next to the runner, the compiler links ordinary executables through `rust-lld` and the `qb-native` library.
- `-z`, `-p` and `--ir` are accepted for old scripts and change nothing. `--emit-ir` (or an `-o` name ending in `.qir`) writes the program's QIR text, for `qb-web`.
- `-s` shows and sets `ignorewarnings` and `debuginfo` (kept for old scripts, no effect). Settings live in `target/qb-config.ini`.
- Without `-o`, the executable (or `--emit-ir`'s `.qir`) is always written next to the source file, never into the QBNex folder. `--exe-with-source` and the `exewithsource` setting (`SaveExeWithSource` in `qb-config.ini`) are removed.
- `qb run <file>` (or `--run`) runs the program after a successful build, from the current folder, and `qb` exits with the program's exit code; arguments after `--` go to the program's `COMMAND$`.
- Friendlier command line: one-letter switches run together (`-wq`), long spellings (`--output`, `--quiet`, `--warnings`, `--no-color`, `--explicit`, `--werror`), "Did you mean" for a mistyped switch or source file name (or the list of `.bas` files in that folder), a hint to use `qb run <file> -- <args>` when a second file name is given, and a "Run it" line after the build.
- The build screen shows an Options line with every switch (and the `ignorewarnings` setting) that changes the build, so a switch whose effect is not visible in a clean build (`-e`, `-w`, `-Werror`, `-d`, `-k`) still shows that it was taken.
- `qb fmt`, `qb lsp` and `qb dap` work when `qb` is `qb.exe` on the PATH (before, `qb.exe` came first and took the subcommand for a source file name); `qb-lsp` and `qb-dap` answer `--help` and `--version`.
- Windows: `OPEN`, `SHELL _HIDE` / `_DONTWAIT`, `FILES` and `_DIR$` use the Unicode ("W") system calls with UTF-8 names, as `_FILEEXISTS` and `KILL` already did; a file with a Thai name, or in a Thai folder, was not found (the compiler said "internal error 76" for such a source file), `FILES` in a Thai folder was "Illegal function call", and `_DIR$` gave `?` for each Thai letter of a user name. Names in other bytes still go through the code page.
- `-o` followed by a switch (`-o -q`) is an error instead of a file called `-q.exe`; `-o prog.bas` is refused on Windows too (it wrote `prog.bas.exe`); a folder given as the source file is named as one, with its `.bas` files; "Did you mean" for a file name with four letters or fewer allows one changed letter; `qb-lsp` says that its input ended instead of "disconnected channel".
- `-r` is no longer an undocumented `-Werror`; `-s:ignorewarnings=true` now also keeps `-Werror` from failing the build, as its help says.

#### Console and build screen

- The compiler's build screen: a shaded logo shading from periwinkle through sky blue and mint to light green, icons, the source file, a progress bar redrawn in place with a carriage return, the line count and the build time. Help, version, info, examples, warnings and diagnostics use the same colors. It no longer runs together on one line or writes over the shell prompt. `-m` or the `NO_COLOR` environment variable keeps plain ASCII output and turns the diagnostics' colors off too.
- Console programs on Linux and macOS: `COLOR` shows the QBasic colors (1 is blue, 4 is red; before, the terminal's ANSI order swapped them), and `CSRLIN`/`POS` read the terminal's cursor. LOCATE, COLOR and CLS go through the `crossterm` library. On a Windows console, `COLOR` 16 to 255 now shows the 256-color palette (as a VT sequence) instead of a wrong 16-color attribute. On every system, text PRINTed before `LOCATE`, `COLOR`, `CLS`, `CSRLIN` or `POS` now reaches the console first.

#### Performance

- The compiler is about 25-30% faster with the same QIR output: a 10,000-line program compiles in 14.7 s instead of 20.2 s, a 5,000-line one in 7.3 s instead of 10.5 s, a 10,500-line program with 300 SUBs in 24.0 s instead of 32.3 s, and the compiler itself in 41 s instead of 51 s. An assignment's right side is fixed once instead of twice; the element, operator and symbol lookups take shorter paths (scalar caches, a hash that spreads names over the whole table, an index for the used-variable list); `qb-exec` runs the pure string builtins (UCASE$, LTRIM$, STR$, VAL, MKL$, ...) without the runtime's name dispatch. `QB_PROFILE` also reports inclusive time and exact call counts per function and per caller.
- Compiling large programs is about 10 times faster (10,000 lines: 20 s instead of 250 s): reading part of a long STRING variable (`LEN`, `ASC`, `MID$`, `LEFT$`, `RIGHT$`, `INSTR`, comparisons) no longer copies the whole string first.
- The JIT and `qb-exec build` compile a big program much faster: native code writes frame slots through to memory instead of writing every slot back at each exit (that made Cranelift time grow with slots x exits), already-complete blocks are sealed at once, and the functions are compiled to machine code on all CPU threads while the IR of the next ones is built. A 10,500-line program (305 functions) now compiles in 0.3 s instead of 13.8 s (1.5 s on one thread); its run time and a hot-loop benchmark are unchanged. `QB_JIT_THREADS` sets the number of compiler threads, `QB_JIT_STATS=1` also prints compile times.
- A large program no longer stalls at its first hot loop while the JIT compiles it: big modules are compiled on a background thread while the program keeps running (a 10,500-line program: 1.7 s instead of 16 s). The JIT also declares only the functions each function calls.

#### Build, repository and CI

- `scripts/setup_win.cmd`, `scripts/setup_lnx.sh` and `scripts/setup_osx.command` build `qb-exec` with cargo, pack the bootstrap compiler `bootstrap/qbnex.qir` into `qb-stage0`, and let it compile `compiler/qbnex.bas` into `qb`. `internal/` is gone. `scripts/selfhost_fixpoint.*` checks that the compiler rebuilds itself to the same QIR.
- Reorganized the repository: compiler sources moved from `source/` to `compiler/`; the runtime is a Cargo workspace in `crates/` (`compiler/`, `engine/`, `runtime/`, `tools/`, `web/`); tests live under `tests/` (`smoke/`, `fixtures/`, `conformance/`, `docs/`); setup scripts moved to `scripts/`, Docker files to `docker/`, the VS Code extension to `packaging/vscode/`.
- Rust 1.100.0 is the required toolchain (`rust-toolchain.toml`, `rust-version`). All crates share the workspace version (2.0.0).
- CI is one workflow (`ci.yml`: audit, build, clippy, tests, smoke, conformance, self-host fixpoint, native executables on Linux, macOS and Windows x64) plus `release.yml`, and `docs.yml` compiles the BASIC examples of the README and the manual; they run with read-only repository permissions.
- `release.yml` signs `qb-fmt`, `qb-lsp` and `qb-dap` when signing secrets are set (Windows: `signtool` with a `.pfx`; macOS: `codesign` and `notarytool`) and skips with a notice otherwise; the secrets are listed in CONTRIBUTING.md. The macOS and Linux CI build no longer fails on the conformance harness, the smoke tests keep the system `TMPDIR` (macOS sets it), and each smoke script runs under the shell its first line names.
- Release bundles include `qb-fmt`, `qb-lsp` and `qb-dap`, next to the one-file installers.
- The Windows installer has the QBNex icon and version information (description, file and product version, product name, copyright, language), written as a resource file by its build script and linked without a resource compiler.
- CI also runs the GPU tests on a software adapter (Mesa lavapipe on Linux, WARP on Windows), a compiled program in a real X11 window under Xvfb (`tests/smoke/window_smoke.sh`: the drawing on screen, a key press), and the one-file installer on Linux, macOS and Windows (install over a folder with the user's files, compile and run a program with it, install again, uninstall: `.github/scripts/installer_check.*`).
- Developer documents are `docs/dev` (QIR format, legacy defects and deviations, FFI, 3D API).

#### License

- QBNex is now licensed under the GNU General Public License, version 3 or later, with the QBNex Compiled Program Exception (`LICENSE-EXCEPTION.txt`): programs compiled with QBNex may be licensed under any terms. The parts that come from QB64 keep their MIT license (`licenses/QB64.txt`). Releases made before this change remain available under the MIT license. Added `NOTICE.txt`, `TRADEMARKS.md` (use of the name and logo) and `CLA.md` (contributor agreement).

#### Standard library

- One flat module per file in `compiler/stdlib/`: `core`, `collections`, `strings`, `json`, `url`, `path`, `csv`, `math`, `sys`, `result`, the Rust-backed `regex`, `hash`, `zip`, `http`, `utf8` and `datetime` (with their shared `ext`), and `oop.class` / `oop.interface` for CLASS. They are imported as `'$IMPORT:'collections'`, `'$IMPORT:'sys'`, ...; `'$IMPORT:'qbnex'` imports all of them (`compiler/stdlib/qbnex.bas`). The old dotted names (`collections.list`, `sys.env`, `io.path`, `ext.regex`, ...) are gone.
- Collections: `List`, `Dict` and `Set` of strings are ready to use without an Init call, and a copy is the same collection. `List` has `Add`, `Insert`, `Get$` and `Set` with negative indexes counting from the end, `Pop$`, `RemoveAt`, `Remove`, `IndexOf`, `Has`, `Join$` (default `", "`), `Split`, `Sort`, `Reverse`, `Clear` and `Free`; `Dict` has `Get$(key$[, fallback$])`, `Set`, `Has`, `Remove`, `Count`, `Key$`, `Value$`; `Set` has `Add`, `Has`, `Remove`, `Count`, `Join$`.
- New names: `Text_*` is `Str_*` (`Str_Has&`, `Str_Replace$`, `Str_Trim$`, ...); `Env_*` and `Args_*` are `Sys_*` (`Sys_Platform$` returns `"windows"`, `"linux"` or `"macos"`, `Sys_Env$`, `Sys_Arg$`); `Path_FileName$`/`DirName$`/`Extension$`/`Separator$` are `Path_Base$`/`Dir$`/`Ext$`/`Sep$` (plus `Path_Stem$`, `Path_Exists&`); `Math_Deg2Rad#`/`Rad2Deg#` are `Math_Radians#`/`Degrees#`; CSV rows are a `List` (`Csv_Row$`, `Csv_Parse`).
- JSON: `Json_Parse`, then path reads such as `Json_Str$(root, "users[0].name")`, `Json_Num#`, `Json_Bool%`, `Json_Type$`, `Json_Has%`, `Json_Count`, `Json_Key$`; building with `Json_Object`, `Json_Array`, `Json_SetStr`/`SetNum`/`SetBool`/`SetNull`/`Set`, `Json_PushStr`/`PushNum`/`PushBool`/`Push`, `Json_Remove`; `Json_Stringify$(v[, indent])` replaces `JSON_Stringify$` and `JSON_StringifyPretty$`.
- URL: `DIM u AS Url: u.Parse text$` replaces `UrlParse` with `UrlParts`; `u.Query$`, `u.SetQuery`, `u.Format$`, `Url_Encode$`, `Url_Decode$`, `Url_Resolve$`, `Url_ToPath$`, `Url_FromPath$`.
- `Result` is a TYPE with the fields `Failed`, `Value`, `Message` and `Code`, set by `r.Ok`, `r.Fail message$[, code&]` and `r.Context where$`.
- Native modules: `Regex_Test&` replaces `Regex_IsMatch&`; `Regex_Find$` returns the match (with `Regex_Group$`, `Regex_Pos&`) instead of `Regex_Find&` + `Regex_Match$`; `Regex_Split` and `Regex_FindAll` fill a `List`; `Http_Get$`, `Http_Post$` and `Http_Request$` return the body, with `Http_Status&` and `Http_Header$`; `Zip_List` fills a `List`; the `DT_*` functions are `Date_*` (`Date_Now#`, `Date_Make#`, `Date_Iso$`, `Date_Format$`, `Date_Parse#`, ...) and take an optional last argument for local time.
- One `LastError$` (module `core`) holds the message of the last failed library call for every module, `""` after a call that worked; it replaces `Ext_LastError$`, `JSON_LastError$` and `UrlLastError$`.
- `LIST` is no longer a reserved word, so a TYPE or a variable can be named `List`.
- The manual, the README, the VS Code snippets and the language server's completion write library calls without the type suffix of the FUNCTION (`names.Get(0)`, `Json_Str(root, "user.name")`, `LastError`); writing the suffix still works.
- A compile error on a line that method syntax rewrote shows the line as written (for `x = l.Get(0)` it showed `x = LIST_Get(l, 0)`).

#### In 2.0.0-preview.3

- `DECLARE LIBRARY "name"` and `DECLARE DYNAMIC LIBRARY "name"` without a path no longer load a file of that name from the current directory. The library is looked for in the program's folder (for `qb-exec prog.qir`, the folder of `prog.qir`; under the debugger, the folder of the `.bas` file), then in the system folders. A library that sits only in the folder the program is started from must now be named `"./name"` (the source folder) or with a path, or be put next to the program. `"./name"` means the source folder also when the source was given without a folder (`qb prog.bas`).
- Console `INPUT` asks again with "Redo from start", as QBasic does, when the answer has too few or too many items, or a numeric item is not a number or is too large for its variable. At the end of redirected input the last answer is taken as it is. Numeric `INPUT` in a window ignores keys that cannot be part of a number. In a terminal `INPUT` works line by line (stdin used to be read to its end first) and `PRINT` output shows at once; into a redirected stdout `PRINT` is no longer flushed after every item, but before input, `SLEEP`, `SHELL`/`RUN`/`CHAIN`, error messages and at the end.
- BYREF parameters are real references: a SHARED variable changed under its own name inside the procedure is changed for the parameter too, and the reverse; a whole array passed as `a()` stays usable under its SHARED name during the call; `RESUME label`, `RETURN label` and failed calls no longer lose what procedures did to their BYREF strings and arrays; `ON ERROR` and event handlers see the arguments' current values.
- `LOCK`/`UNLOCK` work on Linux and macOS (fcntl record locks; error 70 on a conflict; `UNLOCK` must name a locked range); `OPEN … LOCK READ/WRITE` is enforced on Linux.
- Sound: `_SNDLIMIT` limits how long a sound plays from its `_SNDPLAY`/`_SNDLOOP` (it counted from when the audio engine started, so a sound played later stopped at once); `_SNDCLOSE` of a looping sound lets it finish its current pass and frees it (it looped for ever); `_SNDOPEN(f$, "STREAM")` and `_SNDPLAYFILE` decode the file while it plays; a sound decoded into memory is limited to 4 hours and 4 GiB of samples (a longer file fails to open: use "STREAM"); `SOUND` and `PLAY` render without holding up other sounds, and a long `SOUND` is generated as it plays.
- Window settings made while the window is hidden (`$SCREENHIDE` with `_FULLSCREEN`, `_RESIZE ON`, `_SCREENMOVE`, `_MOUSESHOW` cursor, `_ICON`, size) take effect when it is shown. Windows: `_SCREENCLICK x, y, button` sends one press and release of that button (it pressed the left button too and left it down).
- Compiler: `$IF`/`$END IF` no longer close the BASIC block that is open, so a block may open in a `$IF` branch and close after `$END IF`, or the reverse; `$IF THEN` / `$ELSEIF THEN` with no condition, `END SUB`/`EXIT SUB` inside a FUNCTION (and the reverse) and a typed `CONST` whose value does not fit its type are compile errors; a leading unary plus is accepted (`x = +5`); `$INCLUDE` names are matched ignoring letter case on Linux and macOS when the exact name does not exist; `$IMPORT` lines inside `$INCLUDE` files are hoisted like those of the main file; the compiler no longer rewrites `target/qb-config.ini` on every start.
- stdlib: `'qbnex'` imports its modules instead of holding a copy of them, and combines with any of them in any order; collections have no fixed limit on lists or items (it was 256 lists) and item access is constant time; a failed JSON parse keeps nothing; URL fields are variable-length and an invalid port is reported as an error.
- Speed: `INPUT #`, `LINE INPUT #` and `INPUT$` of files read ahead (`LINE INPUT` of a 5 MB file: 1.45 s to 0.05 s); built-in calls are resolved once at load (PRINT loops about 30% faster) and one-argument math functions (`SQR`, `SIN`, `INT`, `ABS`, ...) skip the name dispatch (a `SQR` loop runs about 3 times faster); fewer allocations per array-element access, string-element access and `READ`; faster native start-up; `_PRINTWIDTH` and PRINT with proportional `_LOADFONT` fonts use a glyph cache; `VAL` of extremely long digit strings is fast and still correctly rounded.

#### In 2.0.0-preview.4

- The setup scripts build `qb-exec` with the `gpu` feature, so the release bundles and every packaged program draw `_DRAW3D`, `_LOADMODEL`, `_MESH*` and `_SHADER` with wgpu (Vulkan, DX12, Metal) and show the window through the GPU; `QBNEX_GPU=0` builds without it. With only a software adapter the window keeps the software presenter; with no adapter or `QB_GPU=off` 3D draws nothing and `_GPU3D` returns 0; a GPU error is printed once and turns 3D off instead of ending the program.
- 3D `_MAPTRIANGLE` is queued and drawn on the GPU in batches, with a depth buffer kept on the GPU per image; the software renderer still draws without a hardware adapter, after a GPU error and for images handed out by `_MEMIMAGE`. The native kit builds `qb-native` with GPU 3D too.
- 3D speed: the `_DRAW3D` layer keeps its target and readback buffers between frames (about 330 to 1000 fps at 800x600); `_MAPTRIANGLE` skips the builtin name lookup and reuses its GPU buffers; the 3D layer and batched `_MAPTRIANGLE` share one GPU device (half the GPU memory); the software triangle rasterizer finds each row's span from the edges and works in runs of 16 pixels, with bit-identical pixels and depth (a large textured mesh: 1289 to 619 ms per frame).
- `qb --help`: `-s:<name>=value` saves the setting without printing the help, `-d` shows the source lines around a diagnostic, `-k` hides detail notes also with `-Werror`, `-w` prints warnings on their own lines and ends with a warning count, `-i`, `-g` and `-s` show more, and `-m` works anywhere on the line. `-c`, `-x`, `-p`, `-z` and `--ir` change nothing and are no longer listed, but are still accepted.
- `DECLARE LIBRARY` and `DECLARE DYNAMIC LIBRARY` are checked at compile time with the same search order the runner uses to load the library.
- `qb-fmt` and the language server read `a$"..."` as a name followed by a plain string, as the compiler does; they took the `$` of the name for the start of an interpolated string, and formatting could change the program.
- `examples/showcase`: eight runnable programs shown in the README (among them `life.bas`, Conway's Game of Life), `shapes3d.bas` (six 3D shapes drawn with `_DRAW3D` or `_MAPTRIANGLE` 3D), `physics3d.bas` (five animated physics scenes on the GPU with `_SHADER` highlights and soft shadows), and `raytrace_gpu.bas` (six animated scenes ray traced live by a WGSL `_SHADER`: reflections, glass, soft shadows, coloured lamps).

#### In 2.0.0-preview.5

- Smaller programs: a compiled program is the launcher `qb-stub` with the runner packed behind it (brotli with a branch filter, a third of its size) and the QIR text as a zlib stream (a fifth of its size). The launcher unpacks the runner once per runner build into the user's cache folder and starts it there. On Windows x64 a hello world is 4.2 MB instead of 18.4 MB, a window or 3D program 5.7 MB, the compiler `qb.exe` 5.4 MB instead of 24.2 MB. Run time is unchanged; a start takes about 15 ms more on Windows, where the runner is a child process of the launcher (it passes on the exit code, leaves Ctrl+C to the program and ends the runner when it is killed). `COMMAND$(0)`, `DECLARE DYNAMIC LIBRARY` and the "own console" check go by the program file, not the cached runner.
- Console-only programs that use no 3D get the runner built without the GPU feature (`qb-exec-lite.pack`, 4.2 MB packed instead of 5.7 MB); window programs keep the GPU runner, which presents the window through the GPU.
- The release binaries keep no symbol table, and the runner builds only the host's Cranelift back end. Fat LTO was measured (3% smaller, twice the build time and memory) and left off.
- `qb-payload` holds the layout of a compiled program in one place for the runner, the launcher and `qb-dap`, which now also reads compressed programs. Setup builds `qb-stub` and packs the runners with `qb-pack`; `QBNEX_PACK=0` writes a copy of the runner as before.

#### Since 2.0.0-preview.5

- The compiler is about twice as fast with the same QIR output: it compiles itself in 11.4 s instead of 21.7 s (Linux x64), a 941-line program in 0.65 s instead of 1.04 s. The compiler keeps the positions of a line's elements (tokens) instead of scanning the line again for each one, cuts a statement out of its line at once, and walks a symbol's hash chain without a call per candidate. `qb-exec`, which runs the compiler and every program: the memory-backed variables of a SUB/FUNCTION call are one allocation instead of one per variable, string registers and memory strings keep their buffers between calls, a TYPE assignment is one copy instead of one per field, a SHARED string read by LEN/INSTR/MID$/a comparison or appended to (`g$ = g$ + x$`) is no longer copied first, `INSTR(p, text$, CHR$(13))` no longer copies all of `text$`, and UCASE$ / the TRIMs write into the result's own buffer. Programs and the JIT run as before; the self-host fixpoint and the conformance suite are unchanged.
- Programs start about 20% sooner: loading the QIR no longer rescans a whole function at every label, and the names are hashed with FxHash. The compiler reaches its first line in 140 ms instead of 173 ms, most of the time of compiling a small program (the examples, tests and conformance sources, 304 files: 67 s instead of 94 s).
- Dates and times (`TIME$`, `DATE$`, `TIMER`'s local midnight, the `datetime` module) use the `jiff` crate instead of `chrono`, which is no longer maintained (RUSTSEC-2026-0543). The documented format codes give the same text. Differences: years outside -9999..9999 are invalid (NaN), `Date_Make` rejects 1000 ms or more (a leap second), and `%Q` formats the time zone name instead of being an error. On Windows, where the system has no tz database files, the runner carries jiff's copy (the runner is 0.45 MB larger, a compiled program about 0.1 MB).

### Added

#### Language

- Language extensions: `ENUM`, `FOR EACH`, `TRY`/`CATCH`/`FINALLY`, `OPTIONAL` parameters, `$"..{expr}.."` interpolation, `_IIF`, `_TOSTR$`, `_ANDALSO`/`_ORELSE`, `_CONTINUE`, `$ASSERTS`/`_ASSERT` (see `docs/manual/en/language.md`).
- `DEF FN` functions, single-line (`DEF FnName(params) = expression`) and multi-line (`DEF FnName ... END DEF`, with `EXIT DEF` and STATIC variables).
- `RANDOMIZE` without a seed asks for one, as in QBasic.
- `VARPTR$` of a STRING variable, for `DRAW "X"` and `PLAY "X"`.
- `_ECHO` writes a line to the console.
- `ON KEY(n) SubName` and `ON TIMER(x) SubName`, also inside a SUB or FUNCTION.
- `ON STRIG(n) GOSUB` (and `ON STRIG(n) SubName`) with `STRIG(n) ON/OFF/STOP`: the handler runs when the joystick button is pressed.
- `ON PLAY(n) GOSUB` and `PLAY ON/OFF/STOP`: the handler runs when the background music queue drops below n notes.
- `CHAIN` passes the COMMON variables (numbers, STRINGs, fixed-length strings, TYPEs) and COMMON arrays to the next program by position: numeric, fixed-length string and TYPE arrays with their bounds and values, STRING arrays element by element. A dynamic array arrives with the passed bounds; a static array of the same size gets the values.
- `LPRINT`, `LPRINT USING`, `LPOS` and `WIDTH LPRINT`: pages of 60 lines go to the default printer (Windows), to `lp` (Linux, macOS) or, with `QBNEX_LPRINT=<file>`, to a text file. `_PRINTIMAGE` prints an image the same way.
- `CALL INTERRUPTX` and the `INTERRUPT[X] n, in, out` form; `_MEMFILL` of a variable without `AS type`; `_MEMGET` into a variable-length STRING; `_MEM` of a fixed-length STRING array.
- `_MEM(a$)` of a variable-length STRING (an extension; QB64 rejects it): a block over the string's current characters, one byte per element, valid until the string is assigned again. `_MEM` of a variable-length STRING array stays an error with a clearer message.
- `_MEMFILL` of a value that is not a variable, without `AS type`, uses the value's own type (its suffix, or the type of the expression).
- `TIME$ = "hh:mm:ss"` and `DATE$ = "mm-dd-yyyy"` (also `hh`, `hh:mm`, `mm/dd/yy`) set a clock of the program: TIME$, DATE$ and TIMER count on from the set time; the system clock is not changed. A badly formed value raises illegal function call, as in QBasic.
- Method syntax on TYPE values: for a variable, parameter, array element or field of a TYPE `T` that has no field of that name, `x.Name(args)` calls `T_Name(x, args)`, the statement `x.Add "a"` calls `T_Add x, "a"`, and the expression `x.Count` calls `T_Count(x)`. CLASS methods come first. It works for user TYPEs as well as for the library's `List`, `Dict`, `Set`, `Url` and `Result`.

#### Graphics, window and sound

- 3D API (preview): `_LOADMODEL`, `_MESH*`, `_DRAW3D`, `_CAMERA`, `_LIGHT`, `_AMBIENT`, `_CLEAR3D`, `_GPU3D` and user WGSL shaders (`_SHADER`, `_SHADERPARAM`, `_MESHSHADER`), drawn with wgpu by a runtime built with the `gpu` feature; without a GPU the statements run and draw nothing. `_MAPTRIANGLE` 3D is drawn on the GPU in batches when a hardware adapter is present, else by the software renderer.
- `SUB _GL` and the `_gl*` functions run on a real OpenGL context (WGL, EGL/GLX, CGL; an offscreen one when headless); `QB_GL=off` turns it off.
- The QB64 keywords the QIR back end did not compile yet now compile and run: `_RESIZE`/`$RESIZE`, `_WINDOWHASFOCUS`, `_WINDOWHANDLE`, file drop, `_FPS`, `_ICON`, `_PRINTSTRING`, `_MEMIMAGE`, `_SCREENIMAGE`, `_SCREENCLICK`, `_SCREENPRINT`, `_MOUSEMOVE`, mouse pipes, `_DEVICES` and the device functions with `STICK` and `STRIG`, `_MAPUNICODE`, `LOCK`/`UNLOCK`, console input, cursor and font, `SHELL` with `_HIDE` and `_DONTWAIT`. QuickBASIC statements old programs still contain (`FRE`, `SETMEM`, `FILEATTR`, `IOCTL`, `PEN`, ...) compile and answer as a machine with plenty of memory and no light pen (see the limitations page).
- Variable-length `STRING` fields in `TYPE`.
- ALT+ENTER switches a window between windowed, stretched and square-pixel full screen; `_ALLOWFULLSCREEN` limits the modes or, with `_OFF`, leaves the keys to the program.
- A silent audio device: without an output device (or with `QB_AUDIO_DEVICE=null`) sound is mixed in real time and discarded, so `PLAY(n)`, `ON PLAY(n) GOSUB` and sound timing work as with speakers. `QB_AUDIO_DEVICE=none` still starts no audio at all.

#### Standard library, tools and installer

- Standard library modules backed by Rust: `regex`, `hash` (with Base64 and hex), `zip`, `http` (HTTPS through rustls), `utf8` and `datetime`, with their shared plumbing in `ext`.
- Tools: formatter `qb-fmt`, language server `qb-lsp`, debugger `qb-dap` (run as `qbnex fmt|lsp|dap`), a VS Code extension (`packaging/vscode`), and a WebAssembly build of the runner (`crates/web`).
- One-file installer `qbnex-setup` (crate `crates/tools/setup`): releases publish `qbnex_<tag>_<os>-setup(.exe)`, which installs per user without administrator rights (Windows: `%LOCALAPPDATA%\Programs\QBNex`, user PATH, Start menu, Apps & features entry; Linux/macOS: `~/.local/share/qbnex` with links in `~/.local/bin` and a "QBNex Terminal" menu entry) and uninstalls with `--uninstall`. A setup window leads through the license, the folder and the optional tasks (desktop shortcut, "Compile with QBNex" for `.bas` files), shows the progress and can be cancelled (a cancelled or failed install puts back what was there); without a display it asks in the terminal. `--yes`, `--dir`, `--no-path`, `--no-menu`, `--desktop`, `--associate`, `--console` (and `/S`, `/DIR=`) script it. It keeps the user's PATH entries and files.
- User manual in English and Thai (`docs/manual`), checked by `tests/docs/check_docs.ps1`.

### Fixed

- Console programs on a terminal: box drawing (`CHR$(201)`, `STRING$(5, 205)`) shows as code page 437 instead of stopping all later output on a Windows console that is not in code page 65001; Thai printed a byte at a time still comes out whole. `INKEY$` reads the keys typed in a `$CONSOLE:ONLY` program and `INPUT$(n)` takes them without Enter or echo, on Windows, Linux and macOS (arrows and F1-F12 as `CHR$(0)` + scan code).
- Output redirected to a file reaches it while the program runs (at least every quarter second and before `_LIMIT` waits); a program stopped with Ctrl+C left an empty file.
- The UTF-8 byte order mark at the start of a text file (`OPEN ... FOR INPUT`) or of stdin is no part of the first line.
- `SHELL`, `RUN` and `CHAIN` pass a program path with spaces and quoted arguments to `cmd /s /c` as written; `COMMAND$`, `ENVIRON$` and `_CWD$` keep names that are not UTF-8 (the runner panicked on a Latin-1 argument on Linux); `KILL` and `FILES` wildcards follow DOS rules (`*.*` matches names without a dot; case-sensitive only on Linux); the clipboard, the console title and the printer name keep Thai text.
- `$INCLUDE` looks next to the including file, then the main source folder, then the current folder, and says where it looked when the file is missing; `$INCLUDEONCE` works; an install folder with `'` in its name, UNC source paths, `$EXEICON` and `DECLARE LIBRARY` folders relative to the source, and an output file that is in use (a clear message instead of "internal error 75") are fixed.
- The installer keeps a user's file that has the name of a QBNex file (renamed `.before-qbnex`), uninstalls files before it unregisters and keeps what is still in use, warns about an elevated install outside the user's folders and about another `qb` earlier on PATH, reads the Linux desktop folder from `user-dirs.dirs`, and escapes `.desktop` entries and `%` in Windows shortcut commands. `qb.cmd` passes `( ) & !` in arguments and keeps the exit code.
- `qb-fmt` goes on after a missing file, writes files atomically and reads `-` as stdin; `qb-lsp` answers a malformed message with an error instead of ending, applies incremental changes in UTF-16 positions and finds `$INCLUDE` files as the compiler does; `qb-dap` passes the launch `args`, reports the program's real exit code, keeps breakpoints set before launch and stops in `$INCLUDE` files.
- Integer `\` and `MOD` by zero raise a catchable error 11; runtime errors with redirected output go to stderr with exit code 1; and the other intentional changes listed in `docs/manual/en/differences.md`.
- DOUBLE and `_FLOAT` numbers print like QBasic 4.5 and QB64 in `PRINT`, `STR$`, `PRINT #` and `WRITE`: `d# = 2.5: PRINT d#` shows ` 2.5` instead of ` 2.50`, 42 shows ` 42` instead of ` 42.0` (at most 16 significant digits, no trailing zeros).
- Module code with labels placed after the SUBs (an `ON ERROR` handler, a `GOSUB` target) compiles and runs at module level; its variables are the main module's.
- Module code with labels after an `$INCLUDE` that brings the SUBs is moved in front of the first SUB of that file, so its labels work too.
- Module code moved in front of a first SUB that is in an `$INCLUDE` file now lands after what that file declares before the SUB, so it can use the file's `DIM SHARED` variables, `TYPE`s and `CONST`s. A runtime error in an included file names the line in that file (error message, `_INCLERRORLINE`, `_INCLERRORFILE$`), also in that moved code.
- Module code with labels after the SUBs inside an `$INCLUDE` file (also a nested one) is moved in front of the first SUB as well, so an `ON ERROR` or `GOSUB` label there compiles; a compile error in that code still names the included file and its line.
- `DATE$` and `TIME$` returned an empty string; they give the local date (`mm-dd-yyyy`) and time (`hh:mm:ss`) again.
- `TIMER` without an argument ticks 18.2 times a second (a SINGLE counted from local midnight), as in QBasic and QB64.
- `TIMER ON` after `TIMER STOP` delivers the event queued during the stop.
- `ON TIMER(x) SubName` compiled without error but never called the SUB.
- `LINE INPUT #` on a BINARY file reads a final line of 1 or 2 bytes.
- A failed `_MEMGET` check of 0 bytes reports the check error instead of error 518.
- `SUB _GL` without a visible window (`QBNEX_HEADLESS`) draws into an offscreen OpenGL framebuffer, and its frame (with the software screen per `_GLRENDER`) now reaches the window layer, so input-script snapshots show it. Input scripts get `pixel x y`.
- The window follows the size of the screen page: SCREEN 12 no longer loses its bottom 80 rows, and SCREEN 9 no longer shows a black band.
- A second `OPEN "COMn:..."` parses its options instead of failing with `Bad file name`.
- Native images (`qb-exec build`) of programs that use TYPEs or fixed-length strings in SUBs ran only by chance: the bytecode lowering allocated registers in hash-map order.
- An empty `$IMPORT` head file no longer stops the compiler with internal error 62.
- `CALL INTERRUPT` compiled to nothing: INT 33h (mouse) calls now answer as under `CALL ABSOLUTE`.
- `CHAIN "name"` without a directory runs the program in the current directory on Linux and macOS too.
- `CHAIN` inside a SUB or FUNCTION works when a COMMON variable or array is not SHARED (the build stopped with `QIR: unsupported`). COMMON variables and arrays no longer make the whole program run in the slower memory mode. `RUN file$` and `CHAIN` replace the program on Linux and macOS (exec); on Windows the program closes its files, stops its sound and hides its window before it waits, and ends with the other program's exit code.
- `REDIM _PRESERVE a(UBOUND(b))`, and any `DIM`/`REDIM` whose bounds read another array, resizes `a` again instead of `b`.
- Name lookups of `_OPENCLIENT` and friends give up after 10 seconds instead of blocking forever.
- Closing the window while the first `SOUND`, `PLAY` or other sound statement opens the audio device ends the program at once instead of after the device is up (0.4-1 s).
- A tight `SOUND` or `PLAY` loop no longer queues audio until memory runs out (3 GB in 5 s, then a crash): like the QBasic music buffer, a statement waits while more than 10 seconds of sound per voice is queued.
- `SOUND`, `BEEP` and `PLAY` follow `PLAY "MF"`/`"MB"`: in `MF` (the QBasic default) the statement returns once its notes have played; after `MB` it returns at once, with the 10-second queue limit. A window close during the wait ends the program at once.
- Found in a full audit of the runtime and tools. Memory safety: `LINE` on images above about 4200 pixels, `PRINT` on an image smaller than a character cell, tiled `_MAPTRIANGLE`, the image handle -2147483648, `WIDTH` with huge values and `LOCATE , , cursor` no longer write or read outside their buffers; a SUB that redimensions the SHARED array whose element it was passed keeps valid memory. Wrong results: a string comparison in a FUNCTION called from a compiled loop, a BYREF array element whose subscript the callee changes, arguments lost by a call that fails, `REDIM` with bounds wider than 64 bits, `LINE INPUT` on a BINARY file dropping the last byte, a failed `OPEN` keeping its file number, `OPEN ... LEN = 0` (now error 5), "Permission denied" (70) on Linux and macOS for a file that may not be opened. Aborts that are now run-time errors: `VARPTR`/`SADD` past the 64 KB segment, `ENVIRON` with a malformed name, `_LOADFONT` of a damaged font
- `'$IMPORT:'qbnex'` combines with the modules it bundles, in any order (the later import used to be dropped).
- Standard library: setting or removing a list item no longer rebuilds the list (a 2000-item queue took minutes); JSON numbers near the DOUBLE limit
- Tools: the debugger shows Thai output split across reads, and a second "continue" no longer cancels the next breakpoint; the formatter keeps the case of an unquoted `ALIAS` name and formats a `_` glued to a number or name once; `qb-fmt` and `qb-lsp` survive thousands of nested blocks and a wrong `Content-Length`; closed sounds are freed
- Installer: installing into a folder that already holds files replaces the files QBNex installs and leaves the rest; a failed or cancelled install puts every replaced file back. `qbnex fmt|lsp|dap` work from the installed link, and an uninstall finds its links when the folder is reached through a symlink
- Native images (`qb-exec build`) use the baseline instruction set of the architecture, not the extensions of the CPU they were built on
- Compiler, found in the same audit. `TRY`: the program's own `ON ERROR GOTO` handler is in force again after `END TRY`, an inner `TRY ... FINALLY` passes its error to the enclosing `TRY`, and a `TRY` left with `EXIT FOR`/`DO`/`WHILE`, `_CONTINUE` or `EXIT SUB` no longer keeps catching every later error. Line numbers after a `TRY` block or a `CLASS` are the source lines again. `DEF FN` works after a line number or a label, with another statement after `:`, with variables declared `DIM name AS type`, with fields of a `TYPE` variable, and under a `DEFINT` that changes later in the file. `CONST`: `-2 ^ 2` is -4, a negative constant keeps its sign under `^`, brackets nest more than two deep. An array used without `DIM` starts at 1 under `OPTION BASE 1`. `EXIT FOR` leaves a `FOR EACH` over several dimensions. A method inherited through `EXTENDS` can be called on the derived class, and `object.method()` is a statement without `CALL`. Module code after a `SUB` uses the module's variables. `END n` sets the exit code. `VARPTR` of a `TYPE` variable, a `TYPE` variable in brackets and a `CASE` with over 100 values no longer end in an internal compiler error
- `CALL ABSOLUTE` accepts prefixes in any order and 32-bit operands with a SIB byte; a timer freed in its own handler, or `RUN` inside an event handler, no longer stops the timer for good; `ON TIMER` with an interval of 0 or less is error 5
- Files and input: `FIELD` on a variable of a SUB ends when the SUB returns (a later `GET` wrote into freed memory); `FIELD`s over the same bytes show each other's `LSET`; `OPEN "R", #n, file$, reclen` uses the record length; `TAB` in `PRINT #` counts from the column of the file; `INPUT` and `INPUT #` read `_INTEGER64` values exactly; `READ` and `INPUT` wrap `_BIT` values; `PUT`/`GET` take a whole array; a fixed-length string starts as `CHR$(0)` bytes everywhere (it was spaces outside a `TYPE`); `PALETTE USING` works; a whole-number literal past 64 bits is a floating-point value
- Compiler command line: a relative `-o` path is checked in the folder the compiler was started from, `-o` without a name and a second source file are errors, `qb name` finds `name.bas`, and `--emit-ir -o x.exe` writes `x.qir` on every system
- `TRY`: a `GOTO` out of the body ends it. `DEF FN` works in `$INCLUDE` files. A `CONST` keeps the precision of a DOUBLE
- Sound and network: `PLAY "Nn"` notes and `N0` rests, `PLAY(n)` counts notes, `SOUND f, 0` stops the sound, `PLAY "X" + VARPTR$(s$)`, `_SNDOPEN` with "VOL"/"SYNC" keeps `_MEMSOUND`; on TCP handles `PUT`/`GET` of a whole array and `EOF(handle)` work; the HTTP client repeats a POST/PUT on a 307/308 redirect and keeps header bytes that are not UTF-8
- Windows: native executables are linked again when the native kit is present (cmd.exe took the quotes off the link command), `CHAIN`/`RUN` of a path with `(`, `)` or `&`, `COM10:` and higher, `KILL "D:name"`, `DECLARE DYNAMIC LIBRARY` of a DLL in the current folder, `qb fmt` with `&` in a quoted file name, uninstalling from inside the install folder; `CHAIN "..\next.bas"` and other paths with a `.` in a folder name find the program on every system; "Compile with QBNex" in the file manager writes the program next to the source
- Images and 3D: `PRINT` that scrolls an image lower than one character row no longer writes past its pixels; a PNG with a palette that is not whole entries (which aborted the program) or with a tRNS chunk stb rejected returns -1; the 3D form of `_MAPTRIANGLE` (`TO (x, y, z)-...`) projects with perspective, uses the depth buffer and `_CLOCKWISE`/`_ANTICLOCKWISE` (it drew a 2D triangle at x, y), and `_DEPTHBUFFER ON|OFF|LOCK|_CLEAR` works; `_COPYIMAGE(img&, 33)` of a 32-bit image; `_MESHVERTEX` rejects NaN and infinity
- Web build: output and input are UTF-8 (Thai text), and a byte outside UTF-8 is its code page 437 character
- `CLOSE` without a file number, and `RUN`, `CHAIN` and `CLEAR`, close the TCP/IP handles too
- `ON TIMER(n)` set when the program starts fires after n seconds, not 2n: the clock counts from the start of the program, and the first tick waited for one interval before it started counting (issue #7)
- Windows: a window program (no `$CONSOLE`) built as the runner with the program appended (no native kit) is a GUI executable, as `qb-exec build` already made it, so Windows no longer opens an empty console next to its window (issue #7)
- Linux: a program that opens a window, and the setup window, no longer abort when libxkbcommon-x11 (or libxkbcommon) is not installed; the program runs without a window and says which library is missing, setup asks its questions in the terminal
- GPU feature: a program made one Vulkan instance per GPU user (window, 3D scene) and enumerated adapters each time; the Vulkan loader loads and unloads drivers while it does that, which crashed another thread that was using its device. The instance and adapter are now made once per process.
- Found in a third audit, before 2.0.0. Events and errors: `RETURN label` out of an `ON TIMER`/`ON KEY`/`ON PLAY`/`ON STRIG` handler arms the trap again and leaves the SUB the event interrupted (main-module code ran on the SUB's variables and the event never fired again); `ON ERROR GOTO 0` inside a handler stops the program with the error being handled, as in QBasic; a program that leaves `GOSUB` routines by `GOTO` forever gets error 7 instead of using all memory. Comparisons with NaN are false in `IF`, `WHILE` and `LOOP` conditions as they are in an expression (`IF n < 1` was taken).
- Arrays and strings: `ERASE` of a static array clears it in place (an element passed by reference pointed into freed memory); `a(i) = f()` stores into the array as `f` left it when `f` changes its size with `REDIM` (the value was lost, or the program crashed); a SHARED string passed by reference keeps its text under its own name during the call; `ASC(s$, position)` past the end of the string is error 5 (it returned -1); `INPUT$(n)` in a window returns n bytes after an extended key.
- Compiler: a `SUB` or `FUNCTION` inside a `$IF` branch that is not compiled no longer makes all module code after it disappear, and an `$INCLUDE` in such a branch opens no file; `CONST` expressions with an intermediate value of 1E+15 or more keep the rest of the expression and all digits of a whole number (`CONST c = 3000000000 * 3000000000 + 1 - 3000000000 * 3000000000` was 9000000000000000000), and `OR` followed by `XOR` is accepted; `SELECT CASE` on a SINGLE matches fractional `CASE` values (`CASE 0.1`); `ABS` and `SGN` of an `_UNSIGNED _INTEGER64` from 2^63 up; `-o` naming the source file is an error instead of overwriting the source; a switch is matched whole (`-emit-ir` was taken for `-e`, and `-O2 file.bas` took the file as the output name); `OPTIONAL` defaults are filled for a call inside the arguments of another call (`h(h(1))` was "Incorrect number of arguments"); `Sys_Platform$` answers `macos` on macOS (it said Linux). Unused procedures left from the IDE and the old back end were removed from the compiler.
- Screen and sound: `TAB(n)` on a screen page moves to the next line when the cursor is past column n, as on the console; text printed on a text page is read as UTF-8 only when all of it is UTF-8, so a box drawn with `STRING$(10, 196) + CHR$(191)` keeps its corner; `VIEW` on a text page is error 5; `_RED`, `_GREEN` and `_BLUE` of a colour number above 255 on a text page are error 5 (they read past the palette); `_MESHTEXTURE` in a `$CONSOLE:ONLY` program raises an error instead of crashing; `_LIMIT` keeps the fraction of the frame time (`_LIMIT 60` ran at 62.5 frames a second, and anything above 1000 was not limited); `_LOADIMAGE(f$, 256)` frees its image when it fails; a PCX file whose header claims a picture far larger than the file can hold is not decoded (128 bytes could ask for gigabytes of memory); a `PLAY` statement that ended in an error no longer leaves its dots to the next one, and `V` and `N` reject negative values from a variable.
- Files and programs: `NAME` raises error 58 when the new name exists (the file was replaced); a full disk is error 61 ("Disk full"), not "Permission denied"; on Linux and macOS file names keep bytes that are not UTF-8 (two such names opened one file), `OPEN "COMn:"` is error 68 instead of creating a file of that name, and a read interrupted by a signal is repeated; `RUN` and `CLEAR` give back the DOS memory of `SADD`/`VARPTR` (a program that restarted itself with `RUN` ran out after some dozens of runs); the page collected by `LPRINT` is printed when the window is closed and before `CHAIN`/`RUN file$`; `RUN file$` and `CHAIN` start a program whose name has a `$` or a quote in it.
- Tools and installer: the formatter and the language server read `ELSE IF c THEN` at the end of a line as a block of its own (a correct program got "END IF without IF"); files of the previous version that an upgrade could not delete are no longer taken for an interrupted install and moved back over the new version; the debugger no longer copies the breakpoint set at every statement; `licenses/THIRD_PARTY.TXT` covers the tools and the installer too. "Compile with QBNex" in the file manager writes the program next to the source file (it went into the installation folder) through the new `--exe-with-source` switch. A program with many array accesses in one SUB starts quickly (the loader's work grew with the square of their number: 5 s for 20,000 accesses, 20 s for 40,000; now under 0.1 s).
- In 2.0.0-preview.3. Compiler: CONST expressions with `NOT` after an operator (`1 + NOT 0`, `10 / NOT 1`) and some mixed `AND`/`OR`/`XOR` expressions evaluate correctly (they were rejected or wrong); a one-line `SUB a: ...: END SUB` followed by module code compiles. VM: a fused compare-and-branch could leave a comparison result unwritten when it was also used through a widening conversion; the QIR loader and validator refuse malformed payloads (sparse register numbers, signed hex bytes, non-null pointer constants, malformed `meta extfn`, bad extern-call, memory-variable and CHAIN operands) instead of panicking or allocating huge tables. Runtime: `INPUT$(n, #f)` no longer allocates n bytes before checking the file; `_OPENCLIENT` gives up connecting after 10 s and `CLOSE` of a TCP connection waits at most 10 s; the window input queue is bounded; `_MEM` blocks are copied unaligned; Windows `$CONSOLE`: `COLOR` with one colour keeps the other; VIEW PRINT rows after a page switch follow the `_LOADFONT` font's height; `GET` of a picture too wide for its header (more than 8191 pixels in 256-colour modes, 32767 in SCREEN 1) is error 5 instead of a truncated header; image files whose header claims far more pixels than the file holds, or more than 16384x16384 pixels for compressed formats, fail to load (0/-1) instead of allocating gigabytes.
- Since 2.0.0-preview.5: `KILL`, `FILES` and `NAME` match a pattern with many `*` in linear time (`KILL "*a*a*a*a*a*a*a*a*b"` never returned); `ERASE` of a string array gives its memory back (freed strings kept up to 16 KB each for reuse, without a limit on the total); `qb-dap` ends the session on a `Content-Length` that is not a number instead of reading the message body as headers and hanging. The web build (`qb-web`) compiles again: the file layer's Unix-only parts (file identity, `flock`/`fcntl` locks) are kept to Unix, and CI checks the wasm32 build with clippy.

### Security

- `_CONNECTIONADDRESS` of a host asks api.ipify.org over HTTPS instead of plain HTTP.
- CI actions are pinned to commit SHAs.
- Found in the third audit: the compiler passes the output path to `chmod` and the native linker as one quoted word (`-o 'x$(command)'` ran the command); the `http` module does not send `Authorization`, `Cookie` or a request body on to another server a redirect names, refuses a redirect from https to http, and its timeout covers the whole request; `QBNEX_CHAIN` is honoured only for a `qbnex-chain-*.bin` file of the temporary folder (a program started with it deleted the file it named); the bytecode validator rejects a bad argument list instead of panicking; the local HTTP server that `qb-ext` has for its tests answers only under the test runner (`QBNEX_TEST_HOOKS=1`), not in every compiled program. The manual says that `DECLARE LIBRARY "name"` without a path tries the current directory first.
- In 2.0.0-preview.3: a bare `DECLARE LIBRARY` name is not loaded from the current directory (library planting, see Changed); qb-dap only accepts the debuggee that presents a random per-session token, so another local process can no longer take over a debug session through the loopback port; Docker base images are pinned by digest and rustup is installed from a checksum-verified, pinned `rustup-init`, the dev image runs as your uid/gid (`QBNEX_UID`/`QBNEX_GID`) and docker-compose no longer uses the host network (publish ports with `ports:`); the VS Code extension's minimatch is 11.0.8 (GHSA-g3hv-75wg-m249); the archived `paste` crate is replaced by its maintained fork `pastey`, and the remaining unmaintained-crate notices are documented in `.cargo/audit.toml`; CI checkout keeps no credentials, workflow permissions are minimal, and new jobs test the VS Code extension and the Docker image.

### Removed

- The old back end and runtime: `internal/` (the old runtime library, its build scripts and toolchain downloads), the old build system and the generated-code output of `-z`.
- One-shot migration scripts (`scripts/reorg_crates*.ps1`), the legacy oracle helpers (`tests/conformance/oracle`), the corpus harness that needed the removed back end (`tests/corpus-run`) and the Inno Setup script (`packaging/installer`), replaced by `qbnex-setup`.
- From the standard library: `Stack`, `Queue` (use a `List` with `Pop$` and `Pop$(0)`), `StrBuilder` (add the pieces to a `List` and `Join$` them), `ext.collections` (`XList`, `XDict`), the `QBNex_Date` TYPE of `sys.datetime` (use `datetime`), the JSON text builders of `io.json` (`Json_Object3$`, ...), the `Result` source, cause, expect, describe and propagate procedures, the URL path helpers, `QBNex_StdLib_Version`/`QBNex_StdLib_Info`, `Zip_EntrySize`, and the import aliases `stdlib`, `all` and `qbnex_stdlib` with their files `stdlib.bas` and `qbnex_stdlib.bas`.

## [1.0.4] - 2026-05-05

### Added

#### Input Runtime
- Added Unicode key event handling for non-ASCII Windows `WM_CHAR` input so extended characters are routed through the QBNex keyboard path instead of being truncated to single-byte callbacks.

### Changed

#### Build System
- Enabled self-hosting by default in the build so the standard build target produces the final `qb`/`qb.exe` compiler.
- Added an explicit stage0 source snapshot step that refreshes `internal/temp` from `internal/source` before building `qb-stage0`.

#### Compiler Progress
- Tracked the last rendered compiler progress percentage to avoid redundant progress redraws.
- Moved final progress completion to the successful native-build preparation path so progress output no longer finishes before late diagnostics and build setup run.
- Added progress cancellation for frontend error paths so diagnostics start on a clean line instead of being mixed with an active progress bar.

### Fixed

#### Compiler Shutdown
- Closed open file handles before compiler process exit paths, reducing stale locks after success or failure.

#### Test Cleanup
- Updated CLI smoke tests to remove the default `-z` output binary so test runs no longer leave `label_recompile_success` executables in the repository root.

## [1.0.3] - 2026-04-24

### Changed

#### Build System
- Refined the native build flow and documentation so builds are easier to follow across supported platforms.
- Removed the generated compiler output from the tracked build inputs so the build uses freshly regenerated output instead of a stale checked-in copy.

#### Compiler Progress
- Improved compiler progress rendering so the banner shows progress immediately after startup.
- Updated progress completion to redraw the final 100% line, clear stale characters from shorter updates, and leave the console cursor on a clean line.

## [1.0.2] - 2026-04-23

### Added

#### Smart Linking
- Added an explicit GUI-core dependency flag so text-console programs can stay console-only while graphics programs still link the window/OpenGL runtime.
- Expanded smart-link smoke coverage to verify `PRINT`, `BEEP`, `CLS`, `LOCATE`, and `COLOR` do not pull in the audio or OpenGL runtime.

#### Audio Synthesis
- Added 4-voice polyphonic synthesis for `SOUND` and `PLAY`, with `_VOICE` for fixed or automatic voice selection.
- Added `_ADSR` envelope controls for attack, decay, sustain, and release shaping.
- Added `_WAVE` waveform selection with built-in sine, square, saw, triangle, white noise, pink noise, brown noise, LFSR noise, and custom sample-table waveforms.
- Added audio synth smoke fixtures covering `_VOICE`, `_ADSR`, `_WAVE`, `SOUND`, and `PLAY`.

### Fixed

#### Runtime Memory Cleanup
- Released retained text-cell and image/palette vector capacity when images switch ownership or are freed.
- Cleared stale page references when image slots are reclaimed to reduce long-running screen-buffer leaks and dangling state.

## [1.0.1] - 2026-04-22

### Changed

#### Compiler Performance
- Reduced repeated linker symbol scans by caching `nm` output during native build preparation.
- Reduced repeated build-script reads by caching Windows and Unix build command templates.
- Added token access caching in the parser hot path to cut repeated sequential string scans.
- Added Windows precompiled-header generation for the shared runtime header so repeated compiler runs can reuse a dependency-specific PCH.

#### Compiler Structure
- Split static link symbol registration and cached build-line helpers out of `qbnex.bas` into dedicated utility modules.
- Simplified the monolithic compiler flow by routing static symbol registration through shared helpers instead of duplicating dynamic array growth logic inline.

#### Validation
- Added a larger benchmark fixture and extended benchmark smoke coverage to exercise small, medium, and large compile paths.
- Verified the release build against CLI, diagnostics, warnings, encoding, labels, stdlib, and benchmark smoke suites on Windows.

## [1.0.0] - 2026-04-21

### Initial Release

#### Release Engineering
- Added GitHub Actions release packaging for Linux, macOS, Windows x86, and Windows x64 artifacts.
- Added tag-driven GitHub Release publishing for tags matching `v*`, with generated release notes and packaged archives.
- Updated push and pull-request CI workflows to build cross-platform artifacts instead of Linux-only builds.
- Removed smoke and benchmark suites from the default GitHub-hosted build workflows; these suites remain available for manual verification.

#### Compatibility Fixes
- Fixed the macOS build of `sub_environ` with Apple toolchains by using a mutable string buffer pointer.

#### Documentation
- Updated `README.md` to reflect the current release assets, CI matrix, tag-based release flow, and the distinction between local smoke tests and default hosted CI behavior.

#### Core Features
- Complete QBasic/QB4.5 compatible compiler
- Self-hosting compiler written in QBNex BASIC (~26,000 lines)
- Compiles BASIC source to native binaries
- Command-line interface with comprehensive flag support
- Support for 150+ QBasic/QB64 keywords and functions
- TCP/IP networking support with `_OPENHOST`, `_OPENCLIENT`, and connection management
- OpenGL extension support with `_GLRENDER` and `_DISPLAYORDER` metacommands
- TrueType font rendering via FreeType library
- Image format loading support (BMP, PCX, PNG, JPEG, etc.) via STB Image
- Optional ZLIB compression support
- Game controller/gamepad input support
- Compiler settings management via INI configuration (`internal/config.ini`)
- `-z` flag to output generated code without building an executable
- `-s` flag to view/edit compiler settings
- `-p` flag to purge all pre-compiled content
- `-e` flag to enable `OPTION _EXPLICIT` for compilation
- Auto-build message support via `internal/version.txt` (Git integration)
- Debug mode with GDB debugging information (`DebugInfo` setting)
- `IgnoreWarnings` and `SaveExeWithSource` compiler settings
- Network socket support with conditional compilation (`DEPENDENCY_SOCKETS`)
- Audio output via miniaudio library with cross-platform support
- Support for unsigned integer types (`UNSIGNED BYTE`, `UNSIGNED INTEGER`, `UNSIGNED LONG`, `UNSIGNED _INTEGER64`)
- Pointer types (`OFFSET` / `UNSIGNED OFFSET`)
- 64-bit integer support (`_INTEGER64`)
- Extended precision floating-point (`_FLOAT`)

#### Standard Library
- **Complete stdlib implementation** with 18 modules covering collections, strings, I/O, system utilities, math, error handling, and OOP
- **Collections Module** (`collections.*`):
  - `list.bas` - Dynamic array with automatic resizing (List_Init, List_Add, List_Get, List_Remove, List_Count, List_Join, List_Free)
  - `stack.bas` - LIFO stack implementation (Stack_Init, Stack_Push, Stack_Pop, Stack_Peek, Stack_Count, Stack_Free)
  - `queue.bas` - FIFO queue implementation (Queue_Init, Queue_Enqueue, Queue_Dequeue, Queue_Peek, Queue_Count, Queue_Free)
  - `set.bas` - Hash-based set with unique values (HashSet_Init, HashSet_Add, HashSet_Contains, HashSet_Remove, HashSet_Count, HashSet_ToString, HashSet_Free)
  - `dictionary.bas` - Key-value store (Dict_Init, Dict_Set, Dict_Get, Dict_Remove, Dict_Count, Dict_HasKey, Dict_Free)
- **String Utilities** (`strings.*`):
  - `text.bas` - String manipulation (Text_PadLeft, Text_PadRight, Text_Repeat, Text_StartsWith, Text_EndsWith, Text_Contains)
  - `strbuilder.bas` - Efficient string concatenation (SB_Init, SB_Append, SB_AppendLine, SB_ToString, SB_Free)
- **I/O Utilities** (`io.*`):
  - `path.bas` - Cross-platform path manipulation (Path_Join, Path_FileName, Path_DirName, Path_Extension, Path_WithoutExtension, Path_Normalize)
  - `csv.bas` - CSV generation (CSV_Row3, CSV_Escape)
  - `json.bas` - JSON object creation and parsing (Json_Object3, Json_String, Json_Number, Json_Array, json_parse, json_get_str)
- **Network & Web Utilities** (`net.*` / Built-in):
  - `http.bas` - HTTP client implementation (get, post, put, delete, fetch)
  - `url.bas` - URL encoding, decoding, and parsing (encode, decode, url_parse)
  - Web Server - Built-in functionality for HTTP servers (server, route_get, route_post, listen)
- **System Utilities** (`sys.*`):
  - `env.bas` - Platform detection and environment variables (Env_Platform, Env_Is64Bit, Env_GetHome, Env_Get)
  - `args.bas` - Command-line argument access (Args_Count, Args_Get)
  - `datetime.bas` - Date/time utilities (Date_SetNow, Date_ToISOString, Date_GetFullYear, Date_GetMonth, Date_GetDay, Date_NowMs, Date_IsLeapYear)
- **Math Utilities** (`math.*`):
  - `numeric.bas` - Mathematical helpers (Math_Clamp, Math_Min, Math_Max)
- **Error Handling** (`error.*`):
  - `result.bas` - Result pattern for error handling (Result_Ok, Result_Fail, Result_FailCode, Result_IsOk, Result_Value, Result_Message, Result_ErrorChain)
- **OOP Support** (`oop.*`):
  - `class.bas` - Class registry and inheritance (QBNEX_RegisterClass, QBNEX_FindClass, QBNEX_RegisterMethod, QBNEX_FindMethodSlot, QBNEX_IsInstance, QBNEX_ObjectInit)
  - `interface.bas` - Interface implementation (QBNEX_RegisterInterface, QBNEX_FindInterface, QBNEX_Implements)
- **Core Library**:
  - `qbnex_stdlib.bas` - Unified stdlib combining all modules (18 modules in one file)
- **Modern Import System**:
  - Clean Python-style module imports (`IMPORT module.name`) alongside traditional syntax (`'$IMPORT:'module.name'`)
- **Example Programs** (9 comprehensive examples):
  - `stdlib_demo.bas` - Full stdlib demonstration
  - `class_syntax_demo.bas` - Native CLASS syntax examples
  - `import_smoke.bas` - Import system verification
  - `runtime_smoke.bas` - Runtime functionality tests
  - `data_smoke.bas` - Data structure tests
  - `ecosystem_smoke.bas` - Integration tests
  - `top_level_runtime_regression.bas` - Runtime regression tests
  - `method_chain_regression.bas` - Method chaining tests
  - `top_level_qbnex_runtime_min.bas` - Minimal runtime tests

#### Language Support
- **Control Flow**: IF/THEN/ELSE, SELECT CASE, FOR/NEXT, DO/LOOP, WHILE/WEND, GOTO, GOSUB
- **Data Types**: BIT, BYTE, INTEGER, LONG, _INTEGER64, SINGLE, DOUBLE, _FLOAT, STRING, OFFSET
- **Variables & Arrays**: DIM, REDIM, REDIM PRESERVE, multi-dimensional arrays, OPTION BASE
- **User-Defined Types**: TYPE...END TYPE with nested structures
- **Subroutines & Functions**: SUB, FUNCTION, DECLARE with parameter support
- **String Operations**: LEFT$, RIGHT$, MID$, INSTR, LCASE$, UCASE$, LTRIM$, RTRIM$, TRIM$, etc.
- **Math Functions**: ABS, SGN, SIN, COS, TAN, ATN, EXP, LOG, SQR, INT, FIX, RND, etc.
- **Type Conversion**: CINT, CLNG, CSNG, CDBL, CSTR, MKI$, MKL$, CVS, CVD, etc.
- **Modern Extended Syntax**:
  - `IMPORT` statement for modular ecosystem (`IMPORT module_name`)
  - Augmented assignment operators (`+=`, `-=`, `*=`, `/=`)
  - Alternative comment syntax (`# comment`)
  - Modern function type definitions (`FUNCTION name AS STRING` instead of `FUNCTION name$`)
  - Shorter function declarations (`FUNC name()`)
  - Lambda-like single-line functions (`DEF name(x) = x*2`)

#### Graphics Capabilities
- OpenGL-based graphics subsystem with FreeGLUT
- SCREEN modes (0-12+) with VGA and hi-res graphics
- Drawing primitives: PSET, PRESET, LINE, CIRCLE, PAINT, DRAW
- Image manipulation: GET/PUT with transfer modes (PSET, AND, OR, XOR)
- Viewport and window management: VIEW, WINDOW, PMAP
- Color and palette control: COLOR, PALETTE, POINT
- Text positioning: CLS, LOCATE, WIDTH
- TrueType font support via FreeType

#### Sound Capabilities
- BEEP, SOUND, PLAY commands
- Cross-platform audio via miniaudio (Windows, ALSA, CoreAudio)
- Music string syntax with tempo and octave control
- Tone generation with frequency and duration control

#### File I/O
- Sequential file access: OPEN, PRINT #, WRITE #, INPUT #, LINE INPUT #
- Random file access: OPEN FOR RANDOM, GET, PUT, FIELD, LSET, RSET
- Binary file access: OPEN FOR BINARY, GET, PUT
- File management: FREEFILE, EOF, LOF, LOC, SEEK
- Directory operations: KILL, NAME...AS, FILES, CHDIR, MKDIR, RMDIR
- Binary load/save: BLOAD, BSAVE

#### System Features
- Timer and date/time functions: TIMER, DATE$, TIME$
- Command-line argument access: COMMAND$
- Environment variables: ENVIRON$
- Memory operations: PEEK, POKE, DEF SEG, VARPTR, VARSEG, SADD
- Process control: SHELL, CHAIN, CALL, CALL ABSOLUTE
- Error handling: ON ERROR GOTO, RESUME, ERR, ERL

#### Build System
- Automated setup scripts for Windows (`setup_win.cmd`), Linux (`setup_lnx.sh`), and macOS (`setup_osx.command`)
- CI/CD pipelines for all platforms via GitHub Actions
- Cross-compilation support for Windows x86 and x64
- Dependency management with conditional compilation
- Build utilities and file management tools
- Refactored from QB64 to CLI-driven compiler without legacy IDE components
- Modernized build system with automated dependency installation
- Improved cross-platform compatibility (Windows, Linux, macOS)
- Enhanced graphics subsystem with OpenGL and FreeGLUT
- Updated sound system to use miniaudio instead of legacy APIs

#### Platform Support
- **Windows**: Windows 7+ (32-bit and 64-bit), native compiler toolchain
- **Linux**: OpenGL, ALSA, FreeGLUT, X11, native compiler toolchain
- **macOS**: Xcode command line tools, OpenGL, CoreAudio
- **Docker**: Ubuntu 22.04 base container with all dependencies pre-installed

#### Developer Tools
- Compiler version tracking (`-v` flag)
- Help and documentation (`-h`, `--help`)
- Examples display (`-g` flag)
- Warning system with `-w` flag
- Quiet mode (`-q` flag)
- Monochrome output option (`-m` flag)
- Settings management (`-s` flag)
- Pre-compiled content purge (`-p` flag)
- Generated-code output without building (`-z` flag)
- OPTION _EXPLICIT enforcement (`-e` flag)
- Compile and run immediately (`-x` flag)
- Custom output naming (`-o` flag)

#### Error Handling
- Expanded `QBNex_Result` in `error.result` and `qbnex_stdlib.bas` from a minimal success/message container into a structured result type with `Code`, `Context`, `Source`, and `Cause` metadata.
- Added richer result helpers for contextual propagation and inspection: `Result_FailCode`, `Result_FailWithContext`, `Result_AddContext`, `Result_SetSource`, `Result_SetCause`, `Result_Propagate`, `Result_IsError`, `Result_Code`, `Result_Context`, `Result_Source`, `Result_Cause`, `Result_ErrorChain`, `Result_Describe`, and `Result_Expect`.
- Upgraded compiler diagnostics in `source/utils/error_handler.bas` with phase-aware reporting, context-flow tracing, duplicate suppression, and blocking-diagnostic summaries.
- Reworked diagnostic presentation into a QBNex-specific format using markers such as `[x]`, `[!!]`, `[@]`, `[#]`, `[>]`, `[::]`, and `[=]` instead of generic compiler-style notes.
- Added compact, modern diagnostic summaries such as `QBNex :: Build Halted` and `QBNex :: Build Complete` to better distinguish build outcome from individual errors.

#### Testing & Quality Assurance
- **Comprehensive test suite** (`test_all.bas`) with 17 test categories
- **Core language tests** (15 tests): Runtime paths, variables, math, strings, control flow, loops, arrays, types, functions, date/time, file I/O, SELECT CASE, type conversion, logical operations
- **Standard library compilation tests** (18 modules): All stdlib modules compile successfully
- **Example program tests** (9 programs): All example programs compile and run correctly
- **Test automation**: `run_tests.cmd` script for Windows
- **Test documentation**: `TEST_README.md` with comprehensive testing guide
- **Test results**: `TEST_RESULTS.md` with detailed test execution report
- **100% test success rate**: All 17 test categories pass
- **Zero compilation errors**: Clean compilation across all modules
- **Zero warnings**: No compiler warnings in stdlib or test suite

#### Docker Support
- Multi-stage Dockerfile for production builds (~300MB)
- Development Dockerfile with build cache support (~500MB)
- Docker Compose configuration for easy deployment
- Comprehensive `.dockerignore` for optimized build context
- Volume mounting for seamless development workflow
- Graphics support via X11 forwarding (Linux, macOS, Windows)
- Network mode support for TCP/IP applications
- Interactive development mode with bash shell
- Cross-platform compilation without local dependencies
- CI/CD ready Docker configuration
- Merged Docker documentation into main README.md

#### Documentation
- Comprehensive README.md with code examples
- Supported commands reference by category
- Installation guides for all platforms
- Usage examples and common patterns
- Docker usage guide integrated into main README
- Complete Docker documentation with troubleshooting
- Updated Table of Contents with Docker sections
- Standard library reference with function signatures
- Testing documentation with usage examples
- CHANGELOG.md with detailed version history

#### Bug Fixes
- **Fixed missing DIM declarations** for loop variables in stdlib modules (path.bas, file.bas, opengl_methods.bas)
- **Fixed missing return values** in FUNCTION definitions (Date_IsLeapYear, Date_PartValue, Text_Repeat, Text_StartsWith, Text_EndsWith, Text_Contains, Stack_Peek, Stack_Pop, Queue_Peek, Queue_Dequeue)
- **Fixed unreachable code warnings** by converting inline EXIT FUNCTION to multi-line format
- **Fixed GOTO label case sensitivity** issues (errorCleanup → ErrorCleanup in file.bas)
- **Replaced SYSTEM 1 calls** with graceful error handling in stdlib (List_Init, QBNEX_RegisterClass, QBNEX_RegisterInterfaceName, QBNEX_RegisterMethod, QBNEX_RegisterInterface)
- **Fixed missing TYPE declarations** in interface.bas (added QBNex_ClassInfo and related shared variables)
- **Fixed OOP function return values** (QBNEX_FindClass, QBNEX_FindMethodSlot, QBNEX_ClassName, QBNEX_IsInstance, QBNEX_FindInterface, QBNEX_Implements)
- **Cross-platform compilation issues** on Windows x86, x64, Linux, and macOS
- **Graphics rendering consistency** across different platforms
- **Audio output stability** and performance
- **File I/O operations** for sequential, random, and binary access modes

#### Security
- Added input validation for file operations to prevent buffer overflows
- Improved memory safety in pointer operations
- Enhanced network socket security with proper connection handling
- Graceful error handling instead of abrupt program termination

---

## Notes

### Versioning Scheme
- **Major**: Significant breaking changes or architectural shifts
- **Minor**: New features, backward-compatible enhancements
- **Patch**: Bug fixes, performance improvements, documentation updates

### Where the version lives (2.0)
- The compiler version is `Version$` in `compiler/global/version.bas` (`qb --version`); a build may add a line from `target/qb-version.txt`.
- All Rust crates share `version` in the workspace `Cargo.toml`.

### Compiler settings (2.0)
`qb -s` reads and writes `target/qb-config.ini`:
- `exewithsource`: write the executable next to the source instead of the QBNex folder
- `debuginfo`: accepted for old scripts; it has no effect
- `IgnoreWarnings` (set in the INI file only): hide warnings

1.x kept these in `internal/config.ini`, where `DebugInfo` added GDB symbols to the native build.

### Dependencies (2.0)
- Building QBNex needs the Rust toolchain (`cargo`); compiled programs need nothing else.
- Linux builds need a system linker (the `gcc` package), ALSA, udev, xkbcommon, X11 and `pkg-config` development packages.
- Window, graphics, sound, fonts, images and compression are Rust crates (see `licenses/THIRD_PARTY.TXT`).

1.x needed an external compiler toolchain with OpenGL, FreeGLUT, GLEW, FreeType, ZLIB and the platform audio libraries.

---

[Unreleased]: https://github.com/thirawat27/QBNex/compare/v3.2.0...HEAD
[3.2.0]: https://github.com/thirawat27/QBNex/compare/v3.1.0...v3.2.0
[3.1.0]: https://github.com/thirawat27/QBNex/compare/v3.0.2...v3.1.0
[3.0.2]: https://github.com/thirawat27/QBNex/compare/v3.0.1...v3.0.2
[3.0.1]: https://github.com/thirawat27/QBNex/compare/v3.0.0...v3.0.1
[3.0.0]: https://github.com/thirawat27/QBNex/compare/v2.7.0...v3.0.0
[2.7.0]: https://github.com/thirawat27/QBNex/compare/v2.6.2...v2.7.0
[2.6.2]: https://github.com/thirawat27/QBNex/compare/v2.6.1...v2.6.2
[2.6.1]: https://github.com/thirawat27/QBNex/compare/v2.6.0...v2.6.1
[2.6.0]: https://github.com/thirawat27/QBNex/compare/v2.5.0...v2.6.0
[2.5.0]: https://github.com/thirawat27/QBNex/compare/v2.4.1...v2.5.0
[2.4.1]: https://github.com/thirawat27/QBNex/compare/v2.4.0...v2.4.1
[2.4.0]: https://github.com/thirawat27/QBNex/compare/v2.3.3...v2.4.0
[2.3.3]: https://github.com/thirawat27/QBNex/compare/v2.3.2...v2.3.3
[2.3.2]: https://github.com/thirawat27/QBNex/compare/v2.3.1...v2.3.2
[2.3.1]: https://github.com/thirawat27/QBNex/compare/v2.3.0...v2.3.1
[2.3.0]: https://github.com/thirawat27/QBNex/compare/v2.2.0...v2.3.0
[2.2.0]: https://github.com/thirawat27/QBNex/compare/v2.1.2...v2.2.0
[2.1.2]: https://github.com/thirawat27/QBNex/compare/v2.1.1...v2.1.2
[2.1.1]: https://github.com/thirawat27/QBNex/compare/v2.1.0...v2.1.1
[2.1.0]: https://github.com/thirawat27/QBNex/compare/v2.0.1...v2.1.0
[2.0.1]: https://github.com/thirawat27/QBNex/compare/v2.0.0...v2.0.1
[2.0.0]: https://github.com/thirawat27/QBNex/releases/tag/v2.0.0
[1.0.4]: https://github.com/thirawat27/QBNex/releases/tag/v1.0.4
[1.0.3]: https://github.com/thirawat27/QBNex/releases/tag/v1.0.3
[1.0.2]: https://github.com/thirawat27/QBNex/releases/tag/v1.0.2
[1.0.1]: https://github.com/thirawat27/QBNex/releases/tag/v1.0.1
[1.0.0]: https://github.com/thirawat27/QBNex/releases/tag/v1.0.0
