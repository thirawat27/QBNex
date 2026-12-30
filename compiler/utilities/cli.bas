SUB PrintCommandLineBanner
    IF qbnexversionprinted = 0 THEN
        qbnexversionprinted = -1
        PrintVersionLine
    END IF
END SUB

SUB PrintVersionLine
    'the name and version as every screen shows them (the build banner too)
    TuiTitle "QBNex Compiler "
    TuiColor 114: PRINT "v" + Version$
    TuiDefault
END SUB

SUB CliError (m$)
    'what went wrong on the command line, in the soft red of the build's errors
    TuiColor 210: PRINT m$
    TuiDefault
END SUB

SUB CliHint (before$, code$, after$)
    'a hint with a command line or a name in it, colored as the help colors them
TuiDefault: PRINT before$;
    PaintCmd code$
    PRINT after$
END SUB

FUNCTION CmdWordColor& (w$)
    'qb itself green, its commands and switches periwinkle, the files and values they take sky:
    'three colors of the logo
    SELECT CASE w$
        CASE "qb", "qbit", "cargo": CmdWordColor& = 114
        CASE "run", "fmt", "lsp", "dap", "web", "update", "build", "fmt|lsp|dap|web|update": CmdWordColor& = 105
        CASE ELSE
            IF LEFT$(w$, 1) = "-" THEN CmdWordColor& = 105 ELSE CmdWordColor& = 117
    END SELECT
END FUNCTION

SUB PaintCmd (c$)
    'a command line word by word in the colors of CmdWordColor&; a comma between two
    'switches stays in the text color. Ends in the text color, on the same line.
    DIM i AS LONG, j AS LONG
    i = 1
    DO WHILE i <= LEN(c$)
        IF MID$(c$, i, 1) = " " THEN
            PRINT " ";
            i = i + 1
        ELSE
            j = INSTR(i, c$, " ")
            IF j = 0 THEN j = LEN(c$) + 1
            w$ = MID$(c$, i, j - i)
            comma$ = ""
            IF RIGHT$(w$, 1) = "," THEN w$ = LEFT$(w$, LEN(w$) - 1): comma$ = ","
            TuiColor CmdWordColor&(w$): PRINT w$;
            IF LEN(comma$) THEN TuiDefault: PRINT comma$;
            i = j
        END IF
    LOOP
    TuiDefault
END SUB

SUB HelpHead (h$)
    'a heading in the sky blue of the name, apart from the green of qb itself
    TuiColor 75: PRINT h$
    TuiDefault
END SUB

SUB HelpRow (sw$, desc$)
    'a switch in a 24-column field, then its description
    PRINT "  ";: PaintCmd sw$
    IF LEN(desc$) THEN
TuiDefault: PRINT SPACE$(24 - LEN(sw$)) + desc$
    ELSE
        PRINT
    END IF
    TuiDefault
END SUB

SUB ShowCommandLineHelp
    _DEST _CONSOLE
    PrintCommandLineBanner
    PRINT
    TuiColor 75: PRINT "Usage: ";
    PaintCmd "qb <file> [switches]": PRINT
    PRINT "       ";: PaintCmd "qb run <file> [switches] [-- program arguments]": PRINT
    PRINT "       ";: PaintCmd "qb fmt|lsp|dap|web|update [tool options]": PRINT
    PRINT
    HelpHead "Commands:"
    HelpRow "run <file>", "Compile, then run the program (same as --run)"
    HelpRow "-h, --help", "Show this help"
    HelpRow "-v, --version", "Show the compiler version (one line)"
    HelpRow "-i, --info, --about", "Show project information: folders, settings"
    HelpRow "", "   file, platform, license and links"
    HelpRow "-g, --examples", "Show common command lines with what each does"
    HelpRow "fmt [options] [files]", "Format source files (qb fmt --help)"
    HelpRow "lsp", "Language server on stdio (for editors)"
    HelpRow "dap", "Debug adapter on stdio (for editors)"
    HelpRow "web <file> [options]", "Pack a program for the browser (qb web --help)"
    HelpRow "update [options]", "Look for a newer release and install it (qb update --help)"
    PRINT
    HelpHead "Options:"
    HelpRow "<file>", "Source file to compile; without -o the executable"
    HelpRow "", "   is written next to it"
    HelpRow "-o, --output <file>", "Write output executable to <file> (on macOS a name"
    HelpRow "", "   ending in .app makes an app bundle)"
    HelpRow "--run", "Run the program after a successful build (qb then"
    HelpRow "", "   exits with the program's exit code)"
    HelpRow "-- <arguments>", "Arguments for the program (COMMAND$); also runs it"
    HelpRow "-w, --warnings", "Show warnings, and a warning count at the end"
    HelpRow "-Werror, --warnings-as-errors", ""
    HelpRow "", "Treat warnings as blocking diagnostics (exit code 1)"
    HelpRow "-q, --quiet", "Quiet mode: no banner or progress (warnings and"
    HelpRow "", "   errors are still shown)"
    HelpRow "-m, --no-color", "Do not colorize compiler output (monochrome mode;"
    HelpRow "", "   also when NO_COLOR is set)"
    HelpRow "-d, --verbose-errors", "Detailed diagnostics (the default) plus the"
    HelpRow "", "   source lines around each one"
    HelpRow "-k, --compact-errors", "Use compact diagnostics (hide extra detail notes)"
    HelpRow "-e, --explicit", "Enable OPTION _EXPLICIT, making variable declaration"
    HelpRow "", "   mandatory (per-compilation; doesn't affect the"
    HelpRow "", "   source file or global settings)"
    HelpRow "-s[:switch=true/false]", "View/edit compiler settings (-s lists them)"
    HelpRow "--emit-ir", "Write the program's QIR text instead of an executable"
    HelpRow "", "   (also when -o names a .qir file; for qb-web)"
    HelpRow "--native", "Link the program to an ordinary executable of machine"
    HelpRow "", "   code (get the linker once: qb update --native-kit)"
    HelpRow "--desktop-file", "Linux: also write <name>.desktop (and the $EXEICON"
    HelpRow "", "   as <name>.png) next to the program"
    PRINT
    TuiColor 248: PRINT "One-letter switches can be run together: -wq is -w -q."
    TuiDefault
    PRINT
END SUB

SUB WelcomeRow (cmd$, desc$)
    'a command in a 24-column field, then what it does
    PRINT "  ";: PaintCmd cmd$
    PRINT SPACE$(24 - LEN(cmd$)) + desc$
END SUB

SUB ShowWelcome
    'qb with nothing to do: what QBNex is and the few commands to start with; every
    'switch is one qb -h away
    _DEST _CONSOLE
    PRINT
    PrintCommandLineBanner
TuiDefault: PRINT "QBasic and QuickBASIC programs, compiled into standalone executables."
    PRINT
    HelpHead "Start here:"
    WelcomeRow "qb hello.bas", "Compile hello.bas into a program next to it"
    WelcomeRow "qb run hello.bas", "Compile it and run it at once"
    WelcomeRow "qb web game.bas", "Pack it to play in a web browser"
    WelcomeRow "qb fmt -w hello.bas", "Tidy its indentation and keyword case"
    PRINT
    HelpHead "More:"
    WelcomeRow "qb -g", "Common command lines with what each does"
    WelcomeRow "qb -h", "Every command and switch"
    WelcomeRow "qb update", "Install the newest release"
    PRINT
    TuiColor 248: PRINT "Manual and examples: https://github.com/thirawat27/QBNex"
    TuiDefault
    PRINT
END SUB

SUB ShowDoubleClickHelp
    'qb was started by a double-click: say what it is and how to use it, and keep
    'the window open until a key is pressed
    _DEST _CONSOLE
    PRINT
    PrintCommandLineBanner
    PRINT
TuiDefault: PRINT "QBNex is a command-line compiler: it runs in a terminal, not on its own."
    PRINT
    TuiColor 248: PRINT "  1. ";
TuiDefault: PRINT "Open a terminal (Windows Terminal, PowerShell or Command Prompt)."
    TuiColor 248: PRINT "  2. ";
TuiDefault: PRINT "Go to the folder of your program and run:  ";
    PaintCmd "qb myprogram.bas": PRINT
    TuiColor 248: PRINT "  3. ";
TuiDefault: PRINT "Run ";
    PaintCmd "qb -h"
    PRINT " to see every option."
    PRINT
    TuiColor 248: PRINT "To install QBNex and put qb on your PATH, run the qbnex-setup installer."
    PRINT
TuiDefault: PRINT "Press any key to close this window . . .";
    SLEEP
    PRINT
END SUB

'qb was started with a source file in a console window of its own (Explorer's "Compile with
'QBNex" runs qb.exe "file.bas"), which closes when qb ends: the build runs as a child in
'this window, then the window waits for a key and qb ends with the child's exit code. The
'child shares this console, so the runner does not mark it as owning one; the variable is
'cleared too, so the child builds instead of doing this again.
SUB RunInOwnConsoleWindow
    DIM c$, k AS LONG, rc AS LONG
    c$ = ShellArg$(COMMAND$(0))
    FOR k = 1 TO _COMMANDCOUNT
        c$ = c$ + " " + ShellArg$(COMMAND$(k))
    NEXT
    ENVIRON "QBNEX_OWN_CONSOLE="
    'the build folder (#26) is free for the child, and relative names are resolved where
    'qb was started
    FOR k = 1 TO 255: CLOSE k: NEXT
    CHDIR _STARTDIR$
    'cmd /c takes away the first and the last quote of a line with several quoted names
    IF os$ = "WIN" THEN c$ = CHR$(34) + c$ + CHR$(34)
    rc = SHELL(c$)
    _DEST _CONSOLE
    PRINT
TuiDefault: PRINT "Press any key to close this window . . .";
    SLEEP
    PRINT
    SYSTEM rc
END SUB

'target/qb-temp in the QBNex folder cannot be made or written (installed in a folder the
'user cannot write to): say which folder, not an internal error or a wait for ever
SUB ReportNoBuildFolder
    CliError "Unable to create a build folder in 'target': " + QBNexRoot$ + "target" + pathsep$ + " cannot be written"
    PRINT "QBNex builds in its own folder: install it where you can write, or make that folder writable."
    SYSTEM 1
END SUB

SUB InfoRow (label$, value$)
    'a label in the color of the help's switches, then its value
    TuiColor 111: PRINT label$;
TuiDefault: PRINT value$
END SUB

FUNCTION NativePath$ (p$)
    'a path as the system writes it: backslashes on Windows
    r$ = p$
    IF os$ = "WIN" THEN
        FOR k = 1 TO LEN(r$)
            IF MID$(r$, k, 1) = "/" THEN MID$(r$, k, 1) = "\"
        NEXT
    END IF
    NativePath$ = r$
END FUNCTION

FUNCTION SettingsFilePath$
    SettingsFilePath$ = NativePath$(QBNexRoot$ + ConfigFile$)
END FUNCTION

SUB ShowProjectInfo
    _DEST _CONSOLE
    PrintVersionLine
    TuiColor 248: PRINT "A QBasic/QB64-compatible BASIC compiler: BASIC -> QIR -> executable"
    TuiDefault
    PRINT
    platform$ = "Linux"
    IF os$ = "WIN" THEN platform$ = "Windows"
    IF MacOSX THEN platform$ = "macOS"
    InfoRow "Executable:  ", "qb (" + NativePath$(COMMAND$(0)) + ")"
    InfoRow "Home:        ", NativePath$(QBNexRoot$) + "  (holds crates and compiler)"
    InfoRow "Output:      ", "next to the source file (without -o)"
    InfoRow "Settings:    ", SettingsFilePath$ + "  (qb -s)"
    InfoRow "Platform:    ", platform$ + " " + LTRIM$(STR$(OS_BITS)) + "-bit"
    InfoRow "License:     ", "GPL-3.0 with the QBNex Compiled Program Exception"
    InfoRow "Owner:       ", "thirawat27"
    InfoRow "Repository:  ", "https://github.com/thirawat27/QBNex"
    InfoRow "Manual:      ", "https://github.com/thirawat27/QBNex/tree/main/docs/manual"
END SUB

SUB ExampleRow (cmd$, desc$)
    'a command line in a 36-column field, then what it does
    PRINT "  ";: PaintCmd cmd$
    TuiColor 248: PRINT SPACE$(36 - LEN(cmd$)) + desc$
    TuiDefault
END SUB

SUB ShowCommandExamples
    _DEST _CONSOLE
    IF os$ = "WIN" THEN exe$ = "hello.exe" ELSE exe$ = "hello"
    HelpHead "Examples:"
    ExampleRow "qb hello.bas", "compile; " + exe$ + " goes next to hello.bas"
    ExampleRow "qb run hello.bas", "compile, then run the program"
    ExampleRow "qb run hello.bas -- a b", "run it with COMMAND$ = " + CHR$(34) + "a b" + CHR$(34)
    ExampleRow "qb hello.bas -o " + exe$, "choose the output file"
    ExampleRow "qb hello.bas -w", "also show warnings"
    ExampleRow "qb hello.bas -Werror", "fail the build on any warning"
    ExampleRow "qb hello.bas -e", "every variable must be declared (DIM)"
    ExampleRow "qb hello.bas -q", "no banner or progress, only problems"
    ExampleRow "qb hello.bas -wq", "-w and -q together"
    ExampleRow "qb hello.bas -m", "no colors (setting NO_COLOR does the same)"
    ExampleRow "qb broken.bas -k", "short diagnostics"
    ExampleRow "qb broken.bas -d", "diagnostics with the lines around them"
    ExampleRow "qb hello.bas -o hello.qir", "write QIR text for qb-web (or --emit-ir)"
    ExampleRow "qb -s", "list the compiler settings"
    ExampleRow "qb fmt --write hello.bas", "format hello.bas in place"
    ExampleRow "qb --info", "show folders, settings file and license"
END SUB

SUB ShowSettingsUsageAndExit (token$)
    TuiColor 210: PRINT "Invalid settings switch: ";
TuiDefault: PRINT token$
    PRINT
    HelpHead "Valid switches:"
    HelpRow "-s:ignorewarnings=true/false", ""
    HelpRow "", "Hide warnings, even with -w or -Werror"
    HelpRow "-s:checkupdates=true/false", ""
    HelpRow "", "Check three times a day, say when a newer release exists"
    HelpRow "-s:debuginfo=true/false", ""
    HelpRow "", "Accepted for old scripts; no effect"
    SYSTEM 1
END SUB

SUB SettingRow (name$, value AS LONG, note$)
    TuiColor 111: PRINT "  " + name$ + SPACE$(15 - LEN(name$));
TuiDefault: PRINT "= ";
    TuiColor 114: IF value THEN PRINT "true "; ELSE PRINT "false";
    TuiColor 248: PRINT "   " + note$
    TuiDefault
END SUB

SUB SettingLine (name$, value AS LONG)
    'one setting read or just changed with -s:<name>[=true|false]
    TuiColor 111: PRINT name$;
TuiDefault: PRINT " = ";
    TuiColor 114: IF value THEN PRINT "true" ELSE PRINT "false"
    TuiDefault
END SUB

SUB HandleSettingsSwitch (token$)
    _DEST _CONSOLE
    PrintCommandLineBanner

    SELECT CASE LCASE$(MID$(token$, 3))
        CASE ""
            TuiColor 111: PRINT "Settings file: ";
TuiDefault: PRINT SettingsFilePath$
            SettingRow "ignorewarnings", (IgnoreWarnings), "hide warnings, even with -w or -Werror"
            SettingRow "debuginfo", (compilerdebuginfo), "kept for old scripts; no effect"
            SettingRow "checkupdates", CheckUpdatesEnabled%, "check three times a day, say when a newer release exists"
            PRINT
            TuiColor 248: PRINT "Change one with -s:<name>=true or -s:<name>=false."
            TuiDefault
            SYSTEM
        CASE ":ignorewarnings"
            SettingLine "ignorewarnings", (IgnoreWarnings)
            SYSTEM
        CASE ":ignorewarnings=true"
            WriteConfigSetting generalSettingsSection$, "IgnoreWarnings", "True"
            SettingLine "ignorewarnings", -1
            IgnoreWarnings = -1
        CASE ":ignorewarnings=false"
            WriteConfigSetting generalSettingsSection$, "IgnoreWarnings", "False"
            SettingLine "ignorewarnings", 0
            IgnoreWarnings = 0
        CASE ":checkupdates"
            SettingLine "checkupdates", CheckUpdatesEnabled%
            SYSTEM
        CASE ":checkupdates=true"
            WriteConfigSetting generalSettingsSection$, "CheckUpdates", "True"
            SettingLine "checkupdates", -1
        CASE ":checkupdates=false"
            WriteConfigSetting generalSettingsSection$, "CheckUpdates", "False"
            SettingLine "checkupdates", 0
        CASE ":debuginfo"
            SettingLine "debuginfo", (compilerdebuginfo)
            SYSTEM
        CASE ":debuginfo=true"
            SettingLine "debuginfo", -1
            WriteConfigSetting generalSettingsSection$, "DebugInfo", "True" + DebugInfoIniWarning$
            compilerdebuginfo = 1
        CASE ":debuginfo=false"
            SettingLine "debuginfo", 0
            WriteConfigSetting generalSettingsSection$, "DebugInfo", "False" + DebugInfoIniWarning$
            compilerdebuginfo = 0
        CASE ELSE
            ShowSettingsUsageAndExit token$
    END SELECT

    _DEST 0
END SUB

FUNCTION NormalizeCommandToken$ (token$)
    DIM normalized AS STRING

    normalized = LCASE$(token$)
    IF normalized = "-h" OR normalized = "/?" OR normalized = "--help" OR normalized = "/help" THEN normalized = "-?"
    IF normalized = "-v" OR normalized = "--version" OR normalized = "/version" THEN normalized = "-v"
    IF normalized = "-i" OR normalized = "--info" OR normalized = "--about" OR normalized = "/info" OR normalized = "/about" THEN normalized = "-i"
    IF normalized = "-g" OR normalized = "--examples" OR normalized = "--example" OR normalized = "/examples" OR normalized = "/example" THEN normalized = "-g"
    IF normalized = "--verbose-errors" OR normalized = "--detailed-errors" THEN normalized = "-d"
    IF normalized = "--compact-errors" OR normalized = "--compact-diagnostics" THEN normalized = "-k"
    IF normalized = "--warnings-as-errors" OR normalized = "--werror" THEN normalized = "-werror"
    IF normalized = "--run" THEN normalized = "-run"
    'long spellings people try first
    IF normalized = "--output" THEN normalized = "-o"
    IF normalized = "--quiet" THEN normalized = "-q"
    IF normalized = "--warnings" THEN normalized = "-w"
    IF normalized = "--explicit" THEN normalized = "-e"
    IF normalized = "--no-color" OR normalized = "--no-colour" OR normalized = "--monochrome" THEN normalized = "-m"
    IF normalized = "--settings" THEN normalized = "-s"
    IF normalized = "--ir" THEN normalized = "-ir"
    IF normalized = "--emit-ir" THEN normalized = "-irtext"
    IF normalized = "--native" THEN normalized = "-native"
    IF normalized = "--desktop-file" THEN normalized = "-desktop"

    NormalizeCommandToken$ = normalized
END FUNCTION

'the switches and settings that change this build, for the line under the banner, so each
'one shows that it was taken (empty: none). -q has no banner and -m shows by itself.
FUNCTION ActiveOptionsText$ (sep$)
    DIM r$
    IF ShowWarnings THEN r$ = r$ + sep$ + "-w show warnings"
    IF WarningsAsErrors THEN r$ = r$ + sep$ + "-Werror warnings stop the build"
    IF optionexplicit_cmd THEN r$ = r$ + sep$ + "-e OPTION _EXPLICIT"
    IF DiagnosticNeighborLines > 0 THEN r$ = r$ + sep$ + "-d errors with the lines around them"
    IF VerboseMode = 0 THEN r$ = r$ + sep$ + "-k compact errors"
    IF LEN(outputfile_cmd$) THEN r$ = r$ + sep$ + "-o " + outputfile_cmd$
    IF IrEmitText THEN r$ = r$ + sep$ + "--emit-ir QIR text"
    IF NativeWanted THEN r$ = r$ + sep$ + "--native machine code"
    IF RunAfterBuild THEN r$ = r$ + sep$ + "--run run after the build"
    IF IgnoreWarnings THEN r$ = r$ + sep$ + "ignorewarnings=true (qb -s)"
    ActiveOptionsText$ = MID$(r$, LEN(sep$) + 1)
END FUNCTION

'one program argument for the shell: "..." on Windows (the quoting rules the Rust
'programs qb starts read), '...' elsewhere.
'SHELL on Windows goes through cmd /c, which ends a quoted part at every " it sees and
'ignores the \ before it: an argument a"&calc written as "a\"&calc" ran calc. A quote in
'the argument is written as "" instead (Rust and the C runtime read "" inside quotes as
'one "), so cmd sees the quote close and open again and the rest of the argument stays
'between quotes, where & | < > ^ ( ) are plain characters.
FUNCTION ShellArg$ (a$)
    DIM r$, k AS LONG, bs AS LONG, c$
    IF os$ <> "WIN" THEN ShellArg$ = QuotedFilename$(a$): EXIT FUNCTION
    r$ = CHR$(34)
    FOR k = 1 TO LEN(a$)
        c$ = MID$(a$, k, 1)
        IF c$ = "\" THEN
            bs = bs + 1
        ELSEIF c$ = CHR$(34) THEN
            'backslashes before a quote are doubled, and the quote is doubled
            r$ = r$ + STRING$(bs * 2, "\") + c$ + c$: bs = 0
        ELSE
            r$ = r$ + STRING$(bs, "\") + c$: bs = 0
        END IF
    NEXT
    'backslashes at the end are doubled, so the closing quote stays a quote (C:\dir\)
    r$ = r$ + STRING$(bs * 2, "\") + CHR$(34)
    'SHELL runs cmd /c, which replaces %NAME% even between quotes: each % leaves the
    'quotes as "^%" (cmd drops the ^, and the program still reads one argument, as
    '"a"%"b" is a%b). Between two such % signs cmd sees a name with " and ^ in it, which
    'is no variable, so nothing is replaced.
    k = INSTR(r$, "%")
    DO WHILE k
        r$ = LEFT$(r$, k - 1) + CHR$(34) + "^%" + CHR$(34) + MID$(r$, k + 1)
        k = INSTR(k + 4, r$, "%")
    LOOP
    ShellArg$ = r$
END FUNCTION

'qb run: what qb itself prints (banner, diagnostics, "Running ...") goes to stderr, so that
'the program's output is alone on stdout (qb run app.bas > out.txt). onoff -1 switches it on;
'0 gives stdout back, for the program qb starts.
SUB StdErrForMessages (onoff AS LONG)
    IF onoff THEN
        _STDERR ON
    ELSE
        _STDERR OFF
    END IF
END SUB

'qb fmt / qb lsp / qb dap / qb web / qb update: run qb-fmt, qb-lsp, qb-dap, qb-web-pack or qb-update with the arguments after the
'subcommand, and exit with its exit code. On the PATH, qb finds qb.exe before qb.cmd, so
'qb.exe has to do what qb.cmd and the Unix launcher do. The current directory is the
'QBNex folder here (VerifyInternalFolderOrExit): the tool is looked up next to qb, then
'in a cargo build of this checkout, then on the PATH.
SUB RunToolSubcommand (sc$)
    DIM pkg$, exe$, c$, k AS LONG, rc AS LONG
    pkg$ = "qb-" + sc$
    IF sc$ = "web" THEN pkg$ = "qb-web-pack"
    exe$ = FindTool$(pkg$)
    IF LEN(exe$) THEN c$ = ShellArg$(exe$) ELSE c$ = ShellArg$(pkg$)
    FOR k = 2 TO _COMMANDCOUNT
        c$ = c$ + " " + ShellArg$(COMMAND$(k))
    NEXT
    'the tools drop their first argument when it is the subcommand named here (qb.cmd
    'passes it on); it is not passed on from here
    ENVIRON "QBNEX_SUBCOMMAND="
    'the tool reads and writes files relative to the folder qb was started in
    CHDIR _STARTDIR$
    'cmd /c takes away the first and the last quote of a line with several quoted names:
    'a line that starts with two quotes is one the runtime passes as it is
    IF os$ = "WIN" THEN c$ = CHR$(34) + c$ + CHR$(34)
    rc = SHELL(c$)
    IF LEN(exe$) = 0 AND ((os$ = "WIN" AND rc = 9009) OR (os$ <> "WIN" AND rc = 127)) THEN
        CliError "qb: " + pkg$ + " was not found."
        CliHint "Build it with: ", "cargo build --release -p " + pkg$ + " --target-dir target", ""
    END IF
    SYSTEM rc
END SUB

'the full name of tool pkg$ (qb-fmt, qb-update, ...; .exe added on Windows): next to qb,
'then in a cargo build of this checkout (target/release, target/debug, then
'CARGO_TARGET_DIR, whose tools are newer than an installed one on the PATH); "" when it
'is in none of them. The current directory is the QBNex folder (VerifyInternalFolderOrExit).
FUNCTION FindTool$ (pkg$)
    DIM tool$, d$, k AS LONG
    tool$ = pkg$
    IF os$ = "WIN" THEN tool$ = tool$ + ".exe"
    FOR k = 1 TO 3
        SELECT CASE k
            CASE 1: d$ = ""
            CASE 2: d$ = "target" + pathsep$ + "release" + pathsep$
            CASE 3: d$ = "target" + pathsep$ + "debug" + pathsep$
        END SELECT
        IF _FILEEXISTS(d$ + tool$) THEN FindTool$ = QBNexRoot$ + d$ + tool$: EXIT FUNCTION
    NEXT
    d$ = ENVIRON$("CARGO_TARGET_DIR")
    IF LEN(d$) = 0 THEN EXIT FUNCTION
    IF RIGHT$(d$, 1) <> pathsep$ AND RIGHT$(d$, 1) <> "/" THEN d$ = d$ + pathsep$
    IF _FILEEXISTS(d$ + "release" + pathsep$ + tool$) THEN
        FindTool$ = d$ + "release" + pathsep$ + tool$
    ELSEIF _FILEEXISTS(d$ + "debug" + pathsep$ + tool$) THEN
        FindTool$ = d$ + "debug" + pathsep$ + tool$
    END IF
END FUNCTION

'the checkupdates setting: true unless the settings file says false (a missing value is
'true, and reading it writes nothing)
FUNCTION CheckUpdatesEnabled%
    CheckUpdatesEnabled% = (TFStringToBool%(ReadSetting$(ConfigFile$, generalSettingsSection$, "CheckUpdates")) <> 0)
END FUNCTION

'minutes since 1970-01-01 on the local clock (DATE$ is mm-dd-yyyy, TIME$ is hh:mm:ss);
'the update check compares two of these, so the time zone does not matter
FUNCTION LocalMinutes&
    DIM d$, t$, y AS LONG, m AS LONG, dd AS LONG, era AS LONG, yoe AS LONG, doy AS LONG, days AS LONG
    d$ = DATE$: t$ = TIME$
    m = VAL(LEFT$(d$, 2)): dd = VAL(MID$(d$, 4, 2)): y = VAL(MID$(d$, 7, 4))
    IF m <= 2 THEN y = y - 1
    era = y \ 400
    yoe = y - era * 400
    IF m > 2 THEN doy = (153 * (m - 3) + 2) \ 5 + dd - 1 ELSE doy = (153 * (m + 9) + 2) \ 5 + dd - 1
    days = era * 146097 + yoe * 365 + yoe \ 4 - yoe \ 100 + doy - 719468
    LocalMinutes& = days * 1440 + VAL(LEFT$(t$, 2)) * 60 + VAL(MID$(t$, 4, 2))
END FUNCTION

'After a successful build: say when a newer release is known, from the file qb-update
'wrote (no network here), and when that file is eight hours old (three checks a day) start
'qb-update --refresh in the background without waiting for it. Nothing is shown for -q,
'CI, output that is not a terminal, qb run, or -s:checkupdates=false.
SUB ShowUpdateNotice
    DIM f$, fh AS LONG, ln$, p AS LONG, k$, v$, exe$, c$
    DIM checked AS LONG, installed$, newest$, update AS LONG, now AS LONG, fresh AS LONG
    IF QuietMode OR RunAfterBuild THEN EXIT SUB
    IF LEN(ENVIRON$("CI")) THEN EXIT SUB
    IF ENVIRON$("QBNEX_STDOUT_TERMINAL") <> "1" THEN EXIT SUB
    IF CheckUpdatesEnabled% = 0 THEN EXIT SUB
    now = LocalMinutes&
    f$ = QBNexRoot$ + "target" + pathsep$ + "update-check.txt"
    IF _FILEEXISTS(f$) THEN
        fh = FREEFILE
        OPEN f$ FOR INPUT AS #fh
        DO WHILE NOT EOF(fh)
            LINE INPUT #fh, ln$
            p = INSTR(ln$, "=")
            IF p THEN
                k$ = LEFT$(ln$, p - 1): v$ = MID$(ln$, p + 1)
                SELECT CASE k$
                    CASE "checked": checked = VAL(v$)
                    CASE "installed": installed$ = v$
                    CASE "newest": newest$ = v$
                    CASE "update": update = (VAL(v$) = 1)
                END SELECT
            END IF
        LOOP
        CLOSE #fh
        'a stamp of 0 (written by a check run by hand) or one from the future is old
        fresh = (checked > 0 AND now >= checked AND now - checked < 480)
    END IF
    'the answer was worked out for this version: after an update it says nothing
    IF update AND LEN(newest$) AND installed$ = Version$ THEN
        PRINT
        IF MonochromeLoggingMode THEN
            PRINT "A newer QBNex is available: v" + newest$ + " (this is v" + Version$ + "). Update with: qb update"
        ELSE
            TuiColor 222: PRINT "  A newer QBNex is available: v" + newest$;
            TuiColor 248: PRINT "  (this is v" + Version$ + ")  ";
            PaintCmd "qb update": PRINT
        END IF
    END IF
    IF fresh THEN EXIT SUB
    'qb-update is next to qb, or in a cargo build of this checkout
    exe$ = FindTool$("qb-update")
    IF LEN(exe$) = 0 THEN EXIT SUB
    c$ = ShellArg$(exe$) + " --refresh --root " + ShellArg$(QBNexRoot$) + " --stamp " + LTRIM$(STR$(now))
    IF os$ = "WIN" THEN c$ = CHR$(34) + c$ + CHR$(34)
    SHELL _DONTWAIT _HIDE c$
END SUB

'how many one-character edits turn a$ into b$, letter case ignored ("did you mean")
FUNCTION EditDistance& (a$, b$)
    DIM x$, y$, i AS LONG, j AS LONG, m AS LONG, diag AS LONG, up AS LONG, c AS LONG
    x$ = LCASE$(a$): y$ = LCASE$(b$)
    m = LEN(y$)
    REDIM row(0 TO m) AS LONG
    FOR j = 0 TO m: row(j) = j: NEXT
    FOR i = 1 TO LEN(x$)
        diag = row(0): row(0) = i
        FOR j = 1 TO m
            up = row(j)
            c = diag: IF MID$(x$, i, 1) <> MID$(y$, j, 1) THEN c = diag + 1
            IF up + 1 < c THEN c = up + 1
            IF row(j - 1) + 1 < c THEN c = row(j - 1) + 1
            row(j) = c
            diag = up
        NEXT
    NEXT
    EditDistance& = row(m)
END FUNCTION

'the closest of the space-separated words$ to w$: at most two edits away, or a word that
'starts with w$ (--out for --output). "" when none is close.
FUNCTION ClosestWord$ (w$, words$)
    DIM p AS LONG, q AS LONG, c$, best$, bestd AS LONG, d AS LONG
    bestd = 3
    p = 1
    DO WHILE p <= LEN(words$)
        q = INSTR(p, words$, " ")
        IF q = 0 THEN q = LEN(words$) + 1
        c$ = MID$(words$, p, q - p)
        p = q + 1
        IF LEN(c$) THEN
            d = EditDistance&(w$, c$)
            IF LEN(w$) >= 4 AND LCASE$(LEFT$(c$, LEN(w$))) = LCASE$(w$) THEN d = 1
            IF d < bestd THEN bestd = d: best$ = c$
        END IF
    LOOP
    ClosestWord$ = best$
END FUNCTION

SUB ReportUnknownSwitch (raw$)
    DIM s$
    _DEST _CONSOLE
    CliError "Unknown switch: " + raw$
    'one-letter switches are too short to guess from
    IF LEN(raw$) > 2 THEN
        s$ = ClosestWord$(raw$, "--help --version --info --examples --output --run --warnings -Werror --warnings-as-errors --quiet --no-color --verbose-errors --compact-errors --explicit --settings --emit-ir --native --desktop-file")
        IF LEN(s$) THEN CliHint "Did you mean ", s$, "?"
    END IF
    CliHint "Run ", "qb --help", " for usage."
    SYSTEM 1
END SUB

'the source file is not there: say so, and name the .bas file that was probably meant,
'or the ones that are in that folder. isFolder: f$ is a folder (qb sub), so its own
'.bas files are listed.
SUB ReportMissingSource (f$, isFolder AS LONG)
    DIM typed$, dir$, nm$, listing$, e$, best$, names$, p AS LONG, q AS LONG, n AS LONG
    DIM d AS LONG, bestd AS LONG, allowed AS LONG
    _DEST _CONSOLE
    IF isFolder THEN
        CliError f$ + " is a folder, not a source file"
        typed$ = f$
        IF RIGHT$(typed$, 1) <> "/" AND RIGHT$(typed$, 1) <> "\" THEN typed$ = typed$ + pathsep$
        nm$ = ""
    ELSE
        CliError "Cannot find the source file: " + f$
        CommandWordHint LCASE$(RemoveFileExtension$(f$))
        typed$ = getfilepath$(f$)
        nm$ = MID$(f$, LEN(typed$) + 1)
    END IF
    'a short name is close only one edit away: sub was taken for gui.bas
    allowed = 2
    IF LEN(RemoveFileExtension$(nm$)) <= 4 THEN allowed = 1
    bestd = allowed + 1
    dir$ = typed$
    IF IsAbsolutePath%(dir$) = 0 THEN dir$ = JoinPath$(_STARTDIR$, dir$)
    IF RIGHT$(dir$, 1) <> "/" AND RIGHT$(dir$, 1) <> "\" THEN dir$ = dir$ + pathsep$
    IF _DIREXISTS(dir$) = 0 THEN
        CliError "The folder does not exist: " + typed$
        SYSTEM 1
    END IF
    'the folder's .bas files (dir's *.bas matches every letter case on Windows)
    IF os$ = "WIN" THEN
        listing$ = FolderListing$(dir$, "*.bas", -1)
    ELSE
        listing$ = FolderListing$(dir$, "*.bas *.BAS *.Bas", -1)
    END IF
    p = 1
    DO WHILE p <= LEN(listing$)
        q = INSTR(p, listing$, CHR$(10))
        IF q = 0 THEN q = LEN(listing$) + 1
        e$ = MID$(listing$, p, q - p)
        p = q + 1
        IF RIGHT$(e$, 1) = CHR$(13) THEN e$ = LEFT$(e$, LEN(e$) - 1)
        IF LEN(e$) THEN
            n = n + 1
            IF n <= 6 THEN names$ = names$ + "  " + typed$ + e$ + CHR$(10)
            IF n = 7 THEN names$ = names$ + "  ..." + CHR$(10)
            'the closest name, with or without .bas (qb helo)
            IF LEN(nm$) THEN
                d = EditDistance&(nm$, e$)
                IF EditDistance&(RemoveFileExtension$(nm$), RemoveFileExtension$(e$)) < d THEN d = EditDistance&(RemoveFileExtension$(nm$), RemoveFileExtension$(e$))
                IF d < bestd THEN bestd = d: best$ = e$
            END IF
        END IF
    LOOP
    IF LEN(best$) THEN
        CliHint "Did you mean ", typed$ + best$, "?"
    ELSEIF n THEN
        IF isFolder THEN HelpHead "Source files in it:" ELSE HelpHead "Source files in that folder:"
        TuiColor 152: PRINT names$;
        TuiDefault
    ELSE
        CliError "There is no .bas file in that folder."
        CliHint "Write a program in any text editor, save it as hello.bas, then run ", "qb run hello.bas", ""
    END IF
    SYSTEM 1
END SUB

'a command of other tools typed where the source file goes (qb help): says what does it here
'and ends qb. Only for a name that is no file, so help.bas still compiles with qb help.
SUB CommandWordHint (word$)
    SELECT CASE word$
        CASE "help", "version", "info", "examples": CliHint "Did you mean ", "qb --" + word$, "?"
        CASE "build", "compile": CliHint "To compile a program, run ", "qb hello.bas", ""
        CASE "new", "init", "add", "install", "remove", "search", "publish": CliHint "Packages have their own tool: ", "qbit " + word$, ""
        CASE ELSE: EXIT SUB
    END SELECT
    SYSTEM 1
END SUB

'-w -q -m -d -k -e, alone or run together (-wq)
SUB ApplyLetterSwitch (c$)
    SELECT CASE c$
        CASE "w": ShowWarnings = -1
        CASE "q": QuietMode = -1
        CASE "m": MonochromeLoggingMode = -1
        CASE "d"
            'the default detail, plus the source lines around each diagnostic
            SetVerboseMode - 1
            DiagnosticNeighborLines = 2
        CASE "k"
            SetVerboseMode 0
            DiagnosticNeighborLines = 0
        CASE "e": optionexplicit_cmd = -1
    END SELECT
END SUB

SUB CliColorSettings (runSubcommand AS LONG)
    'What turns the colors of the messages off
    DIM i AS LONG, termVar$
    'NO_COLOR (no-color.org): any non-empty value turns colors off, like -m
    IF LEN(ENVIRON$("NO_COLOR")) THEN MonochromeLoggingMode = -1
    'output going to a pipe, a file or a CI log gets no color escape sequences; qb run
    'writes its messages to stderr
    termVar$ = "QBNEX_STDOUT_TERMINAL"
    IF runSubcommand THEN termVar$ = "QBNEX_STDERR_TERMINAL"
    IF ENVIRON$(termVar$) <> "1" THEN MonochromeLoggingMode = -1
    '-m anywhere on the line, also after -h, -i, -g or -s, which print before the
    'arguments are read up to it
    FOR i = 1 TO _COMMANDCOUNT
        IF COMMAND$(i) = "--" THEN EXIT FOR
        IF LCASE$(COMMAND$(i)) = "-m" THEN MonochromeLoggingMode = -1
    NEXT i
END SUB

SUB CollectRunArgs (first AS LONG)
    'The arguments from number first on are for the program that runs after the build
    DIM k AS LONG
    FOR k = first TO _COMMANDCOUNT
        RunArgs$ = RunArgs$ + " " + ShellArg$(COMMAND$(k))
        IF INSTR(COMMAND$(k), " ") OR LEN(COMMAND$(k)) = 0 THEN
            RunArgsShown$ = RunArgsShown$ + " " + CHR$(34) + COMMAND$(k) + CHR$(34)
        ELSE
            RunArgsShown$ = RunArgsShown$ + " " + COMMAND$(k)
        END IF
    NEXT
END SUB

FUNCTION CliSwitchName$ (token$)
    'A switch is its letter alone: -emit-ir was taken for -e, and -O2 took the next
    'word (the source file) as the name after -o. Longer ones: -ir, -irtext, -s:name.
    DIM sw$
    sw$ = LCASE$(LEFT$(token$, 2))
    IF LEN(token$) > 2 AND LEFT$(token$, 1) = "-" THEN
        IF token$ <> "-ir" AND token$ <> "-irtext" AND sw$ <> "-s" THEN sw$ = ""
        IF token$ = "-werror" OR token$ = "-run" OR token$ = "-desktop" OR token$ = "-native" THEN sw$ = token$
    END IF
    CliSwitchName$ = sw$
END FUNCTION

SUB CheckOutputName (outName$)
    'Ends the compiler when outName$, the word after -o, is no file name
    IF LEN(outName$) = 0 THEN
        CliError "Missing file name after -o"
        CliHint "Run ", "qb --help", " for usage."
        SYSTEM 1
    END IF
    'qb x.bas -o -q wrote -q.exe and dropped -q; a name that starts with - is
    'written .\-name (./-name)
    IF LEFT$(outName$, 1) = "-" THEN
        CliError "Missing file name after -o: " + outName$ + " is a switch"
        CliHint "For a file whose name starts with -, write ", "." + pathsep$ + outName$, ""
        SYSTEM 1
    END IF
END SUB

FUNCTION IsSwitchWord% (rawtoken$, token$)
    'a switch starts with "-" (or "/" on Windows); on macOS/Linux "/..." is an absolute path,
    'and an existing file is always a path
    DIM path$
    IF LEFT$(token$, 1) <> "-" AND (LEFT$(token$, 1) <> "/" OR os$ <> "WIN") THEN EXIT FUNCTION
    '(qb works in its own folder: the name is relative to the one it was started in)
    IF IsAbsolutePath%(rawtoken$) THEN path$ = rawtoken$ ELSE path$ = JoinPath$(_STARTDIR$, rawtoken$)
    IsSwitchWord% = (_FILEEXISTS(path$) = 0)
END FUNCTION

SUB ApplyJoinedSwitches (rawtoken$, token$)
    'one-letter switches run together: -wq is -w -q; anything else is an unknown switch
    DIM k AS LONG, known AS LONG
    known = (LEFT$(token$, 1) = "-" AND LEN(token$) > 2)
    FOR k = 2 TO LEN(token$)
        IF INSTR("wqmdke", MID$(token$, k, 1)) = 0 THEN known = 0
    NEXT
    IF known = 0 THEN ReportUnknownSwitch rawtoken$
    FOR k = 2 TO LEN(token$)
        ApplyLetterSwitch MID$(token$, k, 1)
    NEXT
END SUB

SUB CliSecondSourceFile (firstName$, secondName$)
    CliError "Only one source file can be compiled: " + firstName$ + " and " + secondName$
    CommandWordHint LCASE$(firstName$)
    PRINT "To pass arguments to the program, put them after --:"
    CliHint "  ", "qb run " + firstName$ + " -- " + secondName$, ""
    SYSTEM 1
END SUB

SUB CliNote (text$)
    'a note in the gray of the help's notes
    IF QuietMode THEN EXIT SUB
    TuiColor 248: PRINT "Note: " + text$
    TuiDefault
END SUB

FUNCTION ParseCMDLineArgs$ ()
    DIM PassedFileName$, firstArg AS LONG, runSubcommand AS LONG, noEffect$

    'qb fmt / lsp / dap go to the tools; qb run <file> builds and runs; everything else
    'is for the compiler
    firstArg = 1
    IF _COMMANDCOUNT >= 1 THEN
        SELECT CASE LCASE$(COMMAND$(1))
            CASE "fmt", "lsp", "dap", "web", "update": RunToolSubcommand LCASE$(COMMAND$(1))
            CASE "run": runSubcommand = -1: RunAfterBuild = -1: firstArg = 2: StdErrForMessages - 1
        END SELECT
    END IF

    CliColorSettings runSubcommand

    FOR i = firstArg TO _COMMANDCOUNT
        'everything after -- is for the program, which then runs after the build
        IF COMMAND$(i) = "--" THEN
            CollectRunArgs i + 1
            RunAfterBuild = -1
            cmdlineswitch = -1
            EXIT FOR
        END IF
        token$ = NormalizeCommandToken$(COMMAND$(i))
        sw$ = CliSwitchName$(token$)
        SELECT CASE sw$
            CASE "-run"
                RunAfterBuild = -1
                cmdlineswitch = -1
            CASE "-native"
                NativeWanted = -1
                cmdlineswitch = -1
            CASE "-desktop"
                'only Linux desktops read .desktop files; elsewhere a note says it did nothing
                IF os$ = "LNX" AND MacOSX = 0 THEN DesktopFileWanted = -1 ELSE desktopIgnored = -1
                cmdlineswitch = -1
            CASE "-?"
                ShowCommandLineHelp
                SYSTEM
            CASE "-v"
                _DEST _CONSOLE
                PrintVersionLine
                SYSTEM
            CASE "-i"
                IF LCASE$(token$) = "-ir" THEN
                    cmdlineswitch = -1 'not in the help; accepted for old scripts: QIR is the only output
                ELSEIF LCASE$(token$) = "-irtext" THEN
                    IrEmitText = -1 'write the QIR text (qb-web) instead of an executable
                    cmdlineswitch = -1
                ELSE
                    ShowProjectInfo
                    SYSTEM
                END IF
            CASE "-g"
                ShowCommandExamples
                SYSTEM
            CASE "-c", "-x", "-p", "-z"
                'QB64 switches that change nothing here (compiling is what qb always does,
                'it always prints to the console and nothing is precompiled): not in the help,
                'but accepted so old build scripts keep working; a note says they did nothing
                noEffect$ = noEffect$ + " " + COMMAND$(i)
                cmdlineswitch = -1
            CASE "-o"
                CheckOutputName COMMAND$(i + 1)
                outputfile_cmd$ = COMMAND$(i + 1): i = i + 1
                cmdlineswitch = -1
            CASE "-w", "-q", "-m", "-d", "-k", "-e"
                ApplyLetterSwitch MID$(sw$, 2, 1)
                cmdlineswitch = -1
            CASE "-werror"
                SetWarningsAsErrors - 1
                cmdlineswitch = -1
            CASE "-s"
                HandleSettingsSwitch token$
                'set here: the one in HandleSettingsSwitch is that SUB's own variable, so
                '-s:name=value went on to the "no source file" help and exit code 1
                settingsMode = -1
            CASE "-l"
                CliError "The -l switch is no longer supported in the CLI compiler."
                SYSTEM 1
            CASE ELSE
                IF IsSwitchWord%(COMMAND$(i), token$) THEN
                    ApplyJoinedSwitches COMMAND$(i), token$
                    cmdlineswitch = -1
                ELSEIF PassedFileName$ = "" THEN
                    PassedFileName$ = COMMAND$(i)
                ELSE
                    CliSecondSourceFile PassedFileName$, COMMAND$(i)
                END IF
        END SELECT
    NEXT i

    IF LEN(noEffect$) THEN CliNote "QB64 switch(es)" + noEffect$ + " have no effect in qb (it always builds an executable)."
    IF desktopIgnored THEN CliNote "--desktop-file writes a Linux .desktop file; it has no effect on this system."

    'the ignorewarnings setting hides warnings, also the ones -Werror would block on
    IF IgnoreWarnings THEN SetWarningsAsErrors 0

    'qb run / --run / --: qb's own messages go to stderr (StdErrForMessages), so no colors
    'when stderr is no terminal either
    IF RunAfterBuild THEN
        IF ENVIRON$("QBNEX_STDERR_TERMINAL") <> "1" THEN MonochromeLoggingMode = -1
        StdErrForMessages - 1
    END IF

    IF LEN(PassedFileName$) THEN
        ParseCMDLineArgs$ = PassedFileName$
    ELSEIF runSubcommand OR LEN(RunArgs$) THEN
        CliHint "Name the source file to build and run, for example:  ", "qb run hello.bas", ""
        SYSTEM 1
    ELSE
        IF cmdlineswitch = 0 AND settingsMode = -1 THEN SYSTEM
    END IF
END FUNCTION
