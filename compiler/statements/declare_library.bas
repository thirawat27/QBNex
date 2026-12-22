' DECLARE, DECLARE LIBRARY and what it names (part of qbnex.bas)

    'skip DECLARE SUB/FUNCTION
    IF n >= 1 THEN
        IF firstelement$ = "DECLARE" THEN

            IF secondelement$ = "LIBRARY" OR secondelement$ = "DYNAMIC" OR secondelement$ = "CUSTOMTYPE" OR secondelement$ = "STATIC" THEN

                declaringlibrary = 1
                dynamiclibrary = 0
                customtypelibrary = 0
                indirectlibrary = 0
                staticlinkedlibrary = 0

                x = 3
                l$ = SCase$("Declare" + sp + "Library")

                IF secondelement$ = "DYNAMIC" THEN
                    e$ = getelement$(a$, 3): IF e$ <> "LIBRARY" THEN a$ = "Expected DYNAMIC LIBRARY " + CHR$(34) + "..." + CHR$(34): GOTO errmes
                    dynamiclibrary = 1
                    x = 4
                    l$ = SCase$("Declare" + sp + "Dynamic" + sp + "Library")
                    IF n = 3 THEN a$ = "Expected DECLARE DYNAMIC LIBRARY " + CHR$(34) + "..." + CHR$(34): GOTO errmes
                    indirectlibrary = 1
                END IF

                IF secondelement$ = "CUSTOMTYPE" THEN
                    e$ = getelement$(a$, 3): IF e$ <> "LIBRARY" THEN a$ = "Expected CUSTOMTYPE LIBRARY": GOTO errmes
                    customtypelibrary = 1
                    x = 4
                    l$ = SCase$("Declare" + sp + "CustomType" + sp + "Library")
                    indirectlibrary = 1
                END IF

                IF secondelement$ = "STATIC" THEN
                    e$ = getelement$(a$, 3): IF e$ <> "LIBRARY" THEN a$ = "Expected STATIC LIBRARY": GOTO errmes
                    x = 4
                    l$ = SCase$("Declare" + sp + "Static" + sp + "Library")
                    staticlinkedlibrary = 1
                END IF

                sfdeclare = 0: sfheader = 0
                IrLibSpec = ""

                IF n >= x THEN

                    sfdeclare = 1

                    addlibrary:

                    libname$ = ""
                    headername$ = ""


                    'assume library name in double quotes follows
                    'assume library is in main qbnex folder
                    x$ = getelement$(ca$, x)
                    IF ASC(x$) <> 34 THEN a$ = "Expected LIBRARY " + CHR$(34) + "..." + CHR$(34): GOTO errmes
                    x$ = RIGHT$(x$, LEN(x$) - 1)
                    z = INSTR(x$, CHR$(34))
                    IF z = 0 THEN a$ = "Expected LIBRARY " + CHR$(34) + "..." + CHR$(34): GOTO errmes
                    x$ = LEFT$(x$, z - 1)

                    IF dynamiclibrary <> 0 AND LEN(x$) = 0 THEN a$ = "Expected DECLARE DYNAMIC LIBRARY " + CHR$(34) + "..." + CHR$(34): GOTO errmes
                    IF customtypelibrary <> 0 AND LEN(x$) = 0 THEN a$ = "Expected DECLARE CUSTOMTYPE LIBRARY " + CHR$(34) + "..." + CHR$(34): GOTO errmes


                    'convert '\\' to '\'
                    WHILE INSTR(x$, "\\")
                        z = INSTR(x$, "\\")
                        x$ = LEFT$(x$, z - 1) + RIGHT$(x$, LEN(x$) - z)
                    WEND

                    autoformat_x$ = x$ 'used for autolayout purposes

                    'Remove version number from library name
                    'Eg. libname:1.0 becomes libname <-> 1.0 which later becomes libname.so.1.0
                    v$ = ""
                    striplibver:
                    FOR z = LEN(x$) TO 1 STEP -1
                        a = ASC(x$, z)
                        IF a = ASC_BACKSLASH OR a = ASC_FORWARDSLASH THEN EXIT FOR
                        IF a = ASC_FULLSTOP OR a = ASC_COLON THEN
                            IF isuinteger(RIGHT$(x$, LEN(x$) - z)) THEN
                                IF LEN(v$) THEN v$ = RIGHT$(x$, LEN(x$) - z) + "." + v$ ELSE v$ = RIGHT$(x$, LEN(x$) - z)
                                x$ = LEFT$(x$, z - 1)
                                IF a = ASC_COLON THEN EXIT FOR
                                GOTO striplibver
                            ELSE
                                EXIT FOR
                            END IF
                        END IF
                    NEXT
                    libver$ = v$


                    IF os$ = "WIN" THEN
                        'convert forward-slashes to back-slashes
                        DO WHILE INSTR(x$, "/")
                            z = INSTR(x$, "/")
                            x$ = LEFT$(x$, z - 1) + "\" + RIGHT$(x$, LEN(x$) - z)
                        LOOP
                    END IF

                    IF os$ = "LNX" THEN
                        'convert any back-slashes to forward-slashes
                        DO WHILE INSTR(x$, "\")
                            z = INSTR(x$, "\")
                            x$ = LEFT$(x$, z - 1) + "/" + RIGHT$(x$, LEN(x$) - z)
                        LOOP
                    END IF

                    'Separate path from name
                    libpath$ = ""
                    FOR z = LEN(x$) TO 1 STEP -1
                        a = ASC(x$, z)
                        IF a = 47 OR a = 92 THEN '\ or /
                        libpath$ = LEFT$(x$, z)
                        x$ = RIGHT$(x$, LEN(x$) - z)
                        EXIT FOR
                    END IF
                NEXT

                'Accept ./ and .\ as a reference to the source file
                'folder, replacing it with the actual full path, if available
                IF libpath$ = "./" OR libpath$ = ".\" THEN
                    libpath$ = ""
                    libpath$ = path.source$
                    'a source file named without a folder is in the folder the compiler
                    'started in; a bare name would be searched for in the program's and
                    'the system folders at run time, not in the source folder
                    IF LEN(libpath$) = 0 THEN libpath$ = currentdir$
                    IF LEN(libpath$) > 0 AND RIGHT$(libpath$, 1) <> pathsep$ THEN libpath$ = libpath$ + pathsep$
                END IF
                'a relative folder ("lib\x", "./lib/x") is next to the source file too, as "./x"
                'is, when the library is there (not in the QBNex folder the compiler works in);
                'else the path stays as written (the loader also tries it under System32)
                libsearched$ = ""
                IF LEN(libpath$) > 0 AND IsAbsolutePath%(libpath$) = 0 THEN
                    libsearched$ = libpath$
                    DO WHILE LEFT$(libsearched$, 2) = "./" OR LEFT$(libsearched$, 2) = ".\"
                        libsearched$ = MID$(libsearched$, 3)
                    LOOP
                    IF LEN(path.source$) THEN libsearched$ = JoinPath$(path.source$, libsearched$) ELSE libsearched$ = JoinPath$(_STARTDIR$, libsearched$)
                    IF LibraryFilesInFolder%(libsearched$, x$, libver$) THEN libpath$ = libsearched$
                END IF

                'Create a path which can be used for inline code (uses \\ instead of \)
                libpath_inline$ = ""
                FOR z = 1 TO LEN(libpath$)
                    a = ASC(libpath$, z)
                    libpath_inline$ = libpath_inline$ + CHR$(a)
                    IF a = 92 THEN libpath_inline$ = libpath_inline$ + "\"
                NEXT

                'QIR: the runner opens this library (qb-ffi: name.dll, libname.so, libname.dylib)
                IF LEN(IrLibSpec) = 0 AND LEN(x$) > 0 THEN
                    IrLibSpec = libpath$ + x$
                    IF LEN(libver$) THEN IrLibSpec = IrLibSpec + ":" + libver$
                END IF

                IF LEN(x$) THEN
                    IF dynamiclibrary = 0 THEN
                        'Static library

                        IF os$ = "WIN" THEN
                            'check for .lib
                            IF LEN(libname$) = 0 THEN
                                IF _FILEEXISTS(libpath$ + x$ + ".lib") THEN
                                    libname$ = libpath$ + x$ + ".lib"
                                END IF
                            END IF
                            'check for .a
                            IF LEN(libname$) = 0 THEN
                                IF _FILEEXISTS(libpath$ + x$ + ".a") THEN
                                    libname$ = libpath$ + x$ + ".a"
                                END IF
                            END IF
                            'check for .o
                            IF LEN(libname$) = 0 THEN
                                IF _FILEEXISTS(libpath$ + x$ + ".o") THEN
                                    libname$ = libpath$ + x$ + ".o"
                                END IF
                            END IF
                            'check for .lib
                            IF LEN(libname$) = 0 THEN
                                IF _FILEEXISTS(x$ + ".lib") THEN
                                    libname$ = x$ + ".lib"
                                END IF
                            END IF
                            'check for .a
                            IF LEN(libname$) = 0 THEN
                                IF _FILEEXISTS(x$ + ".a") THEN
                                    libname$ = x$ + ".a"
                                END IF
                            END IF
                            'check for .o
                            IF LEN(libname$) = 0 THEN
                                IF _FILEEXISTS(x$ + ".o") THEN
                                    libname$ = x$ + ".o"
                                END IF
                            END IF
                        END IF 'Windows

                        IF os$ = "LNX" THEN
                            IF staticlinkedlibrary = 0 THEN

                                IF MacOSX THEN 'dylib support
                                'check for .dylib (direct)
                                IF LEN(libname$) = 0 THEN
                                    IF _FILEEXISTS(libpath$ + "lib" + x$ + "." + libver$ + ".dylib") THEN
                                        libname$ = libpath$ + "lib" + x$ + "." + libver$ + ".dylib"
                                    END IF
                                END IF
                                IF LEN(libname$) = 0 THEN
                                    IF _FILEEXISTS(libpath$ + "lib" + x$ + ".dylib") THEN
                                        libname$ = libpath$ + "lib" + x$ + ".dylib"
                                    END IF
                                END IF
                            END IF

                            'check for .so (direct)
                            IF LEN(libname$) = 0 THEN
                                IF _FILEEXISTS(libpath$ + "lib" + x$ + ".so." + libver$) THEN
                                    libname$ = libpath$ + "lib" + x$ + ".so." + libver$
                                END IF
                            END IF
                            IF LEN(libname$) = 0 THEN
                                IF _FILEEXISTS(libpath$ + "lib" + x$ + ".so") THEN
                                    libname$ = libpath$ + "lib" + x$ + ".so"
                                END IF
                            END IF
                        END IF
                        'check for .a (direct)
                        IF LEN(libname$) = 0 THEN
                            IF _FILEEXISTS(libpath$ + "lib" + x$ + ".a") THEN
                                libname$ = libpath$ + "lib" + x$ + ".a"
                            END IF
                        END IF
                        'check for .o (direct)
                        IF LEN(libname$) = 0 THEN
                            IF _FILEEXISTS(libpath$ + "lib" + x$ + ".o") THEN
                                libname$ = libpath$ + "lib" + x$ + ".o"
                            END IF
                        END IF
                        IF staticlinkedlibrary = 0 THEN
                            'check for .so (usr/lib64)
                            IF LEN(libname$) = 0 THEN
                                IF _FILEEXISTS("/usr/lib64/" + libpath$ + "lib" + x$ + ".so." + libver$) THEN
                                    libname$ = "/usr/lib64/" + libpath$ + "lib" + x$ + ".so." + libver$
                                END IF
                            END IF
                            IF LEN(libname$) = 0 THEN
                                IF _FILEEXISTS("/usr/lib64/" + libpath$ + "lib" + x$ + ".so") THEN
                                    libname$ = "/usr/lib64/" + libpath$ + "lib" + x$ + ".so"
                                END IF
                            END IF
                        END IF
                        'check for .a (usr/lib64)
                        IF LEN(libname$) = 0 THEN
                            IF _FILEEXISTS("/usr/lib64/" + libpath$ + "lib" + x$ + ".a") THEN
                                libname$ = "/usr/lib64/" + libpath$ + "lib" + x$ + ".a"
                            END IF
                        END IF
                        IF staticlinkedlibrary = 0 THEN

                            IF MacOSX THEN 'dylib support
                            'check for .dylib (usr/lib)
                            IF LEN(libname$) = 0 THEN
                                IF _FILEEXISTS("/usr/lib/" + libpath$ + "lib" + x$ + "." + libver$ + ".dylib") THEN
                                    libname$ = "/usr/lib/" + libpath$ + "lib" + x$ + "." + libver$ + ".dylib"
                                END IF
                            END IF
                            IF LEN(libname$) = 0 THEN
                                IF _FILEEXISTS("/usr/lib/" + libpath$ + "lib" + x$ + ".dylib") THEN
                                    libname$ = "/usr/lib/" + libpath$ + "lib" + x$ + ".dylib"
                                END IF
                            END IF
                        END IF

                        'check for .so (usr/lib)
                        IF LEN(libname$) = 0 THEN
                            IF _FILEEXISTS("/usr/lib/" + libpath$ + "lib" + x$ + ".so." + libver$) THEN
                                libname$ = "/usr/lib/" + libpath$ + "lib" + x$ + ".so." + libver$
                            END IF
                        END IF
                        IF LEN(libname$) = 0 THEN
                            IF _FILEEXISTS("/usr/lib/" + libpath$ + "lib" + x$ + ".so") THEN
                                libname$ = "/usr/lib/" + libpath$ + "lib" + x$ + ".so"
                            END IF
                        END IF
                    END IF
                    'check for .a (usr/lib)
                    IF LEN(libname$) = 0 THEN
                        IF _FILEEXISTS("/usr/lib/" + libpath$ + "lib" + x$ + ".a") THEN
                            libname$ = "/usr/lib/" + libpath$ + "lib" + x$ + ".a"
                        END IF
                    END IF
                    '--------------------------(without path)------------------------------
                    IF staticlinkedlibrary = 0 THEN

                        IF MacOSX THEN 'dylib support
                        'check for .dylib (direct)
                        IF LEN(libname$) = 0 THEN
                            IF _FILEEXISTS("lib" + x$ + "." + libver$ + ".dylib") THEN
                                libname$ = "lib" + x$ + "." + libver$ + ".dylib"
                            END IF
                        END IF
                        IF LEN(libname$) = 0 THEN
                            IF _FILEEXISTS("lib" + x$ + ".dylib") THEN
                                libname$ = "lib" + x$ + ".dylib"
                            END IF
                        END IF
                    END IF

                    'check for .so (direct)
                    IF LEN(libname$) = 0 THEN
                        IF _FILEEXISTS("lib" + x$ + ".so." + libver$) THEN
                            libname$ = "lib" + x$ + ".so." + libver$
                        END IF
                    END IF
                    IF LEN(libname$) = 0 THEN
                        IF _FILEEXISTS("lib" + x$ + ".so") THEN
                            libname$ = "lib" + x$ + ".so"
                        END IF
                    END IF
                END IF
                'check for .a (direct)
                IF LEN(libname$) = 0 THEN
                    IF _FILEEXISTS("lib" + x$ + ".a") THEN
                        libname$ = "lib" + x$ + ".a"
                    END IF
                END IF
                'check for .o (direct)
                IF LEN(libname$) = 0 THEN
                    IF _FILEEXISTS("lib" + x$ + ".o") THEN
                        libname$ = "lib" + x$ + ".o"
                    END IF
                END IF
                IF staticlinkedlibrary = 0 THEN
                    'check for .so (usr/lib64)
                    IF LEN(libname$) = 0 THEN
                        IF _FILEEXISTS("/usr/lib64/" + "lib" + x$ + ".so." + libver$) THEN
                            libname$ = "/usr/lib64/" + "lib" + x$ + ".so." + libver$
                        END IF
                    END IF
                    IF LEN(libname$) = 0 THEN
                        IF _FILEEXISTS("/usr/lib64/" + "lib" + x$ + ".so") THEN
                            libname$ = "/usr/lib64/" + "lib" + x$ + ".so"
                        END IF
                    END IF
                END IF
                'check for .a (usr/lib64)
                IF LEN(libname$) = 0 THEN
                    IF _FILEEXISTS("/usr/lib64/" + "lib" + x$ + ".a") THEN
                        libname$ = "/usr/lib64/" + "lib" + x$ + ".a"
                    END IF
                END IF
                IF staticlinkedlibrary = 0 THEN

                    IF MacOSX THEN 'dylib support
                    'check for .dylib (usr/lib)
                    IF LEN(libname$) = 0 THEN
                        IF _FILEEXISTS("/usr/lib/" + "lib" + x$ + "." + libver$ + ".dylib") THEN
                            libname$ = "/usr/lib/" + "lib" + x$ + "." + libver$ + ".dylib"
                        END IF
                    END IF
                    IF LEN(libname$) = 0 THEN
                        IF _FILEEXISTS("/usr/lib/" + "lib" + x$ + ".dylib") THEN
                            libname$ = "/usr/lib/" + "lib" + x$ + ".dylib"
                        END IF
                    END IF
                END IF

                'check for .so (usr/lib)
                IF LEN(libname$) = 0 THEN
                    IF _FILEEXISTS("/usr/lib/" + "lib" + x$ + ".so." + libver$) THEN
                        libname$ = "/usr/lib/" + "lib" + x$ + ".so." + libver$
                    END IF
                END IF
                IF LEN(libname$) = 0 THEN
                    IF _FILEEXISTS("/usr/lib/" + "lib" + x$ + ".so") THEN
                        libname$ = "/usr/lib/" + "lib" + x$ + ".so"
                    END IF
                END IF
            END IF
            'check for .a (usr/lib)
            IF LEN(libname$) = 0 THEN
                IF _FILEEXISTS("/usr/lib/" + "lib" + x$ + ".a") THEN
                    libname$ = "/usr/lib/" + "lib" + x$ + ".a"
                END IF
            END IF
        END IF 'Linux


        'check for header
        IF LEN(headername$) = 0 THEN
            IF os$ = "WIN" THEN
                IF _FILEEXISTS(libpath$ + x$ + ".h") THEN
                    headername$ = libpath_inline$ + x$ + ".h"
                    IF customtypelibrary = 0 THEN sfdeclare = 0
                    sfheader = 1
                    GOTO GotHeader
                END IF
                IF _FILEEXISTS(libpath$ + x$ + ".hpp") THEN
                    headername$ = libpath_inline$ + x$ + ".hpp"
                    IF customtypelibrary = 0 THEN sfdeclare = 0
                    sfheader = 1
                    GOTO GotHeader
                END IF
                '--------------------------(without path)------------------------------
                IF _FILEEXISTS(x$ + ".h") THEN
                    headername$ = x$ + ".h"
                    IF customtypelibrary = 0 THEN sfdeclare = 0
                    sfheader = 1
                    GOTO GotHeader
                END IF
                IF _FILEEXISTS(x$ + ".hpp") THEN
                    headername$ = x$ + ".hpp"
                    IF customtypelibrary = 0 THEN sfdeclare = 0
                    sfheader = 1
                    GOTO GotHeader
                END IF
            END IF 'Windows

            IF os$ = "LNX" THEN
                IF _FILEEXISTS(libpath$ + x$ + ".h") THEN
                    headername$ = libpath_inline$ + x$ + ".h"
                    IF customtypelibrary = 0 THEN sfdeclare = 0
                    sfheader = 1
                    GOTO GotHeader
                END IF
                IF _FILEEXISTS(libpath$ + x$ + ".hpp") THEN
                    headername$ = libpath_inline$ + x$ + ".hpp"
                    IF customtypelibrary = 0 THEN sfdeclare = 0
                    sfheader = 1
                    GOTO GotHeader
                END IF
                IF _FILEEXISTS("/usr/include/" + libpath$ + x$ + ".h") THEN
                    headername$ = "/usr/include/" + libpath_inline$ + x$ + ".h"
                    IF customtypelibrary = 0 THEN sfdeclare = 0
                    sfheader = 1
                    GOTO GotHeader
                END IF
                IF _FILEEXISTS("/usr/include/" + libpath$ + x$ + ".hpp") THEN
                    headername$ = "/usr/include/" + libpath_inline$ + x$ + ".hpp"
                    IF customtypelibrary = 0 THEN sfdeclare = 0
                    sfheader = 1
                    GOTO GotHeader
                END IF
                '--------------------------(without path)------------------------------
                IF _FILEEXISTS(x$ + ".h") THEN
                    headername$ = x$ + ".h"
                    IF customtypelibrary = 0 THEN sfdeclare = 0
                    sfheader = 1
                    GOTO GotHeader
                END IF
                IF _FILEEXISTS(x$ + ".hpp") THEN
                    headername$ = x$ + ".hpp"
                    IF customtypelibrary = 0 THEN sfdeclare = 0
                    sfheader = 1
                    GOTO GotHeader
                END IF
                IF _FILEEXISTS("/usr/include/" + x$ + ".h") THEN
                    headername$ = "/usr/include/" + x$ + ".h"
                    IF customtypelibrary = 0 THEN sfdeclare = 0
                    sfheader = 1
                    GOTO GotHeader
                END IF
                IF _FILEEXISTS("/usr/include/" + x$ + ".hpp") THEN
                    headername$ = "/usr/include/" + x$ + ".hpp"
                    IF customtypelibrary = 0 THEN sfdeclare = 0
                    sfheader = 1
                    GOTO GotHeader
                END IF
            END IF 'Linux

            GotHeader:
        END IF

        'Headers are never compiled: a header whose functions are not in a library the
        'program can load (inline functions, macros) cannot be called. Say so now instead of
        'failing with error 453 when the program runs.
        IF LEN(headername$) <> 0 AND LEN(libname$) = 0 THEN
            IF _FILEEXISTS(libpath$ + x$ + ".dll") = 0 AND _FILEEXISTS(libpath$ + "lib" + x$ + ".so") = 0 AND _FILEEXISTS(libpath$ + "lib" + x$ + ".dylib") = 0 THEN
                a$ = "DECLARE LIBRARY " + CHR$(34) + x$ + CHR$(34) + " names the header file " + headername$ + ": header files are not supported. Build the functions into a DLL (.so, .dylib) and declare that library": GOTO errmes
            END IF
        END IF

    ELSE
        'dynamic library: the runner opens it by name (IrLibSpec) with qb-ffi's search, so
        'this checks the files that search tries (IrSharedLibFound, as for DECLARE LIBRARY)
        IF IrSharedLibFound%(libpath$, x$) THEN libname$ = libpath$ + x$

END IF 'Dynamic

'library found?
IF dynamiclibrary <> 0 AND LEN(libname$) = 0 THEN a$ = "DYNAMIC LIBRARY " + LibraryNotFoundText$(autoformat_x$, LibraryFolderShown$(libpath$, libsearched$), x$): GOTO errmes
'QIR has no linker: DECLARE LIBRARY "name" without a static library or header uses the
'shared library of that name at run time, as DECLARE DYNAMIC LIBRARY does
IF LEN(libname$) = 0 AND LEN(headername$) = 0 THEN
    IF IrSharedLibFound%(libpath$, x$) = 0 THEN a$ = "LIBRARY " + LibraryNotFoundText$(autoformat_x$, LibraryFolderShown$(libpath$, libsearched$), x$): GOTO errmes
END IF

END IF

l$ = l$ + sp + CHR$(34) + autoformat_x$ + CHR$(34)

IF n > x THEN
    IF dynamiclibrary THEN a$ = "Cannot specify multiple DYNAMIC LIBRARY names in a single DECLARE statement": GOTO errmes
    x = x + 1: x2$ = getelement$(a$, x): IF x2$ <> "," THEN a$ = "Expected ,": GOTO errmes
    l$ = l$ + sp2 + ","
    x = x + 1: IF x > n THEN a$ = "Expected , ...": GOTO errmes
    GOTO addlibrary
END IF

END IF 'n>=x

layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
GOTO finishednonexec
END IF

IF n >= 3 AND secondelement$ = "SUB" THEN declaredsubnames$ = declaredsubnames$ + sp + getelement$(a$, 3) + sp 'for the 'Subprogram missing' diagnostic
GOTO finishednonexec 'note: no layout required
END IF
END IF

