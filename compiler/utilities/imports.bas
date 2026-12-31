FUNCTION StdLib_NormalizeImportKey$ (module$)
    DIM importKey AS STRING
    DIM importChar AS STRING
    DIM resultText AS STRING

    importKey = LCASE$(LTRIM$(RTRIM$(module$)))
    IF LEN(importKey) = 0 THEN EXIT FUNCTION

    DO WHILE LEFT$(importKey, 7) = "stdlib."
        importKey = MID$(importKey, 8)
    LOOP
    IF LEFT$(importKey, 7) = "stdlib\" THEN importKey = MID$(importKey, 8)
    IF LEFT$(importKey, 7) = "stdlib/" THEN importKey = MID$(importKey, 8)

    IF RIGHT$(importKey, 4) = ".bas" THEN importKey = LEFT$(importKey, LEN(importKey) - 4)

    FOR i = 1 TO LEN(importKey)
        importChar = MID$(importKey, i, 1)
        IF importChar = "\" OR importChar = "/" THEN importChar = "."
        resultText = resultText + importChar
    NEXT

    DO WHILE INSTR(resultText, "..")
        i = INSTR(resultText, "..")
        resultText = LEFT$(resultText, i - 1) + RIGHT$(resultText, LEN(resultText) - i)
    LOOP

    IF LEFT$(resultText, 1) = "." THEN resultText = MID$(resultText, 2)
    IF RIGHT$(resultText, 1) = "." THEN resultText = LEFT$(resultText, LEN(resultText) - 1)

    StdLib_NormalizeImportKey$ = resultText
END FUNCTION

FUNCTION StdLib_ImportPath$ (module$)
    DIM normalizedKey AS STRING
    DIM relativeModulePath AS STRING
    DIM importChar AS STRING

    normalizedKey = StdLib_NormalizeImportKey$(module$)
    IF LEN(normalizedKey) = 0 THEN EXIT FUNCTION

    FOR i = 1 TO LEN(normalizedKey)
        importChar = MID$(normalizedKey, i, 1)
        IF importChar = "." THEN importChar = pathsep$
        relativeModulePath = relativeModulePath + importChar
    NEXT

    StdLib_ImportPath$ = QBNexRoot$ + "compiler" + pathsep$ + "stdlib" + pathsep$ + relativeModulePath + ".bas"
    IF _FILEEXISTS(QBNexRoot$ + "compiler" + pathsep$ + "stdlib" + pathsep$ + relativeModulePath + ".bas") THEN EXIT FUNCTION
    'not in the standard library: a module of an installed package
    relativeModulePath = StdLib_PackageModulePath$(normalizedKey)
    IF LEN(relativeModulePath) THEN StdLib_ImportPath$ = relativeModulePath
END FUNCTION

'Installed packages (qbit, docs/superpowers/plans/2026-12-08-packages-and-qbit.md) live in one
'store per user, each version in <store>/<name>/<version>/ with an index.txt that qbit writes
'for this platform: "module<TAB>name<TAB>path" and "lib<TAB>path" lines, paths relative to
'the version folder with / between folders. A project's qbnex.lock (in the source file's
'folder or a folder above it) picks the versions; without one, <store>/current.txt does.
FUNCTION StdLib_PackageStore$
    DIM s$, h$
    s$ = ENVIRON$("QBNEX_PACKAGES")
    IF LEN(s$) = 0 THEN
        IF os$ = "WIN" THEN
            s$ = ENVIRON$("LOCALAPPDATA")
            IF LEN(s$) THEN s$ = s$ + "\QBNex\packages"
        ELSE
            h$ = ENVIRON$("HOME")
            IF MacOSX THEN
                IF LEN(h$) THEN s$ = h$ + "/Library/Application Support/QBNex/packages"
            ELSE
                s$ = ENVIRON$("XDG_DATA_HOME")
                'the XDG rule, as qbit follows it: a relative XDG_DATA_HOME is ignored
                IF LEFT$(s$, 1) <> "/" THEN s$ = ""
                IF LEN(s$) = 0 AND LEN(h$) THEN s$ = h$ + "/.local/share"
                IF LEN(s$) THEN s$ = s$ + "/qbnex/packages"
            END IF
        END IF
    END IF
    IF LEN(s$) = 0 THEN EXIT FUNCTION
    'a relative QBNEX_PACKAGES is from the folder qb was started in, as for qbit (the
    'compiler itself works from the QBNex folder)
    IF IsAbsolutePath%(s$) = 0 THEN s$ = JoinPath$(_STARTDIR$, s$)
    IF RIGHT$(s$, 1) <> pathsep$ THEN s$ = s$ + pathsep$
    StdLib_PackageStore$ = s$
END FUNCTION

'The text of a file, its lines ended by CHR$(10) ("" when there is none).
FUNCTION StdLib_ReadLines$ (f$)
    DIM fh AS LONG, l$, all$
    IF _FILEEXISTS(f$) = 0 THEN EXIT FUNCTION
    fh = FREEFILE
    OPEN f$ FOR INPUT AS #fh
    DO WHILE EOF(fh) = 0
        LINE INPUT #fh, l$
        IF RIGHT$(l$, 1) = CHR$(13) THEN l$ = LEFT$(l$, LEN(l$) - 1)
        IF LEN(l$) THEN all$ = all$ + l$ + CHR$(10)
    LOOP
    CLOSE #fh
    StdLib_ReadLines$ = all$
END FUNCTION

'Field n (from 1) of a tab-separated line.
FUNCTION StdLib_IndexField$ (l$, n AS LONG)
    DIM p AS LONG, e AS LONG, k AS LONG
    p = 1
    FOR k = 1 TO n - 1
        e = INSTR(p, l$, CHR$(9))
        IF e = 0 THEN EXIT FUNCTION
        p = e + 1
    NEXT
    e = INSTR(p, l$, CHR$(9))
    IF e = 0 THEN e = LEN(l$) + 1
    StdLib_IndexField$ = MID$(l$, p, e - p)
END FUNCTION

'The value of a `key = "value"` line of qbnex.lock ("" for another line).
FUNCTION StdLib_LockValue$ (l$, key$)
    DIM t$, q AS LONG
    t$ = LTRIM$(RTRIM$(l$))
    IF LEFT$(t$, LEN(key$)) <> key$ THEN EXIT FUNCTION
    t$ = LTRIM$(MID$(t$, LEN(key$) + 1))
    IF LEFT$(t$, 1) <> "=" THEN EXIT FUNCTION
    t$ = LTRIM$(MID$(t$, 2))
    IF LEFT$(t$, 1) <> CHR$(34) THEN EXIT FUNCTION
    q = INSTR(2, t$, CHR$(34))
    IF q = 0 THEN EXIT FUNCTION
    StdLib_LockValue$ = MID$(t$, 2, q - 2)
END FUNCTION

'qbnex.lock is looked for in every folder above the program, and current.txt and index.txt
'are plain files: what they name is taken only when qbit itself could have written it, so
'no name, version or path in them leads out of the package store. The rules are those of
'qbit (crates/tools/qbit/src/manifest.rs check_name and check_rel_path).

'A package name: lower-case letters, digits and -, starting with a letter, not ending in -.
FUNCTION StdLib_PackageNameOk% (pkgName$)
    DIM i AS LONG, c AS LONG
    IF LEN(pkgName$) = 0 OR LEN(pkgName$) > 64 THEN EXIT FUNCTION
    c = ASC(pkgName$, 1)
    IF c < 97 OR c > 122 THEN EXIT FUNCTION
    IF RIGHT$(pkgName$, 1) = "-" THEN EXIT FUNCTION
    FOR i = 2 TO LEN(pkgName$)
        c = ASC(pkgName$, i)
        IF (c < 97 OR c > 122) AND (c < 48 OR c > 57) AND c <> 45 THEN EXIT FUNCTION
    NEXT
    StdLib_PackageNameOk% = -1
END FUNCTION

'A version as qbit writes it (semver): a digit first, then digits, letters, ".", "+" and "-".
FUNCTION StdLib_PackageVersionOk% (pkgVersion$)
    DIM i AS LONG, c AS LONG
    IF LEN(pkgVersion$) = 0 OR LEN(pkgVersion$) > 128 THEN EXIT FUNCTION
    c = ASC(pkgVersion$, 1)
    IF c < 48 OR c > 57 THEN EXIT FUNCTION
    IF INSTR(pkgVersion$, "..") THEN EXIT FUNCTION
    FOR i = 2 TO LEN(pkgVersion$)
        c = ASC(pkgVersion$, i)
        IF (c < 48 OR c > 57) AND (c < 65 OR c > 90) AND (c < 97 OR c > 122) AND c <> 46 AND c <> 43 AND c <> 45 THEN EXIT FUNCTION
    NEXT
    StdLib_PackageVersionOk% = -1
END FUNCTION

'A path inside a package folder: relative, / between folders, no empty, . or .. part, no
'drive, and nothing Windows cannot hold (a device name, a part ending in a dot or a space,
'a control character or one of \ : < > " | ? *).
FUNCTION StdLib_PackagePathOk% (pkgPath$)
    DIM i AS LONG, c AS LONG, s AS LONG, e AS LONG, k AS LONG, pkgPart$, pkgStem$
    IF LEN(pkgPath$) = 0 OR LEFT$(pkgPath$, 1) = "/" THEN EXIT FUNCTION
    FOR i = 1 TO LEN(pkgPath$)
        c = ASC(pkgPath$, i)
        IF c < 32 OR c = 127 THEN EXIT FUNCTION
        IF INSTR("\:<>|?*" + CHR$(34), CHR$(c)) THEN EXIT FUNCTION
    NEXT
    s = 1
    DO
        e = INSTR(s, pkgPath$, "/")
        IF e = 0 THEN e = LEN(pkgPath$) + 1
        pkgPart$ = MID$(pkgPath$, s, e - s)
        IF LEN(pkgPart$) = 0 OR pkgPart$ = "." OR pkgPart$ = ".." THEN EXIT FUNCTION
        IF RIGHT$(pkgPart$, 1) = "." OR RIGHT$(pkgPart$, 1) = " " THEN EXIT FUNCTION
        k = INSTR(pkgPart$, ".")
        IF k THEN pkgStem$ = LEFT$(pkgPart$, k - 1) ELSE pkgStem$ = pkgPart$
        pkgStem$ = UCASE$(RTRIM$(pkgStem$))
        SELECT CASE pkgStem$
            CASE "CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$": EXIT FUNCTION
        END SELECT
        IF LEN(pkgStem$) = 4 AND (LEFT$(pkgStem$, 3) = "COM" OR LEFT$(pkgStem$, 3) = "LPT") THEN
            IF INSTR("0123456789", RIGHT$(pkgStem$, 1)) THEN EXIT FUNCTION
        END IF
        IF e > LEN(pkgPath$) THEN EXIT DO
        s = e + 1
    LOOP
    StdLib_PackagePathOk% = -1
END FUNCTION

'Adds "name<TAB>version" to the active packages pkgList$ when both are ones qbit could write.
SUB StdLib_AddActivePackage (pkgList$, pkgName$, pkgVersion$)
    IF StdLib_PackageNameOk%(pkgName$) = 0 OR StdLib_PackageVersionOk%(pkgVersion$) = 0 THEN EXIT SUB
    pkgList$ = pkgList$ + pkgName$ + CHR$(9) + pkgVersion$ + CHR$(10)
END SUB

'Folder path d$ (ending in a separator) with its "." and ".." parts worked out, so that
'walking up from it passes only the folders that really hold it.
FUNCTION StdLib_CollapseDots$ (d$)
    DIM parts$(1 TO 256), n AS LONG, s AS LONG, e AS LONG, part$, head$, r$, i AS LONG, w$
    w$ = d$
    IF os$ = "WIN" THEN
        FOR i = 1 TO LEN(w$)
            IF MID$(w$, i, 1) = "/" THEN MID$(w$, i, 1) = "\"
        NEXT
    END IF
    'the part that is not walked: a drive ("C:\"), a UNC share ("\\server\share\") or "/"
    IF os$ = "WIN" AND LEFT$(w$, 2) = "\\" THEN
        e = INSTR(3, w$, "\")
        IF e THEN e = INSTR(e + 1, w$, "\")
        IF e = 0 THEN StdLib_CollapseDots$ = d$: EXIT FUNCTION
        head$ = LEFT$(w$, e)
    ELSEIF os$ = "WIN" AND MID$(w$, 2, 2) = ":\" THEN
        head$ = LEFT$(w$, 3)
    ELSEIF LEFT$(w$, 1) = pathsep$ THEN
        head$ = pathsep$
    ELSE
        StdLib_CollapseDots$ = d$: EXIT FUNCTION
    END IF
    s = LEN(head$) + 1
    DO WHILE s <= LEN(w$)
        e = INSTR(s, w$, pathsep$)
        IF e = 0 THEN e = LEN(w$) + 1
        part$ = MID$(w$, s, e - s)
        IF part$ = ".." THEN
            IF n > 0 THEN n = n - 1
        ELSEIF LEN(part$) > 0 AND part$ <> "." THEN
            IF n < 256 THEN n = n + 1: parts$(n) = part$
        END IF
        s = e + 1
    LOOP
    r$ = head$
    FOR i = 1 TO n
        r$ = r$ + parts$(i) + pathsep$
    NEXT
    StdLib_CollapseDots$ = r$
END FUNCTION

'The packages this program can import, as "name<TAB>version" lines: those of the nearest
'qbnex.lock, else those of current.txt. Worked out once per compile pass. The walk up stops
'at the first project folder (a qbnex.toml, as qbit finds the project): a project without a
'lock yet uses current.txt, not the lock of a project around it.
FUNCTION StdLib_ActivePackages$
    DIM d$, k AS LONG, all$, l$, p AS LONG, nm$, v$, inPkg AS INTEGER, out$
    IF stdlibPackagesReady THEN StdLib_ActivePackages$ = stdlibPackagesActive$: EXIT FUNCTION
    stdlibPackagesReady = -1
    stdlibPackagesActive$ = ""
    stdlibPackageLock$ = ""
    d$ = StdLib_CollapseDots$(getfilepath$(sourcefile$))
    DO WHILE LEN(d$)
        IF _FILEEXISTS(d$ + "qbnex.lock") THEN stdlibPackageLock$ = d$ + "qbnex.lock": EXIT DO
        IF _FILEEXISTS(d$ + "qbnex.toml") THEN EXIT DO
        IF RIGHT$(d$, 1) = "\" OR RIGHT$(d$, 1) = "/" THEN d$ = LEFT$(d$, LEN(d$) - 1)
        'not above a UNC share (\\server\share)
        IF os$ = "WIN" AND LEFT$(d$, 2) = "\\" THEN
            IF INSTR(INSTR(3, d$, "\") + 1, d$, "\") = 0 THEN EXIT DO
        END IF
        k = _INSTRREV(d$, pathsep$)
        IF os$ = "WIN" AND _INSTRREV(d$, "/") > k THEN k = _INSTRREV(d$, "/")
        IF k = 0 THEN EXIT DO
        d$ = LEFT$(d$, k)
    LOOP
    IF LEN(stdlibPackageLock$) THEN
        all$ = StdLib_ReadLines$(stdlibPackageLock$)
        p = 1
        DO WHILE p <= LEN(all$)
            l$ = StdLib_NextPart$(all$, p, CHR$(10))
            IF LTRIM$(RTRIM$(l$)) = "[[package]]" THEN
                StdLib_AddActivePackage out$, nm$, v$
                nm$ = "": v$ = "": inPkg = -1
            ELSEIF inPkg THEN
                IF LEN(StdLib_LockValue$(l$, "name")) THEN nm$ = LCASE$(StdLib_LockValue$(l$, "name"))
                IF LEN(StdLib_LockValue$(l$, "version")) THEN v$ = StdLib_LockValue$(l$, "version")
            END IF
        LOOP
        StdLib_AddActivePackage out$, nm$, v$
    ELSEIF LEN(StdLib_PackageStore$) THEN
        all$ = StdLib_ReadLines$(StdLib_PackageStore$ + "current.txt")
        p = 1
        DO WHILE p <= LEN(all$)
            l$ = StdLib_NextPart$(all$, p, CHR$(10))
            StdLib_AddActivePackage out$, StdLib_IndexField$(l$, 1), StdLib_IndexField$(l$, 2)
        LOOP
    END IF
    stdlibPackagesActive$ = out$
    StdLib_ActivePackages$ = out$
END FUNCTION

'The folder of version v$ of package name$ in the store (with a separator at its end).
FUNCTION StdLib_PackageDir$ (name$, v$)
    StdLib_PackageDir$ = StdLib_PackageStore$ + name$ + pathsep$ + v$ + pathsep$
END FUNCTION

'The full path of rel$ (a path with / between folders) inside folder dir$.
FUNCTION StdLib_PackageFile$ (dir$, rel$)
    DIM r$, i AS LONG, c$
    FOR i = 1 TO LEN(rel$)
        c$ = MID$(rel$, i, 1)
        IF c$ = "/" OR c$ = "\" THEN c$ = pathsep$
        r$ = r$ + c$
    NEXT
    StdLib_PackageFile$ = dir$ + r$
END FUNCTION

'The part of text$ from position p to the next ends$, which p then goes past (each part of
'the lists read with this has one after it).
FUNCTION StdLib_NextPart$ (text$, p AS LONG, ends$)
    DIM e AS LONG
    e = INSTR(p, text$, ends$)
    IF e = 0 THEN e = LEN(text$) + 1
    StdLib_NextPart$ = MID$(text$, p, e - p)
    p = e + LEN(ends$)
END FUNCTION

'The file of module key$ in an active package ("" when none has it). The package is noted,
'so its native libraries go next to the executable.
FUNCTION StdLib_PackageModulePath$ (key$)
    DIM act$, pl$, p AS LONG, nm$, v$, dir$, idx$, l$, q AS LONG, path$
    act$ = StdLib_ActivePackages$
    p = 1
    DO WHILE p <= LEN(act$)
        pl$ = StdLib_NextPart$(act$, p, CHR$(10))
        nm$ = StdLib_IndexField$(pl$, 1): v$ = StdLib_IndexField$(pl$, 2)
        dir$ = StdLib_PackageDir$(nm$, v$)
        idx$ = StdLib_ReadLines$(dir$ + "index.txt")
        q = 1
        DO WHILE q <= LEN(idx$)
            l$ = StdLib_NextPart$(idx$, q, CHR$(10))
            IF StdLib_IndexField$(l$, 1) = "module" AND LCASE$(StdLib_IndexField$(l$, 2)) = key$ THEN
                'a path qbit could not have written is no module of this package
                IF StdLib_PackagePathOk%(StdLib_IndexField$(l$, 3)) = 0 THEN _CONTINUE
                path$ = StdLib_PackageFile$(dir$, StdLib_IndexField$(l$, 3))
                'a package missing its file does not hide the same module in the next one
                IF _FILEEXISTS(path$) = 0 THEN _CONTINUE
                IF INSTR(stdlibPackagesUsed$, "@" + nm$ + CHR$(9) + v$ + "@") = 0 THEN
                    IF LEN(stdlibPackagesUsed$) = 0 THEN stdlibPackagesUsed$ = "@"
                    stdlibPackagesUsed$ = stdlibPackagesUsed$ + nm$ + CHR$(9) + v$ + "@"
                END IF
                StdLib_NotePackageFile path$, key$
                StdLib_PackageModulePath$ = path$
                EXIT FUNCTION
            END IF
        LOOP
    LOOP
END FUNCTION

'A package module's file is a library module like those under compiler\stdlib (its
'variables are hidden, its errors name the $IMPORT): remember which module it is.
SUB StdLib_NotePackageFile (path$, key$)
    DIM p$
    p$ = Path_Normalize$(path$)
    IF os$ = "WIN" THEN p$ = UCASE$(p$)
    IF INSTR(stdlibPackageFiles$, CHR$(0) + p$ + CHR$(1)) THEN EXIT SUB
    stdlibPackageFiles$ = stdlibPackageFiles$ + CHR$(0) + p$ + CHR$(1) + key$
END SUB

'The module key of a package module's file ("" when f$ is none).
FUNCTION StdLib_PackageFileKey$ (f$)
    DIM p$, k AS LONG, e AS LONG
    IF LEN(stdlibPackageFiles$) = 0 THEN EXIT FUNCTION
    p$ = Path_Normalize$(f$)
    IF os$ = "WIN" THEN p$ = UCASE$(p$)
    k = INSTR(stdlibPackageFiles$, CHR$(0) + p$ + CHR$(1))
    IF k = 0 THEN EXIT FUNCTION
    k = k + LEN(p$) + 2
    e = INSTR(k, stdlibPackageFiles$, CHR$(0))
    IF e = 0 THEN e = LEN(stdlibPackageFiles$) + 1
    StdLib_PackageFileKey$ = MID$(stdlibPackageFiles$, k, e - k)
END FUNCTION
'The version the active packages give package name$ ("" when it is not one of them).
FUNCTION StdLib_ActiveVersion$ (name$)
    DIM act$, pl$, p AS LONG
    act$ = StdLib_ActivePackages$
    p = 1
    DO WHILE p <= LEN(act$)
        pl$ = StdLib_NextPart$(act$, p, CHR$(10))
        IF StdLib_IndexField$(pl$, 1) = name$ THEN StdLib_ActiveVersion$ = StdLib_IndexField$(pl$, 2): EXIT FUNCTION
    LOOP
END FUNCTION

'The package of QBNex's own that has module key$, for the message when it is not installed.
FUNCTION StdLib_KnownPackage$ (key$)
    SELECT CASE key$
        CASE "tensor", "nn", "ml", "onnx", "vision", "llm", "ai", "dfai": StdLib_KnownPackage$ = "mlkit"
        CASE "dataframe": StdLib_KnownPackage$ = "dataframe"
    END SELECT
END FUNCTION

'What to do about an $IMPORT of key$ that neither the standard library nor an active
'package has.
FUNCTION StdLib_MissingModuleText$ (key$)
    DIM pk$, v$, act$, p AS LONG, pl$, missing AS LONG
    pk$ = StdLib_KnownPackage$(key$)
    IF LEN(pk$) THEN
        v$ = StdLib_ActiveVersion$(pk$)
        IF LEN(v$) > 0 AND _FILEEXISTS(StdLib_PackageDir$(pk$, v$) + "index.txt") THEN
            'installed, but this version is older than the module
            StdLib_MissingModuleText$ = "Module '" + key$ + "' is not in " + pk$ + " " + v$ + ", the version this program uses: a newer one has it (run  qbit update " + pk$ + ")"
        ELSEIF LEN(stdlibPackageLock$) > 0 AND LEN(v$) > 0 THEN
            StdLib_MissingModuleText$ = "Module '" + key$ + "' is in the '" + pk$ + "' package: " + stdlibPackageLock$ + " asks for version " + v$ + ", which is not installed (run  qbit install  in the project folder)"
        ELSEIF LEN(stdlibPackageLock$) THEN
            StdLib_MissingModuleText$ = "Module '" + key$ + "' is in the '" + pk$ + "' package, which " + stdlibPackageLock$ + " does not list: run  qbit install " + pk$ + "  in the project folder"
        ELSE
            StdLib_MissingModuleText$ = "Module '" + key$ + "' is in the '" + pk$ + "' package, which is not installed: run  qbit install " + pk$
        END IF
        EXIT FUNCTION
    END IF
    'a lock whose packages are not all installed (a project just cloned) may be why
    IF LEN(stdlibPackageLock$) THEN
        act$ = StdLib_ActivePackages$
        p = 1
        DO WHILE p <= LEN(act$)
            pl$ = StdLib_NextPart$(act$, p, CHR$(10))
            IF _FILEEXISTS(StdLib_PackageDir$(StdLib_IndexField$(pl$, 1), StdLib_IndexField$(pl$, 2)) + "index.txt") = 0 THEN missing = missing + 1
        LOOP
        IF missing THEN
            StdLib_MissingModuleText$ = "No module named '" + key$ + "', and " + LTRIM$(STR$(missing)) + " package(s) of " + stdlibPackageLock$ + " are not installed: run  qbit install  in the project folder"
            EXIT FUNCTION
        END IF
    END IF
    StdLib_MissingModuleText$ = "No standard library or package module named '" + key$ + "' (standard modules: core, collections, strings, json, url, path, csv, math, sys, result, regex, hash, zip, http, utf8, datetime, qbnex; qbit list shows the installed packages, qbit search finds more)"
END FUNCTION

'"a and b" when module key$, found at importPath$, is in more than one active package (""
'otherwise, and for a module of the standard library, which comes first): which one
'a program gets must not depend on what else happens to be installed.
FUNCTION StdLib_ModuleClash$ (key$, importPath$)
    DIM act$, pl$, p AS LONG, idx$, q AS LONG, l$, nm$, hits$, n AS LONG
    IF LEN(StdLib_PackageStore$) = 0 OR INSTR(importPath$, StdLib_PackageStore$) <> 1 THEN EXIT FUNCTION
    act$ = StdLib_ActivePackages$
    p = 1
    DO WHILE p <= LEN(act$)
        pl$ = StdLib_NextPart$(act$, p, CHR$(10))
        nm$ = StdLib_IndexField$(pl$, 1)
        idx$ = StdLib_ReadLines$(StdLib_PackageDir$(nm$, StdLib_IndexField$(pl$, 2)) + "index.txt")
        q = 1
        DO WHILE q <= LEN(idx$)
            l$ = StdLib_NextPart$(idx$, q, CHR$(10))
            IF StdLib_IndexField$(l$, 1) = "module" AND LCASE$(StdLib_IndexField$(l$, 2)) = key$ THEN
                n = n + 1
                IF n > 1 THEN hits$ = hits$ + " and "
                hits$ = hits$ + nm$
                EXIT DO
            END IF
        LOOP
    LOOP
    IF n > 1 THEN StdLib_ModuleClash$ = hits$
END FUNCTION

FUNCTION StdLib_QueueImport$ (module$)
    DIM normalizedKey AS STRING
    DIM importPath AS STRING

    normalizedKey = StdLib_NormalizeImportKey$(module$)
    IF LEN(normalizedKey) = 0 THEN
        Give_Error "Expected $IMPORT:'module.name'"
        EXIT FUNCTION
    END IF

    IF INSTR(importedModules$, "@" + normalizedKey + "@") THEN EXIT FUNCTION

    importedModules$ = importedModules$ + normalizedKey + "@"
    importPath = StdLib_ImportPath$(normalizedKey)
    IF _FILEEXISTS(importPath) = 0 THEN
        Give_Error StdLib_MissingModuleText$(normalizedKey)
        EXIT FUNCTION
    END IF
    IF LEN(StdLib_ModuleClash$(normalizedKey, importPath)) THEN
        Give_Error "Module '" + normalizedKey + "' is in the packages " + StdLib_ModuleClash$(normalizedKey, importPath) + ": a program can use only one of them (qbit remove <name> takes the other out)"
        EXIT FUNCTION
    END IF
    StdLib_QueueImport$ = importPath
END FUNCTION

'-------------------------------------------------------------------------------
' Hoisted imports: '$IMPORT lines of the main source are resolved before the
' compile passes. Each module is split into its declaration head (lines before
' its first SUB/FUNCTION) and its procedure body. All heads are included before
' the program's first line and all bodies after its last line, so module-level
' DIM/REDIM SHARED stay in the main module and the program's own code after an
' import is not "after a SUB" (the top-level runtime lowering).
'-------------------------------------------------------------------------------

'LTRIM$ for a line of the program: t$ without the spaces and tabs in front.
FUNCTION StdLib_LTrimBlank$ (t$)
    DIM a AS LONG, c AS LONG
    IF INSTR(t$, CHR$(9)) = 0 THEN StdLib_LTrimBlank$ = LTRIM$(t$): EXIT FUNCTION
    FOR a = 1 TO LEN(t$)
        c = ASC(t$, a)
        IF c <> 32 AND c <> 9 THEN EXIT FOR
    NEXT
    StdLib_LTrimBlank$ = MID$(t$, a)
END FUNCTION

't$ without the spaces and tabs at its ends (a CR at the end goes too).
FUNCTION StdLib_TrimBlank$ (t$)
    DIM a AS LONG, b AS LONG, c AS LONG
    a = LEN(t$) - LEN(StdLib_LTrimBlank$(t$)) + 1: b = LEN(t$)
    DO WHILE b >= a
        c = ASC(t$, b)
        IF c <> 32 AND c <> 9 AND c <> 13 THEN EXIT DO
        b = b - 1
    LOOP
    StdLib_TrimBlank$ = MID$(t$, a, b - a + 1)
END FUNCTION

FUNCTION StdLib_MetaArgFromLine$ (rawLine$, meta$)
    DIM t AS STRING
    DIM p AS LONG
    DIM q1 AS LONG
    DIM q2 AS LONG

    'a line indented with tabs is a meta command too, as the parser reads it
    t = StdLib_TrimBlank$(rawLine$)
    DO WHILE LEFT$(t, 1) = "'"
        t = StdLib_TrimBlank$(MID$(t, 2))
    LOOP
    IF UCASE$(LEFT$(t, 4)) = "REM " OR UCASE$(LEFT$(t, 4)) = "REM" + CHR$(9) THEN t = StdLib_TrimBlank$(MID$(t, 5))
    IF UCASE$(LEFT$(t, LEN(meta$))) <> meta$ THEN EXIT FUNCTION
    'the meta command itself, not one that begins with its name ($INCLUDEONCE)
    p = INSTR(" :" + CHR$(9), MID$(t, LEN(meta$) + 1, 1))
    IF p = 0 OR LEN(t) = LEN(meta$) THEN EXIT FUNCTION
    p = INSTR(t, ":")
    IF p = 0 THEN EXIT FUNCTION
    q1 = INSTR(p, t, "'")
    IF q1 = 0 THEN EXIT FUNCTION
    q2 = INSTR(q1 + 1, t, "'")
    IF q2 = 0 THEN EXIT FUNCTION
    StdLib_MetaArgFromLine$ = MID$(t, q1 + 1, q2 - q1 - 1)
END FUNCTION

FUNCTION StdLib_ReadText$ (path$)
    DIM fh AS LONG
    DIM text AS STRING

    fh = FREEFILE
    OPEN path$ FOR BINARY AS #fh
    IF LOF(fh) THEN text = SPACE$(LOF(fh)): GET #fh,, text
    CLOSE #fh
    IF Source_NeedsCleaning%(text) THEN text = Source_Cleaned$(text)
    StdLib_ReadText$ = text
END FUNCTION

FUNCTION StdLib_FindInclude$ (folder$, name$, fromFolder AS LONG)
    'The file an $INCLUDE of name$ in a file in folder$ opens, found as the include managers
    'find it (ResolveIncludeFile$). fromFolder is -1 when it is relative to folder$. "" when
    'there is none.
    DIM mode AS LONG, foundIn AS LONG

    IF IsCompilerFile%(folder$) THEN mode = 1
    StdLib_FindInclude$ = ResolveIncludeFile$(name$, folder$, mode, foundIn)
    fromFolder = (foundIn = 1)
END FUNCTION

'The folder an $INCLUDE is looked for in, k-th in the search order (mode 0: a user's file,
'1: a file of the compiler, 2: a file the compiler includes at the first or last line).
'A user's file is looked for next to the including file (in folder$), next to the main
'source file, then in the folder qb was started in: never in the QBNex folder the compiler
'works in, where it found QBNex's own files (README.md). The compiler's files are next to
'the including file or in the QBNex folder. "" when there is no k-th folder.
FUNCTION IncludeSearchFolder$ (k AS LONG, folder$, mode AS LONG)
    SELECT CASE mode * 10 + k
        CASE 1, 11: IncludeSearchFolder$ = folder$
        CASE 2: IncludeSearchFolder$ = getfilepath$(sourcefile$)
        CASE 3: IncludeSearchFolder$ = JoinPath$(_STARTDIR$, "")
        CASE 12, 21: IncludeSearchFolder$ = QBNexRoot$
    END SELECT
END FUNCTION

'The file an $INCLUDE of name$ opens; folder$ is the including file's folder. An absolute
'path is taken as written, a relative one is looked for in the IncludeSearchFolder$ order:
'each name as written first, then (Linux, macOS) with another letter case
'(ResolvePathCase$), so an exact match anywhere wins. foundIn is the folder's number in that
'order. Returns: the path to open, or "" when there is none.
FUNCTION ResolveIncludeFile$ (name$, folder$, mode AS LONG, foundIn AS LONG)
    DIM nm AS STRING, d AS STRING, f AS STRING, k AS LONG, pass AS LONG

    foundIn = 0
    nm = name$
    DO WHILE LEFT$(nm, 2) = "./" OR LEFT$(nm, 2) = ".\"
        nm = MID$(nm, 3)
    LOOP
    FOR pass = 1 TO 2
        FOR k = 1 TO 3
            f = ""
            IF IsAbsolutePath%(nm) THEN
                IF k = 1 THEN f = nm
            ELSE
                d = IncludeSearchFolder$(k, folder$, mode)
                IF LEN(d) THEN f = Path_Normalize$(d + nm)
            END IF
            IF LEN(f) AND pass = 2 THEN f = ResolvePathCase$(f)
            IF LEN(f) THEN
                IF _FILEEXISTS(f) THEN ResolveIncludeFile$ = f: foundIn = k: EXIT FUNCTION
            END IF
        NEXT
    NEXT
END FUNCTION

'The path of the file an $INCLUDE names: a user's file next to the including file, the main
'source file or in the folder qb was started in; the files the compiler includes from the
'first and last line (fromRoot) in the QBNex folder.
FUNCTION Include_Find$ (name$, fromRoot)
    DIM mode AS LONG, folder$, f$, foundIn AS LONG
    IF inclevel = 0 THEN
        IF fromRoot THEN mode = 2
        folder$ = getfilepath$(sourcefile$)
    ELSE
        IF IsCompilerFile%(incname(inclevel)) THEN mode = 1
        folder$ = getfilepath$(incname(inclevel))
    END IF
    f$ = ResolveIncludeFile$(name$, folder$, mode, foundIn)
    IF LEN(f$) = 0 THEN Give_Error IncludeNotFoundText$(name$, folder$, mode)
    Include_Find$ = f$
END FUNCTION

'Opens the file spec$ of an $INCLUDE (name, or name|from|to): the next lines come from it.
'A file with $INCLUDEONCE in it is read the first time only.
SUB Include_Open (spec$)
    DIM f$, f2$, fh AS LONG
    StdLib_SplitIncludeRange spec$, incRangeFrom, incRangeTo
    IF inclevel = 100 THEN Give_Error "Too many indwelling INCLUDE files": EXIT SUB
    f$ = Include_Find$(spec$, includingFromRoot)
    IF Error_Happened THEN EXIT SUB
    IF IncludeOnce_Skip%(f$, incRangeTo) THEN EXIT SUB
    fh = 99 + inclevel + 1
    f2$ = Source_IncludeToOpen$(f$)
    ioFailed = 0
    ON ERROR GOTO qberror_test
    OPEN f2$ FOR BINARY AS #fh
    ON ERROR GOTO qberror
    IF ioFailed THEN Give_Error "File " + f$ + " cannot be read": EXIT SUB
    Include_Enter f$, fh
END SUB

'The next line comes from the include file name$, open as #fh, from line incRangeFrom on.
SUB Include_Enter (name$, fh)
    DIM skipped$, i AS LONG
    inclevel = inclevel + 1: incname$(inclevel) = name$: inclinenumber(inclevel) = 0
    incRangeEnd(inclevel) = incRangeTo
    IF incRangeFrom <= 1 THEN EXIT SUB
    FOR i = 2 TO incRangeFrom
        IF EOF(fh) = 0 THEN LINE INPUT #fh, skipped$
    NEXT
    inclinenumber(inclevel) = incRangeFrom - 1
END SUB

'"File name not found", with the folders it was looked for in.
FUNCTION IncludeNotFoundText$ (name$, folder$, mode AS LONG)
    DIM r AS STRING, d AS STRING, seen AS STRING, k AS LONG

    r = "File " + name$ + " not found"
    IF IsAbsolutePath%(name$) THEN IncludeNotFoundText$ = r: EXIT FUNCTION
    seen = CHR$(0)
    FOR k = 1 TO 3
        d = IncludeSearchFolder$(k, folder$, mode)
        IF LEN(d) THEN
            IF INSTR(seen, CHR$(0) + d + CHR$(0)) = 0 THEN
                IF seen = CHR$(0) THEN r = r + " (looked in " ELSE r = r + ", "
                r = r + d
                seen = seen + d + CHR$(0)
            END IF
        END IF
    NEXT
    IF seen <> CHR$(0) THEN r = r + ")"
    IncludeNotFoundText$ = r
END FUNCTION

'A file of the compiler: under the QBNex folder's compiler folder (the stdlib modules), or
'a generated import file; its own includes may be in the QBNex folder.
FUNCTION IsCompilerFile% (f$)
    DIM r AS STRING, p AS STRING

    IF StdLib_IsGeneratedFile%(f$) THEN IsCompilerFile% = -1: EXIT FUNCTION
    r = Path_Normalize$(QBNexRoot$ + "compiler" + Path_Sep$)
    p = Path_Normalize$(f$)
    IF os$ = "WIN" THEN p = UCASE$(p): r = UCASE$(r)
    IF LEFT$(p, LEN(r)) = r THEN IsCompilerFile% = -1
END FUNCTION

'A path in the QBNex folder written relative to it, for the generated $INCLUDE lines: the
'folder's own name may have a ' in it (O'Neil), which would end '$INCLUDE:'...' early.
FUNCTION StdLib_RootRelative$ (path$)
    DIM r AS STRING, p AS STRING

    StdLib_RootRelative$ = path$
    r = QBNexRoot$
    p = path$
    IF os$ = "WIN" THEN r = UCASE$(r): p = UCASE$(p)
    IF LEFT$(p, LEN(r)) = r THEN StdLib_RootRelative$ = MID$(path$, LEN(r) + 1)
END FUNCTION

'Files with $INCLUDEONCE (QB64-PE) are included the first time only; the key is a file's
'full path (letter case ignored on Windows), so another relative name of the same file
'is the same file.
FUNCTION IncludeOnce_Key$ (f$)
    DIM d AS STRING, k AS STRING, n AS LONG

    n = Path_LastSep&(f$)
    d = LEFT$(f$, n)
    k = ResolveAbsoluteDirectory$(d)
    IF LEN(k) = 0 THEN k = d
    k = Path_Normalize$(k + MID$(f$, n + 1))
    IF os$ = "WIN" THEN k = UCASE$(k)
    IncludeOnce_Key$ = CHR$(0) + k + CHR$(0)
END FUNCTION

SUB IncludeOnce_Mark (f$)
    IF IncludeOnce_Seen%(f$) THEN EXIT SUB
    includeOnceFiles$ = includeOnceFiles$ + IncludeOnce_Key$(f$)
END SUB

FUNCTION IncludeOnce_Seen% (f$)
    IF LEN(includeOnceFiles$) = 0 THEN EXIT FUNCTION
    IF INSTR(includeOnceFiles$, IncludeOnce_Key$(f$)) THEN IncludeOnce_Seen% = -1
END FUNCTION

'The include managers skip file f$ (a line range up to rangeTo when that is not 0): a file
'with $INCLUDEONCE already read is skipped, except for a range the generated import files
'ask for. There a module is read as two ranges, its declarations and then its procedures,
'and the first range marks the file as read; StdLib_HoistFile already takes each
'$INCLUDEONCE file once.
FUNCTION IncludeOnce_Skip% (f$, rangeTo AS LONG)
    IF rangeTo > 0 AND inclevel > 0 THEN
        IF StdLib_IsGeneratedFile%(incname$(inclevel)) THEN EXIT FUNCTION
    END IF
    IncludeOnce_Skip% = IncludeOnce_Seen%(f$)
END FUNCTION

SUB StdLib_SplitIncludeRange (spec$, fromLine AS LONG, toLine AS LONG)
    'an include written as 'file|from|to' reads only that line range of the file (hoisted imports);
    'the reader keeps the real file name and line numbers for diagnostics
    'read from the right: the file name itself may have a | in it (Linux, macOS)
    DIM p AS LONG
    DIM q AS LONG

    fromLine = 0
    toLine = 0
    q = _INSTRREV(spec$, "|")
    IF q < 2 THEN EXIT SUB
    p = _INSTRREV(q - 1, spec$, "|")
    IF p = 0 THEN EXIT SUB
    IF StdLib_AllDigits%(MID$(spec$, p + 1, q - p - 1)) = 0 OR StdLib_AllDigits%(MID$(spec$, q + 1)) = 0 THEN EXIT SUB
    fromLine = VAL(MID$(spec$, p + 1, q - p - 1))
    toLine = VAL(MID$(spec$, q + 1))
    spec$ = LEFT$(spec$, p - 1)
END SUB

'Digits only, at least one.
FUNCTION StdLib_AllDigits% (t$)
    DIM i AS LONG, c AS LONG
    IF LEN(t$) = 0 OR LEN(t$) > 9 THEN EXIT FUNCTION
    FOR i = 1 TO LEN(t$)
        c = ASC(t$, i)
        IF c < 48 OR c > 57 THEN EXIT FUNCTION
    NEXT
    StdLib_AllDigits% = -1
END FUNCTION

SUB StdLib_EmitRange (path$, fromLine AS LONG, toLine AS LONG, inBody AS INTEGER, headText$, bodyText$)
    DIM directive AS STRING

    IF fromLine > toLine THEN EXIT SUB
    'relative to the QBNex folder (the include managers look there for the compiler's files)
    directive = "'$INCLUDE:'" + StdLib_RootRelative$(path$) + "|" + LTRIM$(STR$(fromLine)) + "|" + LTRIM$(STR$(toLine)) + "'" + CHR$(13) + CHR$(10)
    IF inBody THEN bodyText$ = bodyText$ + directive ELSE headText$ = headText$ + directive
END SUB

SUB StdLib_HoistFile (path$, headText$, bodyText$, depth AS LONG)
    'split one file into declaration ranges (before its first SUB/FUNCTION) and procedure ranges;
    'its relative $INCLUDE files are split the same way, its $IMPORT dependencies are hoisted first
    DIM text AS STRING
    DIM lineText AS STRING
    DIM upperText AS STRING
    DIM depKey AS STRING
    DIM incName AS STRING
    DIM incPath AS STRING
    DIM inBody AS INTEGER
    DIM inDeclare AS INTEGER
    DIM inClass AS INTEGER
    DIM lineNo AS LONG
    DIM segStart AS LONG
    DIM p AS LONG
    DIM fromFolder AS LONG
    DIM pkgKey AS STRING
    DIM onceKey AS STRING

    text = StdLib_ReadText$(path$)
    segStart = 1
    p = 1
    DO WHILE p <= LEN(text)
        lineText = StdLib_NextPart$(text, p, CHR$(10))
        IF RIGHT$(lineText, 1) = CHR$(13) THEN lineText = LEFT$(lineText, LEN(lineText) - 1)
        lineNo = lineNo + 1

        depKey = StdLib_MetaArgFromLine$(lineText, "$IMPORT")
        IF LEN(depKey) THEN StdLib_HoistModule depKey, headText$, bodyText$ 'the line itself stays, as a no-op
        IF SyntaxExt_LineHasTry%(lineText) THEN syntaxExtUsesTry = -1

        incPath = ""
        incName = StdLib_MetaArgFromLine$(lineText, "$INCLUDE")
        IF LEN(incName) AND depth < 20 THEN
            'only an include relative to this file is split here; any other one stays in place
            incPath = StdLib_FindInclude$(getfilepath$(path$), incName, fromFolder)
            IF fromFolder = 0 THEN incPath = ""
        END IF
        IF LEN(incPath) THEN
            StdLib_EmitRange path$, segStart, lineNo - 1, inBody, headText$, bodyText$
            'a file a package module includes is part of that package module: its variables
            'are hidden and its errors name the $IMPORT, as for the module's own file
            pkgKey = StdLib_PackageFileKey$(path$)
            IF LEN(pkgKey) THEN StdLib_NotePackageFile incPath, pkgKey
            'a file with $INCLUDEONCE is split here the first time only (the include
            'managers read every range the generated files ask for, see IncludeOnce_Skip%)
            onceKey = ""
            IF INSTR(UCASE$(StdLib_ReadText$(incPath)), "$INCLUDEONCE") THEN onceKey = IncludeOnce_Key$(incPath)
            IF LEN(onceKey) = 0 OR INSTR(stdlibHoistedOnce$, onceKey) = 0 THEN
                stdlibHoistedOnce$ = stdlibHoistedOnce$ + onceKey
                StdLib_HoistFile incPath, headText$, bodyText$, depth + 1
            END IF
            segStart = lineNo + 1
        ELSEIF inBody = 0 THEN
            upperText = UCASE$(StdLib_LTrimBlank$(lineText))
            'SUB/FUNCTION prototypes inside DECLARE [DYNAMIC|CUSTOMTYPE|STATIC] LIBRARY
            '... END DECLARE are declarations: they stay in the head.
            IF inDeclare THEN
                IF LEFT$(upperText, 11) = "END DECLARE" THEN inDeclare = 0
            ELSEIF LEFT$(upperText, 8) = "DECLARE " AND INSTR(upperText, " LIBRARY") > 0 THEN
                inDeclare = -1
            ELSEIF inClass THEN
                'its SUBs and FUNCTIONs, and what a method named Sub gives ("Sub = 5"), are part of it
                IF LEFT$(upperText, 9) = "END CLASS" THEN inClass = 0
            ELSEIF LEFT$(upperText, 6) = "CLASS " THEN
                inClass = -1
            ELSEIF LEFT$(upperText, 4) = "SUB " OR LEFT$(upperText, 9) = "FUNCTION " THEN
                StdLib_EmitRange path$, segStart, lineNo - 1, 0, headText$, bodyText$
                segStart = lineNo
                inBody = -1
            END IF
        END IF
    LOOP
    StdLib_EmitRange path$, segStart, lineNo, inBody, headText$, bodyText$
END SUB

SUB StdLib_HoistModule (module$, headText$, bodyText$)
    DIM moduleKey AS STRING
    DIM modulePath AS STRING

    moduleKey = StdLib_NormalizeImportKey$(module$)
    IF LEN(moduleKey) = 0 THEN EXIT SUB
    'same de-duplication as StdLib_QueueImport$: each module once ('qbnex' is the list of
    'its modules, each imported by its own key, so it combines with them in any order)
    IF INSTR(stdlibHoisted$, "@" + moduleKey + "@") THEN EXIT SUB
    modulePath = StdLib_ImportPath$(moduleKey)
    IF _FILEEXISTS(modulePath) = 0 THEN EXIT SUB 'left to the in-place $IMPORT, which reports it
    IF LEN(StdLib_ModuleClash$(moduleKey, modulePath)) THEN EXIT SUB 'reported there too
    stdlibHoisted$ = stdlibHoisted$ + moduleKey + "@"
    stdlibImportOrigins$ = stdlibImportOrigins$ + CHR$(0) + moduleKey + CHR$(1) + stdlibOriginNow$
    'the in-place $IMPORT lines (also inside modules) become no-ops
    importedModules$ = stdlibHoisted$
    StdLib_NoteGlobals modulePath
    StdLib_HoistFile modulePath, headText$, bodyText$, 0
END SUB

SUB StdLib_PrepareHoistedImports
    DIM text AS STRING
    DIM lineText AS STRING
    DIM moduleName AS STRING
    DIM headText AS STRING
    DIM bodyText AS STRING
    DIM fh AS LONG
    DIM p AS LONG
    DIM usesTry AS INTEGER
    DIM fromFolder AS LONG
    DIM lineNo AS LONG

    stdlibHoisted$ = "@"
    stdlibImportOrigins$ = ""
    stdlibGlobalNames$ = ""
    stdlibReservedHit$ = ""
    stdlibPackagesUsed$ = "": stdlibPackageFiles$ = "": stdlibHoistedOnce$ = ""
    stdlibPackagesReady = 0
    'each pass (and a recompile) starts at the first line here: $INCLUDEONCE files are read again
    includeOnceFiles$ = ""
    syntaxExtUsesTry = 0
    stdlibHeadFile$ = ""
    stdlibBodyFile$ = ""
    stdlibBodyDue = 0
    IF _FILEEXISTS(sourcefile$) = 0 THEN EXIT SUB

    text = StdLib_ReadText$(sourcefile$)
    p = 1
    'a source without any of these words has nothing to find below
    lineText = UCASE$(text)
    IF INSTR(lineText, "$IMPORT") = 0 AND INSTR(lineText, "$INCLUDE") = 0 AND INSTR(lineText, "TRY") = 0 THEN p = LEN(text) + 1
    PreIf_ResetScan
    DO WHILE p <= LEN(text)
        lineText = StdLib_NextPart$(text, p, CHR$(10))
        lineNo = lineNo + 1
        IF PreIf_SkipsLine%(lineText) THEN GOTO nextline
        stdlibOriginNow$ = "line " + LTRIM$(STR$(lineNo)) + " of " + sourcefile$
        moduleName = StdLib_MetaArgFromLine$(lineText, "$IMPORT")
        IF LEN(moduleName) THEN StdLib_HoistModule moduleName, headText, bodyText
        IF RIGHT$(lineText, 1) = CHR$(13) THEN lineText = LEFT$(lineText, LEN(lineText) - 1)
        IF SyntaxExt_LineHasTry%(lineText) THEN usesTry = -1
        'TRY inside an $INCLUDE file of the main source needs the handler too
        moduleName = StdLib_MetaArgFromLine$(lineText, "$INCLUDE")
        IF LEN(moduleName) THEN
            moduleName = StdLib_FindInclude$(getfilepath$(sourcefile$), moduleName, fromFolder)
            'and its $IMPORT lines are hoisted like the main source's
            StdLib_HoistIncludeImports moduleName, headText, bodyText, 0
        END IF
nextline:
    LOOP
    PreIf_ResetScan
    IF syntaxExtUsesTry THEN usesTry = -1 'a hoisted module uses TRY
    syntaxExtUsesTry = usesTry 'TRY somewhere in the program: SyntaxExt_ProcessLine$ tracks the loops
    IF stdlibHoisted$ = "@" AND usesTry = 0 AND LEN(defFnBodyText$) = 0 THEN EXIT SUB

    'FUNCTIONs made from single-line DEF FN (deffn.bas) go after the program's last line
    bodyText = bodyText + defFnBodyText$

    'the in-place $IMPORT lines become no-ops
    IF stdlibHoisted$ <> "@" THEN importedModules$ = stdlibHoisted$

    'TRY ... END TRY (syntax_ext.bas) needs one module-level error handler
    IF usesTry THEN
        headText = "DIM SHARED QBNEX_TRYERR AS LONG" + CHR$(13) + CHR$(10) + "GOTO QBNEX_TRY_SKIP" + CHR$(13) + CHR$(10) + "QBNEX_TRY_HANDLER:" + CHR$(13) + CHR$(10) + "QBNEX_TRYERR = ERR" + CHR$(13) + CHR$(10) + "ON ERROR GOTO QBNEX_TRY_CAUGHT" + CHR$(13) + CHR$(10) + "RESUME NEXT" + CHR$(13) + CHR$(10) + "QBNEX_TRY_SKIP:" + CHR$(13) + CHR$(10) + headText
    END IF


    'these files are included before the first line and after the last one; none is made when
    'there is nothing to put there: including an empty file reads past its end
    'full paths: diagnostics name them, and the include managers open them as written
    IF LEN(headText) THEN
        stdlibHeadFile$ = QBNexRoot$ + MID$(tmpdir$, 3) + "imports_head.bas"
        fh = FREEFILE
        OPEN stdlibHeadFile$ FOR OUTPUT AS #fh
        PRINT #fh, headText;
        CLOSE #fh
    END IF
    IF LEN(bodyText) THEN
        stdlibBodyFile$ = QBNexRoot$ + MID$(tmpdir$, 3) + "imports_body.bas"
        fh = FREEFILE
        OPEN stdlibBodyFile$ FOR OUTPUT AS #fh
        PRINT #fh, bodyText;
        CLOSE #fh
        stdlibBodyDue = -1
    END IF
END SUB
SUB StdLib_HoistIncludeImports (path$, headText$, bodyText$, depth AS LONG)
    'hoists the $IMPORT lines of an $INCLUDE file of the main source and of the files
    'it includes in turn, and notes a TRY in them. In place, a module would come after the SUBs of the code before it,
    'where its CONST and DIM SHARED cannot be (an include of stdlib/qbnex.bas imports them all).
    DIM text AS STRING
    DIM lineText AS STRING
    DIM argText AS STRING
    DIM p AS LONG
    DIM fromFolder AS LONG
    DIM lineNo AS LONG

    IF depth > 20 OR LEN(path$) = 0 THEN EXIT SUB
    IF _FILEEXISTS(path$) = 0 THEN EXIT SUB
    text = StdLib_ReadText$(path$)
    lineText = UCASE$(text)
    IF INSTR(lineText, "$IMPORT") = 0 AND INSTR(lineText, "$INCLUDE") = 0 AND INSTR(lineText, "TRY") = 0 AND INSTR(lineText, "$LET") = 0 THEN EXIT SUB
    p = 1
    DO WHILE p <= LEN(text)
        lineText = StdLib_NextPart$(text, p, CHR$(10))
        lineNo = lineNo + 1
        IF PreIf_SkipsLine%(lineText) THEN GOTO nextline
        stdlibOriginNow$ = "line " + LTRIM$(STR$(lineNo)) + " of " + path$
        argText = StdLib_MetaArgFromLine$(lineText, "$IMPORT")
        IF LEN(argText) THEN StdLib_HoistModule argText, headText$, bodyText$
        argText = StdLib_MetaArgFromLine$(lineText, "$INCLUDE")
        IF LEN(argText) THEN StdLib_HoistIncludeImports StdLib_FindInclude$(getfilepath$(path$), argText, fromFolder), headText$, bodyText$, depth + 1
        IF RIGHT$(lineText, 1) = CHR$(13) THEN lineText = LEFT$(lineText, LEN(lineText) - 1)
        IF SyntaxExt_LineHasTry%(lineText) THEN syntaxExtUsesTry = -1
nextline:
    LOOP
END SUB

'The generated import files: target\qb-temp\imports_head.bas and imports_body.bas.
FUNCTION StdLib_IsGeneratedFile% (f$)
    DIM a AS STRING, b AS STRING, p AS STRING

    'asked for each line read from an $INCLUDE file: most paths differ in length
    IF LEN(f$) <> LEN(stdlibHeadFile$) AND LEN(f$) <> LEN(stdlibBodyFile$) THEN EXIT FUNCTION
    p = f$: a = stdlibHeadFile$: b = stdlibBodyFile$
    IF os$ = "WIN" THEN p = UCASE$(p): a = UCASE$(a): b = UCASE$(b)
    IF (LEN(a) > 0 AND p = a) OR (LEN(b) > 0 AND p = b) THEN StdLib_IsGeneratedFile% = -1
END FUNCTION

'Where the stdlib module in path$ was imported ("line 3 of D:\x\main.bas"), and its name
'in modKey$; "" when path$ is no hoisted module.
FUNCTION StdLib_ImportOriginOf$ (path$, modKey$)
    DIM rel AS STRING, r AS STRING, p AS LONG, q AS LONG

    modKey$ = ""
    r = Path_Normalize$(QBNexRoot$ + "compiler" + pathsep$ + "stdlib" + pathsep$)
    rel = Path_Normalize$(path$)
    IF os$ = "WIN" THEN p = (UCASE$(LEFT$(rel, LEN(r))) = UCASE$(r)) ELSE p = (LEFT$(rel, LEN(r)) = r)
    IF p THEN
        modKey$ = StdLib_NormalizeImportKey$(MID$(rel, LEN(r) + 1))
    ELSE
        modKey$ = StdLib_PackageFileKey$(path$)
        IF LEN(modKey$) = 0 THEN EXIT FUNCTION
    END IF
    p = INSTR(stdlibImportOrigins$, CHR$(0) + modKey$ + CHR$(1))
    IF p = 0 THEN modKey$ = "": EXIT FUNCTION
    p = p + LEN(modKey$) + 2
    q = INSTR(p, stdlibImportOrigins$, CHR$(0))
    IF q = 0 THEN q = LEN(stdlibImportOrigins$) + 1
    StdLib_ImportOriginOf$ = MID$(stdlibImportOrigins$, p, q - p)
END FUNCTION

'How an include chain names incname$(x): a generated import file by the $IMPORT in the
'program that brought the next file in, else as QBNex's generated file, with its full path.
FUNCTION IncludePositionText$
    'where in the included files the compiler is, for the end of a message
    DIM x AS LONG, through AS STRING

    FOR x = 1 TO inclevel - 1
        IF x > 1 THEN
            IF x = inclevel - 1 THEN through = through + " then " ELSE through = through + ", "
        END IF
        through = through + IncludeChainName$(x)
    NEXT
    IF LEN(through) THEN through = " (through " + through + ")"
    IncludePositionText$ = " in line " + str2(inclinenumber(inclevel)) + " of " + IncludeChainName$(CLNG(inclevel)) + " included" + through
END FUNCTION

FUNCTION IncludeChainName$ (x AS LONG)
    DIM o AS STRING, modKey AS STRING, k AS STRING

    IncludeChainName$ = incname$(x)
    IF StdLib_IsGeneratedFile%(incname$(x)) = 0 THEN EXIT FUNCTION
    'asked for every line of an imported module: the same answer until the next file
    k = MKL$(LEN(stdlibImportOrigins$)) + incname$(x)
    IF x < inclevel THEN k = k + CHR$(0) + incname$(x + 1)
    IF k = incChainKey$ THEN IncludeChainName$ = incChainText$: EXIT FUNCTION
    IF x < inclevel THEN o = StdLib_ImportOriginOf$(incname$(x + 1), modKey)
    IF LEN(o) THEN
        'no quotes: the first quoted name in a message is the one it is about
        incChainText$ = "the $IMPORT of module " + modKey + " in " + o
    ELSE
        incChainText$ = "QBNex's generated file " + incname$(x)
    END IF
    incChainKey$ = k
    IncludeChainName$ = incChainText$
END FUNCTION

'-------------------------------------------------------------------------------
' The library's own variables. QBasic does not allow a variable inside a SUB or
' FUNCTION to have the name of a SUB, FUNCTION or CONST of the program, so a
' program could not have its own FUNCTION count or CONST sep beside a module
' that uses count or sep inside. As the lines of a module are read, the
' parameters and local variables of its procedures become QBNexLib_<name>, and
' validname refuses names starting with QBNexLib_ anywhere else: whatever a
' module uses inside, the program's own names never meet it.
'-------------------------------------------------------------------------------

'A file of a standard library module (under the QBNex folder's compiler\stdlib) or of a package.
FUNCTION StdLib_IsModuleFile% (f$)
    DIM r AS STRING, p AS STRING

    'asked for each line read from an $INCLUDE file: the same file again and again
    IF f$ = stdlibHideLastFile$ THEN StdLib_IsModuleFile% = stdlibHideLastIs: EXIT FUNCTION
    stdlibHideLastFile$ = f$
    stdlibHideLastIs = 0
    r = Path_Normalize$(QBNexRoot$ + "compiler" + pathsep$ + "stdlib" + pathsep$)
    p = Path_Normalize$(f$)
    IF os$ = "WIN" THEN p = UCASE$(p): r = UCASE$(r)
    IF LEFT$(p, LEN(r)) = r THEN stdlibHideLastIs = -1 ELSE stdlibHideLastIs = (LEN(StdLib_PackageFileKey$(f$)) > 0)
    StdLib_IsModuleFile% = stdlibHideLastIs
END FUNCTION

'The line being compiled comes from a standard library module.
FUNCTION StdLib_InModuleLine%
    IF inclevel > 0 THEN StdLib_InModuleLine% = StdLib_IsModuleFile%(incname$(inclevel))
END FUNCTION

'The code of a line: string literals emptied, the comment cut off.
FUNCTION StdLib_CodeOf$ (lineText$)
    DIM r AS STRING, i AS LONG, j AS LONG, c AS LONG

    i = 1
    DO WHILE i <= LEN(lineText$)
        c = ASC(lineText$, i)
        IF c = 34 THEN
            j = INSTR(i + 1, lineText$, CHR$(34))
            IF j = 0 THEN j = LEN(lineText$)
            r = r + CHR$(34) + CHR$(34)
            i = j + 1
        ELSEIF c = 39 THEN
            EXIT DO
        ELSE
            r = r + CHR$(c)
            i = i + 1
        END IF
    LOOP
    StdLib_CodeOf$ = r
END FUNCTION

'The name at the start of t$ (letters, digits, underscores), "" when there is none.
FUNCTION StdLib_LeadingName$ (t$)
    DIM s AS STRING, i AS LONG, c AS LONG

    s = LTRIM$(t$)
    i = 1
    DO WHILE i <= LEN(s)
        c = ASC(s, i)
        IF (c < 65 OR c > 90) AND (c < 97 OR c > 122) THEN
            IF i = 1 THEN EXIT DO
            IF (c < 48 OR c > 57) AND c <> 95 THEN EXIT DO
        END IF
        i = i + 1
    LOOP
    StdLib_LeadingName$ = LEFT$(s, i - 1)
END FUNCTION

'Adds to names$ ("@A@B@") the first name of each comma-separated part of list$ (commas
'inside parentheses do not separate), leaving out the words in skip$ and the names in
'notThese$.
SUB StdLib_AddListNames (list$, names$, skip$, notThese$)
    DIM part AS STRING, nm AS STRING, w AS STRING
    DIM i AS LONG, depth AS LONG, c AS LONG

    FOR i = 1 TO LEN(list$) + 1
        IF i <= LEN(list$) THEN c = ASC(list$, i) ELSE c = 44
        IF c = 40 THEN depth = depth + 1
        IF c = 41 THEN depth = depth - 1
        IF c = 44 AND depth <= 0 THEN
            part = LTRIM$(part)
            DO
                w = UCASE$(StdLib_LeadingName$(part))
                IF LEN(w) = 0 OR INSTR(skip$, "@" + w + "@") = 0 THEN EXIT DO
                part = LTRIM$(MID$(part, LEN(w) + 1))
            LOOP
            nm = UCASE$(StdLib_LeadingName$(part))
            IF LEN(nm) THEN
                IF INSTR(notThese$, "@" + nm + "@") = 0 AND INSTR(names$, "@" + nm + "@") = 0 THEN names$ = names$ + nm + "@"
            END IF
            part = ""
        ELSE
            part = part + CHR$(c)
        END IF
    NEXT
END SUB

'Finds the parameters and local variables (DIM, REDIM, STATIC, FOR) of every SUB,
'FUNCTION and method of module file f$, once per file. A record per procedure in stdlibHideProcs$:
'CHR$(0) file CHR$(1) MKL$(first line) MKL$(last line) "@NAME@NAME@" CHR$(2).
SUB StdLib_ScanLocals (f$)
    DIM text AS STRING, lineText AS STRING, codeText AS STRING, st AS STRING, u AS STRING
    DIM fileKey AS STRING, names AS STRING, sharedNames AS STRING
    DIM p AS LONG, lineNo AS LONG, procStart AS LONG, pass AS LONG
    DIM q1 AS LONG, q2 AS LONG, k AS LONG
    DIM inDeclare AS INTEGER, inClass AS INTEGER, begins AS INTEGER, ends AS INTEGER

    fileKey = CHR$(0) + UCASE$(f$) + CHR$(1)
    IF INSTR(stdlibHideScanned$, fileKey) THEN EXIT SUB
    stdlibHideScanned$ = stdlibHideScanned$ + fileKey
    text = StdLib_ReadText$(f$)
    sharedNames = "@"
    'pass 1: the module's DIM SHARED names (a procedure may REDIM them); pass 2: the procedures
    FOR pass = 1 TO 2
        p = 1: lineNo = 0: procStart = 0: inDeclare = 0: inClass = 0
        DO WHILE p <= LEN(text)
            lineText = StdLib_NextPart$(text, p, CHR$(10))
            lineNo = lineNo + 1
            codeText = StdLib_CodeOf$(lineText)
            u = UCASE$(LTRIM$(RTRIM$(codeText)))
            IF RIGHT$(u, 1) = CHR$(13) THEN u = RTRIM$(LEFT$(u, LEN(u) - 1))
            u = StdLib_LTrimBlank$(u)
            begins = ClassSyntax_IsProcedureHeader%(u)
            ends = (LEFT$(u, 7) = "END SUB" OR LEFT$(u, 12) = "END FUNCTION")
            IF inClass THEN
                IF ClassSyntax_IsMethodHeader%(u) THEN begins = -1
                IF ClassSyntax_IsMethodEnd%(u) THEN ends = -1
                IF u = "END CLASS" THEN inClass = 0: procStart = 0
            ELSEIF procStart = 0 AND LEFT$(u, 6) = "CLASS " THEN
                inClass = -1
            END IF
            IF inDeclare THEN
                IF LEFT$(u, 11) = "END DECLARE" THEN inDeclare = 0
            ELSEIF LEFT$(u, 8) = "DECLARE " THEN
                IF INSTR(u, " LIBRARY") THEN inDeclare = -1
            ELSEIF procStart = 0 THEN
                IF begins THEN
                    procStart = lineNo
                    names = "@"
                    q1 = INSTR(codeText, "(")
                    q2 = _INSTRREV(codeText, ")")
                    IF pass = 2 AND q1 > 0 AND q2 > q1 THEN StdLib_AddListNames MID$(codeText, q1 + 1, q2 - q1 - 1), names, "@OPTIONAL@BYVAL@BYREF@", ""
                ELSEIF pass = 1 AND (LEFT$(u, 11) = "DIM SHARED " OR LEFT$(u, 13) = "REDIM SHARED ") THEN
                    StdLib_AddListNames MID$(u, INSTR(u, "SHARED ") + 7), sharedNames, "", ""
                END IF
            ELSEIF ends THEN
                IF pass = 2 AND LEN(names) > 1 THEN
                    stdlibHideProcs$ = stdlibHideProcs$ + fileKey + MKL$(procStart) + MKL$(lineNo) + names + CHR$(2)
                END IF
                procStart = 0
            ELSEIF pass = 2 THEN
                'each statement of the line
                DO
                    k = INSTR(u, ":")
                    IF k THEN st = LTRIM$(LEFT$(u, k - 1)): u = MID$(u, k + 1) ELSE st = LTRIM$(u): u = ""
                    IF LEFT$(st, 4) = "DIM " OR LEFT$(st, 6) = "REDIM " OR LEFT$(st, 7) = "STATIC " THEN
                        st = LTRIM$(MID$(st, INSTR(st, " ") + 1))
                        'REDIM _PRESERVE is of arrays that are there: those of the procedure are known
                        'from their DIM or REDIM, others can be SHARED ones of an imported module
                        IF LEFT$(st, 7) <> "SHARED " AND LEFT$(st, 10) <> "_PRESERVE " THEN StdLib_AddListNames st, names, "", sharedNames
                    ELSEIF LEFT$(st, 4) = "FOR " THEN
                        StdLib_AddListNames MID$(st, 5), names, "@EACH@", sharedNames
                    END IF
                LOOP WHILE LEN(u)
            END IF
        LOOP
    NEXT
END SUB

'The names ("@A@B@") to rename on line lineNo of module file f$; "" outside a procedure.
FUNCTION StdLib_LocalsAt$ (f$, lineNo AS LONG)
    DIM fileKey AS STRING
    DIM p AS LONG, q AS LONG, a AS LONG, b AS LONG

    'lines come in order: mostly the same procedure as the line before
    IF f$ = stdlibHideAtFile$ AND lineNo >= stdlibHideAtFrom AND lineNo <= stdlibHideAtTo THEN
        StdLib_LocalsAt$ = stdlibHideAtNames$
        EXIT FUNCTION
    END IF
    'the records of a file are in line order: go on from the last one found, and remember
    'the lines between two of them too (searching from the first record for each of those
    'lines took a tenth of the compile of a program with a large package)
    fileKey = CHR$(0) + UCASE$(f$) + CHR$(1)
    IF f$ = stdlibHideAtFile$ AND lineNo > stdlibHideAtTo THEN p = stdlibHideAtNext ELSE p = INSTR(stdlibHideProcs$, fileKey)
    stdlibHideAtFile$ = f$: stdlibHideAtFrom = lineNo: stdlibHideAtTo = 2147483647
    stdlibHideAtNames$ = "": stdlibHideAtNext = 0
    DO WHILE p
        q = p + LEN(fileKey)
        a = CVL(MID$(stdlibHideProcs$, q, 4))
        IF lineNo < a THEN stdlibHideAtTo = a - 1: stdlibHideAtNext = p: EXIT FUNCTION
        b = CVL(MID$(stdlibHideProcs$, q + 4, 4))
        p = INSTR(q + 8, stdlibHideProcs$, CHR$(2))
        IF lineNo <= b THEN
            stdlibHideAtTo = b
            stdlibHideAtNames$ = MID$(stdlibHideProcs$, q + 8, p - q - 8)
            stdlibHideAtNext = INSTR(p, stdlibHideProcs$, fileKey)
            StdLib_LocalsAt$ = stdlibHideAtNames$
            EXIT FUNCTION
        END IF
        p = INSTR(p, stdlibHideProcs$, fileKey)
    LOOP
END FUNCTION

'Line lineNo of file f$ as the compiler reads it: in a standard library module, the
'parameters and local variables of the procedure it belongs to become QBNexLib_<name>.
'Strings, comments, members after a dot and &H/&O/&B literals stay as written.
FUNCTION StdLib_HideLocals$ (f$, lineNo AS LONG, sourceLine$)
    DIM lineText AS STRING, names AS STRING, r AS STRING, w AS STRING, before AS STRING, opens AS INTEGER, starts AS INTEGER
    DIM i AS LONG, j AS LONG, c AS LONG, pc AS LONG, segStart AS LONG

    StdLib_HideLocals$ = sourceLine$
    IF StdLib_IsModuleFile%(f$) = 0 THEN EXIT FUNCTION
    StdLib_ScanLocals f$
    names = StdLib_LocalsAt$(f$, lineNo)
    IF LEN(names) < 3 THEN EXIT FUNCTION
    lineText = sourceLine$
    'the {name} of a $"..." are names too
    IF INSTR(lineText, "$" + CHR$(34)) THEN lineText = SyntaxExt_Interpolate$(lineText)
    StdLib_HideLocals$ = lineText
    segStart = 1
    starts = -1
    i = 1
    DO WHILE i <= LEN(lineText)
        c = ASC(lineText, i)
        IF c = 34 THEN
            j = INSTR(i + 1, lineText, CHR$(34))
            IF j = 0 THEN j = LEN(lineText)
            i = j + 1
        ELSEIF c = 39 THEN
            EXIT DO
        ELSEIF (c >= 65 AND c <= 90) OR (c >= 97 AND c <= 122) THEN
            j = i + 1
            DO WHILE j <= LEN(lineText)
                pc = ASC(lineText, j)
                IF (pc >= 65 AND pc <= 90) OR (pc >= 97 AND pc <= 122) OR (pc >= 48 AND pc <= 57) OR pc = 95 THEN j = j + 1 ELSE EXIT DO
            LOOP
            w = MID$(lineText, i, j - i)
            pc = 0
            IF i > 1 THEN pc = ASC(lineText, i - 1)
            IF UCASE$(w) = "REM" THEN EXIT DO
            IF pc <> 46 AND pc <> 38 THEN
                w = UCASE$(w)
                'AS Num and NEW Num name a type, also with a variable num; OPEN f$ AS n and
                'NAME a$ AS b$ do not
                IF (w = "OPEN" OR w = "NAME") AND INSTR(" (" + CHR$(9) + CHR$(34), MID$(lineText, j, 1)) > 0 THEN opens = -1
                IF INSTR(names, "@" + w + "@") = 0 THEN
                ELSEIF opens = 0 AND (before = "AS" OR before = "NEW") THEN
                ELSEIF StdLib_IsKeywordHere%(lineText, w, j, before, starts) THEN
                ELSE
                    r = r + MID$(lineText, segStart, i - segStart) + "QBNexLib_" + MID$(lineText, i, j - i)
                    segStart = j
                END IF
                before = w
                starts = (w = "THEN" OR w = "ELSE" OR (w = "STATIC" AND starts <> 0))
            END IF
            i = j
        ELSEIF (c >= 48 AND c <= 57) OR c = 95 THEN
            'digits run into a name: 1E5, x1, a_b
            j = i + 1
            DO WHILE j <= LEN(lineText)
                pc = ASC(lineText, j)
                IF (pc >= 65 AND pc <= 90) OR (pc >= 97 AND pc <= 122) OR (pc >= 48 AND pc <= 57) OR pc = 95 THEN j = j + 1 ELSE EXIT DO
            LOOP
            i = j
        ELSE
            IF c <> 32 AND c <> 9 THEN before = CHR$(c): starts = (c = 58)
            IF c = 58 THEN opens = 0
            i = i + 1
        END IF
    LOOP
    IF segStart > 1 THEN StdLib_HideLocals$ = r + MID$(lineText, segStart)
END FUNCTION

'The words of CLASS, TRY, FOR EACH and OPTIONAL are not reserved: a parameter can be named
'method. Whether word w$, which ends before position after, is such a word where it stands.
'before$: the word or character before it; starts: it begins a statement.
FUNCTION StdLib_IsKeywordHere% (lineText$, w$, after AS LONG, before$, starts AS INTEGER)
    DIM i AS LONG, c AS STRING, following AS STRING

    IF INSTR(" METHOD PROPERTY CONSTRUCTOR GET SET LET NEW EACH IN OPTIONAL TRY CATCH FINALLY ENUM ", " " + w$ + " ") = 0 THEN EXIT FUNCTION
    i = after
    DO WHILE i <= LEN(lineText$)
        IF ASC(lineText$, i) <> 32 AND ASC(lineText$, i) <> 9 THEN EXIT DO
        i = i + 1
    LOOP
    c = MID$(lineText$, i, 1)
    following = UCASE$(StdLib_LeadingName$(MID$(lineText$, i)))
    SELECT CASE w$
        CASE "METHOD", "PROPERTY", "CONSTRUCTOR"
            IF before$ = "END" OR before$ = "EXIT" THEN StdLib_IsKeywordHere% = -1: EXIT FUNCTION
            IF starts THEN StdLib_IsKeywordHere% = (LEN(following) > 0 OR c = "_" OR (w$ = "CONSTRUCTOR" AND c <> "="))
        CASE "GET", "SET", "LET"
            StdLib_IsKeywordHere% = (before$ = "PROPERTY")
        CASE "NEW"
            IF LEN(following) = 0 OR INSTR("=(,", before$) = 0 THEN EXIT FUNCTION
            StdLib_IsKeywordHere% = (INSTR(" THEN ELSE GOTO GOSUB TO STEP AND OR XOR EQV IMP MOD IS AS FOR _ANDALSO _ORELSE ", " " + following + " ") = 0)
        CASE "EACH"
            StdLib_IsKeywordHere% = (before$ = "FOR" AND c <> "=")
        CASE "IN"
            StdLib_IsKeywordHere% = (UCASE$(LEFT$(StdLib_LTrimBlank$(lineText$), 9)) = "FOR EACH " AND LEN(following) > 0 AND before$ <> "EACH")
        CASE "OPTIONAL"
            StdLib_IsKeywordHere% = (LEN(following) > 0 AND following <> "AS")
        CASE ELSE 'TRY, CATCH name, FINALLY, ENUM name
            IF before$ = "END" THEN StdLib_IsKeywordHere% = -1: EXIT FUNCTION
            IF starts THEN StdLib_IsKeywordHere% = (LEN(c) = 0 OR c = "'" OR LEN(following) > 0)
    END SELECT
END FUNCTION

'The program's own names may not start with QBNexLib_ (StdLib_HideLocals$).
FUNCTION StdLib_ReservedName% (n$)
    IF UCASE$(LEFT$(n$, 9)) <> "QBNEXLIB_" THEN EXIT FUNCTION
    IF StdLib_InModuleLine% THEN EXIT FUNCTION
    'the methods of a module's classes come behind it (NextDeferredLine$)
    IF stdlibMethodLine THEN IF INSTR(stdlibHideProcs$, "@" + UCASE$(ClassSyntax_RemoveTypeSuffix$(MID$(n$, 10))) + "@") THEN EXIT FUNCTION
    stdlibReservedHit$ = n$
    StdLib_ReservedName% = -1
END FUNCTION

'Records the module-level names of module file path$ (TYPEs, CONSTs, DIM SHARED,
'procedures) for StdLib_ExplainNameError$.
SUB StdLib_NoteGlobals (path$)
    DIM text AS STRING, u AS STRING, modKey AS STRING, nm AS STRING, list AS STRING
    DIM p AS LONG, k AS LONG

    nm = StdLib_ImportOriginOf$(path$, modKey)
    IF LEN(modKey) = 0 THEN
        modKey = LCASE$(MID$(path$, Path_LastSep&(path$) + 1))
        IF RIGHT$(modKey, 4) = ".bas" THEN modKey = LEFT$(modKey, LEN(modKey) - 4)
    END IF
    text = StdLib_ReadText$(path$)
    p = 1
    DO WHILE p <= LEN(text)
        u = UCASE$(LTRIM$(RTRIM$(StdLib_CodeOf$(StdLib_NextPart$(text, p, CHR$(10))))))
        IF RIGHT$(u, 1) = CHR$(13) THEN u = RTRIM$(LEFT$(u, LEN(u) - 1))
        nm = ""
        list = ""
        IF LEFT$(u, 5) = "TYPE " THEN nm = StdLib_LeadingName$(MID$(u, 6))
        IF LEFT$(u, 6) = "CONST " THEN nm = StdLib_LeadingName$(MID$(u, 7))
        IF LEFT$(u, 4) = "SUB " THEN nm = StdLib_LeadingName$(MID$(u, 5))
        IF LEFT$(u, 9) = "FUNCTION " THEN nm = StdLib_LeadingName$(MID$(u, 10))
        IF LEFT$(u, 11) = "DIM SHARED " THEN list = "@": StdLib_AddListNames MID$(u, 12), list, "", ""
        IF LEN(nm) THEN list = "@" + nm + "@"
        DO WHILE LEN(list) > 1
            k = INSTR(2, list, "@")
            nm = MID$(list, 2, k - 2)
            list = MID$(list, k)
            IF INSTR(stdlibGlobalNames$, "@" + nm + "=") = 0 THEN stdlibGlobalNames$ = stdlibGlobalNames$ + "@" + nm + "=" + modKey
        LOOP
    LOOP
    stdlibGlobalNames$ = stdlibGlobalNames$ + "@"
END SUB

'A message about a name that the program and the standard library both use says so.
FUNCTION StdLib_ExplainNameError$ (m$)
    DIM nm AS STRING, modKey AS STRING
    DIM p AS LONG, q AS LONG

    StdLib_ExplainNameError$ = m$
    IF LEN(stdlibReservedHit$) THEN
        IF LEFT$(m$, 7) = "Invalid" THEN
            StdLib_ExplainNameError$ = "Invalid name (" + stdlibReservedHit$ + "): names starting with QBNexLib_ are kept for the variables of the standard library"
        END IF
        stdlibReservedHit$ = ""
        EXIT FUNCTION
    END IF
    IF m$ = "Undefined type" AND LEN(classSyntaxTypes) > 0 THEN
        'the first field of each class
        IF ClassSyntax_FindUDTIndex&("QBNex_ObjectHeader") = 0 THEN
            StdLib_ExplainNameError$ = "CLASS needs the object system of the standard library: add '$IMPORT:'oop.class' at the top of the program"
            EXIT FUNCTION
        END IF
    END IF
    IF LEFT$(m$, 21) <> "Name already in use (" THEN EXIT FUNCTION
    q = INSTR(22, m$, ")")
    IF q = 0 THEN EXIT FUNCTION
    nm = UCASE$(StdLib_LeadingName$(MID$(m$, 22, q - 22)))
    p = INSTR(stdlibGlobalNames$, "@" + nm + "=")
    IF p = 0 OR LEN(nm) = 0 THEN EXIT FUNCTION
    p = p + LEN(nm) + 2
    q = INSTR(p, stdlibGlobalNames$, "@")
    modKey = MID$(stdlibGlobalNames$, p, q - p)
    StdLib_ExplainNameError$ = m$ + ": also a name of the standard library module " + modKey + "; rename yours, or import only the modules the program uses"
END FUNCTION