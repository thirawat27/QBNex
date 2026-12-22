'All variables will be of type LONG unless explicitly defined
DEFLNG A-Z

'All arrays will be dynamically allocated so they can be REDIM-ed
'$DYNAMIC

'A command-line program: it reads and writes the console and has no screen
$CONSOLE:ONLY

'Mostly string work, and short runs: the interpreter alone is as fast as with the JIT
'and needs a fraction of the memory
$JIT:OFF

$EXEICON:'./qbnex.ico'

$VERSIONINFO:FILEVERSION#=2,6,2,0
$VERSIONINFO:PRODUCTVERSION#=2,6,2,0
$VERSIONINFO:CompanyName=thirawat27
$VERSIONINFO:FileDescription=QBNex CLI Compiler
$VERSIONINFO:FileVersion=2.6.2
$VERSIONINFO:InternalName=qb.exe
$VERSIONINFO:LegalCopyright=Copyright (c) 2026 thirawat27
$VERSIONINFO:LegalTrademarks=QBNex
$VERSIONINFO:OriginalFilename=qb.exe
$VERSIONINFO:ProductName=QBNex
$VERSIONINFO:ProductVersion=2.6.2
$VERSIONINFO:Comments=QBNex IS a modern extended BASIC programming language that retains QB4.5/QBasic compatibility AND compiles native binaries FOR Windows, Linux AND macOS.
$VERSIONINFO:Web=https://github.com/thirawat27/QBNex

' Error handler declarations and bootstrap globals must stay above later implementation includes.
'$INCLUDE:'includes\bootstrap.bas'

DEFLNG A-Z

'-------- Optional layout component (1/2) --------

DIM SHARED OName(1000) AS STRING 'Operation name
DIM SHARED PL(1000) AS INTEGER 'Priority level
DIM SHARED PLFirst(0 TO 250) AS INTEGER, PLNext(0) AS INTEGER 'first operator of each level, next one of the same level
DIM SHARED PP_TypeMod(0) AS STRING, PP_ConvertedMod(0) AS STRING 'Prepass Name Conversion variables.
Set_OrderOfOperations

DIM SHARED vWatchOn, vWatchRecompileAttempts, vWatchDesiredState
DIM SHARED vWatchNewVariable$, vWatchVariableExclusions$
vWatchVariableExclusions$ = "@__LONG_VWATCH_LINENUMBER@__LONG_VWATCH_SUBLEVEL@__LONG_VWATCH_GOTO@@__STRING_VWATCH_SUBNAME@__STRING_VWATCH_CALLSTACK@__ARRAY_BYTE_VWATCH_BREAKPOINTS@__ARRAY_BYTE_VWATCH_SKIPLINES@__STRING_VWATCH_INTERNALSUBNAME@__ARRAY_STRING_VWATCH_STACK@"


DIM SHARED qbnexprefix_set_recompileAttempts, qbnexprefix_set_desiredState
DIM SHARED opex_recompileAttempts, opex_desiredState
DIM SHARED opexarray_recompileAttempts, opexarray_desiredState

REDIM SHARED EveryCaseSet(100), SelectCaseCounter AS _UNSIGNED LONG
REDIM SHARED SelectCaseHasCaseBlock(100)
DIM SHARED ExecLevel(255), ExecCounter AS INTEGER
'Line of each open $IF, for "$IF without $END IF". $IF nesting is kept apart from the
'block stack (controltype) so a block may be opened inside a $IF and closed after it.
DIM SHARED ExecRef(255) AS LONG
'Error message set by helper FUNCTIONs in the modules (they cannot set a$, which is not SHARED)
DIM SHARED ModuleError$
DIM SHARED UserDefineName(0 TO 1000) AS STRING
DIM SHARED UserDefineValue(0 TO 1000) AS STRING
DIM SHARED InValidLine(10000) AS _BYTE
DIM SHARED DefineElse(255) AS _BYTE
DIM SHARED UserDefineCount AS INTEGER
UserDefineName$(0) = "WINDOWS": UserDefineName$(1) = "WIN"
UserDefineName$(2) = "LINUX"
UserDefineName$(3) = "MAC": UserDefineName$(4) = "MACOSX"
UserDefineName$(5) = "32BIT": UserDefineName$(6) = "64BIT"
UserDefineName$(7) = "VERSION"
IF INSTR(_OS$, "WIN") THEN UserDefineValue$(0) = "-1": UserDefineValue$(1) = "-1" ELSE UserDefineValue$(0) = "0": UserDefineValue$(1) = "0"
IF INSTR(_OS$, "LINUX") THEN UserDefineValue$(2) = "-1" ELSE UserDefineValue$(2) = "0"
IF INSTR(_OS$, "MAC") THEN UserDefineValue$(3) = "-1": UserDefineValue$(4) = "-1" ELSE UserDefineValue$(3) = "0": UserDefineValue$(4) = "0"
IF INSTR(_OS$, "32BIT") THEN UserDefineValue$(5) = "-1": UserDefineValue$(6) = "0" ELSE UserDefineValue$(5) = "0": UserDefineValue$(6) = "-1"
UserDefineValue$(7) = Version$
IF INSTR(Version$, "-") THEN UserDefineValue$(7) = LEFT$(Version$, INSTR(Version$, "-") - 1) 'a pre-release still compares as its release number

InitCompilerServices
VerifyInternalFolderOrExit

DIM SHARED DEPENDENCY_LAST
CONST DEPENDENCY_LOADFONT = 1: DEPENDENCY_LAST = DEPENDENCY_LAST + 1
CONST DEPENDENCY_AUDIO_CONVERSION = 2: DEPENDENCY_LAST = DEPENDENCY_LAST + 1
CONST DEPENDENCY_AUDIO_DECODE = 3: DEPENDENCY_LAST = DEPENDENCY_LAST + 1
CONST DEPENDENCY_AUDIO_OUT = 4: DEPENDENCY_LAST = DEPENDENCY_LAST + 1
CONST DEPENDENCY_GL = 5: DEPENDENCY_LAST = DEPENDENCY_LAST + 1
CONST DEPENDENCY_IMAGE_CODEC = 6: DEPENDENCY_LAST = DEPENDENCY_LAST + 1
CONST DEPENDENCY_CONSOLE_ONLY = 7: DEPENDENCY_LAST = DEPENDENCY_LAST + 1 '=2 if via -g switch, =1 if via metacommand $CONSOLE:ONLY

'Mostly string work, and short runs: the interpreter alone is as fast as with the JIT
'and needs a fraction of the memory
$JIT:OFF
CONST DEPENDENCY_SOCKETS = 8: DEPENDENCY_LAST = DEPENDENCY_LAST + 1
CONST DEPENDENCY_PRINTER = 9: DEPENDENCY_LAST = DEPENDENCY_LAST + 1
CONST DEPENDENCY_ICON = 10: DEPENDENCY_LAST = DEPENDENCY_LAST + 1
CONST DEPENDENCY_SCREENIMAGE = 11: DEPENDENCY_LAST = DEPENDENCY_LAST + 1
CONST DEPENDENCY_DEVICEINPUT = 12: DEPENDENCY_LAST = DEPENDENCY_LAST + 1 'removes support for gamepad input if not present
CONST DEPENDENCY_ZLIB = 13: DEPENDENCY_LAST = DEPENDENCY_LAST + 1 'ZLIB library linkage, if desired, for compression/decompression.

DIM SHARED DEPENDENCY(1 TO DEPENDENCY_LAST)

DIM SHARED UseGL 'declared SUB _GL (no params)
InitPlatformDefaults

TYPE usedVarList
    AS LONG id, linenumber, includeLevel, includedLine, scope, localIndex
    AS LONG arrayElementSize
    AS _BYTE used, watch, isarray, displayFormat 'displayFormat: 0=DEC;1=HEX;2=BIN;3=OCT
    AS STRING NAME, cname, varType, includedFile, subfunc
    AS STRING watchRange, indexes, elements, elementTypes 'for Arrays and UDTs
    AS STRING elementOffset, storage
END TYPE

DIM SHARED typeDefinitions$
DIM SHARED totalVariablesCreated AS LONG, totalMainVariablesCreated AS LONG
'usedVariableList entries chained by a hash of their internal name (manageVariableList looks a
'name up on every identifier found; scanning the whole list made it quadratic)
DIM SHARED varListHead(0 TO 4095) AS LONG, varListNext(1000) AS LONG, varListHeadCount AS LONG
DIM SHARED totalWarnings AS LONG, warningListItems AS LONG
DIM SHARED ExeIconSet AS LONG, qbnexprefix$, qbnexprefix_set
DIM SHARED recompileDimSharedInitialized AS _BYTE
DIM SHARED VersionInfoSet AS _BYTE
'$EXEICON: the icon file, found next to the source (Windows builds put it into the executable)
DIM SHARED ExeIconPath$

'Variables to handle $VERSIONINFO metacommand:
DIM SHARED viFileVersionNum$, viProductVersionNum$, viCompanyName$
DIM SHARED viFileDescription$, viFileVersion$, viInternalName$
DIM SHARED viLegalCopyright$, viLegalTrademarks$, viOriginalFilename$
DIM SHARED viProductName$, viProductVersion$, viComments$, viWeb$

DIM SHARED Console
DIM SHARED ScreenHide
DIM SHARED JitOff
'$RESIZE: the window may be resized (Resize); the screen is then stretched (1) or smoothed (2)
DIM SHARED Resize, Resize_Scale
DIM SHARED Asserts
DIM SHARED OptMax AS LONG
OptMax = 256
DIM SHARED Opt(1 TO OptMax, 1 TO 10) AS STRING * 256
'   (1,1)="READ"
'   (1,2)="WRITE"
'   (1,3)="READ WRITE"
DIM SHARED OptWords(1 TO OptMax, 1 TO 10) AS INTEGER 'The number of words of each opt () element
'   (1,1)=1 '"READ"
'   (1,2)=1 '"WRITE"
'   (1,3)=2 '"READ WRITE"
DIM SHARED T(1 TO OptMax) AS INTEGER 'The type of the entry
'   t is 0 for ? opts
'   ---------- 0 means ? , 1+ means a symbol or {}block ----------
'   t is 1 for symbol opts
'   t is the number of rhs opt () index enteries for {READ|WRITE|READ WRITE} like opts
DIM SHARED Lev(1 TO OptMax) AS INTEGER 'The indwelling level of each opt () element (the lowest is 0)
DIM SHARED EntryLev(1 TO OptMax) AS INTEGER 'The level required from which this opt () can be validly be entered/checked-for
DIM SHARED DitchLev(1 TO OptMax) AS INTEGER 'The lowest level recorded between the previous Opt and this Opt
DIM SHARED DontPass(1 TO OptMax) AS INTEGER 'Set to 1 or 0, with 1 meaning don't pass
'Determines whether the opt () entry needs to actually be passed to the sub/function
DIM SHARED TempList(1 TO OptMax) AS INTEGER
DIM SHARED PassRule(1 TO OptMax) AS LONG
'0 means no pass rule
'negative values refer to an opt () element
'positive values refer to a flag value
DIM SHARED LevelEntered(OptMax) 'up to 64 levels supported
DIM SHARED separgs(OptMax + 1) AS STRING
DIM SHARED separgslayout(OptMax + 1) AS STRING
DIM SHARED separgsUsed AS LONG 'entries of these arrays the last seperateargs call may have filled
DIM SHARED separgs_local(OptMax + 1) AS STRING
DIM SHARED separgslayout_local(OptMax + 1) AS STRING
DIM SHARED E
DIM SHARED Error_Happened AS LONG
DIM SHARED Error_Message AS STRING
DIM SHARED FrontendErrorHandled AS _BYTE
DIM SHARED LastFrontendErrorKey AS STRING


extension$ = ".exe"
IF os$ = "LNX" THEN extension$ = "" 'no extension under Linux

pathsep$ = "\"
IF os$ = "LNX" THEN pathsep$ = "/"
'note: QBNex handles OS specific path separators automatically except under SHELL calls

ON ERROR GOTO qberror_test

'build files go to target/qb-temp[N] (one folder per running compiler, locked through #26)
IF os$ = "WIN" THEN tmpdir$ = ".\target\qb-temp\"
IF os$ = "LNX" THEN tmpdir$ = "./target/qb-temp/"

IF NOT _DIREXISTS("target") THEN MKDIR "target"
IF NOT _DIREXISTS(tmpdir$) THEN MKDIR tmpdir$

DECLARE LIBRARY
FUNCTION getpid& ()
    END DECLARE

    thisinstancepid = getpid&
    IF os$ = "LNX" THEN
        'the errors go to qberror_test (E = 1): a read-only QBNex folder is said as such
        'one compiler at a time reads and writes the folder records: MKDIR of search.lock
        'fails while another holds it. OPEN ... LOCK is not enforced on macOS, so without it
        'two compilers started together took the same folder and read each other's output.
        'A lock left by a stopped compiler is passed after about five seconds.
        searchlock$ = "./target/qb-temp/search.lock"
        FOR searchtry = 1 TO 50
            E = 0
            MKDIR searchlock$
            IF E = 0 THEN EXIT FOR
            'not made and not there: the folder is read-only, reported below
            IF _DIREXISTS(searchlock$) = 0 THEN EXIT FOR
            _DELAY 0.1
        NEXT
        E = 0
        fh = FREEFILE
        OPEN "./target/qb-temp/tempfoldersearch.bin" FOR RANDOM AS #fh LEN = LEN(tempfolderindex)
        IF E THEN ReportNoBuildFolder
        tempfolderrecords = LOF(fh) / LEN(tempfolderindex)
        i = 1
        IF tempfolderrecords = 0 THEN
            'first run ever?
            PUT #fh, 1, thisinstancepid
        ELSE
            FOR i = 1 TO tempfolderrecords
                'check if any of the temp folders is being used = pid still active
                GET #fh, i, tempfoldersearch

                'ps answers 0 (running) or 1; without ps (127) /proc or kill -0 answer, so a
                'missing ps does not make every folder busy and add one more each run
                pidtext$ = LTRIM$(STR$(tempfoldersearch))
                SHELL _HIDE "ps -p " + pidtext$ + " > /dev/null 2>&1; r=$?; if [ $r -eq 127 ]; then if [ -d /proc/self ]; then [ -d /proc/" + pidtext$ + " ]; else kill -0 " + pidtext$ + " 2>/dev/null; fi; r=$?; fi; echo $r > target/qb-temp/checkpid.bin"
                checkpid$ = ""
                fh2 = FREEFILE
                OPEN "target/qb-temp/checkpid.bin" FOR BINARY AS #fh2
                LINE INPUT #fh2, checkpid$
                CLOSE #fh2
                IF VAL(checkpid$) <> 0 THEN
                    'This temp folder was locked by an instance that's no longer active, so
                    'this will be our temp folder
                    PUT #fh, i, thisinstancepid
                    EXIT FOR
                END IF
            NEXT
            IF i > tempfolderrecords THEN
                'All indexes were busy. Let's initiate a new one:
                PUT #fh, i, thisinstancepid
            END IF
        END IF
        CLOSE #fh
        IF _DIREXISTS(searchlock$) THEN RMDIR searchlock$
        E = 0
        IF i > 1 THEN
            tmpdir$ = "./target/qb-temp" + str2$(i) + "/"
            IF _DIREXISTS(tmpdir$) = 0 THEN
                MKDIR tmpdir$
            END IF
        END IF
        E = 0
        OPEN tmpdir$ + "temp.bin" FOR OUTPUT LOCK WRITE AS #26
        'locked: another compiler read the records at the same moment and took this folder,
        'so the next one is tried, as on Windows. Only a folder that cannot be made ends it.
        DO WHILE E
            i = i + 1
            IF i = 1000 THEN ReportNoBuildFolder
            tmpdir$ = "./target/qb-temp" + str2$(i) + "/"
            IF _DIREXISTS(tmpdir$) = 0 THEN MKDIR tmpdir$
            IF _DIREXISTS(tmpdir$) = 0 THEN ReportNoBuildFolder
            E = 0
            OPEN tmpdir$ + "temp.bin" FOR OUTPUT LOCK WRITE AS #26
        LOOP
    ELSE
        ON ERROR GOTO qberror_test
        E = 0
        i = 1
        OPEN tmpdir$ + "temp.bin" FOR OUTPUT LOCK WRITE AS #26
        DO WHILE E
            i = i + 1
            IF i = 1000 THEN ReportNoBuildFolder
            IF _DIREXISTS(".\target\qb-temp" + str2$(i)) = 0 THEN MKDIR ".\target\qb-temp" + str2$(i)
            'a folder that cannot be made: target is read-only, the next numbers fail too
            IF _DIREXISTS(".\target\qb-temp" + str2$(i)) = 0 THEN ReportNoBuildFolder
            'this branch is Windows only (Linux and macOS take the one above)
            tmpdir$ = ".\target\qb-temp" + str2$(i) + "\"
            E = 0
            OPEN tmpdir$ + "temp.bin" FOR OUTPUT LOCK WRITE AS #26
        LOOP
    END IF


    'temp folder established
    tempfolderindex = i


    ON ERROR GOTO qberror


    DIM SHARED compilerdebuginfo
    DIM SHARED seperateargs_error
    DIM SHARED seperateargs_error_message AS STRING

    DIM SHARED reginternalsubfunc
    DIM SHARED reginternalvariable


    DIM SHARED optionexplicit AS _BYTE
    DIM SHARED optionexplicitarray AS _BYTE
    DIM SHARED optionexplicit_cmd AS _BYTE

    '$INCLUDE:'global\compiler_settings.bas'

    CMDLineFile = ParseCMDLineArgs$
    'started from Explorer with a source file: build in a child and keep the window open
    IF CMDLineFile <> "" AND ENVIRON$("QBNEX_OWN_CONSOLE") = "1" THEN RunInOwnConsoleWindow
    IF CMDLineFile <> "" THEN
        'a relative source path is relative to the folder qb was started in, never to the
        'QBNex folder qb works in; the name as typed is kept for the messages
        cmdTypedFile$ = CMDLineFile
        f$ = CMDLineFile
        IF IsAbsolutePath%(f$) = 0 THEN f$ = JoinPath$(_STARTDIR$, f$)
        'qb sub, where sub is a folder (and there is no sub.bas): not "sub.BAS was not found"
        IF _DIREXISTS(f$) AND _FILEEXISTS(f$ + ".bas") = 0 AND _FILEEXISTS(f$ + ".BAS") = 0 THEN ReportMissingSource cmdTypedFile$, -1
        IF FileHasExtension(f$) = 0 THEN
            'name.bas where it exists (file names are case sensitive outside Windows), else name.BAS
            IF _FILEEXISTS(f$ + ".BAS") AND _FILEEXISTS(f$ + ".bas") = 0 THEN cmdExt$ = ".BAS" ELSE cmdExt$ = ".bas"
            f$ = f$ + cmdExt$
            cmdTypedFile$ = cmdTypedFile$ + cmdExt$
        END IF
        'not there: say which .bas file was probably meant, before the build starts. Outside
        'Windows a name that differs only in letter case is the file (ResolvePathCase$), and
        'that name is the one opened.
        cmdResolvedFile$ = ResolvePathCase$(f$)
        IF cmdResolvedFile$ = "" THEN ReportMissingSource cmdTypedFile$, 0
        CMDLineFile = cmdResolvedFile$
    END IF

    ConsoleMode = -1
    _DEST _CONSOLE

    'Hash table layout. Keep this near the top-level declarations because the
    'hash arrays are shared across parser, semantic, and build phases.
    TYPE HashListItem
        Flags AS LONG
        Reference AS LONG
        NextItem AS LONG
        PrevItem AS LONG
        LastItem AS LONG 'note: this value is only valid on the first item in the list
        'note: name is stored in a seperate array of strings
    END TYPE
    DIM SHARED HashFind_NextListItem AS LONG
    DIM SHARED HashFind_Reverse AS LONG
    DIM SHARED HashFind_SearchFlags AS LONG
    DIM SHARED HashFind_Name AS STRING
    DIM SHARED HashListSize AS LONG
    DIM SHARED HashListNext AS LONG
    'hash lookup tables
    DIM SHARED hash1char(255) AS INTEGER
    FOR x = 1 TO 26
        hash1char(64 + x) = x
        hash1char(96 + x) = x
    NEXT
    hash1char(95) = 27 '_
    hash1char(48) = 28 '0
    hash1char(49) = 29 '1
    hash1char(50) = 30 '2
    hash1char(51) = 31 '3
    hash1char(52) = 23 '4 'note: x, y, z and beginning alphabet letters avoided because of common usage (eg. a2, y3)
    hash1char(53) = 22 '5
    hash1char(54) = 20 '6
    hash1char(55) = 19 '7
    hash1char(56) = 18 '8
    hash1char(57) = 17 '9
    'Use a compact hash table and chaining rather than the historical oversized
    'fixed table. This keeps memory usage predictable without changing behavior.
    CONST HASH_TABLE_MASK = 65535 '2^16 entries, for fast modulo using AND
    HashListSize = 65536
    HashListNext = 1
    DIM SHARED HashList(1 TO HashListSize) AS HashListItem
    DIM SHARED HashListName(1 TO HashListSize) AS STRING
    DIM SHARED HashTable(0 TO HASH_TABLE_MASK) AS LONG '256KB lookup table with chaining for collisions

    CONST HASHFLAG_LABEL = 2
    CONST HASHFLAG_TYPE = 4
    CONST HASHFLAG_RESERVED = 8
    CONST HASHFLAG_OPERATOR = 16
    CONST HASHFLAG_CUSTOMSYNTAX = 32
    CONST HASHFLAG_SUB = 64
    CONST HASHFLAG_FUNCTION = 128
    CONST HASHFLAG_UDT = 256
    CONST HASHFLAG_UDTELEMENT = 512
    CONST HASHFLAG_CONSTANT = 1024
    CONST HASHFLAG_VARIABLE = 2048
    CONST HASHFLAG_ARRAY = 4096
    CONST HASHFLAG_XELEMENTNAME = 8192
    CONST HASHFLAG_XTYPENAME = 16384

    TYPE Label_Type
        State AS _UNSIGNED _BYTE '0=label referenced, 1=label created
        cn AS STRING * 256
        Scope AS LONG
        Data_Offset AS _INTEGER64 'offset within data
        Data_Referenced AS _UNSIGNED _BYTE 'set to 1 if data is referenced (data_offset will be used to create the data offset variable)
        Error_Line AS LONG 'the line number to reference on errors
        Scope_Restriction AS LONG 'cannot exist inside this scope (post checked)
        SourceLineNumber AS LONG
    END TYPE
    DIM SHARED nLabels, Labels_Ubound
    Labels_Ubound = 100
    DIM SHARED Labels(1 TO Labels_Ubound) AS Label_Type
    DIM SHARED Empty_Label AS Label_Type

    DIM SHARED PossibleSubNameLabels AS STRING 'format: name+sp+name+sp+name <-ucase$'d
    DIM SHARED SubNameLabels AS STRING 'format: name+sp+name+sp+name <-ucase$'d
    DIM SHARED CreatingLabel AS LONG

    DIM SHARED AllowLocalName AS LONG


    DIM SHARED prepass


    DIM SHARED autoarray

    DIM SHARED ontimerid, onkeyid, onstrigid

    DIM SHARED revertmaymusthave(1 TO 10000)
    DIM SHARED revertmaymusthaven

    DIM SHARED dim2typepassback AS STRING 'passes back correct case sensitive version of type


    DIM SHARED inclevel
    DIM SHARED incname(100) AS STRING 'must be full path as given
    DIM SHARED inclinenumber(100) AS LONG
    DIM SHARED incerror AS STRING


    DIM SHARED fix046 AS STRING
    fix046$ = "__" + "ASCII" + "_" + "CHR" + "_" + "046" + "__" 'broken up to avoid detection for layout reversion

    DIM SHARED layout AS STRING 'layout text for tooling
    DIM SHARED layoutok AS LONG 'tracks status of entire line

    '$INCLUDE:'global\compile_state.bas'

    ON ERROR GOTO qberror


    DIM id2 AS idstruct


    DIM SHARED sfidlist(1000) AS LONG
    DIM SHARED sfarglist(1000) AS INTEGER
    DIM SHARED sfelelist(1000) AS INTEGER

    '-----------------------QBNex COMPILER ONCE ONLY SETUP CODE ENDS HERE---------------------------------------

    noide:
    IF CMDLineFile = "" THEN
        'no source file: started from Explorer, the console window would close at
        'once, so explain how to use qb and wait; from a terminal, say what QBNex is
        'and how to start (qb -h has every switch)
        IF ENVIRON$("QBNEX_OWN_CONSOLE") = "1" THEN ShowDoubleClickHelp ELSE ShowWelcome
        SYSTEM 1
    ELSE
        f$ = CMDLineFile
    END IF

    f$ = LTRIM$(RTRIM$(f$))

    IF FileHasExtension(f$) = 0 THEN f$ = f$ + ".bas"

    sourcefile$ = f$
    CMDLineFile = sourcefile$
    SetCurrentFile sourcefile$
    'derive name from sourcefile
    f$ = RemoveFileExtension$(f$)

    path.exe$ = ""
    currentdir$ = _CWD$
    path.source$ = getfilepath$(sourcefile$)
    IF LEN(path.source$) THEN
        IF _DIREXISTS(path.source$) = 0 THEN
            PRINT
            PRINT "Cannot locate source file: " + sourcefile$
            IF ConsoleMode THEN SYSTEM 1
            END 1
        END IF
        CHDIR path.source$
        path.source$ = _CWD$
        IF RIGHT$(path.source$, 1) <> pathsep$ THEN path.source$ = path.source$ + pathsep$
        CHDIR currentdir$
    END IF
    'without -o the executable is written next to the source file
    path.exe$ = path.source$
    IF path.exe$ = "" THEN path.exe$ = _STARTDIR$ + pathsep$
    pendingOutputBinary$ = path.exe$ + f$ + extension$

    FOR x = LEN(f$) TO 1 STEP -1
        a$ = MID$(f$, x, 1)
        IF a$ = "/" OR a$ = "\" THEN
            f$ = RIGHT$(f$, LEN(f$) - x)
            EXIT FOR
        END IF
    NEXT
    file$ = f$
    PreparePendingOutputBinary file$

    'if cmemlist(currentid+1)<>0 before calling regid the variable
    'MUST be defined in cmem!

    fullrecompile:

    BU_DEPENDENCY_CONSOLE_ONLY = DEPENDENCY(DEPENDENCY_CONSOLE_ONLY)
    FOR i = 1 TO UBOUND(DEPENDENCY): DEPENDENCY(i) = 0: NEXT
        DEPENDENCY(DEPENDENCY_CONSOLE_ONLY) = BU_DEPENDENCY_CONSOLE_ONLY AND 2 'Restore -g switch if used

        Error_Happened = 0
        FrontendErrorHandled = 0
        LastFrontendErrorKey = ""

        FOR closeall = 1 TO 255
        IF closeall <> 26 THEN CLOSE closeall 'keep the temp folder lock (#26): closing it lets a parallel qb take the folder
    NEXT

            'temp folder lock #26 stays held (no close/relock window)



            FOR i = 1 TO ids_max + 1
                arrayelementslist(i) = 0
                cmemlist(i) = 0
                sfcmemargs(i) = ""
            NEXT

            'erase cmemlist
            'erase sfcmemargs

            lastunresolved = -1 'first pass
            sflistn = -1 'no entries

            SubNameLabels = sp 'QBNex will perform a repass to resolve sub names used as labels

            vWatchDesiredState = 0
            vWatchRecompileAttempts = 0

            qbnexprefix_set_desiredState = 0
            qbnexprefix_set_recompileAttempts = 0

            opex_desiredState = 0
            opex_recompileAttempts = 0

            opexarray_desiredState = 0
            opexarray_recompileAttempts = 0

            topLevelHoist = "": topLevelHoistReady = 0

            recompile:
            vWatchOn = vWatchDesiredState
            vWatchVariable "", -1 'reset internal variables list

            qbnexprefix_set = qbnexprefix_set_desiredState
            qbnexprefix$ = "_"

            optionexplicit = opex_desiredState
            IF optionexplicit_cmd = -1 THEN optionexplicit = -1
            optionexplicitarray = opexarray_desiredState

            lastLineReturn = 0
            lastLine = 0
            firstLine = 1

            Resize = 0
            Resize_Scale = 0

            UseGL = 0
            AutoConsoleOnlyEligible = -1
            AutoConsoleOnlyActive = 0

            Error_Happened = 0
            FrontendErrorHandled = 0
            LastFrontendErrorKey = ""

            HashClear 'clear the hash table

            'add reserved words to hashtable

            f = HASHFLAG_TYPE + HASHFLAG_RESERVED
            HashAdd "_UNSIGNED", f, 0
            HashAdd "_BIT", f, 0
            HashAdd "_BYTE", f, 0
            HashAdd "INTEGER", f, 0
            HashAdd "LONG", f, 0
            HashAdd "_INTEGER64", f, 0
            HashAdd "_OFFSET", f, 0
            HashAdd "SINGLE", f, 0
            HashAdd "DOUBLE", f, 0
            HashAdd "_FLOAT", f, 0
            HashAdd "STRING", f, 0
            HashAdd "ANY", f, 0

            f = HASHFLAG_OPERATOR + HASHFLAG_RESERVED
            HashAdd "NOT", f, 0
            HashAdd "IMP", f, 0
            HashAdd "EQV", f, 0
            HashAdd "AND", f, 0
            HashAdd "OR", f, 0
            HashAdd "XOR", f, 0
            HashAdd "_ANDALSO", f, 0 'short-circuit AND/OR
            HashAdd "_ORELSE", f, 0
            HashAdd "MOD", f, 0

            f = HASHFLAG_RESERVED + HASHFLAG_CUSTOMSYNTAX
            'LIST is not reserved (KEY LIST is matched as text): TYPE List of the standard library
            HashAdd "BASE", f, 0
            HashAdd "_EXPLICIT", f, 0
            HashAdd "AS", f, 0
            HashAdd "IS", f, 0
            HashAdd "OFF", f, 0
            HashAdd "ON", f, 0
            HashAdd "STOP", f, 0
            HashAdd "TO", f, 0
            HashAdd "USING", f, 0
            'PUT(graphics) statement:
            HashAdd "PRESET", f, 0
            HashAdd "PSET", f, 0
            'OPEN statement:
            HashAdd "FOR", f, 0
            HashAdd "OUTPUT", f, 0
            HashAdd "RANDOM", f, 0
            HashAdd "BINARY", f, 0
            HashAdd "APPEND", f, 0
            HashAdd "SHARED", f, 0
            HashAdd "ACCESS", f, 0
            HashAdd "LOCK", f, 0
            HashAdd "READ", f, 0
            HashAdd "WRITE", f, 0
            'LINE statement:
            HashAdd "STEP", f, 0
            'WIDTH statement:
            HashAdd "LPRINT", f, 0
            'VIEW statement:
            HashAdd "PRINT", f, 0

            f = HASHFLAG_RESERVED + HASHFLAG_XELEMENTNAME + HASHFLAG_XTYPENAME
            'A
            'B
            'C
            HashAdd "COMMON", f, 0
            HashAdd "CALL", f, 0
            HashAdd "CASE", f - HASHFLAG_XELEMENTNAME, 0
            HashAdd "COM", f, 0 '(ON...)
            HashAdd "CONST", f, 0
            'D
            HashAdd "DATA", f, 0
            HashAdd "DECLARE", f, 0
            HashAdd "DEF", f, 0
            HashAdd "DEFDBL", f, 0
            HashAdd "DEFINT", f, 0
            HashAdd "DEFLNG", f, 0
            HashAdd "DEFSNG", f, 0
            HashAdd "DEFSTR", f, 0
            HashAdd "DIM", f, 0
            HashAdd "DO", f - HASHFLAG_XELEMENTNAME, 0
            'E
            HashAdd "ERROR", f - HASHFLAG_XELEMENTNAME, 0 '(ON ...)
            HashAdd "ELSE", f, 0
            HashAdd "ELSEIF", f, 0
            HashAdd "ENDIF", f, 0
            HashAdd "EXIT", f - HASHFLAG_XELEMENTNAME, 0
            'F
            HashAdd "FIELD", f - HASHFLAG_XELEMENTNAME, 0
            HashAdd "FUNCTION", f, 0
            'G
            HashAdd "GOSUB", f, 0
            HashAdd "GOTO", f, 0
            'H
            'I
            HashAdd "INPUT", f - HASHFLAG_XELEMENTNAME - HASHFLAG_XTYPENAME, 0 '(INPUT$ function exists, so conflicts if allowed as custom syntax)
            HashAdd "IF", f, 0
            'K
            HashAdd "KEY", f - HASHFLAG_XELEMENTNAME - HASHFLAG_XTYPENAME, 0 '(ON...)
            'L
            HashAdd "LET", f - HASHFLAG_XELEMENTNAME, 0
            HashAdd "LOOP", f - HASHFLAG_XELEMENTNAME, 0
            HashAdd "LEN", f - HASHFLAG_XELEMENTNAME, 0 '(LEN function exists, so conflicts if allowed as custom syntax)
            'M
            'N
            HashAdd "NEXT", f - HASHFLAG_XELEMENTNAME, 0
            'O
            'P
            HashAdd "PLAY", f - HASHFLAG_XELEMENTNAME - HASHFLAG_XTYPENAME, 0 '(ON...)
            HashAdd "PEN", f - HASHFLAG_XELEMENTNAME - HASHFLAG_XTYPENAME, 0 '(ON...)
            'Q
            'R
            HashAdd "REDIM", f, 0
            HashAdd "REM", f, 0
            HashAdd "RESTORE", f - HASHFLAG_XELEMENTNAME, 0
            HashAdd "RESUME", f - HASHFLAG_XELEMENTNAME, 0
            HashAdd "RETURN", f - HASHFLAG_XELEMENTNAME, 0
            HashAdd "RUN", f - HASHFLAG_XELEMENTNAME, 0
            'S
            HashAdd "STATIC", f, 0
            HashAdd "STRIG", f, 0 '(ON...)
            HashAdd "SEG", f, 0
            HashAdd "SELECT", f - HASHFLAG_XELEMENTNAME - HASHFLAG_XTYPENAME, 0
            HashAdd "SUB", f, 0
            HashAdd "SCREEN", f - HASHFLAG_XELEMENTNAME - HASHFLAG_XTYPENAME, 0
            'T
            HashAdd "THEN", f, 0
            HashAdd "TIMER", f - HASHFLAG_XELEMENTNAME - HASHFLAG_XTYPENAME, 0 '(ON...)
            HashAdd "TYPE", f - HASHFLAG_XELEMENTNAME, 0
            'U
            HashAdd "UNTIL", f, 0
            HashAdd "UEVENT", f, 0
            'V
            'W
            HashAdd "WEND", f, 0
            HashAdd "WHILE", f, 0
            'X
            'Y
            'Z


            '$INCLUDE:'passes\pass_reset.bas'

                    '$INCLUDE:'passes\prepass.bas'

                        'add final line
                        IF lastLineReturn = 0 THEN
                            lastLineReturn = 1
                            lastLine = 1
                            wholeline$ = ""
                            GOTO prepassLastLine
                        END IF

                        IF definingtype THEN definingtype = 0 'ignore this error so that auto-formatting can be performed and catch it again later
                        IF declaringlibrary THEN declaringlibrary = 0 'ignore this error so that auto-formatting can be performed and catch it again later

                        totallinenumber = reallinenumber

                        'prepass finished

                        'Labels in module code after the SUBs (in the main file or an included file)
                        'must be module labels; compile again with that code moved in front of the
                        'first SUB (TopLevelRuntime_ProcessLine$)
                        IF topLevelHoistReady = 0 AND topLevelHoistWanted <> 0 AND topLevelHoistSubSeen <> 0 AND compfailed = 0 THEN
                            topLevelHoist = topLevelHoistScan: topLevelHoistReady = -1
                            GOTO do_recompile
                        END IF

                        lineinput3index = 1 'reset input line

                        ResetPrepassManagers

                        'reset altered variables
                        ResetPostPrepassState
                        'firstLine/lastLine/lastLineReturn are main-module variables, not SHARED: the SUB above
                        'cannot reset them, so the main pass would skip its first/last-line includes
                        lastLineReturn = 0: lastLine = 0: firstLine = 1

                        IF compfailed <> 0 OR HasErrors% THEN
                            CancelCompilerProgress
                            IF HasErrors% THEN PrintAllErrors
                            WarnIfStaleOutputBinary
                            CleanupErrorHandler
                            SYSTEM 1
                        END IF


                        'i. check the value of error_line
                        'ii. jump to the appropriate label
                        errorlabels = 0

                        '*** #22 & #23 are reserved for usage by chain & inpchain ***


                        '*****#26 used for locking qbnex


                        gosubid = 1
                        'to be included whenever return without a label is called

                        'return [label] in QBASIC was not possible in a sub/function, but QBNex will support this
                        'special codes will represent special return conditions:
                        '0=return from main to the calling sub/function/proc
                        '1... a global number representing a return point after a gosub
                        'note: RETURN [label] should fail where only a plain return is possible
                        StartMainPassSession
                        IrInit


                        DO
                            includeline:
                            mainpassLastLine:

                            IF lastLine <> 0 OR firstLine <> 0 THEN
                                lineBackup$ = a3$ 'backup the real first line (will be blank when lastline is set)
                                sourceLineBackup$ = classSyntaxSourceLine
                                IF firstLine <> 0 THEN StdLib_PrepareHoistedImports
                                forceIncludeFromRoot$ = ""
                                IF vWatchOn THEN
                                    IF firstLine <> 0 THEN forceIncludeFromRoot$ = "compiler\support\vwatch\vwatch.bi"
                                    IF lastLine <> 0 THEN forceIncludeFromRoot$ = "compiler\support\vwatch\vwatch.bm"
                                ELSE
                                    'IF firstLine <> 0 THEN forceIncludeFromRoot$ = "compiler\support\vwatch\vwatch_stub.bi"
                                    IF lastLine <> 0 THEN forceIncludeFromRoot$ = "compiler\support\vwatch\vwatch_stub.bm"
                                END IF
                                IF firstLine <> 0 AND LEN(stdlibHeadFile$) THEN forceIncludeFromRoot$ = stdlibHeadFile$
                                IF lastLine <> 0 AND LEN(stdlibBodyFile$) THEN forceIncludeFromRoot$ = stdlibBodyFile$
                                firstLine = 0: lastLine = 0
                                IF LEN(forceIncludeFromRoot$) THEN GOTO forceInclude
                                forceIncludeCompleted:
                                a3$ = lineBackup$
                                classSyntaxSourceLine = sourceLineBackup$
                            END IF

                            prepass = 0


                            IF continuelinefrom THEN
                                start = continuelinefrom
                                continuelinefrom = 0
                                GOTO contline
                            END IF

                            'begin a new line

                            impliedendif = 0
                            THENGOTO = 0
                            continueline = 0
                            endifs = 0
                            lineelseused = 0
                            newif = 0

                            'apply metacommands from previous line
                            IF addmetadynamic = 1 THEN addmetadynamic = 0: DynamicMode = 1
                            IF addmetastatic = 1 THEN addmetastatic = 0: DynamicMode = 0

                            'a3$ is passed in when using $include
                            a3$ = NextMainPassLine$(a3$)
                            IF a3$ = CHR$(13) THEN EXIT DO
                            IF classSyntaxQueuedLine = 0 OR linenumber = 0 OR inclevel <> 0 THEN
                                linenumber = linenumber + 1 + sourceJoinedLines
                                reallinenumber = reallinenumber + 1 + sourceJoinedLines
                            END IF
                            IF Error_Happened THEN GOTO errmes

                            IF InValidLine(linenumber) THEN
                                layoutok = 1
                                layout$ = SPACE$(controllevel + 1) + LTRIM$(RTRIM$(a3$))
                                GOTO nextmainpassline
                            END IF

                            layout = ""
                            layoutok = 1

                            IF NOT QuietMode THEN
                                IF totallinenumber > 0 THEN
                                    x = (reallinenumber * 100) \ totallinenumber
                                    IF x > 100 THEN x = 100
                                    IF x <> percentage THEN
                                        percentage = x
                                        UpdateCompilerProgress percentage
                                    END IF
                                END IF
                            END IF

                            a3$ = LTRIM$(RTRIM$(a3$))
                            diagnosticSourceLine = a3$
                            IF LEN(_TRIM$(classSyntaxSourceLine)) THEN diagnosticSourceLine = _TRIM$(classSyntaxSourceLine)
                            wholeline = a3$

                            layoutoriginal$ = a3$
                            layoutcomment$ = "" 'clear any previous layout comment
                            lhscontrollevel = controllevel

                            linefragment = "[INFORMATION UNAVAILABLE]"
                            IF LEN(a3$) = 0 THEN GOTO finishednonexec

                            layoutdone = 1 'validates layout of any following goto finishednonexec/finishedline

                            'We've already figured out in the prepass which lines are invalidated by the precompiler
                            'No need to go over those lines again.
                            'IF InValidLine(linenumber) THEN goto nextmainpassline 'layoutdone = 0: GOTO finishednonexec

                            a3u$ = UCASE$(a3$)

                            'QBNex Metacommands
                            IF ASC(a3$) = 36 THEN '$

                            'precompiler commands should always be executed FIRST.
                            directiveResult = HandleMainPassConditionalDirective%(a3u$)
                            IF directiveResult = 1 THEN GOTO finishednonexec
                            IF directiveResult = 2 THEN a$ = ModuleError$: GOTO errmes

                            IF ExecLevel(ExecCounter) THEN 'don't check for any more metacommands except the one's which worth with the precompiler
                            layoutdone = 0
                            GOTO finishednonexec 'we don't check for anything inside lines that we've marked for skipping
                        END IF

                        directiveResult = HandleSimpleDirective%(a3u$)
                        IF directiveResult = 1 THEN GOTO finishednonexec
                        IF directiveResult = 2 THEN a$ = ModuleError$: GOTO errmes
                        IF directiveResult = 3 THEN GOTO finishedline2

                        directiveResult = HandleVersionInfoDirective%(a3u$, a3$)
                        IF directiveResult = 1 THEN GOTO finishednonexec
                        IF directiveResult = 2 THEN a$ = ModuleError$: GOTO errmes

                        directiveResult = HandleExeIconDirective%(a3u$, a3$)
                        IF directiveResult = 2 THEN a$ = ModuleError$: GOTO errmes
                        IF directiveResult = 3 THEN GOTO finishedline2

                    END IF 'QBNex Metacommands

                    IF ExecLevel(ExecCounter) THEN
                        layoutdone = 0
                        GOTO finishednonexec 'we don't check for anything inside lines that we've marked for skipping
                    END IF


                    entireline$ = lineformat(a3$): IF LEN(entireline$) = 0 THEN GOTO finishednonexec
                    IF Error_Happened THEN GOTO errmes
                    u$ = UCASE$(entireline$)

                    newif = 0

                    'Convert "CASE ELSE" to "CASE C-EL" to avoid confusing compiler
                    'note: CASE does not have to begin on a new line
                    s = 1
                    i = INSTR(s, u$, "CASE" + sp + "ELSE")
                    DO WHILE i
                        skip = 0
                        IF i <> 1 THEN
                            IF MID$(u$, i - 1, 1) <> sp THEN skip = 1
                        END IF
                        IF i <> LEN(u$) - 8 THEN
                            IF MID$(u$, i + 9, 1) <> sp THEN skip = 1
                        END IF
                        IF skip = 0 THEN
                            MID$(entireline$, i) = "CASE" + sp + "C-EL"
                            u$ = UCASE$(entireline$)
                        END IF
                        s = i + 9
                        i = INSTR(s, u$, "CASE" + sp + "ELSE")
                    LOOP

                    n = numelements(entireline$)

                    'line number?
                    a = ASC(entireline$)
                    IF (a >= 48 AND a <= 57) OR a = 46 THEN 'numeric
                    label$ = getelement(entireline$, 1)
                    IF validlabel(label$) THEN

                        IF closedmain <> 0 AND subfunc = "" THEN a$ = "Labels cannot be placed between SUB/FUNCTIONs": GOTO errmes

                        v = HashFind(label$, HASHFLAG_LABEL, ignore, r)
                        addlabchk100:
                        IF v THEN
                            s = Labels(r).Scope
                            IF s = subfuncn OR s = -1 THEN 'same scope?
                            IF s = -1 THEN Labels(r).Scope = subfuncn 'acquire scope
                            IF Labels(r).State = 1 THEN a$ = "Duplicate label (" + RTRIM$(Labels(r).cn) + ")": GOTO errmes
                            'aquire state 0 types
                            tlayout$ = RTRIM$(Labels(r).cn)
                            GOTO addlabaq100
                        END IF 'same scope
                        IF v = 2 THEN v = HashFindCont(ignore, r): GOTO addlabchk100
                    END IF

                    'does not exist
                    nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
                    Labels(nLabels) = Empty_Label
                    HashAdd label$, HASHFLAG_LABEL, nLabels
                    r = nLabels
                    Labels(r).cn = tlayout$
                    Labels(r).Scope = subfuncn
                    addlabaq100:
                    Labels(r).State = 1

                    layout$ = tlayout$
                    IrLabelDef label$: IrPendLL = VAL(label$) 'ERL: set after the "line" marker (IrLine) so RESUME NEXT runs it


                    IF INSTR(label$, "p") THEN MID$(label$, INSTR(label$, "p"), 1) = "."
                    IF RIGHT$(label$, 1) = "d" OR RIGHT$(label$, 1) = "s" THEN label$ = LEFT$(label$, LEN(label$) - 1)
                    inclinenump$ = ""
                    IF inclinenumber(inclevel) THEN
                        inclinenump$ = "," + str2$(inclinenumber(inclevel))
                        thisincname$ = getfilepath$(incname$(inclevel))
                        thisincname$ = MID$(incname$(inclevel), LEN(thisincname$) + 1)
                        inclinenump$ = inclinenump$ + "," + CHR$(34) + thisincname$ + CHR$(34)
                    END IF
                    IF n = 1 THEN GOTO finishednonexec
                    entireline$ = getelements(entireline$, 2, n): u$ = UCASE$(entireline$): n = n - 1
                    'note: fall through, numeric labels can be followed by alphanumeric label
                END IF 'validlabel
            END IF 'numeric
            'it wasn't a line number

            'label?
            'note: ignores possibility that this could be a single command SUB/FUNCTION (as in QBASIC?)
            IF n >= 2 THEN
                x2 = INSTR(entireline$, sp + ":")
                IF x2 THEN
                    IF x2 = LEN(entireline$) - 1 THEN x3 = x2 + 1 ELSE x3 = x2 + 2
                    a$ = LEFT$(entireline$, x2 - 1)

                    CreatingLabel = 1
                    IF validlabel(a$) THEN

                        IF validname(a$) = 0 THEN a$ = "Invalid name": GOTO errmes

                        IF closedmain <> 0 AND subfunc = "" THEN a$ = "Labels cannot be placed between SUB/FUNCTIONs": GOTO errmes

                        v = HashFind(a$, HASHFLAG_LABEL, ignore, r)
                        addlabchk:
                        IF v THEN
                            s = Labels(r).Scope
                            IF s = subfuncn OR s = -1 THEN 'same scope?
                            IF s = -1 THEN Labels(r).Scope = subfuncn 'acquire scope
                            IF Labels(r).State = 1 THEN a$ = "Duplicate label (" + RTRIM$(Labels(r).cn) + ")": GOTO errmes
                            'aquire state 0 types
                            tlayout$ = RTRIM$(Labels(r).cn)
                            GOTO addlabaq
                        END IF 'same scope
                        IF v = 2 THEN v = HashFindCont(ignore, r): GOTO addlabchk
                    END IF
                    'does not exist
                    nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
                    Labels(nLabels) = Empty_Label
                    HashAdd a$, HASHFLAG_LABEL, nLabels
                    r = nLabels
                    Labels(r).cn = tlayout$
                    Labels(r).Scope = subfuncn
                    addlabaq:
                    Labels(r).State = 1
                    Labels(r).SourceLineNumber = linenumber

                    IF LEN(layout$) THEN layout$ = layout$ + sp + tlayout$ + ":" ELSE layout$ = tlayout$ + ":"

                    IrLabelDef a$
                    inclinenump$ = ""
                    IF inclinenumber(inclevel) THEN
                        inclinenump$ = "," + str2$(inclinenumber(inclevel))
                        thisincname$ = getfilepath$(incname$(inclevel))
                        thisincname$ = MID$(incname$(inclevel), LEN(thisincname$) + 1)
                        inclinenump$ = inclinenump$ + "," + CHR$(34) + thisincname$ + CHR$(34)
                    END IF
                    entireline$ = RIGHT$(entireline$, LEN(entireline$) - x3): u$ = UCASE$(entireline$)
                    n = numelements(entireline$): IF n = 0 THEN GOTO finishednonexec
                END IF 'valid
            END IF 'includes sp+":"
        END IF 'n>=2

        'remove leading ":"
        DO WHILE ASC(u$) = 58 '":"
            IF LEN(layout$) THEN layout$ = layout$ + sp2 + ":" ELSE layout$ = ":"
            IF LEN(u$) = 1 THEN GOTO finishednonexec
            entireline$ = getelements(entireline$, 2, n): u$ = UCASE$(entireline$): n = n - 1
        LOOP

        'ELSE at the beginning of a line
        IF ASC(u$) = 69 THEN '"E"

        e1$ = getelement(u$, 1)

        IF e1$ = "ELSE" THEN
            a$ = "ELSE"
            IF n > 1 THEN continuelinefrom = 2
            GOTO gotcommand
        END IF

        IF e1$ = "ELSEIF" THEN
            IF n < 3 THEN a$ = "Expected ... THEN": GOTO errmes
            IF getelement(u$, n) = "THEN" THEN a$ = entireline$: GOTO gotcommand
            FOR i = 3 TO n - 1
                IF getelement(u$, i) = "THEN" THEN
                    a$ = getelements(entireline$, 1, i)
                    continuelinefrom = i + 1
                    GOTO gotcommand
                END IF
            NEXT
            a$ = "Expected THEN": GOTO errmes
        END IF

    END IF '"E"

    start = 1

    GOTO skipcontinit

    contline:

    n = numelements(entireline$)
    u$ = UCASE$(entireline$)

    skipcontinit:

    'jargon:
    'lineelseused - counts how many line ELSEs can POSSIBLY follow
    'endifs - how many implied END IFs must close the end of the line
    'lineelseused - counts the number of indwelling ELSE statements on a line
    'impliedendif - stops autoformat from adding "END IF"

    a$ = ""

    'The command is elements start to i - 1 of entireline$: it is joined where the scan
    'stops (joinelements$, as appending each element did) instead of element by element.
    FOR i = start TO n
        e$ = getelement(u$, i)


        IF e$ = ":" THEN
            IF i = start THEN
                layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp2 + ":" ELSE layout$ = ":"
                IF i <> n THEN continuelinefrom = i + 1
                GOTO finishednonexec
            END IF
            IF i <> n THEN continuelinefrom = i
            a$ = joinelements$(entireline$, start, i - 1)
            GOTO gotcommand
        END IF


        'begin scanning an 'IF' statement
        IF e$ = "IF" THEN
            IF joinelements$(entireline$, start, i - 1) = "" THEN newif = 1
        END IF


        IF e$ = "THEN" OR (e$ = "GOTO" AND newif = 1) THEN
            a$ = joinelements$(entireline$, start, i - 1)
            IF newif = 0 THEN a$ = "THEN without IF": GOTO errmes
            newif = 0
            IF lineelseused > 0 THEN lineelseused = lineelseused - 1
            IF e$ = "GOTO" THEN
                IF i = n THEN a$ = "Expected IF expression GOTO label": GOTO errmes
                i = i - 1
            END IF
            a$ = a$ + sp + e$ '+"THEN"/"GOTO"
            IF i <> n THEN continuelinefrom = i + 1: endifs = endifs + 1
            GOTO gotcommand
        END IF


        IF e$ = "ELSE" THEN

            IF start = i THEN
                IF lineelseused >= 1 THEN
                    'note: more than one else used (in a row) on this line, so close first if with an 'END IF' first
                    'note: parses 'END IF' then (after continuelinefrom) parses 'ELSE'
                    'consider the following: (square brackets make reading easier)
                    'eg. if a=1 then [if b=2 then c=2 else d=2] else e=3
                    impliedendif = 1: a$ = "END" + sp + "IF"
                    endifs = endifs - 1
                    continuelinefrom = i
                    lineelseused = lineelseused - 1
                    GOTO gotcommand
                END IF
                'follow up previously encountered 'ELSE' by applying 'ELSE'
                a$ = "ELSE": continuelinefrom = i + 1
                lineelseused = lineelseused + 1
                GOTO gotcommand
            END IF 'start=i

            'apply everything up to (but not including) 'ELSE'
            continuelinefrom = i
            a$ = joinelements$(entireline$, start, i - 1)
            GOTO gotcommand
        END IF '"ELSE"
    NEXT
    a$ = joinelements$(entireline$, start, n)
    IF n >= start THEN e$ = getelement(entireline$, n) 'as the last element appended left it


    'we're reached the end of the line
    IF endifs > 0 THEN
        endifs = endifs - 1
        impliedendif = 1: entireline$ = entireline$ + sp + ":" + sp + "END" + sp + "IF": n = n + 3
        i = i + 1 'skip the ":" (i is now equal to n+2)
        continuelinefrom = i
        GOTO gotcommand
    END IF


    gotcommand:


    ca$ = a$
    'a last parameter ... (variadic DECLARE LIBRARY function) is one element "..."
    IF declaringlibrary THEN
        x = INSTR(ca$, sp + "." + sp + "." + sp + "." + sp + ")")
        IF x > 0 AND x + 8 >= LEN(ca$) THEN ca$ = LEFT$(ca$, x) + "..." + MID$(ca$, x + 6)
    END IF
    a$ = eleucase$(ca$) '***REVISE THIS SECTION LATER***


    layoutdone = 0

    linefragment = a$
    n = numelements(a$)
    IF n = 0 THEN GOTO finishednonexec

    '$INCLUDE:'statements\type_blocks.bas'

    '$INCLUDE:'statements\declare_library.bas'

'$INCLUDE:'statements\procedures.bas'

'$INCLUDE:'statements\control_flow.bas'

'$INCLUDE:'statements\events.bas'

'$INCLUDE:'statements\shared.bas'

'$INCLUDE:'statements\in_place.bas'

'$INCLUDE:'statements\dim.bas'

'$INCLUDE:'statements\jumps.bas'

'$INCLUDE:'statements\call.bas'

'$INCLUDE:'statements\sub_call.bas'

notsubcall:

IF n >= 1 THEN
    IF firstelement$ = "LET" THEN
        IF n = 1 THEN a$ = "Syntax error - Reference: LET variable = expression (tip: LET is entirely optional)": GOTO errmes
        ca$ = RIGHT$(ca$, LEN(ca$) - 4)
        n = n - 1
        l$ = SCase$("Let")
        IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        'note: layoutdone=1 will be set later
        GOTO letused
    END IF
END IF

'LET ???=???
IF n >= 3 THEN
    IF INSTR(a$, sp + "=" + sp) THEN
        letused:
        assign ca$, n
        IF Error_Happened THEN GOTO errmes
        layoutdone = 1
        IF LEN(layout$) = 0 THEN layout$ = tlayout$ ELSE layout$ = layout$ + sp + tlayout$
        GOTO finishedline
    END IF
END IF '>=3
IF RIGHT$(a$, 2) = sp + "=" THEN a$ = "Expected ... = expression": GOTO errmes

'Syntax error
IF INSTR(declaredsubnames$, sp + firstelement$ + sp) THEN a$ = "Missing subprogram: SUB " + firstelement$ + " is declared, but this program has no SUB " + firstelement$ + " ... END SUB; it may be in a Quick Library or another module": GOTO errmes
a$ = "Syntax error": GOTO errmes

finishedline:
IrStmtEnd
THENGOTO = 0
finishedline2:

inclinenump$ = ""
IF inclinenumber(inclevel) THEN
    inclinenump$ = "," + str2$(inclinenumber(inclevel))
    thisincname$ = getfilepath$(incname$(inclevel))
    thisincname$ = MID$(incname$(inclevel), LEN(thisincname$) + 1)
    inclinenump$ = inclinenump$ + "," + CHR$(34) + thisincname$ + CHR$(34)
END IF

finishednonexec:

firstLine = 0

IF layoutdone = 0 THEN layoutok = 0 'invalidate layout if not handled

IF continuelinefrom = 0 THEN 'note: manager #2 requires this condition

'Include Manager #2 '***
'a $INCLUDE in a $IF branch that is not compiled includes nothing
IF ExecLevel(ExecCounter) THEN addmetainclude$ = ""
IF LEN(addmetainclude$) THEN

    IF inclevel = 0 THEN
        'backup line formatting
        layoutcomment_backup$ = layoutcomment$
        layoutok_backup = layoutok
        layout_backup$ = layout$
    END IF

    a$ = addmetainclude$: addmetainclude$ = "" 'read/clear message

    IF inclevel = 0 THEN
        includingFromRoot = 0
        forceIncludingFile = 0
        forceInclude:
        IF forceIncludeFromRoot$ <> "" THEN
            a$ = forceIncludeFromRoot$
            forceIncludeFromRoot$ = ""
            forceIncludingFile = 1
            includingFromRoot = 1
        END IF
    END IF

    StdLib_SplitIncludeRange a$, incRangeFrom, incRangeTo
    IF inclevel = 100 THEN a$ = "Too many indwelling INCLUDE files": GOTO errmes
    '1. Find the file, as the first pass does (ResolveIncludeFile$)
    fh = 99 + inclevel + 1
    incSearchMode& = 0
    IF includingFromRoot <> 0 AND inclevel = 0 THEN incSearchMode& = 2
    IF inclevel = 0 THEN incFolder$ = getfilepath$(sourcefile$) ELSE incFolder$ = getfilepath$(incname(inclevel))
    IF incSearchMode& = 0 AND inclevel > 0 THEN
        IF IsCompilerFile%(incname(inclevel)) THEN incSearchMode& = 1
    END IF
    f$ = ResolveIncludeFile$(a$, incFolder$, incSearchMode&, incFoundIn&)
    IF LEN(f$) = 0 THEN a$ = IncludeNotFoundText$(a$, incFolder$, incSearchMode&): GOTO errmes
    'a file with $INCLUDEONCE in it is read the first time only
    IF IncludeOnce_Skip%(f$, incRangeTo) = 0 THEN
        qberrorhappened = -2 '***
        OPEN f$ FOR BINARY AS #fh
        qberrorhappened2: '***
        IF qberrorhappened <> -2 THEN qberrorhappened = 0: a$ = "File " + f$ + " cannot be read": GOTO errmes
        qberrorhappened = 0 'opened: a later internal error must not RESUME into this loop
        inclevel = inclevel + 1: incname$(inclevel) = f$: inclinenumber(inclevel) = 0
        incRangeEnd(inclevel) = incRangeTo
        IF incRangeFrom > 1 THEN
            FOR incRangeSkip = 2 TO incRangeFrom
                IF EOF(fh) = 0 THEN LINE INPUT #fh, x$
            NEXT
            inclinenumber(inclevel) = incRangeFrom - 1
        END IF
    END IF
END IF 'fall through to next section...
'--------------------
DO WHILE inclevel
    fh = 99 + inclevel
    '2. Feed next line
    IF LEN(classSyntaxQueue$) THEN
        a3$ = ClassSyntax_DequeueLine$
        a3$ = TopLevelRuntime_ProcessLine$(a3$)
        continuelinefrom = 0
        linenumber = linenumber - 1 'lower official linenumber to counter later increment
        GOTO includeline
    END IF
    IF IncludeHasLine% THEN
        a3$ = TopLevelRuntime_ProcessLine$(ClassSyntax_ProcessLine$(NextIncludeLine$))
        continuelinefrom = 0
        'create extended error string 'incerror$'
        e$ = " in line " + str2(inclinenumber(inclevel)) + " of " + IncludeChainName$(CLNG(inclevel)) + " included"
        IF inclevel > 1 THEN
            e$ = e$ + " (through "
            FOR x = 1 TO inclevel - 1 STEP 1
                e$ = e$ + IncludeChainName$(CLNG(x))
                IF x < inclevel - 1 THEN 'a sep is req
                IF x = inclevel - 2 THEN
                    e$ = e$ + " then "
                ELSE
                    e$ = e$ + ", "
                END IF
            END IF
        NEXT
        e$ = e$ + ")"
    END IF
    incerror$ = e$
    linenumber = linenumber - 1 'lower official linenumber to counter later increment
    GOTO includeline
END IF
IF LEN(classSyntaxDeferredQueue$) THEN
    a3$ = NextDeferredLine$
    continuelinefrom = 0
    linenumber = linenumber - 1
    GOTO includeline
END IF
'3. Close & return control
CLOSE #fh
inclevel = inclevel - 1
IF inclevel = 0 THEN
    IF forceIncludingFile = 1 THEN
        forceIncludingFile = 0
        GOTO forceIncludeCompleted
    END IF
    'restore line formatting
    layoutok = layoutok_backup
    layout$ = layout_backup$
    layoutcomment$ = layoutcomment_backup$
END IF
LOOP 'fall through to next section...
'(end manager)


END IF 'continuelinefrom=0




'layout is not currently used by the compiler, if it was it would be used here
nextmainpassline:
LOOP

'add final line
IF lastLineReturn = 0 THEN
    lastLineReturn = 1
    lastLine = 1
    wholeline$ = ""
    GOTO mainpassLastLine
END IF

linenumber = 0

IF closedmain = 0 THEN closemain

IF definingtype THEN linenumber = definingtypeerror: a$ = "TYPE without END TYPE": GOTO errmes

'$INCLUDE:'passes\finish.bas'

        errmes: 'set a$ to message
        HandleFrontendErrorAndExit a$

        '$INCLUDE:'includes\frontend.bas'

        FUNCTION Type2MemTypeValue (t1)
            t = 0
            IF t1 AND ISARRAY THEN t = t + 65536
            IF t1 AND ISUDT THEN
                IF (t1 AND 511) = 1 THEN
                    t = t + 4096 '_MEM type
                ELSE
                    t = t + 32768
                END IF
            ELSE
                IF t1 AND ISSTRING THEN
                    t = t + 512 'string
                ELSE
                    IF t1 AND ISFLOAT THEN
                        t = t + 256 'float
                    ELSE
                        t = t + 128 'integer
                        IF t1 AND ISUNSIGNED THEN t = t + 1024
                        IF t1 AND ISOFFSET THEN t = t + 8192 'offset type
                    END IF
                    t1s = (t1 AND 511) \ 8
                    IF t1s = 1 THEN t = t + t1s
                    IF t1s = 2 THEN t = t + t1s
                    IF t1s = 4 THEN t = t + t1s
                    IF t1s = 8 THEN t = t + t1s
                    IF t1s = 16 THEN t = t + t1s
                    IF t1s = 32 THEN t = t + t1s
                    IF t1s = 64 THEN t = t + t1s
                END IF
            END IF
            Type2MemTypeValue = t
        END FUNCTION

        'udt is non-zero if this is an array of udt's, to allow examining each udt element
        '$INCLUDE:'includes\codegen.bas'


        SUB vWatchVariable (this$, action AS _BYTE)
            STATIC totalLocalVariables AS LONG
            STATIC totalMainModuleVariables AS LONG

            SELECT CASE action
            CASE -1 'reset
                totalLocalVariables = 0
                totalMainModuleVariables = 0
            CASE 0 'add
                IF INSTR(vWatchVariableExclusions$, "@" + this$ + "@") > 0 OR LEFT$(this$, 12) = "_SUB_VWATCH_" THEN
                    EXIT SUB
                END IF

                vWatchNewVariable$ = this$
                IF subfunc = "" THEN
                    totalMainModuleVariables = totalMainModuleVariables + 1
                    manageVariableList id.cn, this$, totalMainModuleVariables - 1, 0
                ELSE
                    totalLocalVariables = totalLocalVariables + 1
                    manageVariableList id.cn, this$, totalLocalVariables - 1, 0
                END IF
            CASE 1 'reset
                IF subfunc = "" THEN
                    totalMainModuleVariables = 0
                ELSE
                    totalLocalVariables = 0
                END IF
            END SELECT
        END SUB

        SUB closemain
            IrCloseMain
            closedmain = 1
        END SUB


        '$INCLUDE:'utilities\symbols.bas'


        '$INCLUDE:'utilities\parsing.bas'


        SUB getid (i AS LONG)
            IF i = -1 THEN Give_Error "-1 passed to getid!": EXIT SUB
            'no such id: a user defined type where a value is expected, as in s (r) or q = (r)
            '(this was "internal compiler error 9")
            IF i < LBOUND(ids) OR i > UBOUND(ids) OR i < 1 THEN Give_Error "User defined types in expressions are invalid": EXIT SUB

            id = ids(i)

            currentid = i
        END SUB

        '$INCLUDE:'utilities\operators.bas'

        '$INCLUDE:'utilities\tokens.bas'
        '$INCLUDE:'utilities\imports.bas'
        '$INCLUDE:'utilities\deffn.bas'
        '$INCLUDE:'utilities\classes.bas'
        '$INCLUDE:'utilities\syntax_ext.bas'


        '$INCLUDE:'utilities\references.bas'

        SUB reginternal
            reginternalsubfunc = 1
            '$INCLUDE:'subs_functions\subs_functions.bas'
            reginternalsubfunc = 0
        END SUB

        'this sub is faulty atm!
        'sub replacelement (a$, i, newe$)
        ''note: performs no action for out of range values of i
        'e=1
        's=1
        'do
        'x=instr(s,a$,sp)
        'if x then
        'if e=i then
        'a1$=left$(a$,s-1): a2$=right$(a$,len(a$)-x+1)
        'a$=a1$+sp+newe$+a2$ 'note: a2 includes spacer
        'exit sub
        'end if
        's=x+1
        'e=e+1
        'end if
        'loop until x=0
        'if e=i then
        'a$=left$(a$,s-1)+sp+newe$
        'end if
        'end sub


        '$INCLUDE:'utilities\assignments.bas'

    FUNCTION str2$ (v AS LONG)
        str2$ = _TRIM$(STR$(v))
    END FUNCTION

    FUNCTION str2u64$ (v~&&)
        str2u64$ = LTRIM$(RTRIM$(STR$(v~&&)))
    END FUNCTION


    '$INCLUDE:'utilities\print_statements.bas'

FUNCTION IsDigitChar% (ch AS STRING)
    IF LEN(ch) = 0 THEN
        IsDigitChar% = 0
        EXIT FUNCTION
    END IF

    IF ASC(ch) >= 48 AND ASC(ch) <= 57 THEN
        IsDigitChar% = -1
    ELSE
        IsDigitChar% = 0
    END IF
END FUNCTION

'$INCLUDE:'includes\support.bas'


SUB ReserveUniqueNumber
    'takes the next unique number where the expression checker always took one, so
    'the numbers later code takes (and the QIR labels made from them) stay the same
    u = uniquenumber
END SUB

FUNCTION validname (a$)
    'notes:
    '1) '_1' is invalid because it has no alphabet letters
    '2) 'A_' is invalid because it has a trailing _
    '3) '_1A' is invalid because it contains a number before the first alphabet letter
    '4) names cannot be longer than NAME_MAX characters
    l = LEN(a$)

    IF l = 0 OR l > NAME_MAX THEN
        IF l = 0 THEN EXIT FUNCTION
        'Note: variable names with periods need to be obfuscated, and this affects their length
        i = INSTR(a$, fix046$)
        DO WHILE i
            l = l - LEN(fix046$) + 1
            i = INSTR(i + 1, a$, fix046$)
        LOOP
        IF UCASE$(LEFT$(a$, 9)) = "QBNEXLIB_" THEN l = l - 9 'a library module's own variable
        IF l > NAME_MAX THEN EXIT FUNCTION
        l = LEN(a$)
        IF l > 250 THEN EXIT FUNCTION 'the names kept for it (idstruct) have 256
    END IF

    'QBNexLib_ names are the standard library's own variables (imports.bas)
    IF StdLib_ReservedName%(a$) THEN EXIT FUNCTION

    'check for single, leading underscore
    IF l >= 2 THEN
        IF ASC(a$, 1) = 95 AND ASC(a$, 2) <> 95 THEN EXIT FUNCTION
    END IF

    FOR i = 1 TO l
        a = ASC(a$, i)
        IF alphanumeric(a) = 0 THEN EXIT FUNCTION
        IF isnumeric(a) THEN
            trailingunderscore = 0
            IF alphabetletter = 0 THEN EXIT FUNCTION
        ELSE
            IF a = 95 THEN
                trailingunderscore = 1
            ELSE
                alphabetletter = 1
                trailingunderscore = 0
            END IF
        END IF
    NEXT
    IF trailingunderscore THEN EXIT FUNCTION
    validname = 1
END FUNCTION

FUNCTION str_nth$ (x)
    IF x = 1 THEN str_nth$ = "1st": EXIT FUNCTION
    IF x = 2 THEN str_nth$ = "2nd": EXIT FUNCTION
    IF x = 3 THEN str_nth$ = "3rd": EXIT FUNCTION
    str_nth$ = str2(x) + "th"
END FUNCTION

SUB Give_Error (a$)
    Error_Happened = 1
    Error_Message = a$
END SUB

'$INCLUDE:'utilities\preif.bas'

'$INCLUDE:'utilities\udts.bas'
'$INCLUDE:'utilities\ir_emit.bas'
'$INCLUDE:'utilities\ir_stmt.bas'
'$INCLUDE:'utilities\ir_mem.bas'
'$INCLUDE:'utilities\ir_ext.bas'
'$INCLUDE:'utilities\icon.bas'

'$INCLUDE:'utilities\variable_usage.bas'

'$INCLUDE:'utilities\build_screen.bas'

' Generic method (can be used outside of QBNex) includes:

'$INCLUDE:'includes\runtime.bas'

DEFLNG A-Z

'-------- Optional layout component (2/2) --------
