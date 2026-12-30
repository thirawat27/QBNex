' Writes the program: the QIR file, the executable and what goes with it (part of qbnex.bas)

'Marks the functions the program can reach (IrFnUsed): from main, SUB _GL and the code at
'the end, through every call and _OFFSET(name). The rest is left out of the program: a
'module brings all its procedures, and every one was parsed and compiled at each start.
SUB IrMarkUsed
    DIM size AS LONG, i AS LONG, k AS LONG, n AS LONG, p AS LONG, q AS LONG, part AS LONG, t$, nm$, b$
    REDIM IrFnUsed(1 TO IrFnN) AS LONG
    REDIM todo(1 TO IrFnN) AS LONG
    size = 64
    DO WHILE size < IrFnN * 2: size = size * 2: LOOP
    REDIM slots(0 TO size - 1) AS LONG
    FOR i = 1 TO IrFnN
        k = IrNameHash&(IrFnName(i), size)
        DO WHILE slots(k): k = (k + 1) MOD size: LOOP
        slots(k) = i
        IF i = 1 OR IrFnName(i) = "SUB__GL" THEN
            n = n + 1: todo(n) = i: IrFnUsed(i) = -1
        END IF
    NEXT
    DO WHILE n > 0
        i = todo(n): n = n - 1
        FOR part = 1 TO 4
            'the lines "call [%reg] name ..." and "fnaddr %reg name"
            IF part AND 1 THEN b$ = CHR$(10) + IrFnPro(i) ELSE b$ = CHR$(10) + IrFnBody(i)
            IF part <= 2 THEN t$ = CHR$(10) + "call " ELSE t$ = CHR$(10) + "fnaddr "
            p = INSTR(b$, t$)
            DO WHILE p
                p = p + LEN(t$)
                IF ASC(b$, p) = 37 THEN p = INSTR(p, b$, " ") + 1
                q = p
                DO WHILE ASC(b$, q) > 32: q = q + 1: LOOP
                nm$ = MID$(b$, p, q - p)
                k = IrNameHash&(nm$, size)
                DO WHILE slots(k)
                    IF IrFnName(slots(k)) = nm$ THEN
                        IF IrFnUsed(slots(k)) = 0 THEN n = n + 1: todo(n) = slots(k): IrFnUsed(slots(k)) = -1
                        EXIT DO
                    END IF
                    k = (k + 1) MOD size
                LOOP
                p = INSTR(q, b$, t$)
            LOOP
        NEXT
    LOOP
END SUB

'A statement or function that needs a window is used here. The program needs one only when
'it can reach the procedure around it (IrAutoConsole): a module or package may draw in
'procedures that a console program never calls.
SUB IrNeedsWindow
    IF IrFnCur = 0 THEN AutoConsoleOnlyEligible = 0 ELSE IrFnGui(IrFnCur) = -1
END SUB

'A program that says nothing about its console or window ($CONSOLE, $SCREENHIDE, ...) and
'cannot reach anything that needs a window is a console program (after IrMarkUsed).
'SUB _GL draws in the window, whatever else the program does.
SUB IrAutoConsole
    DIM i AS LONG
    IF AutoConsoleOnlyEligible = 0 OR ConsoleOnly <> 0 THEN EXIT SUB
    FOR i = 1 TO IrFnN
        IF IrFnUsed(i) <> 0 AND (IrFnGui(i) <> 0 OR IrFnName(i) = "SUB__GL") THEN EXIT SUB
    NEXT
    ConsoleOnly = 1: Console = 1: AutoConsoleOnlyActive = -1
END SUB

FUNCTION IrNameHash& (nm$, size AS LONG)
    DIM h AS LONG, i AS LONG
    FOR i = 1 TO LEN(nm$): h = (h * 31 + ASC(nm$, i)) AND &HFFFFFF: NEXT
    IrNameHash& = h MOD size
END FUNCTION

'================================================================ packaging

SUB IrFinish (outExe$)
    'Writes the QIR of the program, makes the executable (or the QIR text) and ends the compiler
    DIM ir$, runner$, outPath$
    IrFlush
    IF IrFailMsg <> "" THEN
        PRINT "QIR: unsupported: " + IrFailMsg
        IF ENVIRON$("QBNEX_IR_DEBUG") = "1" THEN PRINT RIGHT$(IrFnBody(IrFnCur), 600)
        SYSTEM 1
    END IF
    IrMarkUsed
    IrAutoConsole
    '--emit-ir or -o <name>.qir: the QIR text itself (what qb-web runs), no executable
    IF LCASE$(RIGHT$(outExe$, 4)) = ".qir" THEN IrEmitText = -1
    ir$ = tmpdir$ + "program.qir"
    IrWriteProgram ir$

    runner$ = IrRunnerPath$
    IF _FILEEXISTS(runner$) = 0 AND IrEmitText = 0 THEN PRINT "QIR: runner not found: " + runner$: SYSTEM 1
    outPath$ = IrOutputPath$(outExe$)
    IF LCASE$(RIGHT$(outPath$, 4)) = ".qir" THEN IrEmitText = -1
    IF IrEmitText THEN
        IrWriteText ir$, outPath$
        ExitCompilerProcess
    END IF

    'qb prog.bas -o prog.bas replaced the source with the executable; checked before .exe is
    'added too, or on Windows it wrote prog.bas.exe
    IrKeepSource outPath$
    'the name's own extension: a folder called app.exe.d does not make prog an .exe
    IF UCASE$(RIGHT$(outPath$, 4)) <> ".EXE" AND os$ = "WIN" THEN outPath$ = outPath$ + ".exe"
    IrKeepSource outPath$

    IF IrLinkNative%(ir$, runner$, outPath$) THEN SYSTEM 0
    IrWritePacked ir$, runner$, outPath$
    IF QuietMode = 0 THEN ShowBuildComplete outPath$ ELSE ShowWarningSummary
    IF HasErrors% = 0 AND compfailed = 0 THEN IrRunAfterBuild outPath$
    ExitCompilerProcess
END SUB

'Writes the QIR text of the whole program into the file ir$.
SUB IrWriteProgram (ir$)
    DIM fh AS INTEGER, i AS LONG
    fh = FREEFILE
    OPEN ir$ FOR OUTPUT AS #fh
    PRINT #fh, "QIR 1"
    IF IrEmitText AND AutoConsoleOnlyActive THEN
        'QIR text is for qb-web: a page has no terminal, so a program that is console-only
        'only because it draws nothing (not $CONSOLE:ONLY) prints on the page's screen
    ELSEIF ConsoleOnly THEN
        PRINT #fh, "meta console only"
    ELSEIF Console THEN
        PRINT #fh, "meta console"
    END IF
    IF ScreenHide THEN PRINT #fh, "meta screenhide"
    IF JitOff THEN PRINT #fh, "meta jit off"
    'an array used without DIM is name(10): from 1 under OPTION BASE 1 (the run time made it 0 TO 10)
    IF optionbase = 1 THEN PRINT #fh, "meta optionbase 1"
    IF Resize THEN
        '$RESIZE: the user may resize the window; the screen keeps its size, is stretched or smoothed
        IF Resize_Scale = 1 THEN
            PRINT #fh, "meta resize stretch"
        ELSEIF Resize_Scale = 2 THEN
            PRINT #fh, "meta resize smooth"
        ELSE
            PRINT #fh, "meta resize on"
        END IF
    END IF
    PRINT #fh, IrExtMeta;
    IF UseGL THEN
        'SUB _GL: the runner calls this function every frame with a GL context current
        FOR i = 2 TO IrFnN
            IF IrFnName(i) = "SUB__GL" THEN PRINT #fh, "meta glsub SUB__GL"
        NEXT
    END IF
    PRINT #fh, IrMod;
    FOR i = 1 TO IrFnN
        IF IrFnUsed(i) = 0 THEN _CONTINUE
        IF IrFnRet(i) <> "" THEN PRINT #fh, "func " + IrFnName(i) + " -> " + IrFnRet(i) ELSE PRINT #fh, "func " + IrFnName(i)
        PRINT #fh, IrFnHead(i);
        PRINT #fh, IrFnPro(i);
        IF i = 1 AND IrRunN > 0 THEN PRINT #fh, IrRunDispatch$;
        PRINT #fh, IrFnBody(i);
        IF i = 1 THEN PRINT #fh, "end"
        PRINT #fh, "endfunc"
    NEXT
    CLOSE #fh
END SUB

'The runner, which becomes the front of the executable.
FUNCTION IrRunnerPath$
    IF os$ = "WIN" THEN
        IrRunnerPath$ = "crates\engine\exec\bin\windows\qb-exec.exe"
    ELSEIF MacOSX THEN
        IrRunnerPath$ = "crates/engine/exec/bin/macos/qb-exec"
    ELSE
        IrRunnerPath$ = "crates/engine/exec/bin/linux/qb-exec"
    END IF
END FUNCTION

'Where the output goes: outExe$ (from -o), else next to the source file.
FUNCTION IrOutputPath$ (outExe$)
    DIM outPath$, folder$, hint$
    outPath$ = outExe$
    'a relative -o is relative to the folder the compiler was started from (the folder
    'check below looked in the compiler's own folder)
    IF outPath$ <> "" AND IsAbsolutePath%(outPath$) = 0 THEN outPath$ = JoinPath$(_STARTDIR$, outPath$)
    'macOS: -o name.app builds an app bundle, the executable in name.app/Contents/MacOS
    IF MacOSX AND IrEmitText = 0 THEN outPath$ = IrAppBundleExe$(outPath$)
    IF outPath$ = "" THEN
        'a folder of that name (app/ next to app.bas on Linux and macOS) cannot be replaced either
        outPath$ = path.exe$ + file$ + extension$
        hint$ = "Choose another name for the executable with -o <name>"
    ELSE
        folder$ = getfilepath$(outPath$)
    END IF
    IF _DIREXISTS(outPath$) THEN IrOutputFailed "it is a folder: " + outPath$, hint$
    IF LEN(folder$) THEN
        IF _DIREXISTS(folder$) = 0 THEN IrOutputFailed "path not found: " + folder$, ""
    END IF
    IrOutputPath$ = outPath$
END FUNCTION

SUB IrKeepSource (outPath$)
    IF IrSamePath%(outPath$, sourcefile$) THEN IrOutputFailed "it is the source file: " + outPath$, ""
END SUB

SUB IrOutputFailed (why$, hint$)
    PRINT
    PRINT "Can't create output executable - " + why$
    IF LEN(hint$) THEN PRINT hint$
    SYSTEM 1
END SUB

FUNCTION IrFileText$ (path$)
    DIM fh AS INTEGER, t$
    fh = FREEFILE
    OPEN path$ FOR BINARY AS #fh
    t$ = SPACE$(LOF(fh))
    GET #fh,, t$
    CLOSE #fh
    IrFileText$ = t$
END FUNCTION

'The QIR text as the output: outPath$ gets the extension .qir.
SUB IrWriteText (ir$, outPath$)
    DIM fh AS INTEGER, q$
    IF LCASE$(RIGHT$(outPath$, 4)) <> ".qir" THEN
        IF LEN(extension$) THEN
            IF LCASE$(RIGHT$(outPath$, LEN(extension$))) = LCASE$(extension$) THEN outPath$ = LEFT$(outPath$, LEN(outPath$) - LEN(extension$))
        END IF
        'x.exe becomes x.qir on every system
        IF LCASE$(RIGHT$(outPath$, 4)) = ".exe" THEN outPath$ = LEFT$(outPath$, LEN(outPath$) - 4)
        outPath$ = outPath$ + ".qir"
    END IF
    q$ = IrFileText$(ir$)
    IrPrepareOutput outPath$
    fh = FREEFILE
    OPEN outPath$ FOR BINARY AS #fh
    PUT #fh,, q$
    CLOSE #fh
    IF QuietMode = 0 THEN PRINT: PRINT "QIR written: " + outPath$
    ShowWarningSummary
    IF RunAfterBuild THEN PRINT "Not run: --run starts an executable, and QIR text was written"
END SUB

'With the native kit next to the runner, links a standard executable (rust-lld + qb-native).
'0 when there is no kit or the link failed.
FUNCTION IrLinkNative% (ir$, runner$, outPath$)
    DIM kit$, c$, rc AS LONG
    kit$ = LEFT$(runner$, LEN(runner$) - LEN("qb-exec" + extension$)) + "native" + pathsep$ + "kit.txt"
    IF _FILEEXISTS(kit$) = 0 THEN EXIT FUNCTION
    'the linker writes the file: it is removed after the check, so a failed link leaves none
    IrPrepareOutput outPath$
    KILL outPath$
    'ShellArg$: cmd /c would replace %NAME% in a path (QuotedFilename$ only adds quotes)
    c$ = ShellArg$(runner$) + " build " + ShellArg$(ir$) + " -o " + ShellArg$(outPath$) + " --native-link"
    'cmd /c takes away the first and the last quote of a line with several quoted
    'names: one more pair around the whole line is what it removes
    IF os$ = "WIN" THEN c$ = CHR$(34) + c$ + CHR$(34)
    rc = _SHELLHIDE(c$)
    IF rc <> 0 OR _FILEEXISTS(outPath$) = 0 THEN
        IF QuietMode = 0 THEN PRINT "QIR: native link failed, writing the runner with the program"
        EXIT FUNCTION
    END IF
    IrExeResources runner$, outPath$
    IrCopyPackageLibs outPath$
    IF QuietMode = 0 THEN PRINT "QIR: linked " + outPath$: ShowRunHint outPath$
    ShowWarningSummary
    IrRunAfterBuild outPath$
    IrLinkNative% = -1
END FUNCTION

'The executable as the runner with the program's QIR behind it.
SUB IrWritePacked (ir$, runner$, outPath$)
    DIM fh AS INTEGER, q$, r$, z$, l$, front$, runnerDir$
    q$ = IrFileText$(ir$)
    'The front of the executable: the launcher with the runner packed behind it (setup's
    'qb-pack; the launcher unpacks it into a cache folder once), else a copy of the runner.
    'A console-only program that does not use the 3D layer gets the runner built without
    'the GPU back end: it opens no window, so nothing would be drawn on the GPU.
    front$ = runner$
    runnerDir$ = LEFT$(runner$, LEN(runner$) - LEN("qb-exec" + extension$))
    IF _FILEEXISTS(runnerDir$ + "qb-exec.pack") THEN front$ = runnerDir$ + "qb-exec.pack"
    IF ConsoleOnly AND IrUsesGpu%(q$) = 0 AND _FILEEXISTS(runnerDir$ + "qb-exec-lite.pack") THEN front$ = runnerDir$ + "qb-exec-lite.pack"
    r$ = IrFileText$(front$)
    'a window program (no $CONSOLE) is a GUI program on Windows, as `qb-exec build` makes
    'it: a console program would open an empty console next to its window
    IF os$ = "WIN" AND ConsoleOnly = 0 AND Console = 0 THEN IrGuiSubsystem r$
    'the QIR text goes in as a zlib stream (a fifth of its size); the runner inflates it at
    'start-up: <zlib><u64 its length><u64 QIR length>QBNEXIZ0
    z$ = _DEFLATE$(q$)
    IrPrepareOutput outPath$
    fh = FREEFILE
    OPEN outPath$ FOR BINARY AS #fh
    PUT #fh,, r$
    PUT #fh,, z$
    l$ = MKL$(LEN(z$)) + MKL$(0) + MKL$(LEN(q$)) + MKL$(0) + "QBNEXIZ0"
    PUT #fh,, l$
    CLOSE #fh
    IrExeResources runner$, outPath$
    IrCopyPackageLibs outPath$
    IF os$ <> "WIN" THEN SHELL _HIDE "chmod +x " + QuotedFilename$(outPath$)
END SUB

'macOS: for an output path that ends in .app (with or without a slash), makes the bundle's
'folders and returns the path of its executable, name.app/Contents/MacOS/name; AppBundle$ is
'then the bundle. Any other path is returned as it is.
FUNCTION IrAppBundleExe$ (p$)
    DIM b$, nm$, d$
    IrAppBundleExe$ = p$
    b$ = p$
    IF RIGHT$(b$, 1) = "/" THEN b$ = LEFT$(b$, LEN(b$) - 1)
    IF LCASE$(RIGHT$(b$, 4)) <> ".app" OR LEN(b$) <= 4 THEN EXIT FUNCTION
    nm$ = MID$(b$, _INSTRREV(b$, "/") + 1)
    nm$ = LEFT$(nm$, LEN(nm$) - 4)
    IF LEN(nm$) = 0 THEN EXIT FUNCTION
    'the bundle goes into a folder that is there (the check of -o's folder says so otherwise)
    d$ = getfilepath$(b$)
    IF LEN(d$) THEN
        IF _DIREXISTS(d$) = 0 THEN EXIT FUNCTION
    END IF
    IF _FILEEXISTS(b$) THEN EXIT FUNCTION
    ON ERROR GOTO qberror_test
    ioFailed = 0
    IF _DIREXISTS(b$) = 0 THEN MKDIR b$
    IF ioFailed = 0 AND _DIREXISTS(b$ + "/Contents") = 0 THEN MKDIR b$ + "/Contents"
    IF ioFailed = 0 AND _DIREXISTS(b$ + "/Contents/MacOS") = 0 THEN MKDIR b$ + "/Contents/MacOS"
    ON ERROR GOTO qberror
    IF ioFailed THEN
        PRINT
        PRINT "Cannot make the app bundle " + b$ + ": its folder is read-only"
        SYSTEM 1
    END IF
    AppBundle$ = b$
    IrAppBundleExe$ = b$ + "/Contents/MacOS/" + nm$
END FUNCTION

'$EXEICON and $VERSIONINFO: the runner writes the icon and the version information into the
'Windows executable as its resource section; the packed runner and the program after it stay
'as they are. A Linux or macOS executable has no place for either: an app bundle and a
'.desktop file carry them instead (IrUnixResources).
SUB IrExeResources (runner$, exe$)
    DIM fh AS LONG, spec$, errf$, c$, rc AS LONG, m$
    IF os$ <> "WIN" THEN IrUnixResources exe$: EXIT SUB
    IF ExeIconSet = 0 AND VersionInfoSet = 0 THEN EXIT SUB
    spec$ = tmpdir$ + "resources.txt"
    errf$ = tmpdir$ + "resources.err"
    fh = FREEFILE
    OPEN spec$ FOR OUTPUT AS #fh
    IF ExeIconSet THEN PRINT #fh, "icon=" + ExeIconPath$
    IF LEN(viFileVersionNum$) THEN PRINT #fh, "FILEVERSION#=" + viFileVersionNum$
    IF LEN(viProductVersionNum$) THEN PRINT #fh, "PRODUCTVERSION#=" + viProductVersionNum$
    IF LEN(viCompanyName$) THEN PRINT #fh, "CompanyName=" + viCompanyName$
    IF LEN(viFileDescription$) THEN PRINT #fh, "FileDescription=" + viFileDescription$
    IF LEN(viFileVersion$) THEN PRINT #fh, "FileVersion=" + viFileVersion$
    IF LEN(viInternalName$) THEN PRINT #fh, "InternalName=" + viInternalName$
    IF LEN(viLegalCopyright$) THEN PRINT #fh, "LegalCopyright=" + viLegalCopyright$
    IF LEN(viLegalTrademarks$) THEN PRINT #fh, "LegalTrademarks=" + viLegalTrademarks$
    IF LEN(viOriginalFilename$) THEN PRINT #fh, "OriginalFilename=" + viOriginalFilename$
    IF LEN(viProductName$) THEN PRINT #fh, "ProductName=" + viProductName$
    IF LEN(viProductVersion$) THEN PRINT #fh, "ProductVersion=" + viProductVersion$
    IF LEN(viComments$) THEN PRINT #fh, "Comments=" + viComments$
    IF LEN(viWeb$) THEN PRINT #fh, "Web=" + viWeb$
    CLOSE #fh
    IF _FILEEXISTS(errf$) THEN KILL errf$
    c$ = ShellArg$(runner$) + " resources " + ShellArg$(exe$) + " " + ShellArg$(spec$) + " 2> " + ShellArg$(errf$)
    'cmd /c takes away the first and the last quote of a line with several quoted names
    rc = _SHELLHIDE(CHR$(34) + c$ + CHR$(34))
    IF rc = 0 THEN EXIT SUB
    m$ = ""
    IF _FILEEXISTS(errf$) THEN
        fh = FREEFILE
        OPEN errf$ FOR INPUT AS #fh
        IF EOF(fh) = 0 THEN LINE INPUT #fh, m$
        CLOSE #fh
    END IF
    IF LEFT$(m$, 9) = "qb-exec: " THEN m$ = MID$(m$, 10)
    IF m$ = "" THEN m$ = "the runner ended with code " + LTRIM$(STR$(rc))
    PRINT
    PRINT "Cannot give " + exe$ + " its icon and version information: " + m$
    IF _FILEEXISTS(exe$) THEN KILL exe$
    SYSTEM 1
END SUB

'$EXEICON and $VERSIONINFO on macOS and Linux. macOS, -o name.app: the bundle gets
'Contents/Info.plist (name, identifier, versions and copyright from $VERSIONINFO) and the
'icon as Contents/Resources/name.icns. Linux, --desktop-file: name.desktop next to the
'program (Name, Comment, Exec, Icon), with the icon as name.png. Otherwise nothing.
SUB IrUnixResources (exe$)
    DIM nm$, ico$, icon$, fh AS LONG, d$, lf$, ver$, short$, id$, title$
    lf$ = CHR$(10)
    nm$ = MID$(exe$, _INSTRREV(exe$, "/") + 1)
    IF ExeIconSet THEN
        fh = FREEFILE: OPEN ExeIconPath$ FOR BINARY AS #fh: ico$ = SPACE$(LOF(fh)): GET #fh,, ico$: CLOSE #fh
    END IF
    title$ = viProductName$
    IF LEN(title$) = 0 THEN title$ = viFileDescription$
    IF LEN(title$) = 0 THEN title$ = nm$
    IF LEN(AppBundle$) THEN
        IF LEN(ico$) THEN
            icon$ = IconIcns$(ico$)
            IF LEN(icon$) THEN
                IF _DIREXISTS(AppBundle$ + "/Contents/Resources") = 0 THEN MKDIR AppBundle$ + "/Contents/Resources"
                IrWriteFile AppBundle$ + "/Contents/Resources/" + nm$ + ".icns", icon$
            ELSEIF QuietMode = 0 THEN
                PRINT "Note: the $EXEICON file has no image of a size macOS uses (16, 32, 64, 128, 256, 512 or 1024 pixels); the app gets no icon"
            END IF
        END IF
        'version numbers: macOS wants up to three numbers (FILEVERSION# 2,3,0,0 is 2.3.0)
        short$ = IrVersionTriple$(viProductVersionNum$)
        IF LEN(short$) = 0 THEN short$ = IrVersionTriple$(viFileVersionNum$)
        IF LEN(short$) = 0 THEN short$ = "1.0"
        ver$ = IrVersionTriple$(viFileVersionNum$)
        IF LEN(ver$) = 0 THEN ver$ = short$
        id$ = IrBundleIdPart$(viCompanyName$)
        IF LEN(id$) = 0 THEN id$ = "org.qbnex.app" ELSE id$ = "com." + id$
        id$ = id$ + "." + IrBundleIdPart$(nm$)
        d$ = "<?xml version=" + CHR$(34) + "1.0" + CHR$(34) + " encoding=" + CHR$(34) + "UTF-8" + CHR$(34) + "?>" + lf$
        d$ = d$ + "<!DOCTYPE plist PUBLIC " + CHR$(34) + "-//Apple//DTD PLIST 1.0//EN" + CHR$(34) + " " + CHR$(34) + "http://www.apple.com/DTDs/PropertyList-1.0.dtd" + CHR$(34) + ">" + lf$
        d$ = d$ + "<plist version=" + CHR$(34) + "1.0" + CHR$(34) + ">" + lf$ + "<dict>" + lf$
        d$ = d$ + IrPlistKey$("CFBundleDevelopmentRegion", "en")
        d$ = d$ + IrPlistKey$("CFBundleExecutable", nm$)
        d$ = d$ + IrPlistKey$("CFBundleIdentifier", id$)
        d$ = d$ + IrPlistKey$("CFBundleInfoDictionaryVersion", "6.0")
        d$ = d$ + IrPlistKey$("CFBundleName", title$)
        d$ = d$ + IrPlistKey$("CFBundleDisplayName", title$)
        d$ = d$ + IrPlistKey$("CFBundlePackageType", "APPL")
        d$ = d$ + IrPlistKey$("CFBundleShortVersionString", short$)
        d$ = d$ + IrPlistKey$("CFBundleVersion", ver$)
        IF LEN(icon$) THEN d$ = d$ + IrPlistKey$("CFBundleIconFile", nm$ + ".icns")
        IF LEN(viLegalCopyright$) THEN d$ = d$ + IrPlistKey$("NSHumanReadableCopyright", viLegalCopyright$)
        IF LEN(viComments$) THEN d$ = d$ + IrPlistKey$("CFBundleGetInfoString", viComments$)
        d$ = d$ + "  <key>NSHighResolutionCapable</key>" + lf$ + "  <true/>" + lf$
        d$ = d$ + "</dict>" + lf$ + "</plist>" + lf$
        IrWriteFile AppBundle$ + "/Contents/Info.plist", d$
        EXIT SUB
    END IF
    IF DesktopFileWanted = 0 THEN EXIT SUB
    IF LEN(ico$) THEN
        icon$ = IconBestPng$(ico$)
        IF LEN(icon$) THEN IrWriteFile exe$ + ".png", icon$
    END IF
    d$ = "[Desktop Entry]" + lf$ + "Type=Application" + lf$
    d$ = d$ + "Name=" + IrDesktopValue$(title$) + lf$
    IF LEN(viFileDescription$) AND viFileDescription$ <> title$ THEN d$ = d$ + "Comment=" + IrDesktopValue$(viFileDescription$) + lf$
    IF LEN(viProductVersion$) THEN d$ = d$ + "X-Version=" + IrDesktopValue$(viProductVersion$) + lf$
    d$ = d$ + "Exec=" + IrDesktopExec$(exe$) + lf$
    IF LEN(icon$) THEN d$ = d$ + "Icon=" + IrDesktopValue$(exe$ + ".png") + lf$
    'a console program opens in a terminal
    IF ConsoleOnly OR Console THEN d$ = d$ + "Terminal=true" + lf$ ELSE d$ = d$ + "Terminal=false" + lf$
    IrWriteFile exe$ + ".desktop", d$
    SHELL _HIDE "chmod +x " + QuotedFilename$(exe$ + ".desktop")
    IF QuietMode = 0 THEN PRINT "Desktop file: " + exe$ + ".desktop"
END SUB

'writes the bytes d$ as file f$ (replacing it)
SUB IrWriteFile (f$, d$)
    DIM fh AS LONG
    IrPrepareOutput f$
    fh = FREEFILE
    OPEN f$ FOR BINARY AS #fh
    PUT #fh,, d$
    CLOSE #fh
END SUB

'"2,3,0,0" ($VERSIONINFO:FILEVERSION#) as "2.3.0"; "" when it has no number
FUNCTION IrVersionTriple$ (v$)
    DIM r$, p AS LONG, q AS LONG, n AS LONG, part$
    p = 1
    DO WHILE p <= LEN(v$) AND n < 3
        q = INSTR(p, v$, ","): IF q = 0 THEN q = LEN(v$) + 1
        part$ = LTRIM$(RTRIM$(MID$(v$, p, q - p)))
        IF LEN(part$) = 0 THEN EXIT DO
        IF n THEN r$ = r$ + "."
        r$ = r$ + LTRIM$(STR$(VAL(part$)))
        n = n + 1
        p = q + 1
    LOOP
    IrVersionTriple$ = r$
END FUNCTION

'a part of a bundle identifier: letters, digits and - only (other characters become -),
'in lower case
FUNCTION IrBundleIdPart$ (s$)
    DIM r$, i AS LONG, c$
    FOR i = 1 TO LEN(s$)
        c$ = LCASE$(MID$(s$, i, 1))
        IF (c$ >= "a" AND c$ <= "z") OR (c$ >= "0" AND c$ <= "9") THEN r$ = r$ + c$ ELSE r$ = r$ + "-"
    NEXT
    IrBundleIdPart$ = r$
END FUNCTION

'one <key>/<string> pair of Info.plist, the text with & < > escaped
FUNCTION IrPlistKey$ (k$, v$)
    DIM r$, i AS LONG, c$
    FOR i = 1 TO LEN(v$)
        c$ = MID$(v$, i, 1)
        SELECT CASE c$
            CASE "&": r$ = r$ + "&amp;"
            CASE "<": r$ = r$ + "&lt;"
            CASE ">": r$ = r$ + "&gt;"
            CASE ELSE: r$ = r$ + c$
        END SELECT
    NEXT
    IrPlistKey$ = "  <key>" + k$ + "</key>" + CHR$(10) + "  <string>" + r$ + "</string>" + CHR$(10)
END FUNCTION

'a .desktop value: one line, with \ written \\
FUNCTION IrDesktopValue$ (v$)
    DIM r$, i AS LONG, c$
    FOR i = 1 TO LEN(v$)
        c$ = MID$(v$, i, 1)
        IF c$ = "\" THEN
            r$ = r$ + "\\"
        ELSEIF c$ = CHR$(10) OR c$ = CHR$(13) THEN
            r$ = r$ + " "
        ELSE
            r$ = r$ + c$
        END IF
    NEXT
    IrDesktopValue$ = r$
END FUNCTION

'the Exec= value for program path p$: quoted, with " ` $ \ escaped and % doubled, as the
'Desktop Entry specification says
FUNCTION IrDesktopExec$ (p$)
    DIM r$, i AS LONG, c$
    FOR i = 1 TO LEN(p$)
        c$ = MID$(p$, i, 1)
        SELECT CASE c$
            CASE CHR$(34), "`", "$", "\": r$ = r$ + "\" + c$
            CASE "%": r$ = r$ + "%%"
            CASE ELSE: r$ = r$ + c$
        END SELECT
    NEXT
    'a backslash in a .desktop value is itself escaped once more
    IrDesktopExec$ = IrDesktopValue$(CHR$(34) + r$ + CHR$(34))
END FUNCTION

'The native libraries of the installed packages the program imports go next to exe$: a
'DECLARE DYNAMIC LIBRARY of a package module is looked for in the executable's folder first,
'so the program runs there and can be handed on as that folder. A library already there and
'the same is left alone; one in use (the program still running) stops the build.
SUB IrCopyPackageLibs (exe$)
    DIM used$, p AS LONG, pv$, nm$, v$, dir$, idx$, l$, q AS LONG
    DIM src$, dst$, out$, a$, b$, fh AS LONG, n AS LONG, libKey$, libNames$, same AS LONG, dup AS LONG
    IF LEN(stdlibPackagesUsed$) < 2 THEN EXIT SUB
    out$ = getfilepath$(exe$)
    used$ = MID$(stdlibPackagesUsed$, 2)
    p = 1
    DO WHILE p <= LEN(used$)
        pv$ = StdLib_NextPart$(used$, p, "@")
        nm$ = StdLib_IndexField$(pv$, 1): v$ = StdLib_IndexField$(pv$, 2)
        dir$ = StdLib_PackageDir$(nm$, v$)
        idx$ = StdLib_ReadLines$(dir$ + "index.txt")
        q = 1
        DO WHILE q <= LEN(idx$)
            l$ = StdLib_NextPart$(idx$, q, CHR$(10))
            IF StdLib_IndexField$(l$, 1) <> "lib" THEN _CONTINUE
            'only a file inside the package folder is copied next to the program
            IF StdLib_PackagePathOk%(StdLib_IndexField$(l$, 2)) = 0 THEN
                PRINT
                PRINT "Package " + nm$ + " " + v$ + " has a damaged index.txt (library path " + StdLib_IndexField$(l$, 2) + "): run  qbit install " + nm$ + "  again"
                SYSTEM 1
            END IF
            src$ = StdLib_PackageFile$(dir$, StdLib_IndexField$(l$, 2))
            IF _FILEEXISTS(src$) = 0 THEN
                PRINT
                PRINT "Package " + nm$ + " " + v$ + " is missing " + src$ + ": run  qbit install " + nm$ + "  again"
                SYSTEM 1
            END IF
            dst$ = out$ + MID$(src$, _INSTRREV(src$, pathsep$) + 1)
            ON ERROR GOTO qberror_test
            ioFailed = 0
            fh = FREEFILE: OPEN src$ FOR BINARY AS #fh
            IF ioFailed = 0 THEN a$ = SPACE$(LOF(fh)): GET #fh,, a$: CLOSE #fh
            ON ERROR GOTO qberror
            IF ioFailed THEN
                PRINT
                PRINT "Cannot read " + src$ + " of package " + nm$ + " " + v$ + ": run  qbit install " + nm$ + "  again"
                SYSTEM 1
            END IF
            libKey$ = CHR$(0) + MID$(src$, _INSTRREV(src$, pathsep$) + 1) + CHR$(0)
            IF os$ = "WIN" THEN libKey$ = UCASE$(libKey$)
            dup = (INSTR(libNames$, libKey$) > 0)
            libNames$ = libNames$ + libKey$
            IF _FILEEXISTS(dst$) THEN
                'a file of another size differs: no need to read it
                same = 0
                fh = FREEFILE: OPEN dst$ FOR BINARY AS #fh
                IF LOF(fh) = LEN(a$) THEN b$ = SPACE$(LOF(fh)): GET #fh,, b$: same = (a$ = b$)
                CLOSE #fh
                b$ = ""
                IF same THEN _CONTINUE
            END IF
            'another package the program uses put a different library of this name there
            IF dup THEN
                PRINT
                PRINT "Two packages the program uses have different libraries named " + MID$(src$, _INSTRREV(src$, pathsep$) + 1) + " (the second is in " + nm$ + " " + v$ + "): only one can go next to the program"
                SYSTEM 1
            END IF
            'a different file of this name is replaced: say so, it may be one of the user's own
            IF _FILEEXISTS(dst$) AND QuietMode = 0 THEN PRINT "Replaced " + dst$ + " with the library of " + nm$ + " " + v$
            IrPrepareOutput dst$
            ON ERROR GOTO qberror_test
            ioFailed = 0
            fh = FREEFILE: OPEN dst$ FOR BINARY AS #fh
            IF ioFailed = 0 THEN PUT #fh,, a$: CLOSE #fh
            ON ERROR GOTO qberror
            IF ioFailed THEN
                PRINT
                PRINT "Cannot write " + dst$ + " (is the disk full?)"
                SYSTEM 1
            END IF
            n = n + 1
        LOOP
    LOOP
    IF n > 0 AND QuietMode = 0 THEN PRINT "Copied the libraries of the packages it uses next to it"
END SUB

'--run: start the executable just built, from the folder qb was started in, and leave with
'its exit code. The build files are closed first, so the build folder is free while it runs.
SUB IrRunAfterBuild (exe$)
    DIM c$, rc AS LONG, k AS LONG
    IF RunAfterBuild = 0 THEN EXIT SUB
    CleanupErrorHandler
    FOR k = 1 TO 255: CLOSE k: NEXT
    CHDIR _STARTDIR$
    c$ = ShellArg$(exe$) + RunArgs$
    IF os$ = "WIN" THEN c$ = CHR$(34) + c$ + CHR$(34)
    IF QuietMode = 0 THEN
        TuiColor 111: PRINT "Running " + exe$ + RunArgsShown$
TuiDefault: PRINT
    END IF
    'the program writes to the real stdout; qb's own lines stay on stderr
    StdErrForMessages 0
    rc = SHELL(c$)
    StdErrForMessages - 1
    IF QuietMode = 0 THEN
        PRINT
        TuiColor 248: PRINT "Program ended, exit code " + LTRIM$(STR$(rc))
        TuiDefault
    END IF
    SYSTEM rc
END SUB

'Removes the old output path$ and creates it empty, so a file that cannot be written (the
'old executable still running, a read-only file or folder) ends the build with a message
'that says so, not with an internal compiler error. A running executable cannot be deleted on
'Windows but can be renamed: it is moved to path$.old (removed by the next build once that
'copy has ended), so a program still open does not stop the build.
SUB IrPrepareOutput (path$)
    DIM fh AS LONG
    ON ERROR GOTO qberror_test
    ioFailed = 0
    IF _FILEEXISTS(path$ + ".old") THEN KILL path$ + ".old"
    ioFailed = 0
    IF _FILEEXISTS(path$) THEN KILL path$
    IF ioFailed <> 0 AND os$ = "WIN" THEN
        IF _FILEEXISTS(path$ + ".old") = 0 THEN ioFailed = 0: NAME path$ AS path$ + ".old"
    END IF
    IF ioFailed = 0 THEN
        fh = FREEFILE
        OPEN path$ FOR BINARY AS #fh
        IF ioFailed = 0 THEN CLOSE #fh
    END IF
    ON ERROR GOTO qberror
    IF ioFailed THEN
        PRINT
        PRINT "Cannot write " + path$ + ": the file is in use (is the program still running?), or it or its folder is read-only"
        SYSTEM 1
    END IF
END SUB

'True when the QIR text calls the 3D layer (the _MESH*, _DRAW3D, _CAMERA*, _LIGHT*, _SHADER*
'and _LOADMODEL keywords of crates/engine/exec/src/rt/scene3d.rs, _GPU3D, _DEPTHBUFFER and
'_MAPTRIANGLE): only the runner with the GPU back end draws it. A name is matched by its
'start, so a new keyword of the same family is found too.
FUNCTION IrUsesGpu% (q$)
    DIM l$, n$, p AS LONG, e AS LONG
    l$ = "mesh draw3d camera ambient light clear3d gpu3d shader loadmodel maptriangle depthbuffer freemesh freelight freeshader "
    p = 1
    DO
        e = INSTR(p, l$, " ")
        IF e = 0 THEN EXIT DO
        n$ = MID$(l$, p, e - p)
        'runtime names are func__<name> / sub__<name>; a program's own names are upper case
        IF INSTR(q$, "__" + n$) THEN IrUsesGpu% = -1: EXIT FUNCTION
        p = e + 1
    LOOP
END FUNCTION

'Marks the Windows executable exe$ as a GUI program: the PE subsystem field (3 console,
'2 GUI) is 4 + 20 + 68 bytes after the "PE"+0+0 signature, whose offset is at &H3C.
SUB IrGuiSubsystem (exe$)
    DIM pe AS LONG
    IF LEN(exe$) < &H40 THEN EXIT SUB
    IF LEFT$(exe$, 2) <> "MZ" THEN EXIT SUB
    pe = CVL(MID$(exe$, &H3D, 4))
    IF pe <= 0 OR pe + 94 > LEN(exe$) THEN EXIT SUB
    IF MID$(exe$, pe + 1, 4) <> "PE" + CHR$(0) + CHR$(0) THEN EXIT SUB
    IF CVI(MID$(exe$, pe + 93, 2)) = 3 THEN MID$(exe$, pe + 93, 2) = MKI$(2)
END SUB
