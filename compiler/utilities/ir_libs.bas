' Finds the libraries that DECLARE LIBRARY names (part of qbnex.bas)

'DECLARE DYNAMIC LIBRARY "path/name[:version]", and DECLARE LIBRARY with no static
'library or header: is there a shared library the runner can open? Windows probes the
'files qb-ffi's loader tries, in its order (crates/engine/ffi/src/loader.rs,
'candidates_for): a written path first (and that path under System32), then the bare
'name in the program's folder, System32, the Windows folder and each absolute PATH
'folder, never the current directory. API set names (api-ms-*, ext-ms-*) have no file;
'the loader's own search resolves them, so they are accepted. Linux and macOS leave the
'search to the loader at run time (ld.so finds libraries outside /usr/lib, such as the
'multiarch folders, and macOS system libraries are only in the dyld cache), so they
'always accept and a missing library is error 453 at the first call.
FUNCTION IrSharedLibFound% (libpath$, x$)
    DIM root$, sys$, pd$, pathv$, d$, b$, p AS LONG, q AS LONG
    IF os$ <> "WIN" THEN IrSharedLibFound% = -1: EXIT FUNCTION
    IF LCASE$(LEFT$(x$, 7)) = "api-ms-" OR LCASE$(LEFT$(x$, 7)) = "ext-ms-" THEN IrSharedLibFound% = -1: EXIT FUNCTION
    root$ = ENVIRON$("SYSTEMROOT"): IF root$ = "" THEN root$ = "C:\Windows"
    IF RIGHT$(root$, 1) = "\" OR RIGHT$(root$, 1) = "/" THEN root$ = LEFT$(root$, LEN(root$) - 1)
    sys$ = root$ + "\System32\"
    IF LEN(libpath$) THEN
        IF _FILEEXISTS(libpath$ + x$ + ".dll") OR _FILEEXISTS(sys$ + libpath$ + x$ + ".dll") THEN IrSharedLibFound% = -1: EXIT FUNCTION
    END IF
    'a package's library: copied next to the program when it is built
    IF IrPackageLibFound%(x$) THEN IrSharedLibFound% = -1: EXIT FUNCTION
    pd$ = IrProgramDir$
    IF LEN(pd$) THEN
        IF _FILEEXISTS(pd$ + x$ + ".dll") THEN IrSharedLibFound% = -1: EXIT FUNCTION
    END IF
    IF _FILEEXISTS(sys$ + x$ + ".dll") OR _FILEEXISTS(root$ + "\" + x$ + ".dll") THEN IrSharedLibFound% = -1: EXIT FUNCTION
    pathv$ = ENVIRON$("PATH") + ";"
    p = 1
    DO
        q = INSTR(p, pathv$, ";")
        IF q = 0 THEN EXIT DO
        d$ = LTRIM$(RTRIM$(MID$(pathv$, p, q - p)))
        p = q + 1
        IF LEFT$(d$, 1) = CHR$(34) THEN d$ = MID$(d$, 2)
        IF RIGHT$(d$, 1) = CHR$(34) THEN d$ = LEFT$(d$, LEN(d$) - 1)
        'only folders that do not depend on the current directory, as the loader does
        b$ = LEFT$(d$, 1)
        IF (MID$(d$, 2, 1) = ":" AND (MID$(d$, 3, 1) = "\" OR MID$(d$, 3, 1) = "/") AND UCASE$(b$) >= "A" AND UCASE$(b$) <= "Z") OR b$ = "\" OR b$ = "/" THEN
            DO WHILE RIGHT$(d$, 1) = "\" OR RIGHT$(d$, 1) = "/"
                d$ = LEFT$(d$, LEN(d$) - 1)
            LOOP
            IF _FILEEXISTS(d$ + "\" + x$ + ".dll") THEN IrSharedLibFound% = -1: EXIT FUNCTION
        END IF
    LOOP
END FUNCTION

'Does a package the program imports carry the library x$ (x.dll, libx.so, libx.dylib)?
'IrCopyPackageLibs puts it next to the program, where the runner looks first.
FUNCTION IrPackageLibFound% (x$)
    DIM used$, p AS LONG, pv$, dir$, idx$, l$, q AS LONG, b$, k AS LONG
    IF LEN(stdlibPackagesUsed$) < 2 THEN EXIT FUNCTION
    used$ = MID$(stdlibPackagesUsed$, 2)
    p = 1
    DO WHILE p <= LEN(used$)
        pv$ = StdLib_NextPart$(used$, p, "@")
        dir$ = StdLib_PackageDir$(StdLib_IndexField$(pv$, 1), StdLib_IndexField$(pv$, 2))
        idx$ = StdLib_ReadLines$(dir$ + "index.txt")
        q = 1
        DO WHILE q <= LEN(idx$)
            l$ = StdLib_NextPart$(idx$, q, CHR$(10))
            IF StdLib_IndexField$(l$, 1) <> "lib" THEN _CONTINUE
            b$ = LCASE$(StdLib_IndexField$(l$, 2))
            k = _INSTRREV(b$, "/")
            IF k THEN b$ = MID$(b$, k + 1)
            IF b$ = LCASE$(x$) + ".dll" OR b$ = "lib" + LCASE$(x$) + ".so" OR b$ = "lib" + LCASE$(x$) + ".dylib" THEN IrPackageLibFound% = -1: EXIT FUNCTION
        LOOP
    LOOP
END FUNCTION
'Is there a library (or a header) named x$ in folder$, which ends in a separator? The
'names DECLARE [DYNAMIC] LIBRARY looks for: x.dll, libx.so[.ver], libx[.ver].dylib, the
'static ones and the headers, or x$ itself when it names the file.
FUNCTION LibraryFilesInFolder% (folder$, x$, libver$)
    DIM b$, l$
    b$ = folder$ + x$
    l$ = folder$ + "lib" + x$
    IF _FILEEXISTS(b$ + ".dll") OR _FILEEXISTS(l$ + ".so") OR _FILEEXISTS(l$ + ".dylib") OR _FILEEXISTS(b$) THEN LibraryFilesInFolder% = -1: EXIT FUNCTION
    IF _FILEEXISTS(b$ + ".lib") OR _FILEEXISTS(b$ + ".a") OR _FILEEXISTS(b$ + ".o") OR _FILEEXISTS(l$ + ".a") OR _FILEEXISTS(l$ + ".o") THEN LibraryFilesInFolder% = -1: EXIT FUNCTION
    IF _FILEEXISTS(b$ + ".h") OR _FILEEXISTS(b$ + ".hpp") THEN LibraryFilesInFolder% = -1: EXIT FUNCTION
    IF LEN(libver$) THEN
        IF _FILEEXISTS(l$ + ".so." + libver$) OR _FILEEXISTS(l$ + "." + libver$ + ".dylib") THEN LibraryFilesInFolder% = -1
    END IF
END FUNCTION

'the C header x$ (.h, then .hpp) in folder$, with the folder written as shown$; "" when there is none
FUNCTION HeaderFile$ (folder$, shown$, x$)
    IF _FILEEXISTS(folder$ + x$ + ".hpp") THEN HeaderFile$ = shown$ + x$ + ".hpp"
    IF _FILEEXISTS(folder$ + x$ + ".h") THEN HeaderFile$ = shown$ + x$ + ".h"
END FUNCTION

'The folder a library written with a folder was looked for in: next to the source file for
'a relative one that is not there either, else the folder as written ("" for a bare name).
FUNCTION LibraryFolderShown$ (libpath$, searched$)
    IF LEN(searched$) THEN LibraryFolderShown$ = searched$ ELSE LibraryFolderShown$ = libpath$
END FUNCTION

'"name" not found, and where it was looked for (IrSharedLibFound%'s folders on Windows):
'a library written with a folder in that folder (folder$, next to the source file for a
'relative one), a bare name in the program's folder and the system's folders.
FUNCTION LibraryNotFoundText$ (written$, folder$, x$)
    DIM r$, pd$
    r$ = CHR$(34) + written$ + CHR$(34) + " not found: there is no " + x$ + ".dll in "
    IF LEN(folder$) THEN
        r$ = r$ + folder$
    ELSE
        pd$ = IrProgramDir$
        IF LEN(pd$) THEN r$ = r$ + pd$ + ", "
        r$ = r$ + "System32, the Windows folder or a folder on the PATH"
    END IF
    LibraryNotFoundText$ = r$
END FUNCTION

'The folder the program is written to, which the runner searches first for a library
'named without a path: the folder of -o (relative to the folder the compiler was started
'from), else the source folder. IrFinish picks the output path by the same rules.
FUNCTION IrProgramDir$
    DIM o$
    o$ = outputfile_cmd$
    IF o$ <> "" THEN
        IF IsAbsolutePath%(o$) = 0 THEN o$ = JoinPath$(_STARTDIR$, o$)
        IrProgramDir$ = getfilepath$(o$)
        EXIT FUNCTION
    END IF
    IrProgramDir$ = path.exe$
END FUNCTION
