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

$VERSIONINFO:FILEVERSION#=2,6,0,0
$VERSIONINFO:PRODUCTVERSION#=2,6,0,0
$VERSIONINFO:CompanyName=thirawat27
$VERSIONINFO:FileDescription=QBNex CLI Compiler
$VERSIONINFO:FileVersion=2.6.0
$VERSIONINFO:InternalName=qb.exe
$VERSIONINFO:LegalCopyright=Copyright (c) 2026 thirawat27
$VERSIONINFO:LegalTrademarks=QBNex
$VERSIONINFO:OriginalFilename=qb.exe
$VERSIONINFO:ProductName=QBNex
$VERSIONINFO:ProductVersion=2.6.0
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

DIM SHARED nativeDataTypes$
nativeDataTypes$ = "@_OFFSET@OFFSET@_UNSIGNED _OFFSET@UNSIGNED OFFSET@_BIT@BIT@_UNSIGNED _BIT@UNSIGNED BIT@_BYTE@_UNSIGNED _BYTE@BYTE@UNSIGNED BYTE@INTEGER@_UNSIGNED INTEGER@UNSIGNED INTEGER@LONG@_UNSIGNED LONG@UNSIGNED LONG@_INTEGER64@INTEGER64@_UNSIGNED _INTEGER64@UNSIGNED INTEGER64@SINGLE@DOUBLE@_FLOAT@FLOAT@STRING@"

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
DIM SHARED UserDefineCount AS INTEGER, UserDefineList$
UserDefineList$ = "@DEFINED@UNDEFINED@WINDOWS@WIN@LINUX@MAC@MACOSX@32BIT@64BIT@VERSION@"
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
DIM SHARED bypassNextVariable AS _BYTE
DIM SHARED totalWarnings AS LONG, warningListItems AS LONG
DIM SHARED maxLineNumber AS LONG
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

    'Appended to generated temp-file names when multiple compiler instances run.
    IF tempfolderindex <> 1 THEN tempfolderindexstr$ = "(" + str2$(tempfolderindex) + ")"


    DIM SHARED compilerdebuginfo
    DIM SHARED seperateargs_error
    DIM SHARED seperateargs_error_message AS STRING

    DIM SHARED reginternalsubfunc
    DIM SHARED reginternalvariable


    DIM SHARED symboltype_size
    symboltype_size = 0

    DIM SHARED optionexplicit AS _BYTE
    DIM SHARED optionexplicitarray AS _BYTE
    DIM SHARED optionexplicit_cmd AS _BYTE
    DIM SHARED errorLineInInclude AS LONG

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
            IF _FILEEXISTS(f$ + ".bas") THEN cmdExt$ = ".bas" ELSE cmdExt$ = ".BAS"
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
    CONST HASH_TABLE_SIZE = 65536 '2^16 entries for better cache locality
    CONST HASH_TABLE_MASK = 65535 'For fast modulo using AND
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

    DIM SHARED linecontinuation

    DIM SHARED dim2typepassback AS STRING 'passes back correct case sensitive version of type


    DIM SHARED inclevel
    DIM SHARED incname(100) AS STRING 'must be full path as given
    DIM SHARED inclinenumber(100) AS LONG
    DIM SHARED incerror AS STRING


    DIM SHARED fix046 AS STRING
    fix046$ = "__" + "ASCII" + "_" + "CHR" + "_" + "046" + "__" 'broken up to avoid detection for layout reversion

    DIM SHARED layout AS STRING 'layout text for tooling
    DIM SHARED layoutok AS LONG 'tracks status of entire line

    DIM SHARED layoutcomment AS STRING

    DIM SHARED tlayout AS STRING 'temporary layout string set by supporting functions
    DIM SHARED layoutdone AS LONG 'tracks status of single command


    DIM SHARED fooindwel

    DIM SHARED alphanumeric(255)
    FOR i = 48 TO 57
        alphanumeric(i) = -1
    NEXT
    FOR i = 65 TO 90
        alphanumeric(i) = -1
    NEXT
    FOR i = 97 TO 122
        alphanumeric(i) = -1
    NEXT
    '_ is treated as an alphabet letter
    alphanumeric(95) = -1

    DIM SHARED isalpha(255)
    FOR i = 65 TO 90
        isalpha(i) = -1
    NEXT
    FOR i = 97 TO 122
        isalpha(i) = -1
    NEXT
    '_ is treated as an alphabet letter
    isalpha(95) = -1

    DIM SHARED isnumeric(255)
    FOR i = 48 TO 57
        isnumeric(i) = -1
    NEXT


    DIM SHARED lfsinglechar(255)
    lfsinglechar(40) = 1 '(
    lfsinglechar(41) = 1 ')
    lfsinglechar(42) = 1 '*
    lfsinglechar(43) = 1 '+
    lfsinglechar(45) = 1 '-
    lfsinglechar(47) = 1 '/
    lfsinglechar(60) = 1 '<
    lfsinglechar(61) = 1 '=
    lfsinglechar(62) = 1 '>
    lfsinglechar(92) = 1 '\
    lfsinglechar(94) = 1 '^

    lfsinglechar(44) = 1 ',
    lfsinglechar(46) = 1 '.
    lfsinglechar(58) = 1 ':
    lfsinglechar(59) = 1 ';

    lfsinglechar(35) = 1 '# (file no only)
    lfsinglechar(36) = 1 '$ (metacommand only)
    lfsinglechar(63) = 1 '? (print macro)
    lfsinglechar(95) = 1 '_


    DIM SHARED nextrunlineindex AS LONG

    DIM SHARED lineinput3buffer AS STRING
    DIM SHARED lineinput3index AS LONG
    DIM SHARED classSyntaxQueue AS STRING
    DIM SHARED classSyntaxQueuedLine AS LONG 'the line just read was made by lowering: it has no source line of its own
    DIM SHARED classSyntaxDeferredQueue AS STRING
    DIM SHARED classSyntaxActive AS LONG
    DIM SHARED classSyntaxTypeOpen AS LONG
    DIM SHARED classSyntaxInMethod AS LONG
    DIM SHARED classSyntaxHelperEmitted AS LONG
    DIM SHARED classSyntaxClassName AS STRING
    DIM SHARED classSyntaxBaseName AS STRING
    DIM SHARED classSyntaxInterfaces AS STRING
    DIM SHARED classSyntaxMethodKind AS STRING
    DIM SHARED classSyntaxMethodAlias AS STRING
    DIM SHARED classSyntaxGeneratedName AS STRING
    DIM SHARED classSyntaxOwnFieldLines AS STRING
    DIM SHARED classSyntaxRegistryCount AS LONG
    DIM SHARED classSyntaxTypedVars AS LONG 'a variable of a TYPE was seen: x.Method(...) may need rewriting
    DIM SHARED classSyntaxSourceLine AS STRING 'the source line as written, before method syntax and CLASS rewrite it (for diagnostics)
    DIM SHARED classSyntaxRegistryName(1 TO 256) AS STRING
    DIM SHARED classSyntaxRegistryBase(1 TO 256) AS STRING
    DIM SHARED classSyntaxRegistryOwnFields(1 TO 256) AS STRING
    DIM SHARED classSyntaxRegistryFlatFields(1 TO 256) AS STRING
    DIM SHARED classSyntaxRegistryMethods(1 TO 256) AS STRING
    DIM SHARED classSyntaxRegistryHeaders(1 TO 256) AS STRING 'per class: METHOD=header line of the generated procedure
    DIM SHARED classSyntaxInheritPending AS STRING, classSyntaxInheritDone AS LONG 'inherited methods of the class being read
    DIM SHARED classSyntaxScopeDepth AS LONG
    DIM SHARED classSyntaxScopeVars(0 TO 63) AS STRING

    DIM SHARED dimstatic AS LONG

    DIM SHARED staticarraylist AS STRING
    DIM SHARED staticarraylistn AS LONG
    DIM SHARED commonarraylist AS STRING
    DIM SHARED commonarraylistn AS LONG

    'CONST support
    DIM SHARED constmax AS LONG
    constmax = 100
    DIM SHARED constlast AS LONG
    constlast = -1
    DIM SHARED constname(constmax) AS STRING
    DIM SHARED constcname(constmax) AS STRING
    DIM SHARED constnamesymbol(constmax) AS STRING 'optional name symbol
    ' `1 and `no-number must be handled correctly
    'DIM SHARED constlastshared AS LONG 'so any defined inside a sub/function after this index can be "forgotten" when sub/function exits
    'constlastshared = -1
    DIM SHARED consttype(constmax) AS LONG 'variable type number
    'consttype determines storage
    DIM SHARED constinteger(constmax) AS _INTEGER64
    DIM SHARED constuinteger(constmax) AS _UNSIGNED _INTEGER64
    DIM SHARED constfloat(constmax) AS _FLOAT
    DIM SHARED conststring(constmax) AS STRING
    DIM SHARED constsubfunc(constmax) AS LONG
    DIM SHARED constdefined(constmax) AS LONG
    'hash index of constname (consteval.bas): CONSTs up to constIndexed are in it
    DIM SHARED constHashFirst(0 TO 4095) AS LONG, constHashLast(0 TO 4095) AS LONG, constHashNext(0 TO 255) AS LONG, constIndexed AS LONG

    'UDT
    'names
    DIM SHARED lasttype AS LONG
    DIM SHARED lasttypeelement AS LONG

    TYPE idstruct

        n AS STRING * 256 'name
        cn AS STRING * 256 'case sensitive version of n

        arraytype AS LONG 'similar to t
        arrayelements AS INTEGER
        staticarray AS INTEGER 'set for arrays declared in the main module with static elements

        mayhave AS STRING * 8 'mayhave and musthave are exclusive of each other
        musthave AS STRING * 8
        t AS LONG 'type

        tsize AS LONG


        subfunc AS INTEGER 'if function=1, sub=2 (max 100 arguments)
        Dependency AS INTEGER
        internal_subfunc AS INTEGER

        callname AS STRING * 640 'holds the name of its procedure and its own
        ccall AS INTEGER
        overloaded AS _BYTE
        args AS INTEGER
        minargs AS INTEGER
        arg AS STRING * 400 'similar to t
        argsize AS STRING * 400 'similar to tsize (used for fixed length strings)
        specialformat AS STRING * 256
        secondargmustbe AS STRING * 256
        secondargcantbe AS STRING * 256
        ret AS LONG 'the value it returns if it is a function (again like t)

        insubfunc AS STRING * 256
        insubfuncn AS LONG

        share AS INTEGER
        nele AS STRING * 100
        nelereq AS STRING * 100
        linkid AS LONG
        linkarg AS INTEGER
        staticscope AS INTEGER
        'For variables which are arguments passed to a sub/function
        sfid AS LONG 'id number of variable's parent sub/function
        sfarg AS INTEGER 'argument/parameter # within call (1=first)

        hr_syntax AS STRING
    END TYPE

    DIM SHARED id AS idstruct

    DIM SHARED idn AS LONG
    DIM SHARED ids_max AS LONG
    ids_max = 1024
    DIM SHARED ids(1 TO ids_max) AS idstruct
    DIM SHARED cmemlist(1 TO ids_max + 1) AS INTEGER 'variables that must be in cmem
    DIM SHARED sfcmemargs(1 TO ids_max + 1) AS STRING * 100 's/f arg that must be in cmem
    DIM SHARED arrayelementslist(1 TO ids_max + 1) AS INTEGER 'arrayelementslist (like cmemlist) helps to resolve the number of elements in arrays with an unknown number of elements. Note: arrays with an unknown number of elements have .arrayelements=-1
    'findid marks the id it finds as a used variable; marking it again changes nothing until
    'the variable list or an id changes (idMarkGen is bumped then) or another procedure
    'names it. Per id: the generation and the procedure of its last marking.
    DIM SHARED idMarkGen AS LONG
    DIM SHARED idMarkedGen(1 TO ids_max) AS LONG
    DIM SHARED idMarkedSub(1 TO ids_max) AS STRING
    idMarkGen = 1 'no id is marked yet
    'the ids SHARED inside the current procedure (MKL$ each), unshared at its end
    DIM SHARED tempSharedIds AS STRING
    DIM SHARED localHashItems AS STRING 'hash items of the current procedure's variables (MKL$ each)


    'create blank id template for idclear to copy (stops strings being set to chr$(0))
    DIM SHARED cleariddata AS idstruct
    cleariddata.cn = ""
    cleariddata.n = ""
    cleariddata.mayhave = ""
    cleariddata.musthave = ""
    cleariddata.callname = ""
    cleariddata.arg = ""
    cleariddata.argsize = ""
    cleariddata.specialformat = ""
    cleariddata.secondargmustbe = ""
    cleariddata.secondargcantbe = ""
    cleariddata.insubfunc = ""
    cleariddata.nele = ""
    cleariddata.nelereq = ""

    DIM SHARED ISSTRING AS LONG
    DIM SHARED ISFLOAT AS LONG
    DIM SHARED ISUNSIGNED AS LONG
    DIM SHARED ISPOINTER AS LONG
    DIM SHARED ISFIXEDLENGTH AS LONG
    DIM SHARED ISINCONVENTIONALMEMORY AS LONG
    DIM SHARED ISOFFSETINBITS AS LONG
    DIM SHARED ISARRAY AS LONG
    DIM SHARED ISREFERENCE AS LONG
    DIM SHARED ISUDT AS LONG
    DIM SHARED ISOFFSET AS LONG

    DIM SHARED STRINGTYPE AS LONG
    DIM SHARED BITTYPE AS LONG
    DIM SHARED UBITTYPE AS LONG
    DIM SHARED BYTETYPE AS LONG
    DIM SHARED UBYTETYPE AS LONG
    DIM SHARED INTEGERTYPE AS LONG
    DIM SHARED UINTEGERTYPE AS LONG
    DIM SHARED LONGTYPE AS LONG
    DIM SHARED ULONGTYPE AS LONG
    DIM SHARED INTEGER64TYPE AS LONG
    DIM SHARED UINTEGER64TYPE AS LONG
    DIM SHARED SINGLETYPE AS LONG
    DIM SHARED DOUBLETYPE AS LONG
    DIM SHARED FLOATTYPE AS LONG
    DIM SHARED OFFSETTYPE AS LONG
    DIM SHARED UOFFSETTYPE AS LONG
    DIM SHARED UDTTYPE AS LONG

    DIM SHARED gosubid AS LONG
    DIM SHARED redimoption AS INTEGER
    DIM SHARED dimoption AS INTEGER
    DIM SHARED arraydesc AS INTEGER
    DIM SHARED qberrorhappened AS INTEGER
    DIM SHARED qberrorcode AS INTEGER
    DIM SHARED qberrorline AS INTEGER
    'COMMON SHARED defineaz() AS STRING
    'COMMON SHARED defineextaz() AS STRING

    DIM SHARED sourcefile AS STRING 'the full path and filename
    DIM SHARED file AS STRING 'name of the file (without .bas or path)

    'COMMON SHARED separgs() AS STRING

    DIM SHARED constequation AS INTEGER
    DIM SHARED DynamicMode AS INTEGER
    DIM SHARED findidsecondarg AS STRING
    DIM SHARED findanotherid AS INTEGER
    DIM SHARED findidinternal AS LONG
    DIM SHARED currentid AS LONG 'is the index of the last ID accessed
    DIM SHARED linenumber AS LONG, reallinenumber AS LONG, totallinenumber AS LONG, definingtypeerror AS LONG
    DIM SHARED wholeline AS STRING
    DIM SHARED diagnosticSourceLine AS STRING
    DIM SHARED linefragment AS STRING
    'COMMON SHARED bitmask() AS _INTEGER64
    'COMMON SHARED bitmaskinv() AS _INTEGER64

    DIM SHARED recompile AS INTEGER 'forces recompilation
    'COMMON SHARED cmemlist() AS INTEGER
    DIM SHARED optionbase AS INTEGER

    DIM SHARED addmetastatic AS INTEGER
    DIM SHARED addmetadynamic AS INTEGER
    DIM SHARED addmetainclude AS STRING
    DIM SHARED importedModules AS STRING
DIM SHARED stdlibHoisted AS STRING, stdlibHeadFile AS STRING, stdlibBodyFile AS STRING 'hoisted $IMPORT modules (imports.bas)
DIM SHARED stdlibImportOrigins AS STRING, stdlibOriginNow AS STRING 'imports.bas: the $IMPORT line that brought each hoisted module in
'imports.bas: the library's parameters and local variables read as QBNexLib_<name> (StdLib_HideLocals$)
DIM SHARED stdlibHideLastFile AS STRING, stdlibHideLastIs AS INTEGER, stdlibHideScanned AS STRING, stdlibHideProcs AS STRING
DIM SHARED stdlibHideAtFile AS STRING, stdlibHideAtFrom AS LONG, stdlibHideAtTo AS LONG, stdlibHideAtNames AS STRING, stdlibHideAtNext AS LONG, incChainKey AS STRING, incChainText AS STRING
DIM SHARED stdlibReservedHit AS STRING, stdlibGlobalNames AS STRING
'installed packages (imports.bas): the ones the program imports (@name<TAB>version@...), the
'ones it can import (name<TAB>version lines, worked out once a pass) and the qbnex.lock used
DIM SHARED stdlibPackagesUsed AS STRING, stdlibPackagesActive AS STRING, stdlibPackageLock AS STRING, stdlibPackageFiles AS STRING, stdlibHoistedOnce AS STRING
DIM SHARED stdlibPackagesReady AS INTEGER
DIM SHARED includeOnceFiles AS STRING 'imports.bas: the files that have $INCLUDEONCE, included once
DIM SHARED defFnBodyText AS STRING 'FUNCTIONs made from single-line DEF FN (deffn.bas)
DIM SHARED defFnDimTypes AS STRING 'deffn.bas: |NAME=TYPE| of the module's DIM name AS type
DIM SHARED defFnIncInDef AS LONG 'deffn.bas: inside DEF FN ... END DEF of an included file
DIM SHARED defFnOnceScanned AS STRING 'deffn.bas: the $INCLUDEONCE files already scanned for DEF FN
DIM SHARED syntaxExtEnumActive AS LONG, syntaxExtEnumNext AS STRING, syntaxExtForStack AS STRING, syntaxExtTryStack AS STRING, syntaxExtCounter AS LONG, syntaxExtOptional AS STRING, syntaxExtArrays AS STRING, syntaxExtUsesTry AS LONG, syntaxExtLoopStack AS STRING, syntaxExtTryLabels AS STRING, syntaxExtMainPass AS LONG 'syntax_ext.bas
DIM SHARED incRangeFrom AS LONG, incRangeTo AS LONG, incRangeSkip AS LONG, incRangeEnd(100) AS LONG 'include of a line range: 'file|from|to'
    DIM SHARED topLevelRuntimeLines AS STRING
    DIM SHARED topLevelRuntimeCallInjected AS LONG
    DIM SHARED topLevelRuntimeFinalized AS LONG
    DIM SHARED topLevelRuntimeProcDepth AS LONG
    DIM SHARED topLevelRuntimeTypeDepth AS LONG
    DIM SHARED topLevelRuntimeDeclareDepth AS LONG
    DIM SHARED topLevelRuntimeSeenProc AS LONG
    'Module code with labels after the SUBs is moved before the first SUB (classes.bas)
    DIM SHARED topLevelHoist AS STRING, topLevelHoistScan AS STRING, topLevelHoistReady AS LONG
    DIM SHARED topLevelHoistWanted AS LONG, topLevelHoistInjected AS LONG
    DIM SHARED topLevelHoistSubSeen AS LONG, topLevelHoistFromMain AS LONG
    DIM SHARED topLevelHoistSrcFile AS STRING, topLevelHoistSrcLine AS LONG

    DIM SHARED closedmain AS INTEGER
    DIM SHARED module AS STRING

    DIM SHARED subfunc AS STRING
    DIM SHARED subfuncn AS LONG
    DIM SHARED closedsubfunc AS _BYTE
    DIM SHARED subfuncid AS LONG

        DIM SHARED dimsfarray AS INTEGER
    DIM SHARED dimshared AS INTEGER

    'Allows passing of known elements to recompilation
    DIM SHARED sflistn AS INTEGER
    'COMMON SHARED sfidlist() AS LONG
    'COMMON SHARED sfarglist() AS INTEGER
    'COMMON SHARED sfelelist() AS INTEGER
    DIM SHARED glinkid AS LONG
    DIM SHARED glinkarg AS INTEGER
    DIM SHARED typname2typsize AS LONG
    DIM SHARED uniquenumbern AS LONG

    'CLEAR , , 16384


    DIM SHARED bitmask(1 TO 64) AS _INTEGER64
    DIM SHARED bitmaskinv(1 TO 64) AS _INTEGER64

    DIM SHARED defineextaz(1 TO 27) AS STRING
    DIM SHARED defineaz(1 TO 27) AS STRING '27 is an underscore

    ISSTRING = 1073741824
    ISFLOAT = 536870912
    ISUNSIGNED = 268435456
    ISPOINTER = 134217728
    ISFIXEDLENGTH = 67108864 'only set for strings with pointer flag
    ISINCONVENTIONALMEMORY = 33554432
    ISOFFSETINBITS = 16777216
    ISARRAY = 8388608
    ISREFERENCE = 4194304
    ISUDT = 2097152
    ISOFFSET = 1048576

    STRINGTYPE = ISSTRING + ISPOINTER
    BITTYPE = 1& + ISPOINTER + ISOFFSETINBITS
    UBITTYPE = 1& + ISPOINTER + ISUNSIGNED + ISOFFSETINBITS 'QBNex will also support BIT*n, eg. DIM bitarray[10] AS _UNSIGNED _BIT*10
    BYTETYPE = 8& + ISPOINTER
    UBYTETYPE = 8& + ISPOINTER + ISUNSIGNED
    INTEGERTYPE = 16& + ISPOINTER
    UINTEGERTYPE = 16& + ISPOINTER + ISUNSIGNED
    LONGTYPE = 32& + ISPOINTER
    ULONGTYPE = 32& + ISPOINTER + ISUNSIGNED
    INTEGER64TYPE = 64& + ISPOINTER
    UINTEGER64TYPE = 64& + ISPOINTER + ISUNSIGNED
    SINGLETYPE = 32& + ISFLOAT + ISPOINTER
    DOUBLETYPE = 64& + ISFLOAT + ISPOINTER
    FLOATTYPE = 256& + ISFLOAT + ISPOINTER '8-32 bytes
    OFFSETTYPE = 64& + ISOFFSET + ISPOINTER: IF OS_BITS = 32 THEN OFFSETTYPE = 32& + ISOFFSET + ISPOINTER
    UOFFSETTYPE = 64& + ISOFFSET + ISUNSIGNED + ISPOINTER: IF OS_BITS = 32 THEN UOFFSETTYPE = 32& + ISOFFSET + ISUNSIGNED + ISPOINTER
    UDTTYPE = ISUDT + ISPOINTER


    DIM SHARED statementn AS LONG
    DIM SHARED everycasenewcase AS LONG


    DIM SHARED controllevel AS INTEGER '0=not in a control block
    DIM SHARED controltype(1000) AS INTEGER
    '1=IF (awaiting END IF)
    '2=FOR (awaiting NEXT)
    '3=DO (awaiting LOOP [UNTIL|WHILE param])
    '4=DO WHILE/UNTIL (awaiting LOOP)
    '5=WHILE (awaiting WEND)
    '6=$IF (precompiler)
    '10=SELECT CASE STRING (awaiting END SELECT/CASE)
    '11=SELECT CASE _INTEGER64 (awaiting END SELECT/CASE)
    '12=SELECT CASE _UNSIGNED _INTEGER64 (awaiting END SELECT/CASE)
    '13=SELECT CASE _FLOAT (awaiting END SELECT/CASE/CASE ELSE)
    '14=SELECT CASE SINGLE
    '15=SELECT CASE DOUBLE
    '16=SELECT CASE LONG
    '17=SELECT CASE _UNSIGNED LONG
    '18=CASE (awaiting END SELECT/CASE/CASE ELSE)
    '19=CASE ELSE (awaiting END SELECT)
    '32=SUB/FUNCTION (awaiting END SUB/FUNCTION)
    DIM controlid(1000) AS LONG
    DIM controlvalue(1000) AS LONG
    DIM controlstate(1000) AS INTEGER
    DIM SHARED controlref(1000) AS LONG 'the line number the control was created on


    ON ERROR GOTO qberror

    i2&& = 1
    FOR i&& = 1 TO 64
        bitmask(i&&) = i2&&
        bitmaskinv(i&&) = NOT i2&&
        i2&& = i2&& + 2 ^ i&&
    NEXT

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


            'clear/init variables
            Console = 0
            ScreenHide = 0
            JitOff = 0
            Asserts = 0
            ResolveStaticFunctions = 0
            dynamiclibrary = 0
            dimsfarray = 0
            dimstatic = 0
            AllowLocalName = 0
            PossibleSubNameLabels = sp 'QBNex will perform a repass to resolve sub names used as labels
            dimshared = 0: dimmethod = 0: dimoption = 0: redimoption = 0: commonoption = 0
            declaringlibrary = 0
            nLabels = 0
            elsefollowup = 0
            ontimerid = 0: onkeyid = 0: onstrigid = 0
            commonarraylist = "": commonarraylistn = 0
            staticarraylist = "": staticarraylistn = 0
            fooindwel = 0
            layout = ""
            layoutok = 0
            inclevel = 0
            errorLineInInclude = 0
            addmetainclude$ = ""
            importedModules$ = "@"
            classSyntaxQueue$ = ""
            classSyntaxDeferredQueue$ = ""
            SyntaxExt_Reset
            defFnIncInDef = 0
            syntaxExtTryLabels$ = "|": syntaxExtMainPass = 0 'labels inside TRY bodies: built in the prepass, used in the main pass
            syntaxExtOptional$ = "" 'OPTIONAL defaults: built in the prepass, used in the main pass
            syntaxExtArrays$ = "" 'array ranks for FOR EACH, same lifetime
            topLevelRuntimeLines = ""
            topLevelRuntimeCallInjected = 0
            topLevelRuntimeFinalized = 0
            topLevelRuntimeProcDepth = 0
            topLevelRuntimeTypeDepth = 0
            topLevelRuntimeDeclareDepth = 0
            topLevelRuntimeSeenProc = 0
            topLevelHoistScan = "": topLevelHoistWanted = 0: topLevelHoistInjected = 0: topLevelHoistSubSeen = 0
            topLevelHoistSrcFile = "": topLevelHoistSrcLine = 0: topLevelHoistFromMain = 0
            classSyntaxActive = 0
            classSyntaxTypeOpen = 0
            classSyntaxInMethod = 0
            classSyntaxHelperEmitted = 0
            classSyntaxClassName$ = ""
            classSyntaxBaseName$ = ""
            classSyntaxInterfaces$ = ""
            classSyntaxMethodKind$ = ""
            classSyntaxMethodAlias$ = ""
            classSyntaxGeneratedName$ = ""
            classSyntaxOwnFieldLines$ = ""
            classSyntaxRegistryCount = 0
            classSyntaxScopeDepth = 0
            ClassSyntax_ClearRegistry
            nextrunlineindex = 1
            lasttype = 0
            lasttypeelement = 0
            IF recompileDimSharedInitialized = 0 THEN
                DIM SHARED udtxname(1000) AS STRING * 256
                DIM SHARED udtxcname(1000) AS STRING * 256
                DIM SHARED udtxsize(1000) AS LONG
                DIM SHARED udtxbytealign(1000) AS INTEGER 'first element MUST be on a byte alignment & size is a multiple of 8
                DIM SHARED udtxnext(1000) AS LONG
                DIM SHARED udtxvariable(1000) AS INTEGER 'true if the udt contains variable length elements
                'elements
                DIM SHARED udtename(1000) AS STRING * 256
                DIM SHARED udtecname(1000) AS STRING * 256
                DIM SHARED udtebytealign(1000) AS INTEGER
                DIM SHARED udtesize(1000) AS LONG
                DIM SHARED udtetype(1000) AS LONG
                DIM SHARED udtetypesize(1000) AS LONG
                DIM SHARED udtearrayelements(1000) AS LONG
                DIM SHARED udtenext(1000) AS LONG
                DIM SHARED usedVariableList(1000) AS usedVarList
                DIM SHARED warning$(1000)
                DIM SHARED warningLines(1000) AS LONG
                DIM SHARED warningIncLines(1000) AS LONG
                DIM SHARED warningIncFiles(1000) AS STRING
                recompileDimSharedInitialized = -1
            END IF
            definingtype = 0
            definingtypeerror = 0
            constlast = -1
            ConstNames_Reset
            'constlastshared = -1
            closedmain = 0
            addmetastatic = 0
            addmetadynamic = 0
            DynamicMode = 0
            optionbase = 0
            ExeIconSet = 0: ExeIconPath$ = ""
            VersionInfoSet = 0
            viFileVersionNum$ = "": viProductVersionNum$ = "": viCompanyName$ = ""
            viFileDescription$ = "": viFileVersion$ = "": viInternalName$ = ""
            viLegalCopyright$ = "": viLegalTrademarks$ = "": viOriginalFilename$ = ""
            viProductName$ = "": viProductVersion$ = "": viComments$ = "": viWeb$ = ""
            statementn = 0
            everycasenewcase = 0
            qberrorhappened = 0: qberrorcode = 0: qberrorline = 0
            FOR i = 1 TO 27: defineaz(i) = "SINGLE": defineextaz(i) = "!": NEXT
                controllevel = 0
                findidsecondarg$ = "": findanotherid = 0: findidinternal = 0: currentid = 0
                linenumber = 0
                wholeline$ = ""
                diagnosticSourceLine = ""
                classSyntaxSourceLine = ""
                linefragment$ = ""
                idn = 0
                tempSharedIds$ = ""
                localHashItems$ = ""
                subfuncn = 0
                closedsubfunc = 0
                subfunc = ""
                SelectCaseCounter = 0
                ExecCounter = 0
                UserDefineCount = 7
                totalVariablesCreated = 0
                idMarkGen = idMarkGen + 1
                typeDefinitions$ = ""
                totalMainVariablesCreated = 0
                totalWarnings = 0
                warningListItems = 0
                maxLineNumber = 0
                uniquenumbern = 0


                ''create a type for storing memory blocks
                ''UDT
                ''names
                'DIM SHARED lasttype AS LONG
                'DIM SHARED udtxname(1000) AS STRING * 256
                'DIM SHARED udtxcname(1000) AS STRING * 256
                'DIM SHARED udtxsize(1000) AS LONG
                'DIM SHARED udtxbytealign(1000) AS INTEGER 'first element MUST be on a byte alignment & size is a multiple of 8
                'DIM SHARED udtxnext(1000) AS LONG
                ''elements
                'DIM SHARED lasttypeelement AS LONG
                'DIM SHARED udtename(1000) AS STRING * 256
                'DIM SHARED udtecname(1000) AS STRING * 256
                'DIM SHARED udtebytealign(1000) AS INTEGER
                'DIM SHARED udtesize(1000) AS LONG
                'DIM SHARED udtetype(1000) AS LONG
                'DIM SHARED udtetypesize(1000) AS LONG
                'DIM SHARED udtearrayelements(1000) AS LONG
                'DIM SHARED udtenext(1000) AS LONG

                'import _MEM type
                ptrsz = OS_BITS \ 8

                lasttype = lasttype + 1: i = lasttype
                udtxname(i) = "_MEM"
                udtxcname(i) = "_MEM"
                udtxsize(i) = ((ptrsz) * 5 + (4) * 2 + (8) * 1) * 8
                udtxbytealign(i) = 1
                lasttypeelement = lasttypeelement + 1: i2 = lasttypeelement
                udtename(i2) = "OFFSET"
                udtecname(i2) = "OFFSET"
                udtebytealign(i2) = 1
                udtetype(i2) = OFFSETTYPE: udtesize(i2) = ptrsz * 8
                udtetypesize(i2) = 0 'tsize
                udtxnext(i) = i2
                i3 = i2
                lasttypeelement = lasttypeelement + 1: i2 = lasttypeelement
                udtename(i2) = "SIZE"
                udtecname(i2) = "SIZE"
                udtebytealign(i2) = 1
                udtetype(i2) = OFFSETTYPE: udtesize(i2) = ptrsz * 8
                udtetypesize(i2) = 0 'tsize
                udtenext(i3) = i2
                i3 = i2
                lasttypeelement = lasttypeelement + 1: i2 = lasttypeelement
                udtename(i2) = "$_LOCK_ID"
                udtecname(i2) = "$_LOCK_ID"
                udtebytealign(i2) = 1
                udtetype(i2) = INTEGER64TYPE: udtesize(i2) = 64
                udtetypesize(i2) = 0 'tsize
                udtenext(i3) = i2
                i3 = i2
                lasttypeelement = lasttypeelement + 1: i2 = lasttypeelement
                udtename(i2) = "$_LOCK_OFFSET"
                udtecname(i2) = "$_LOCK_OFFSET"
                udtebytealign(i2) = 1
                udtetype(i2) = OFFSETTYPE: udtesize(i2) = ptrsz * 8
                udtetypesize(i2) = 0 'tsize
                udtenext(i3) = i2
                i3 = i2
                lasttypeelement = lasttypeelement + 1: i2 = lasttypeelement
                udtename(i2) = "TYPE"
                udtecname(i2) = "TYPE"
                udtebytealign(i2) = 1
                udtetype(i2) = OFFSETTYPE: udtesize(i2) = ptrsz * 8
                udtetypesize(i2) = 0 'tsize
                udtenext(i3) = i2
                i3 = i2
                lasttypeelement = lasttypeelement + 1: i2 = lasttypeelement
                udtename(i2) = "ELEMENTSIZE"
                udtecname(i2) = "ELEMENTSIZE"
                udtebytealign(i2) = 1
                udtetype(i2) = OFFSETTYPE: udtesize(i2) = ptrsz * 8
                udtetypesize(i2) = 0 'tsize
                udtenext(i3) = i2
                udtenext(i2) = 0
                i3 = i2
                lasttypeelement = lasttypeelement + 1: i2 = lasttypeelement
                udtename(i2) = "IMAGE"
                udtecname(i2) = "IMAGE"
                udtebytealign(i2) = 1
                udtetype(i2) = LONGTYPE: udtesize(i2) = 32
                udtetypesize(i2) = 0 'tsize
                udtenext(i3) = i2
                udtenext(i2) = 0
                i3 = i2
                lasttypeelement = lasttypeelement + 1: i2 = lasttypeelement
                udtename(i2) = "SOUND"
                udtecname(i2) = "SOUND"
                udtebytealign(i2) = 1
                udtetype(i2) = LONGTYPE: udtesize(i2) = 32
                udtetypesize(i2) = 0 'tsize
                udtenext(i3) = i2
                udtenext(i2) = 0


                'begin compilation
                FOR closeall = 1 TO 255
        IF closeall <> 26 THEN CLOSE closeall 'keep the temp folder lock (#26): closing it lets a parallel qb take the folder
    NEXT
                    'temp folder lock #26 stays held (no close/relock window)


                    qberrorhappened = -1
                    OPEN sourcefile$ FOR INPUT AS #1
                    qberrorhappened1:
                    IF qberrorhappened = 1 THEN
                        PRINT
                        PRINT "Cannot locate source file: " + sourcefile$
                        IF ConsoleMode THEN SYSTEM 1
                        END 1
                    ELSE
                        CLOSE #1
                    END IF
                    qberrorhappened = 0

                    reginternal

                    IF qbnexprefix_set THEN
                        qbnexprefix$ = ""

                        're-add internal keywords without the "_" prefix
                        reginternal

                        f = HASHFLAG_TYPE + HASHFLAG_RESERVED
                        HashAdd "UNSIGNED", f, 0
                        HashAdd "BIT", f, 0
                        HashAdd "BYTE", f, 0
                        HashAdd "INTEGER64", f, 0
                        HashAdd "OFFSET", f, 0
                        HashAdd "FLOAT", f, 0

                        f = HASHFLAG_RESERVED + HASHFLAG_CUSTOMSYNTAX
                        HashAdd "EXPLICIT", f, 0
                    END IF


                    IF NOT QuietMode THEN
                        ShowCompilerBanner
                    END IF

                    lineinput3load sourcefile$
                    IF compfailed <> 0 OR HasErrors% THEN
                        CancelCompilerProgress
                        IF HasErrors% THEN PrintAllErrors
                        WarnIfStaleOutputBinary
                        IF ConsoleMode THEN SYSTEM 1
                        END 1
                    END IF

                    DO

                        '### STEVE EDIT FOR CONST EXPANSION 10/11/2013

                        wholeline$ = NextPrepassLine$
                        IF wholeline$ = CHR$(13) THEN EXIT DO

                        prepassline:
                        prepassLastLine:

                        IF lastLine <> 0 OR firstLine <> 0 THEN
                            lineBackup$ = wholeline$ 'backup the real line (will be blank when lastline is set)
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
                            IF LEN(forceIncludeFromRoot$) THEN GOTO forceInclude_prepass
                            forceIncludeCompleted_prepass:
                            wholeline$ = lineBackup$
                            classSyntaxSourceLine = sourceLineBackup$
                        END IF

                        'errors show the line as written, not as method syntax rewrote it
                        diagnosticSourceLine = wholeline$
                        IF LEN(_TRIM$(classSyntaxSourceLine)) THEN diagnosticSourceLine = _TRIM$(classSyntaxSourceLine)
                        wholestv$ = wholeline$ '### STEVE EDIT FOR CONST EXPANSION 10/11/2013

                        prepass = 1
                        layout = ""
                        layoutok = 0

                        'a line made by lowering (TRY, CLASS, FOR EACH) belongs to the source line before it
                        IF classSyntaxQueuedLine = 0 OR linenumber = 0 THEN
                            linenumber = linenumber + 1
                            reallinenumber = reallinenumber + 1
                        END IF

                        EnsureInvalidLineCapacity linenumber
                        InValidLine(linenumber) = 0

                        IF LEN(wholeline$) THEN

                            IF UCASE$(_TRIM$(wholeline$)) = "$NOPREFIX" THEN
                                qbnexprefix_set_desiredState = 1
                                IF qbnexprefix_set = 0 THEN
                                    IF qbnexprefix_set_recompileAttempts = 0 THEN
                                        qbnexprefix_set_recompileAttempts = qbnexprefix_set_recompileAttempts + 1
                                        GOTO do_recompile
                                    END IF
                                END IF
                            END IF

                            wholeline$ = lineformat(wholeline$)
                            IF Error_Happened THEN GOTO errmes


                            temp$ = LTRIM$(RTRIM$(UCASE$(wholestv$)))

                            IF temp$ = "$COLOR:0" THEN
                                addmetainclude$ = ResolveColorSupportInclude$(0)
                                GOTO finishedlinepp
                            END IF

                            IF temp$ = "$COLOR:32" THEN
                                addmetainclude$ = ResolveColorSupportInclude$(32)
                                GOTO finishedlinepp
                            END IF

                            IF temp$ = "$DEBUG" THEN
                                vWatchDesiredState = 1
                                IF vWatchOn = 0 THEN
                                    IF vWatchRecompileAttempts = 0 THEN
                                        'this is the first time a conflict has occurred, so react immediately with a full recompilation using the desired state
                                        vWatchRecompileAttempts = vWatchRecompileAttempts + 1
                                        GOTO do_recompile
                                    ELSE
                                        'continue compilation to retrieve the final state requested and act on that as required
                                    END IF
                                END IF
                            END IF

                            directiveResult = HandlePrepassConditionalDirective%(temp$)
                            IF directiveResult = 1 THEN GOTO finishedlinepp
                            IF directiveResult = 2 THEN a$ = ModuleError$: GOTO errmes
                        END IF

                        IF ExecLevel(ExecCounter) THEN
                            EnsureInvalidLineCapacity linenumber
                            InValidLine(linenumber) = -1
                            GOTO finishedlinepp 'we don't check for anything inside lines that we've marked for skipping
                        END IF

                        'OPTION _EXPLICIT starts the compile again with it set: at once, not after the
                        'prepass of the whole program (the main pass still checks the statement)
                        IF LEFT$(temp$, 7) = "OPTION " THEN
                            e$ = LTRIM$(MID$(temp$, 8))
                            IF e$ = "_EXPLICIT" AND optionexplicit = 0 AND opex_recompileAttempts = 0 THEN
                                opex_desiredState = -1: opex_recompileAttempts = 1
                                GOTO do_recompile
                            END IF
                            IF e$ = "_EXPLICITARRAY" AND optionexplicitarray = 0 AND opexarray_recompileAttempts = 0 THEN
                                opexarray_desiredState = -1: opexarray_recompileAttempts = 1
                                GOTO do_recompile
                            END IF
                        END IF

                        directiveResult = HandlePrepassMetaDirective%(temp$)
                        IF directiveResult = 1 THEN GOTO finishedlinepp
                        IF directiveResult = 2 THEN a$ = ModuleError$: GOTO errmes


                        cwholeline$ = wholeline$
                        wholeline$ = eleucase$(wholeline$) '********REMOVE THIS LINE LATER********


                        addmetadynamic = 0: addmetastatic = 0
                        wholelinen = numelements(wholeline$)

                        IF wholelinen THEN

                            wholelinei = 1

                            'skip line number?
                            e$ = getelement$(wholeline$, 1)
                            IF (ASC(e$) >= 48 AND ASC(e$) <= 59) OR ASC(e$) = 46 THEN wholelinei = 2: GOTO ppskpl

                            'skip 'POSSIBLE' line label?
                            IF wholelinen >= 2 THEN
                                x2 = INSTR(wholeline$, sp + ":" + sp): x3 = x2 + 2
                                IF x2 = 0 THEN
                                    IF RIGHT$(wholeline$, 2) = sp + ":" THEN x2 = LEN(wholeline$) - 1: x3 = x2 + 1
                                END IF

                                IF x2 THEN
                                    e$ = LEFT$(wholeline$, x2 - 1)
                                    IF validlabel(e$) THEN
                                        wholeline$ = RIGHT$(wholeline$, LEN(wholeline$) - x3)
                                        cwholeline$ = RIGHT$(cwholeline$, LEN(wholeline$) - x3)
                                        wholelinen = numelements(wholeline$)
                                        GOTO ppskpl
                                    END IF 'valid
                                END IF 'includes ":"
                            END IF 'wholelinen>=2

                            ppskpl:
                            IF wholelinei <= wholelinen THEN
                                '----------------------------------------
                                a$ = ""
                                ca$ = ""
                                'the statement is elements ppfirst to wholelinei - 1 of the line, cut out
                                'of it at its end (appending element by element was most of the prepass)
                                ppfirst = wholelinei
                                ppblda:
                                e$ = getelement$(wholeline$, wholelinei)
                                IF e$ = ":" OR e$ = "ELSE" OR e$ = "THEN" OR e$ = "" THEN
                                    IF wholelinei > ppfirst THEN
                                        a$ = getelements$(wholeline$, ppfirst, wholelinei - 1)
                                        IF wholelinei - 1 <= numelements(cwholeline$) THEN
                                            ca$ = getelements$(cwholeline$, ppfirst, wholelinei - 1)
                                        ELSE
                                            'elements past the end of cwholeline$ are empty
                                            FOR ppi = ppfirst TO wholelinei - 1
                                                IF ppi = ppfirst THEN ca$ = getelement$(cwholeline$, ppi) ELSE ca$ = ca$ + sp + getelement$(cwholeline$, ppi)
                                            NEXT
                                        END IF
                                    END IF
                                    IF LEN(a$) THEN
                                        n = numelements(a$)
                                        firstelement$ = getelement(a$, 1)
                                        secondelement$ = getelement(a$, 2)
                                        thirdelement$ = getelement(a$, 3)
                                        '========================================

                                        IF n = 2 AND firstelement$ = "END" AND (secondelement$ = "SUB" OR secondelement$ = "FUNCTION") THEN
                                            closedsubfunc = -1
                                        END IF

                                        'declare library
                                        IF declaringlibrary THEN

                                            IF firstelement$ = "END" THEN
                                                IF n <> 2 OR secondelement$ <> "DECLARE" THEN a$ = "Expected END DECLARE": GOTO errmes
                                                declaringlibrary = 0
                                                GOTO finishedlinepp
                                            END IF 'end declare

                                            declaringlibrary = 2

                                            IF firstelement$ = "SUB" OR firstelement$ = "FUNCTION" THEN subfuncn = subfuncn - 1: GOTO declaresubfunc

                                            a$ = "Expected SUB/FUNCTION definition or END DECLARE (#2)": GOTO errmes
                                        END IF

                                        'UDT TYPE definition
                                        IF definingtype THEN
                                            i = definingtype

                                            IF n >= 1 THEN
                                                IF firstelement$ = "END" THEN
                                                    IF n <> 2 OR secondelement$ <> "TYPE" THEN a$ = "Expected END TYPE": GOTO errmes
                                                    IF udtxnext(i) = 0 THEN a$ = "No elements defined in TYPE": GOTO errmes
                                                    definingtype = 0

                                                    'create global buffer for SWAP space
                                                    siz$ = str2$(udtxsize(i) \ 8)

                                                    'print "END TYPE";udtxsize(i);udtxbytealign(i)
                                                    GOTO finishedlinepp
                                                END IF
                                            END IF

                                            IF n < 3 THEN a$ = "Expected element-name AS type, AS type element-list, or END TYPE": GOTO errmes
                                            n$ = firstelement$

                                            IF n$ <> "AS" THEN
                                                'traditional variable-name AS type syntax, single-element
                                                lasttypeelement = lasttypeelement + 1
                                                i2 = lasttypeelement
                                                WHILE i2 > UBOUND(udtenext): increaseUDTArrays: WEND
                                                    udtenext(i2) = 0

                                                    ii = 2

                                                    udtearrayelements(i2) = 0

                                                    IF ii >= n OR getelement$(a$, ii) <> "AS" THEN a$ = "Expected element-name AS type, AS type element-list, or END TYPE": GOTO errmes
                                                    t$ = getelements$(a$, ii + 1, n)

                                                    IF t$ = RTRIM$(udtxname(definingtype)) THEN a$ = "Invalid self-reference": GOTO errmes
                                                    typ = typname2typ(t$)
                                                    IF Error_Happened THEN GOTO errmes
                                                    IF typ = 0 THEN a$ = "Undefined type": GOTO errmes
                                                    typsize = typname2typsize

                                                    IF validname(n$) = 0 THEN a$ = "Invalid name": GOTO errmes
                                                    udtename(i2) = n$
                                                    udtecname(i2) = getelement$(ca$, 1)
                                                    NormalTypeBlock:
                                                    typeDefinitions$ = typeDefinitions$ + MKL$(i2) + MKL$(LEN(n$)) + n$
                                                    udtetype(i2) = typ
                                                    udtetypesize(i2) = typsize

                                                    hashname$ = n$

                                                    'check for name conflicts (any similar reserved or element from current UDT)
                                                    hashchkflags = HASHFLAG_RESERVED + HASHFLAG_UDTELEMENT
                                                    hashres = HashFind(hashname$, hashchkflags, hashresflags, hashresref)
                                                    DO WHILE hashres
                                                        IF hashresflags AND HASHFLAG_UDTELEMENT THEN
                                                            IF hashresref = i THEN a$ = "Name already in use (" + hashname$ + ")": GOTO errmes
                                                        END IF
                                                        IF hashresflags AND HASHFLAG_RESERVED THEN
                                                            IF hashresflags AND (HASHFLAG_TYPE + HASHFLAG_CUSTOMSYNTAX + HASHFLAG_OPERATOR + HASHFLAG_XELEMENTNAME) THEN a$ = "Name already in use (" + hashname$ + ")": GOTO errmes
                                                        END IF
                                                        IF hashres <> 1 THEN hashres = HashFindCont(hashresflags, hashresref) ELSE hashres = 0
                                                    LOOP
                                                    'add to hash table
                                                    HashAdd hashname$, HASHFLAG_UDTELEMENT, i

                                                    'Calculate element's size
                                                    IF typ AND ISUDT THEN
                                                        u = typ AND 511
                                                        udtesize(i2) = udtxsize(u)
                                                        IF udtxbytealign(u) THEN udtxbytealign(i) = 1: udtebytealign(i2) = 1
                                                        IF udtxvariable(u) THEN udtxvariable(i) = -1
                                                    ELSE
                                                        IF (typ AND ISSTRING) THEN
                                                            IF (typ AND ISFIXEDLENGTH) = 0 THEN
                                                                udtesize(i2) = OFFSETTYPE AND 511
                                                                udtxvariable(i) = -1
                                                            ELSE
                                                                udtesize(i2) = typsize * 8
                                                            END IF
                                                            udtxbytealign(i) = 1: udtebytealign(i2) = 1
                                                        ELSE
                                                            udtesize(i2) = typ AND 511
                                                            IF (typ AND ISOFFSETINBITS) = 0 THEN udtxbytealign(i) = 1: udtebytealign(i2) = 1
                                                        END IF
                                                    END IF

                                                    'Increase block size
                                                    IF udtebytealign(i2) THEN
                                                        IF udtxsize(i) MOD 8 THEN
                                                            udtxsize(i) = udtxsize(i) + (8 - (udtxsize(i) MOD 8))
                                                        END IF
                                                    END IF
                                                    udtxsize(i) = udtxsize(i) + udtesize(i2)

                                                    'Link element to previous element
                                                    IF udtxnext(i) = 0 THEN
                                                        udtxnext(i) = i2
                                                    ELSE
                                                        udtenext(i2 - 1) = i2
                                                    END IF

                                                    'print "+"+rtrim$(udtename(i2));udtetype(i2);udtesize(i2);udtebytealign(i2);udtxsize(i)
                                                    IF newAsTypeBlockSyntax THEN RETURN
                                                    GOTO finishedlinepp
                                                ELSE
                                                    'new AS type variable-list syntax, multiple elements
                                                    ii = 2

                                                    IF ii >= n THEN a$ = "Expected element-name AS type, AS type element-list, or END TYPE": GOTO errmes
                                                    previousElement$ = ""
                                                    t$ = ""
                                                    lastElement$ = ""
                                                    buildTypeName:
                                                    lastElement$ = getelement$(a$, ii)
                                                    IF lastElement$ <> "," AND lastElement$ <> "" THEN
                                                        n$ = lastElement$
                                                        cn$ = getelement$(ca$, ii)
                                                        IF LEN(previousElement$) THEN t$ = t$ + previousElement$ + " "
                                                        previousElement$ = n$
                                                        lastElement$ = ""
                                                        ii = ii + 1
                                                        GOTO buildTypeName
                                                    END IF

                                                    t$ = RTRIM$(t$)
                                                    IF t$ = RTRIM$(udtxname(definingtype)) THEN a$ = "Invalid self-reference": GOTO errmes
                                                    typ = typname2typ(t$)
                                                    IF Error_Happened THEN GOTO errmes
                                                    IF typ = 0 THEN a$ = "Undefined type": GOTO errmes
                                                    typsize = typname2typsize

                                                    previousElement$ = lastElement$
                                                    nexttypeelement:
                                                    lasttypeelement = lasttypeelement + 1
                                                    i2 = lasttypeelement
                                                    WHILE i2 > UBOUND(udtenext): increaseUDTArrays: WEND
                                                        udtenext(i2) = 0
                                                        udtearrayelements(i2) = 0

                                                        udtename(i2) = n$
                                                        udtecname(i2) = cn$

                                                        IF validname(n$) = 0 THEN a$ = "Invalid name": GOTO errmes

                                                        newAsTypeBlockSyntax = -1
                                                        GOSUB NormalTypeBlock
                                                        newAsTypeBlockSyntax = 0

                                                        getNextElement:
                                                        ii = ii + 1
                                                        lastElement$ = getelement$(a$, ii)
                                                        IF lastElement$ = "" THEN GOTO finishedlinepp
                                                        IF ii = n AND lastElement$ = "," THEN a$ = "Expected element-name": GOTO errmes
                                                        IF lastElement$ = "," THEN
                                                            IF previousElement$ = "," THEN a$ = "Expected element-name": GOTO errmes
                                                            previousElement$ = lastElement$
                                                            GOTO getNextElement
                                                        END IF
                                                        n$ = lastElement$
                                                        IF previousElement$ <> "," THEN a$ = "Expected ,": GOTO errmes
                                                        previousElement$ = lastElement$
                                                        cn$ = getelement$(ca$, ii)
                                                        GOTO nexttypeelement
                                                    END IF
                                                END IF 'definingtype

                                                IF definingtype AND n >= 1 THEN a$ = "Expected END TYPE": GOTO errmes

                                                IF n >= 1 THEN
                                                    IF firstelement$ = "TYPE" THEN
                                                        IF n <> 2 THEN a$ = "Expected TYPE typename": GOTO errmes
                                                        'a type value holds the number of its TYPE in 9 bits
                                                        IF lasttype >= 511 THEN a$ = "Too many TYPEs (a program can have 510)": GOTO errmes
                                                        lasttype = lasttype + 1
                                                        typeDefinitions$ = typeDefinitions$ + MKL$(-1) + MKL$(lasttype)
                                                        definingtype = lasttype
                                                        i = definingtype
                                                        WHILE i > UBOUND(udtenext): increaseUDTArrays: WEND
                                                            IF validname(secondelement$) = 0 THEN a$ = "Invalid name": GOTO errmes
                                                            typeDefinitions$ = typeDefinitions$ + MKL$(LEN(secondelement$)) + secondelement$
                                                            udtxname(i) = secondelement$
                                                            udtxcname(i) = getelement(ca$, 2)
                                                            udtxnext(i) = 0
                                                            udtxsize(i) = 0
                                                            udtxvariable(i) = 0

                                                            hashname$ = secondelement$
                                                            hashflags = HASHFLAG_UDT
                                                            'check for name conflicts (any similar reserved/sub/function/UDT name)
                                                            hashchkflags = HASHFLAG_RESERVED + HASHFLAG_SUB + HASHFLAG_FUNCTION + HASHFLAG_UDT
                                                            hashres = HashFind(hashname$, hashchkflags, hashresflags, hashresref)
                                                            DO WHILE hashres
                                                                allow = 0
                                                                IF hashresflags AND (HASHFLAG_SUB + HASHFLAG_FUNCTION) THEN
                                                                    allow = 1
                                                                END IF
                                                                IF hashresflags AND HASHFLAG_RESERVED THEN
                                                                    IF (hashresflags AND (HASHFLAG_TYPE + HASHFLAG_OPERATOR + HASHFLAG_CUSTOMSYNTAX + HASHFLAG_XTYPENAME)) = 0 THEN allow = 1
                                                                END IF
                                                                IF allow = 0 THEN a$ = "Name already in use (" + hashname$ + ")": GOTO errmes
                                                                IF hashres <> 1 THEN hashres = HashFindCont(hashresflags, hashresref) ELSE hashres = 0
                                                            LOOP

                                                            'add to hash table
                                                            HashAdd hashname$, hashflags, i

                                                            GOTO finishedlinepp
                                                        END IF
                                                    END IF


                                                    IF n >= 1 AND firstelement$ = "CONST" THEN
                                                        'l$ = "CONST"
                                                        'DEF... do not change type, the expression is stored in a suitable type
                                                        'based on its value if type isn't forced/specified

                                                        IF subfuncn > 0 AND closedsubfunc <> 0 THEN a$ = "Statement cannot be placed between SUB/FUNCTIONs": GOTO errmes

                                                        'convert periods to _046_
                                                        i2 = INSTR(a$, sp + "." + sp)
                                                        IF i2 THEN
                                                            DO
                                                                a$ = LEFT$(a$, i2 - 1) + fix046$ + RIGHT$(a$, LEN(a$) - i2 - 2)
                                                                ca$ = LEFT$(ca$, i2 - 1) + fix046$ + RIGHT$(ca$, LEN(ca$) - i2 - 2)
                                                                i2 = INSTR(a$, sp + "." + sp)
                                                            LOOP UNTIL i2 = 0
                                                            n = numelements(a$)
                                                            firstelement$ = getelement(a$, 1): secondelement$ = getelement(a$, 2): thirdelement$ = getelement(a$, 3)
                                                        END IF

                                                        IF n < 3 THEN a$ = "Expected CONST name = value/expression": GOTO errmes
                                                        i = 2
                                                        constdefpendingpp:
                                                        pending = 0

                                                        n$ = getelement$(ca$, i): i = i + 1
                                                        typeoverride = 0
                                                        s$ = removesymbol$(n$)
                                                        IF Error_Happened THEN GOTO errmes
                                                        IF s$ <> "" THEN
                                                            typeoverride = typname2typ(s$)
                                                            IF Error_Happened THEN GOTO errmes
                                                            IF typeoverride AND ISFIXEDLENGTH THEN a$ = "Invalid constant type": GOTO errmes
                                                            IF typeoverride = 0 THEN a$ = "Invalid constant type": GOTO errmes
                                                        END IF

                                                        IF getelement$(a$, i) <> "=" THEN a$ = "Expected =": GOTO errmes
                                                        i = i + 1

                                                        'get expression
                                                        e$ = ""
                                                        readable_e$ = ""
                                                        B = 0
                                                        FOR i2 = i TO n
                                                            e2$ = getelement$(ca$, i2)
                                                            IF e2$ = "(" THEN B = B + 1
                                                            IF e2$ = ")" THEN B = B - 1
                                                            IF e2$ = "," AND B = 0 THEN
                                                                pending = 1
                                                                i = i2 + 1
                                                                IF i > n - 2 THEN a$ = "Expected CONST ... , name = value/expression": GOTO errmes
                                                                EXIT FOR
                                                            END IF
                                                            IF LEN(e$) = 0 THEN e$ = e2$ ELSE e$ = e$ + sp + e2$

                                                            e3$ = e2$
                                                            IF LEN(e2$) > 1 THEN
                                                                IF ASC(e2$, 1) = 34 THEN
                                                                    removeComma = _INSTRREV(e2$, ",")
                                                                    e3$ = LEFT$(e2$, removeComma - 1)
                                                                ELSE
                                                                    removeComma = INSTR(e2$, ",")
                                                                    e3$ = MID$(e2$, removeComma + 1)
                                                                END IF
                                                            END IF

                                                            IF LEN(readable_e$) = 0 THEN
                                                                readable_e$ = e3$
                                                            ELSE
                                                                readable_e$ = readable_e$ + " " + e3$
                                                            END IF
                                                        NEXT

                                                        'intercept current expression and pass it through Evaluate_Expression$
                                                        '(unless it is a literal string)
                                                        IF LEFT$(readable_e$, 1) <> CHR$(34) THEN
                                                            temp1$ = _TRIM$(Evaluate_Expression$(readable_e$))
                                                            IF LEFT$(temp1$, 5) <> "ERROR" AND e$ <> temp1$ THEN
                                                                e$ = lineformat(temp1$) 'retrieve parseable format
                                                            ELSE
                                                                IF temp1$ = "ERROR - Division By Zero" THEN a$ = temp1$: GOTO errmes
                                                                IF INSTR(temp1$, "Improper operations") THEN
                                                                    a$ = "Invalid CONST expression.14": GOTO errmes
                                                                END IF
                                                            END IF
                                                        END IF

                                                        'Proceed as usual
                                                        e$ = fixoperationorder(e$)
                                                        IF Error_Happened THEN GOTO errmes

                                                        e$ = evaluateconst(e$, t)
                                                        IF Error_Happened THEN GOTO errmes

                                                        IF t AND ISSTRING THEN 'string type

                                                        IF typeoverride THEN
                                                            IF (typeoverride AND ISSTRING) = 0 THEN a$ = "Type mismatch": GOTO errmes
                                                        END IF

                                                    ELSE 'not a string type

                                                        IF typeoverride THEN
                                                            IF typeoverride AND ISSTRING THEN a$ = "Type mismatch": GOTO errmes
                                                        END IF

                                                        IF t AND ISFLOAT THEN
                                                            constval## = _CV(_FLOAT, e$)
                                                            constval&& = constval##
                                                            constval~&& = constval&&
                                                        ELSE
                                                            IF (t AND ISUNSIGNED) AND (t AND 511) = 64 THEN
                                                                constval~&& = _CV(_UNSIGNED _INTEGER64, e$)
                                                                constval&& = constval~&&
                                                                constval## = constval&&
                                                            ELSE
                                                                constval&& = _CV(_INTEGER64, e$)
                                                                constval## = constval&&
                                                                constval~&& = constval&&
                                                            END IF
                                                        END IF

                                                        'override type?
                                                        IF typeoverride THEN
                                                            IF ConstOverflow%(t, typeoverride, constval##, constval&&, constval~&&) THEN a$ = "Overflow": GOTO errmes
                                                            ConstToUnsigned t, typeoverride, constval##, constval&&, constval~&&
                                                            t = typeoverride
                                                        END IF

                                                    END IF 'not a string type

                                                    constlast = constlast + 1
                                                    IF constlast > constmax THEN
                                                        constmax = constmax * 2
                                                        REDIM _PRESERVE constname(constmax) AS STRING
                                                        REDIM _PRESERVE constcname(constmax) AS STRING
                                                        REDIM _PRESERVE constnamesymbol(constmax) AS STRING 'optional name symbol
                                                        REDIM _PRESERVE consttype(constmax) AS LONG 'variable type number
                                                        REDIM _PRESERVE constinteger(constmax) AS _INTEGER64
                                                        REDIM _PRESERVE constuinteger(constmax) AS _UNSIGNED _INTEGER64
                                                        REDIM _PRESERVE constfloat(constmax) AS _FLOAT
                                                        REDIM _PRESERVE conststring(constmax) AS STRING
                                                        REDIM _PRESERVE constsubfunc(constmax) AS LONG
                                                        REDIM _PRESERVE constdefined(constmax) AS LONG
                                                    END IF

                                                    i2 = constlast

                                                    constsubfunc(i2) = subfuncn
                                                    'IF subfunc = "" THEN constlastshared = i2

                                                    IF validname(n$) = 0 THEN a$ = "Invalid name": GOTO errmes
                                                    constname(i2) = UCASE$(n$)

                                                    hashname$ = n$
                                                    'check for name conflicts (any similar: reserved, sub, function, constant)

                                                    allow = 0
                                                    const_recheck:
                                                    hashchkflags = HASHFLAG_RESERVED + HASHFLAG_SUB + HASHFLAG_FUNCTION + HASHFLAG_CONSTANT
                                                    hashres = HashFind(hashname$, hashchkflags, hashresflags, hashresref)
                                                    DO WHILE hashres
                                                        IF hashresflags AND HASHFLAG_CONSTANT THEN
                                                            IF constsubfunc(hashresref) = subfuncn THEN
                                                                'If merely redefining a CONST with same value
                                                                'just issue a warning instead of an error
                                                                issueWarning = 0
                                                                IF t AND ISSTRING THEN
                                                                    IF conststring(hashresref) = e$ THEN issueWarning = -1: thisconstval$ = e$
                                                                ELSE
                                                                    IF t AND ISFLOAT THEN
                                                                        IF constfloat(hashresref) = constval## THEN issueWarning = -1: thisconstval$ = STR$(constval##)
                                                                    ELSE
                                                                        IF t AND ISUNSIGNED THEN
                                                                            IF constuinteger(hashresref) = constval~&& THEN issueWarning = -1: thisconstval$ = STR$(constval~&&)
                                                                        ELSE
                                                                            IF constinteger(hashresref) = constval&& THEN issueWarning = -1: thisconstval$ = STR$(constval&&)
                                                                        END IF
                                                                    END IF
                                                                END IF
                                                                IF issueWarning THEN
                                                                    IF NOT IgnoreWarnings THEN
                                                                        addWarning linenumber, inclevel, inclinenumber(inclevel), incname$(inclevel), "duplicate constant definition", n$ + " =" + thisconstval$
                                                                    END IF
                                                                    GOTO constAddDone
                                                                ELSE
                                                                    a$ = "Name already in use (" + hashname$ + ")": GOTO errmes
                                                                END IF
                                                            END IF
                                                        END IF
                                                        IF hashresflags AND HASHFLAG_RESERVED THEN
                                                            a$ = "Name already in use (" + hashname$ + ")": GOTO errmes
                                                        END IF
                                                        IF hashresflags AND (HASHFLAG_SUB + HASHFLAG_FUNCTION) THEN
                                                            IF ids(hashresref).internal_subfunc = 0 OR RTRIM$(ids(hashresref).musthave) <> "$" THEN a$ = "Name already in use (" + hashname$ + ")": GOTO errmes
                                                            IF t AND ISSTRING THEN a$ = "Name already in use (" + hashname$ + ")": GOTO errmes
                                                        END IF
                                                        IF hashres <> 1 THEN hashres = HashFindCont(hashresflags, hashresref) ELSE hashres = 0
                                                    LOOP

                                                    'add to hash table
                                                    HashAdd hashname$, HASHFLAG_CONSTANT, i2


                                                    constdefined(i2) = 1
                                                    constcname(i2) = n$
                                                    constnamesymbol(i2) = typevalue2symbol$(t)
                                                    IF Error_Happened THEN GOTO errmes
                                                    consttype(i2) = t
                                                    IF t AND ISSTRING THEN
                                                        conststring(i2) = e$
                                                    ELSE
                                                        IF t AND ISFLOAT THEN
                                                            constfloat(i2) = constval##
                                                        ELSE
                                                            IF t AND ISUNSIGNED THEN
                                                                constuinteger(i2) = constval~&&
                                                            ELSE
                                                                constinteger(i2) = constval&&
                                                            END IF
                                                        END IF
                                                    END IF

                                                    constAddDone:

                                                    IF pending THEN
                                                        'l$ = l$ + sp2 + ","
                                                        GOTO constdefpendingpp
                                                    END IF

                                                    'layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
                                                    GOTO finishedlinepp
                                                END IF


                                                'DEFINE
                                                d = 0
                                                IF firstelement$ = "DEFINT" THEN d = 1
                                                IF firstelement$ = "DEFLNG" THEN d = 1
                                                IF firstelement$ = "DEFSNG" THEN d = 1
                                                IF firstelement$ = "DEFDBL" THEN d = 1
                                                IF firstelement$ = "DEFSTR" THEN d = 1
                                                IF firstelement$ = "_DEFINE" OR (firstelement$ = "DEFINE" AND qbnexprefix_set = 1) THEN d = 1
                                                IF d THEN
                                                    predefining = 1: GOTO predefine
                                                    predefined: predefining = 0
                                                    GOTO finishedlinepp
                                                END IF

                                                'declare library
                                                IF firstelement$ = "DECLARE" THEN
                                                    IF secondelement$ = "LIBRARY" OR secondelement$ = "DYNAMIC" OR secondelement$ = "CUSTOMTYPE" OR secondelement$ = "STATIC" THEN
                                                        declaringlibrary = 1
                                                        indirectlibrary = 0
                                                        IF secondelement$ = "CUSTOMTYPE" OR secondelement$ = "DYNAMIC" THEN indirectlibrary = 1
                                                        GOTO finishedlinepp
                                                    END IF
                                                END IF

                                                'SUB/FUNCTION
                                                dynamiclibrary = 0
                                                declaresubfunc:
                                                firstelement$ = getelement$(a$, 1)
                                                sf = 0
                                                IF firstelement$ = "FUNCTION" THEN sf = 1
                                                IF firstelement$ = "SUB" THEN sf = 2
                                                IF sf THEN

                                                    subfuncn = subfuncn + 1
                                                    closedsubfunc = 0

                                                    IF n = 1 THEN a$ = "Expected name after SUB/FUNCTION": GOTO errmes

                                                    'a last parameter ... (variadic DECLARE LIBRARY function) is one element "..."
                                                    IF declaringlibrary THEN
                                                        i2 = INSTR(a$, sp + "." + sp + "." + sp + "." + sp + ")")
                                                        IF i2 > 0 AND i2 + 8 >= LEN(a$) THEN
                                                            a$ = LEFT$(a$, i2) + "..." + MID$(a$, i2 + 6)
                                                            ca$ = LEFT$(ca$, i2) + "..." + MID$(ca$, i2 + 6)
                                                            n = numelements(a$)
                                                        END IF
                                                    END IF

                                                    'convert periods to _046_
                                                    i2 = INSTR(a$, sp + "." + sp)
                                                    IF i2 THEN
                                                        DO
                                                            a$ = LEFT$(a$, i2 - 1) + fix046$ + RIGHT$(a$, LEN(a$) - i2 - 2)
                                                            ca$ = LEFT$(ca$, i2 - 1) + fix046$ + RIGHT$(ca$, LEN(ca$) - i2 - 2)
                                                            i2 = INSTR(a$, sp + "." + sp)
                                                        LOOP UNTIL i2 = 0
                                                        n = numelements(a$)
                                                        firstelement$ = getelement(a$, 1): secondelement$ = getelement(a$, 2): thirdelement$ = getelement(a$, 3)
                                                    END IF

                                                    n$ = getelement$(ca$, 2)
                                                    symbol$ = removesymbol$(n$)
                                                    IF Error_Happened THEN GOTO errmes
                                                    IF sf = 2 AND symbol$ <> "" THEN a$ = "Type symbols after a SUB name are invalid": GOTO errmes

                                                    'remove STATIC (which is ignored)
                                                    e$ = getelement$(a$, n): IF e$ = "STATIC" THEN a$ = LEFT$(a$, LEN(a$) - 7): ca$ = LEFT$(ca$, LEN(ca$) - 7): n = n - 1

                                                    'check for ALIAS
                                                    aliasname$ = n$ 'use given name by default
                                                    IF n > 2 THEN
                                                        e$ = getelement$(a$, 3)
                                                        IF e$ = "ALIAS" THEN
                                                            IF declaringlibrary = 0 THEN a$ = "ALIAS can only be used with DECLARE LIBRARY": GOTO errmes
                                                            IF n = 3 THEN a$ = "Expected ALIAS name-in-library": GOTO errmes
                                                            e$ = getelement$(ca$, 4)
                                                            'strip string content (optional)
                                                            IF LEFT$(e$, 1) = CHR$(34) THEN
                                                                e$ = RIGHT$(e$, LEN(e$) - 1)
                                                                x = INSTR(e$, CHR$(34)): IF x = 0 THEN a$ = "Expected " + CHR$(34): GOTO errmes
                                                                e$ = LEFT$(e$, x - 1)
                                                            END IF
                                                            'strip fix046$ (created by unquoted periods)
                                                            DO WHILE INSTR(e$, fix046$)
                                                                x = INSTR(e$, fix046$): e$ = LEFT$(e$, x - 1) + "." + RIGHT$(e$, LEN(e$) - x + 1 - LEN(fix046$))
                                                            LOOP
                                                            'validate alias name
                                                            IF LEN(e$) = 0 THEN a$ = "Expected ALIAS name-in-library": GOTO errmes
                                                            FOR x = 1 TO LEN(e$)
                                                                a = ASC(e$, x)
                                                                IF alphanumeric(a) = 0 AND a <> ASC_FULLSTOP AND a <> ASC_COLON THEN a$ = "Expected ALIAS name-in-library": GOTO errmes
                                                            NEXT
                                                            aliasname$ = e$
                                                            'remove ALIAS section from line
                                                            IF n <= 4 THEN a$ = getelements(a$, 1, 2)
                                                            IF n >= 5 THEN a$ = getelements(a$, 1, 2) + sp + getelements(a$, 5, n)
                                                            IF n <= 4 THEN ca$ = getelements(ca$, 1, 2)
                                                            IF n >= 5 THEN ca$ = getelements(ca$, 1, 2) + sp + getelements(ca$, 5, n)
                                                            n = n - 2
                                                        END IF
                                                    END IF

                                                    IF declaringlibrary THEN
                                                        IF indirectlibrary THEN
                                                            aliasname$ = n$ 'override the alias name
                                                        END IF
                                                    END IF

                                                    params = 0
                                                    sfvarargs = 0
                                                    params$ = ""
                                                    paramsize$ = ""
                                                    nele$ = ""
                                                    nelereq$ = ""
                                                    IF n > 2 THEN
                                                        e$ = getelement$(a$, 3)
                                                        IF e$ <> "(" THEN a$ = "Expected (": GOTO errmes
                                                        e$ = getelement$(a$, n)
                                                        IF e$ <> ")" THEN a$ = "Expected )": GOTO errmes
                                                        IF n < 4 THEN a$ = "Expected ( ... )": GOTO errmes
                                                        IF n = 4 THEN GOTO nosfparams
                                                        B = 0
                                                        a2$ = ""
                                                        FOR i = 4 TO n - 1
                                                            e$ = getelement$(a$, i)
                                                            IF e$ = "(" THEN B = B + 1
                                                            IF e$ = ")" THEN B = B - 1
                                                            IF e$ = "," AND B = 0 THEN
                                                                IF i = n - 1 THEN a$ = "Expected , ... )": GOTO errmes
                                                                getlastparam:
                                                                IF a2$ = "" THEN a$ = "Expected ... ,": GOTO errmes
                                                                a2$ = LEFT$(a2$, LEN(a2$) - 1)
                                                                'DECLARE LIBRARY FUNCTION f (fmt AS STRING, ...): a C function with a
                                                                'variable number of arguments; the call passes more values after the named ones
                                                                IF a2$ = "..." THEN
                                                                    IF declaringlibrary = 0 THEN a$ = "... can only be used with DECLARE LIBRARY": GOTO errmes
                                                                    IF i <> n - 1 THEN a$ = "... must be the last parameter": GOTO errmes
                                                                    IF sf <> 1 THEN a$ = "... needs a FUNCTION (call it and ignore the result)": GOTO errmes
                                                                    sfvarargs = 1: a2$ = ""
                                                                    GOTO nosfparams
                                                                END IF
                                                                'possible format: [BYVAL]a[%][(1)][AS][type]
                                                                n2 = numelements(a2$)
                                                                array = 0
                                                                t2$ = ""

                                                                i2 = 1
                                                                e$ = getelement$(a2$, i2): i2 = i2 + 1

                                                                byvalue = 0
                                                                IF e$ = "BYVAL" THEN
                                                                    IF declaringlibrary = 0 THEN a$ = "BYVAL can currently only be used with DECLARE LIBRARY": GOTO errmes
                                                                    e$ = getelement$(a2$, i2): i2 = i2 + 1: byvalue = 1
                                                                END IF

                                                                n2$ = e$
                                                                symbol2$ = removesymbol$(n2$)
                                                                IF validname(n2$) = 0 THEN a$ = "Invalid name": GOTO errmes

                                                                IF Error_Happened THEN GOTO errmes
                                                                m = 0
                                                                FOR i2 = i2 TO n2
                                                                    e$ = getelement$(a2$, i2)
                                                                    IF e$ = "(" THEN
                                                                        IF m <> 0 THEN a$ = "Syntax error - too many opening brackets": GOTO errmes
                                                                        m = 1
                                                                        array = 1
                                                                        GOTO gotaa
                                                                    END IF
                                                                    IF e$ = ")" THEN
                                                                        IF m <> 1 THEN a$ = "Syntax error - closing bracket without opening bracket": GOTO errmes
                                                                        m = 2
                                                                        GOTO gotaa
                                                                    END IF
                                                                    IF e$ = "AS" THEN
                                                                        IF m <> 0 AND m <> 2 THEN a$ = "Syntax error - check your brackets": GOTO errmes
                                                                        m = 3
                                                                        GOTO gotaa
                                                                    END IF
                                                                    IF m = 1 THEN GOTO gotaa 'ignore contents of bracket
                                                                    IF m <> 3 THEN a$ = "Syntax error - check your brackets": GOTO errmes
                                                                    IF t2$ = "" THEN t2$ = e$ ELSE t2$ = t2$ + " " + e$
                                                                    gotaa:
                                                                NEXT i2

                                                                params = params + 1: IF params > 100 THEN a$ = "SUB/FUNCTION exceeds 100 parameter limit": GOTO errmes

                                                                argnelereq = 0

                                                                IF symbol2$ <> "" AND t2$ <> "" THEN a$ = "Syntax error - check parameter types": GOTO errmes
                                                                IF t2$ = "" AND e$ = "AS" THEN a$ = "Expected AS type": GOTO errmes
                                                                IF t2$ = "" THEN t2$ = symbol2$
                                                                IF t2$ = "" THEN
                                                                    IF LEFT$(n2$, 1) = "_" THEN v = 27 ELSE v = ASC(UCASE$(n2$)) - 64
                                                                    t2$ = defineaz(v)
                                                                END IF

                                                                paramsize = 0
                                                                IF array = 1 THEN
                                                                    t = typname2typ(t2$)
                                                                    IF Error_Happened THEN GOTO errmes
                                                                    IF t = 0 THEN a$ = "Illegal SUB/FUNCTION parameter": GOTO errmes
                                                                    IF (t AND ISFIXEDLENGTH) THEN paramsize = typname2typsize
                                                                    t = t + ISARRAY
                                                                    'check for recompilation override
                                                                    FOR i10 = 0 TO sflistn
                                                                        IF sfidlist(i10) = idn + 1 THEN
                                                                            IF sfarglist(i10) = params THEN
                                                                                argnelereq = sfelelist(i10)
                                                                            END IF
                                                                        END IF
                                                                    NEXT
                                                                ELSE
                                                                    t = typname2typ(t2$)
                                                                    IF Error_Happened THEN GOTO errmes
                                                                    IF t = 0 THEN a$ = "Illegal SUB/FUNCTION parameter": GOTO errmes
                                                                    IF (t AND ISFIXEDLENGTH) THEN paramsize = typname2typsize

                                                                    IF byvalue THEN
                                                                        IF t AND ISPOINTER THEN t = t - ISPOINTER
                                                                    END IF

                                                                END IF
                                                                nelereq$ = nelereq$ + CHR$(argnelereq)

                                                                'consider changing 0 in following line too!
                                                                nele$ = nele$ + CHR$(0)

                                                                paramsize$ = paramsize$ + MKL$(paramsize)
                                                                params$ = params$ + MKL$(t)
                                                                a2$ = ""
                                                            ELSE
                                                                a2$ = a2$ + e$ + sp
                                                                IF i = n - 1 THEN GOTO getlastparam
                                                            END IF
                                                        NEXT i
                                                    END IF 'n>2
                                                    nosfparams:

                                                    IF sf = 1 THEN
                                                        'function
                                                        clearid
                                                        id.n = n$
                                                        id.subfunc = 1

                                                        id.callname = "FUNC_" + UCASE$(n$)
                                                        IF declaringlibrary THEN
                                                            id.ccall = 1
                                                            IF indirectlibrary = 0 THEN id.callname = aliasname$
                                                        END IF
                                                        id.args = params
                                                        id.arg = params$
                                                        id.argsize = paramsize$
                                                        id.nele = nele$
                                                        id.nelereq = nelereq$
                                                        IF symbol$ <> "" THEN
                                                            id.ret = typname2typ(symbol$)
                                                            IF Error_Happened THEN GOTO errmes
                                                        ELSE
                                                            IF LEFT$(n$, 1) = "_" THEN v = 27 ELSE v = ASC(UCASE$(n$)) - 64
                                                            symbol$ = defineaz(v)
                                                            id.ret = typname2typ(symbol$)
                                                            IF Error_Happened THEN GOTO errmes
                                                        END IF
                                                        IF id.ret = 0 THEN a$ = "Invalid FUNCTION return type": GOTO errmes
                                                        IF sfvarargs THEN IrVarArgs = IrVarArgs + CHR$(1) + LTRIM$(RTRIM$(removecast$(RTRIM$(id.callname)))) + CHR$(1)

                                                        s$ = LEFT$(symbol$, 1)
                                                        IF s$ <> "~" AND s$ <> "`" AND s$ <> "%" AND s$ <> "&" AND s$ <> "!" AND s$ <> "#" AND s$ <> "$" THEN
                                                            symbol$ = type2symbol$(symbol$)
                                                            IF Error_Happened THEN GOTO errmes
                                                        END IF
                                                        id.mayhave = symbol$
                                                        IF id.ret AND ISPOINTER THEN
                                                            IF (id.ret AND ISSTRING) = 0 THEN id.ret = id.ret - ISPOINTER
                                                        END IF
                                                        regid
                                                        IF Error_Happened THEN GOTO errmes
                                                    ELSE
                                                        'sub
                                                        clearid
                                                        id.n = n$
                                                        id.subfunc = 2
                                                        id.callname = "SUB_" + UCASE$(n$)
                                                        IF declaringlibrary THEN
                                                            id.ccall = 1
                                                            IF indirectlibrary = 0 THEN id.callname = aliasname$
                                                        END IF
                                                        id.args = params
                                                        id.arg = params$
                                                        id.argsize = paramsize$
                                                        id.nele = nele$
                                                        id.nelereq = nelereq$

                                                        'SUB _GL (no params): the runner calls it every frame (QIR "meta glsub"); enables the _gl*/_GL_* table
                                                        IF UCASE$(n$) = "_GL" AND params = 0 AND UseGL = 0 THEN reginternalsubfunc = 1: UseGL = 1: id.n = "_GL": DEPENDENCY(DEPENDENCY_GL) = 1
                                                        regid
                                                        reginternalsubfunc = 0

                                                        IF Error_Happened THEN GOTO errmes
                                                    END IF


                                                END IF

                                                '========================================
                                                finishedlinepp:
                                                firstLine = 0
                                            END IF
                                            a$ = ""
                                            ca$ = ""
                                            ppfirst = wholelinei + 1
                                        END IF
                                        IF wholelinei <= wholelinen THEN wholelinei = wholelinei + 1: GOTO ppblda
                                        '----------------------------------------
                                    END IF 'wholelinei<=wholelinen
                                END IF 'wholelinen
                                'Include Manager #1


                                'a $INCLUDE in a $IF branch that is not compiled includes nothing
                                IF ExecLevel(ExecCounter) THEN addmetainclude$ = ""
                                IF LEN(addmetainclude$) THEN
                                    a$ = addmetainclude$: addmetainclude$ = "" 'read/clear message

                                    IF inclevel = 0 THEN
                                        includingFromRoot = 0
                                        forceIncludingFile = 0
                                        forceInclude_prepass:
                                        IF forceIncludeFromRoot$ <> "" THEN
                                            a$ = forceIncludeFromRoot$
                                            forceIncludeFromRoot$ = ""
                                            forceIncludingFile = 1
                                            includingFromRoot = 1
                                        END IF
                                    END IF

                                    StdLib_SplitIncludeRange a$, incRangeFrom, incRangeTo
                                    IF inclevel = 100 THEN a$ = "Too many indwelling INCLUDE files": GOTO errmes
                                    '1. Find the file (ResolveIncludeFile$): a user's file next to the including
                                    'file, the main source file or in the folder qb was started in; the files the
                                    'compiler includes from the first and last line in the QBNex folder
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
                                        qberrorhappened = -3
                                        'We're using the faster LINE INPUT, which requires a BINARY open.
                                        OPEN f$ FOR BINARY AS #fh
                                        qberrorhappened3:
                                        IF qberrorhappened <> -3 THEN qberrorhappened = 0: a$ = "File " + f$ + " cannot be read": GOTO errmes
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
                                        wholeline$ = ClassSyntax_DequeueLine$
                                        wholeline$ = TopLevelRuntime_ProcessLine$(wholeline$)
                                        linenumber = linenumber - 1 'lower official linenumber to counter later increment


                                        GOTO prepassline
                                    END IF
                                    IF EOF(fh) = 0 AND (incRangeEnd(inclevel) = 0 OR inclinenumber(inclevel) < incRangeEnd(inclevel)) THEN
                                        LINE INPUT #fh, x$
                                        IF LEN(defFnBodyText$) THEN x$ = DefFn_IncludeLine$(x$) 'its DEF FN became a FUNCTION (deffn.bas)
                                        x$ = StdLib_HideLocals$(incname(inclevel), inclinenumber(inclevel) + 1, x$) 'a library module's own variables (imports.bas)

                                        wholeline$ = ClassSyntax_ProcessLine$(x$)
                                        'counted first: TopLevelRuntime_ProcessLine$ records this line's number
                                        inclinenumber(inclevel) = inclinenumber(inclevel) + 1
                                        wholeline$ = TopLevelRuntime_ProcessLine$(wholeline$)
                                        'create extended error string 'incerror$'
                                        errorLineInInclude = inclinenumber(inclevel)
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


                                    GOTO prepassline
                                END IF
                                IF LEN(classSyntaxDeferredQueue$) THEN
                                    wholeline$ = ClassSyntax_DequeueDeferredLine$
                                    linenumber = linenumber - 1


                                    GOTO prepassline
                                END IF
                                '3. Close & return control
                                CLOSE #fh
                                inclevel = inclevel - 1
                                IF forceIncludingFile = 1 AND inclevel = 0 THEN
                                    forceIncludingFile = 0
                                    GOTO forceIncludeCompleted_prepass
                                END IF
                            LOOP
                            '(end manager)

                        LOOP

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
                                linenumber = linenumber + 1
                                reallinenumber = reallinenumber + 1
                            END IF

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

    'convert non-UDT dimensioned periods to _046_
    IF INSTR(ca$, sp + "." + sp) THEN
        a3$ = getelement(ca$, 1)
        except = 0
        aa$ = a3$ + sp 'rebuilt a$ (always has a trailing spacer)
        lastfuse = -1
        FOR x = 2 TO n
            a2$ = getelement(ca$, x)
            IF except = 1 THEN except = 2: GOTO udtperiod 'skip element name
            IF a2$ = "." AND x <> n THEN
                IF except = 2 THEN except = 1: GOTO udtperiod 'sub-element of UDT

                IF a3$ = ")" THEN
                    'assume it was something like typevar(???).x and treat as a UDT
                    except = 1
                    GOTO udtperiod
                END IF

                'find an ID of that type
                try = findid(UCASE$(a3$))
                IF Error_Happened THEN GOTO errmes
                DO WHILE try
                    IF ((id.t AND ISUDT) <> 0) OR ((id.arraytype AND ISUDT) <> 0) THEN
                        except = 1
                        GOTO udtperiod
                    END IF
                    IF try = 2 THEN findanotherid = 1: try = findid(UCASE$(a3$)) ELSE try = 0
                    IF Error_Happened THEN GOTO errmes
                LOOP
                'not a udt; fuse lhs & rhs with _046_
                IF isalpha(ASC(a3$)) = 0 AND lastfuse <> x - 2 THEN a$ = "Invalid '.'": GOTO errmes
                aa$ = LEFT$(aa$, LEN(aa$) - 1) + fix046$
                lastfuse = x
                GOTO periodfused
            END IF '"."
            except = 0
            udtperiod:
            aa$ = aa$ + a2$ + sp
            periodfused:
            a3$ = a2$
        NEXT
        a$ = LEFT$(aa$, LEN(aa$) - 1)
        ca$ = a$
        a$ = eleucase$(ca$)
        n = numelements(a$)
    END IF


    firstelement$ = getelement(a$, 1)
    secondelement$ = getelement(a$, 2)
    thirdelement$ = getelement(a$, 3)

    'non-executable section

    IF n = 1 THEN
        IF firstelement$ = "'" THEN layoutdone = 1: GOTO finishednonexec 'nop
    END IF

    IF n <= 2 THEN
        IF firstelement$ = "DATA" THEN
            l$ = SCase$("Data")
            IF n = 2 THEN

                e$ = SPACE$((LEN(secondelement$) - 1) \ 2)
                FOR x = 1 TO LEN(e$)
                    v1 = ASC(secondelement$, x * 2)
                    v2 = ASC(secondelement$, x * 2 + 1)
                    IF v1 < 65 THEN v1 = v1 - 48 ELSE v1 = v1 - 55
                    IF v2 < 65 THEN v2 = v2 - 48 ELSE v2 = v2 - 55
                    ASC(e$, x) = v1 + v2 * 16
                NEXT
                IrData e$
                l$ = l$ + sp + e$
            END IF 'n=2

            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$

            GOTO finishednonexec
        END IF
    END IF


    'declare library
    IF declaringlibrary THEN

        IF firstelement$ = "END" THEN
            IF n <> 2 OR secondelement$ <> "DECLARE" THEN a$ = "Expected END DECLARE": GOTO errmes
            declaringlibrary = 0
            l$ = SCase$("End" + sp + "Declare")
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishednonexec
        END IF 'end declare

        declaringlibrary = 2

        IF firstelement$ = "SUB" OR firstelement$ = "FUNCTION" THEN
            GOTO declaresubfunc2
        END IF

        a$ = "Expected SUB/FUNCTION definition or END DECLARE": GOTO errmes
    END IF 'declaringlibrary

    'check TYPE declarations (created on prepass)
    IF definingtype THEN

        IF firstelement$ = "END" THEN
            IF n <> 2 OR secondelement$ <> "TYPE" THEN a$ = "Expected END TYPE": GOTO errmes
            definingtype = 0
            l$ = SCase$("End" + sp + "Type")
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishednonexec
        END IF

        'IF n < 3 THEN definingtypeerror = linenumber: a$ = "Expected element-name AS type or AS type element-list": GOTO errmes
        IF n < 3 THEN a$ = "Expected element-name AS type or AS type element-list": GOTO errmes
        definingtype = 2
        IF firstelement$ = "AS" THEN
            l$ = SCase$("As")
            t$ = ""
            wordsInTypeName = 0
            DO
                nextElement$ = getelement$(a$, 2 + wordsInTypeName)
                IF nextElement$ = "," THEN
                    'element-list
                    wordsInTypeName = wordsInTypeName - 2
                    EXIT DO
                END IF

                wordsInTypeName = wordsInTypeName + 1
                IF wordsInTypeName = n - 2 THEN
                    'single element in line
                    wordsInTypeName = wordsInTypeName - 1
                    EXIT DO
                END IF
            LOOP

            t$ = getelements$(a$, 2, 2 + wordsInTypeName)
            typ = typname2typ(t$)
            IF Error_Happened THEN GOTO errmes
            IF typ = 0 THEN a$ = "Undefined type": GOTO errmes
            IF typ AND ISUDT THEN
                IF UCASE$(RTRIM$(t$)) = "MEM" AND RTRIM$(udtxcname(typ AND 511)) = "_MEM" AND qbnexprefix_set = 1 THEN
                    t$ = MID$(RTRIM$(udtxcname(typ AND 511)), 2)
                ELSE
                    t$ = RTRIM$(udtxcname(typ AND 511))
                END IF
                l$ = l$ + sp + t$
            ELSE
                l$ = l$ + sp + SCase2$(t$)
            END IF

            'Now add each variable:
            FOR i = 3 + wordsInTypeName TO n
                thisElement$ = getelement$(ca$, i)
                IF thisElement$ = "," THEN
                    l$ = l$ + thisElement$
                ELSE
                    l$ = l$ + sp + thisElement$
                END IF
            NEXT
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        ELSE
            l$ = getelement(ca$, 1) + sp + SCase$("As")
            t$ = getelements$(a$, 3, n)
            typ = typname2typ(t$)
            IF Error_Happened THEN GOTO errmes
            IF typ = 0 THEN a$ = "Undefined type": GOTO errmes
            IF typ AND ISUDT THEN
                IF UCASE$(RTRIM$(t$)) = "MEM" AND RTRIM$(udtxcname(typ AND 511)) = "_MEM" AND qbnexprefix_set = 1 THEN
                    t$ = MID$(RTRIM$(udtxcname(typ AND 511)), 2)
                ELSE
                    t$ = RTRIM$(udtxcname(typ AND 511))
                END IF
                l$ = l$ + sp + t$
            ELSE
                l$ = l$ + sp + SCase2$(t$)
            END IF
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        END IF
        GOTO finishednonexec

    END IF 'defining type

    IF firstelement$ = "TYPE" THEN
        IF n <> 2 THEN a$ = "Expected TYPE type-name": GOTO errmes
        l$ = SCase$("Type") + sp + getelement(ca$, 2)
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        definingtype = 1
        definingtypeerror = linenumber
        GOTO finishednonexec
    END IF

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
        IF IrSharedLibFound%(libpath$, x$, libver$) THEN libname$ = libpath$ + x$

END IF 'Dynamic

'library found?
IF dynamiclibrary <> 0 AND LEN(libname$) = 0 THEN a$ = "DYNAMIC LIBRARY " + LibraryNotFoundText$(autoformat_x$, LibraryFolderShown$(libpath$, libsearched$), x$): GOTO errmes
'QIR has no linker: DECLARE LIBRARY "name" without a static library or header uses the
'shared library of that name at run time, as DECLARE DYNAMIC LIBRARY does
IF LEN(libname$) = 0 AND LEN(headername$) = 0 THEN
    IF IrSharedLibFound%(libpath$, x$, libver$) = 0 THEN a$ = "LIBRARY " + LibraryNotFoundText$(autoformat_x$, LibraryFolderShown$(libpath$, libsearched$), x$): GOTO errmes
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

'begin SUB/FUNCTION
IF n >= 1 THEN
    dynamiclibrary = 0
    declaresubfunc2:
    sf = 0
    IF firstelement$ = "FUNCTION" THEN sf = 1
    IF firstelement$ = "SUB" THEN sf = 2
    IF sf THEN

        IF declaringlibrary = 0 THEN
            IF LEN(subfunc) THEN a$ = "Expected END SUB/FUNCTION before " + firstelement$: GOTO errmes
        END IF

        IF n = 1 THEN a$ = "Expected name after SUB/FUNCTION": GOTO errmes
        e$ = getelement$(ca$, 2)
        symbol$ = removesymbol$(e$) '$,%,etc.
        IF Error_Happened THEN GOTO errmes
        IF sf = 2 AND symbol$ <> "" THEN a$ = "Type symbols after a SUB name are invalid": GOTO errmes
        try = findid(e$)
        IF Error_Happened THEN GOTO errmes
        DO WHILE try
            IF id.subfunc = sf THEN GOTO createsf
            IF try = 2 THEN findanotherid = 1: try = findid(e$) ELSE try = 0
            IF Error_Happened THEN GOTO errmes
        LOOP
        a$ = "Unregistered SUB/FUNCTION encountered": GOTO errmes
        createsf:
        IF UCASE$(e$) = "_GL" THEN e$ = "_GL"
        IF firstelement$ = "SUB" THEN
            l$ = SCase$("Sub") + sp + e$ + symbol$
        ELSE
            l$ = SCase$("Function") + sp + e$ + symbol$
        END IF
        id2 = id
        targetid = currentid

        'check for ALIAS
        aliasname$ = RTRIM$(id.cn)
        IF n > 2 THEN
            ee$ = getelement$(a$, 3)
            IF ee$ = "ALIAS" THEN
                IF declaringlibrary = 0 THEN a$ = "ALIAS can only be used with DECLARE LIBRARY": GOTO errmes
                IF n = 3 THEN a$ = "Expected ALIAS name-in-library": GOTO errmes
                ee$ = getelement$(ca$, 4)

                'strip string content (optional)
                IF LEFT$(ee$, 1) = CHR$(34) THEN
                    ee$ = RIGHT$(ee$, LEN(ee$) - 1)
                    x = INSTR(ee$, CHR$(34)): IF x = 0 THEN a$ = "Expected " + CHR$(34): GOTO errmes
                    ee$ = LEFT$(ee$, x - 1)
                    l$ = l$ + sp + SCase$("Alias") + sp + CHR_QUOTE + ee$ + CHR_QUOTE
                ELSE
                    l$ = l$ + sp + SCase$("Alias") + sp + ee$
                END IF

                'strip fix046$ (created by unquoted periods)
                DO WHILE INSTR(ee$, fix046$)
                    x = INSTR(ee$, fix046$): ee$ = LEFT$(ee$, x - 1) + "." + RIGHT$(ee$, LEN(ee$) - x + 1 - LEN(fix046$))
                LOOP
                aliasname$ = ee$
                'remove ALIAS section from line
                IF n <= 4 THEN a$ = getelements(a$, 1, 2)
                IF n >= 5 THEN a$ = getelements(a$, 1, 2) + sp + getelements(a$, 5, n)
                IF n <= 4 THEN ca$ = getelements(ca$, 1, 2)
                IF n >= 5 THEN ca$ = getelements(ca$, 1, 2) + sp + getelements(ca$, 5, n)
                n = n - 2
            END IF
        END IF

        IF declaringlibrary THEN GOTO declibjmp1


        IF closedmain = 0 THEN closemain

        'check for open controls (copy #2)
        IF controllevel <> 0 THEN
        a$ = "Unidentified open control block"
        SELECT CASE controltype(controllevel)
        CASE 1: a$ = "IF without END IF"
        CASE 2: a$ = "FOR without NEXT"
        CASE 3, 4: a$ = "DO without LOOP"
        CASE 5: a$ = "WHILE without WEND"
        CASE 10 TO 19: a$ = "SELECT CASE without END SELECT"
        END SELECT
        linenumber = controlref(controllevel)
        GOTO errmes
    END IF

    IF ideindentsubs THEN
        IF controllevel >= 1000 THEN a$ = "Too many nested blocks (the limit is 1000)": GOTO errmes
        controllevel = controllevel + 1
        controltype(controllevel) = 32
        controlref(controllevel) = linenumber
    END IF

    subfunc = RTRIM$(id.callname) 'SUB_..."
    IrBeginFn LTRIM$(RTRIM$(removecast$(RTRIM$(id.callname)))), ""
    IF id.subfunc = 1 THEN subfuncoriginalname$ = "FUNCTION " ELSE subfuncoriginalname$ = "SUB "
    subfuncoriginalname$ = subfuncoriginalname$ + RTRIM$(id.cn)
    subfuncn = subfuncn + 1
    closedsubfunc = 0
    subfuncid = targetid



    declibjmp1:

    IF declaringlibrary THEN
        'QIR call name -> library symbol (the ALIAS, or the declared name) and library
        IrLibOf = IrLibOf + CHR$(1) + LTRIM$(RTRIM$(removecast$(RTRIM$(id2.callname)))) + CHR$(2) + aliasname$ + CHR$(2) + IrLibSpec + CHR$(1)
    END IF


    IF sf = 1 THEN
        rettyp = id.ret

        IF declaringlibrary THEN GOTO declibjmp2

        'create variable to return result
        'if type wasn't specified, define it
        IF symbol$ = "" THEN
            a = ASC(UCASE$(e$)): IF a = 95 THEN a = 91
            a = a - 64 'so A=1, Z=27 and _=28
            symbol$ = defineextaz(a)
        END IF
        reginternalvariable = 1
        ignore = dim2(e$, symbol$, 0, "")
        IF Error_Happened THEN GOTO errmes
        reginternalvariable = 0
        IrFnRet(IrFnCur) = IrTy$(rettyp): IrFnRetVar(IrFnCur) = IrVar$(currentid)
    ELSE

        IF declaringlibrary THEN GOTO declibjmp2
    END IF
    declibjmp2:

    addstatic2layout = 0
    staticsf = 0
    e$ = getelement$(a$, n)
    IF e$ = "STATIC" THEN
        IF declaringlibrary THEN a$ = "STATIC cannot be used in a library declaration": GOTO errmes
        addstatic2layout = 1
        staticsf = 2
        a$ = LEFT$(a$, LEN(a$) - 7): n = n - 1 'remove STATIC
    END IF

    'check items to pass
    params = 0
    AllowLocalName = 1
    IF n > 2 THEN
        e$ = getelement$(a$, 3)
        IF e$ <> "(" THEN a$ = "Expected (": GOTO errmes
        e$ = getelement$(a$, n)
        IF e$ <> ")" THEN a$ = "Expected )": GOTO errmes
        l$ = l$ + sp + "("
        IF n = 4 THEN GOTO nosfparams2
        IF n < 4 THEN a$ = "Expected ( ... )": GOTO errmes
        B = 0
        a2$ = ""
        FOR i = 4 TO n - 1
            e$ = getelement$(ca$, i)
            IF e$ = "(" THEN B = B + 1
            IF e$ = ")" THEN B = B - 1
            IF e$ = "," AND B = 0 THEN
                IF i = n - 1 THEN a$ = "Expected , ... )": GOTO errmes
                getlastparam2:
                IF a2$ = "" THEN a$ = "Expected ... ,": GOTO errmes
                a2$ = LEFT$(a2$, LEN(a2$) - 1)
                'the ... of a variadic DECLARE LIBRARY FUNCTION (checked by the prepass)
                IF declaringlibrary <> 0 AND a2$ = "..." THEN
                    IF RIGHT$(l$, 1) = "(" THEN l$ = l$ + sp2 + "..." ELSE l$ = l$ + sp + "..."
                    GOTO declibjmp3
                END IF
                'possible format: [BYVAL]a[%][(1)][AS][type]
                params = params + 1
                glinkid = targetid
                glinkarg = params


                IF params > 1 THEN


                END IF
                n2 = numelements(a2$)
                array = 0
                t2$ = ""
                e$ = getelement$(a2$, 1)

                byvalue = 0
                IF UCASE$(e$) = "BYVAL" THEN
                    IF declaringlibrary = 0 THEN a$ = "BYVAL can only be used with DECLARE LIBRARY": GOTO errmes
                    byvalue = 1: a2$ = RIGHT$(a2$, LEN(a2$) - 6)
                    IF RIGHT$(l$, 1) = "(" THEN l$ = l$ + sp2 + SCase$("ByVal") ELSE l$ = l$ + sp + SCase$("Byval")
                    n2 = numelements(a2$): e$ = getelement$(a2$, 1)
                END IF

                IF RIGHT$(l$, 1) = "(" THEN l$ = l$ + sp2 + e$ ELSE l$ = l$ + sp + e$

                n2$ = e$
                dimmethod = 0


                symbol2$ = removesymbol$(n2$)
                IF validname(n2$) = 0 THEN a$ = "Invalid name": GOTO errmes

                IF Error_Happened THEN GOTO errmes
                IF symbol2$ <> "" THEN dimmethod = 1
                m = 0
                FOR i2 = 2 TO n2
                    e$ = getelement$(a2$, i2)
                    IF e$ = "(" THEN
                        IF m <> 0 THEN a$ = "Syntax error - too many opening brackets": GOTO errmes
                        m = 1
                        array = 1
                        l$ = l$ + sp2 + "("
                        GOTO gotaa2
                    END IF
                    IF e$ = ")" THEN
                        IF m <> 1 THEN a$ = "Syntax error - closing bracket without opening bracket": GOTO errmes
                        m = 2
                        l$ = l$ + sp2 + ")"
                        GOTO gotaa2
                    END IF
                    IF UCASE$(e$) = "AS" THEN
                        IF m <> 0 AND m <> 2 THEN a$ = "Syntax error - check your brackets": GOTO errmes
                        m = 3
                        l$ = l$ + sp + SCase$("As")
                        GOTO gotaa2
                    END IF
                    IF m = 1 THEN l$ = l$ + sp + e$: GOTO gotaa2 'ignore contents of option bracket telling how many dimensions (add to layout as is)
                    IF m <> 3 THEN a$ = "Syntax error - check your brackets": GOTO errmes
                    IF t2$ = "" THEN t2$ = e$ ELSE t2$ = t2$ + " " + e$
                    gotaa2:
                NEXT i2
                IF m = 1 THEN a$ = "Syntax error - check your brackets": GOTO errmes
                IF symbol2$ <> "" AND t2$ <> "" THEN a$ = "Syntax error - check parameter types": GOTO errmes


                IF LEN(t2$) THEN 'add type-name after AS
                t2$ = UCASE$(t2$)
                t3$ = t2$
                typ = typname2typ(t3$)
                IF Error_Happened THEN GOTO errmes
                IF typ = 0 THEN a$ = "Undefined type": GOTO errmes
                IF typ AND ISUDT THEN
                    IF RTRIM$(udtxcname(typ AND 511)) = "_MEM" AND UCASE$(t3$) = "MEM" AND qbnexprefix_set = 1 THEN
                        t3$ = MID$(RTRIM$(udtxcname(typ AND 511)), 2)
                    ELSE
                        t3$ = RTRIM$(udtxcname(typ AND 511))
                    END IF
                    l$ = l$ + sp + t3$
                ELSE
                    FOR t3i = 1 TO LEN(t3$)
                        IF ASC(t3$, t3i) = 32 THEN ASC(t3$, t3i) = ASC(sp)
                    NEXT
                    t3$ = SCase2$(t3$)
                    l$ = l$ + sp + t3$
                END IF
            END IF

            IF t2$ = "" THEN t2$ = symbol2$
            IF t2$ = "" THEN
                IF LEFT$(n2$, 1) = "_" THEN v = 27 ELSE v = ASC(UCASE$(n2$)) - 64
                t2$ = defineaz(v)
                dimmethod = 1
            END IF


            IF array = 1 THEN
                IF declaringlibrary THEN a$ = "Arrays cannot be passed to a library": GOTO errmes
                dimsfarray = 1
                'note: id2.nele is currently 0
                nelereq = ASC(MID$(id2.nelereq, params, 1))
                IF nelereq THEN
                    nele = nelereq
                    MID$(id2.nele, params, 1) = CHR$(nele)

                    ids(targetid) = id2: idMarkGen = idMarkGen + 1

                    ignore = dim2(n2$, t2$, dimmethod, str2$(nele))
                    IF Error_Happened THEN GOTO errmes
                    IrParam currentid
                ELSE
                    nele = 1
                    MID$(id2.nele, params, 1) = CHR$(nele)

                    ids(targetid) = id2: idMarkGen = idMarkGen + 1

                    ignore = dim2(n2$, t2$, dimmethod, "?")
                    IF Error_Happened THEN GOTO errmes
                    IrParam currentid
                END IF

                dimsfarray = 0
                r$ = refer$(str2$(currentid), id.t, 1)
                IF Error_Happened THEN GOTO errmes
            ELSE

                IF declaringlibrary THEN
                    'is it a udt?
                    xx = UdtByName&(t2$)
                    IF xx THEN GOTO decudt
                    t$ = typkind$(0, t2$)
                    IF Error_Happened THEN GOTO errmes
                    IF t$ = "str" THEN
                        IF byvalue = 1 THEN a$ = "STRINGs cannot be passed using BYVAL": GOTO errmes
                        byvalue = 1 'use t$ as is
                    END IF
                    decudt:
                    GOTO declibjmp3
                END IF

                dimsfarray = 1
                ignore = dim2(n2$, t2$, dimmethod, "")
                IF Error_Happened THEN GOTO errmes
                IrParam currentid


                dimsfarray = 0
                t$ = ""
                typ = id.t 'the typ of the ID created by dim2

                t$ = typkind$(typ, "")
                IF Error_Happened THEN GOTO errmes
                IF t$ = "" THEN a$ = "Unsupported array element type": GOTO errmes
                'searchpoint
                'get the name of the variable
                r$ = refer$(str2$(currentid), id.t, 1)
                IF Error_Happened THEN GOTO errmes
                IF t$ = "str" THEN
                    u$ = str2$(uniquenumber)


                END IF
            END IF
            declibjmp3:
            IF i <> n - 1 THEN l$ = l$ + sp2 + ","

            a2$ = ""
        ELSE
            a2$ = a2$ + e$ + sp
            IF i = n - 1 THEN GOTO getlastparam2
        END IF
    NEXT i
    nosfparams2:
    l$ = l$ + sp2 + ")"
END IF 'n>2
AllowLocalName = 0

IF addstatic2layout THEN l$ = l$ + sp + SCase$("Static")
layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$


IF declaringlibrary THEN GOTO declibjmp4

dimstatic = staticsf

declibjmp4:

GOTO finishednonexec
END IF
END IF

'END SUB/FUNCTION
IF n = 2 THEN
    IF firstelement$ = "END" THEN
        sf = 0
        IF secondelement$ = "FUNCTION" THEN sf = 1
        IF secondelement$ = "SUB" THEN sf = 2
        IF sf THEN

            IF LEN(subfunc) = 0 THEN a$ = "END " + secondelement$ + " without " + secondelement$: GOTO errmes
            'END SUB must close a SUB and END FUNCTION a FUNCTION (as in QBasic)
            IF (sf = 2) <> (LEFT$(subfunc, 4) = "SUB_") THEN a$ = "END " + secondelement$ + " without " + secondelement$: GOTO errmes

            'check for open controls (copy #3)
            IF controllevel <> 0 AND controltype(controllevel) <> 32 THEN
            a$ = "Unidentified open control block"
            SELECT CASE controltype(controllevel)
            CASE 1: a$ = "IF without END IF"
            CASE 2: a$ = "FOR without NEXT"
            CASE 3, 4: a$ = "DO without LOOP"
            CASE 5: a$ = "WHILE without WEND"
            CASE 10 TO 19: a$ = "SELECT CASE without END SELECT"
            END SELECT
            linenumber = controlref(controllevel)
            GOTO errmes
        END IF

        IF controltype(controllevel) = 32 AND ideindentsubs THEN
            controltype(controllevel) = 0
            controllevel = controllevel - 1
        END IF

        IF LEFT$(subfunc, 4) = "SUB_" THEN secondelement$ = SCase$("Sub") ELSE secondelement$ = SCase$("Function")
        l$ = SCase$("End") + sp + secondelement$
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$

        IF vWatchOn = 1 THEN
            vWatchVariable "", 1
        END IF

        staticarraylist = "": staticarraylistn = 0 'remove previously listed arrays
        dimstatic = 0
        IrEndFn

        'release _MEM lock for this scope


        'ret???.txt
        subfunc = ""
        closedsubfunc = -1

        'unshare temp. shared variables
        'only the ids SHARED inside this procedure (every id at every END SUB was quadratic)
        FOR i = 1 TO LEN(tempSharedIds$) STEP 4
            tsi = CVL(MID$(tempSharedIds$, i, 4))
            IF ids(tsi).share AND 2 THEN ids(tsi).share = ids(tsi).share - 2: idMarkGen = idMarkGen + 1
        NEXT
        tempSharedIds$ = ""

        'nothing outside this procedure finds its variables (findid, regid): out of the hash
        'table, or each I of every SUB makes the search for the next one longer
        FOR i = 1 TO LEN(localHashItems$) STEP 4
            lhi = CVL(MID$(localHashItems$, i, 4))
            IF ids(HashList(lhi).Reference).share = 0 THEN HashRemove lhi
        NEXT
        localHashItems$ = ""

        FOR i = 1 TO revertmaymusthaven
            x = revertmaymusthave(i)
            SWAP ids(x).musthave, ids(x).mayhave
        NEXT
        revertmaymusthaven = 0

        'undeclare constants in sub/function's scope
        'constlast = constlastshared
        GOTO finishednonexec

    END IF
END IF
END IF


IF n >= 1 AND firstelement$ = "CONST" THEN
    l$ = SCase$("Const")
    'DEF... do not change type, the expression is stored in a suitable type
    'based on its value if type isn't forced/specified
    IF n < 3 THEN a$ = "Expected CONST name = value/expression": GOTO errmes
    i = 2

    constdefpending:
    pending = 0

    n$ = getelement$(ca$, i): i = i + 1
    l$ = l$ + sp + n$ + sp + "="
    typeoverride = 0
    s$ = removesymbol$(n$)
    IF Error_Happened THEN GOTO errmes
    IF s$ <> "" THEN
        typeoverride = typname2typ(s$)
        IF Error_Happened THEN GOTO errmes
        IF typeoverride AND ISFIXEDLENGTH THEN a$ = "Invalid constant type": GOTO errmes
        IF typeoverride = 0 THEN a$ = "Invalid constant type": GOTO errmes
    END IF

    IF getelement$(a$, i) <> "=" THEN a$ = "Expected =": GOTO errmes
    i = i + 1

    'get expression
    e$ = ""
    B = 0
    FOR i2 = i TO n
        e2$ = getelement$(ca$, i2)
        IF e2$ = "(" THEN B = B + 1
        IF e2$ = ")" THEN B = B - 1
        IF e2$ = "," AND B = 0 THEN
            pending = 1
            i = i2 + 1
            IF i > n - 2 THEN a$ = "Expected CONST ... , name = value/expression": GOTO errmes
            EXIT FOR
        END IF
        IF LEN(e$) = 0 THEN e$ = e2$ ELSE e$ = e$ + sp + e2$
    NEXT

    e$ = fixoperationorder(e$)
    IF Error_Happened THEN GOTO errmes
    l$ = l$ + sp + tlayout$

    'Note: Actual CONST definition handled in prepass

    'Set CONST as defined
    hashname$ = n$
    hashchkflags = HASHFLAG_CONSTANT
    hashres = HashFind(hashname$, hashchkflags, hashresflags, hashresref)
    DO WHILE hashres
        IF constsubfunc(hashresref) = subfuncn THEN constdefined(hashresref) = 1: EXIT DO
        IF hashres <> 1 THEN hashres = HashFindCont(hashresflags, hashresref) ELSE hashres = 0
    LOOP

    IF pending THEN l$ = l$ + sp2 + ",": GOTO constdefpending

    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$

    GOTO finishednonexec
END IF

predefine:
IF n >= 2 THEN
    asreq = 0
    IF firstelement$ = "DEFINT" THEN l$ = SCase$("DefInt"): a$ = a$ + sp + "AS" + sp + "INTEGER": n = n + 2: GOTO definetype
    IF firstelement$ = "DEFLNG" THEN l$ = SCase$("DefLng"): a$ = a$ + sp + "AS" + sp + "LONG": n = n + 2: GOTO definetype
    IF firstelement$ = "DEFSNG" THEN l$ = SCase$("DefSng"): a$ = a$ + sp + "AS" + sp + "SINGLE": n = n + 2: GOTO definetype
    IF firstelement$ = "DEFDBL" THEN l$ = SCase$("DefDbl"): a$ = a$ + sp + "AS" + sp + "DOUBLE": n = n + 2: GOTO definetype
    IF firstelement$ = "DEFSTR" THEN l$ = SCase$("DefStr"): a$ = a$ + sp + "AS" + sp + "STRING": n = n + 2: GOTO definetype
    IF firstelement$ = "_DEFINE" OR (firstelement$ = "DEFINE" AND qbnexprefix_set = 1) THEN
        asreq = 1
        IF firstelement$ = "_DEFINE" THEN l$ = SCase$("_Define") ELSE l$ = SCase$("Define")
        definetype:
        'get type from rhs
        typ$ = ""
        typ2$ = ""
        t$ = ""
        FOR i = n TO 2 STEP -1
            t$ = getelement$(a$, i)
            IF t$ = "AS" THEN EXIT FOR
            typ$ = t$ + " " + typ$
            typ2$ = t$ + sp + typ2$
        NEXT
        typ$ = RTRIM$(typ$)
        IF t$ <> "AS" THEN a$ = qbnexprefix$ + "DEFINE: Expected ... AS ...": GOTO errmes
        IF i = n OR i = 2 THEN a$ = qbnexprefix$ + "DEFINE: Expected ... AS ...": GOTO errmes


        n = i - 1
        'the data is from element 2 to element n
        i = 2 - 1
        definenext:
        'expects an alphabet letter or underscore
        i = i + 1: e$ = getelement$(a$, i): E = ASC(UCASE$(e$))
        IF LEN(e$) > 1 THEN a$ = qbnexprefix$ + "DEFINE: Expected an alphabet letter or the underscore character (_)": GOTO errmes
        IF E <> 95 AND (E > 90 OR E < 65) THEN a$ = qbnexprefix$ + "DEFINE: Expected an alphabet letter or the underscore character (_)": GOTO errmes
        IF E = 95 THEN E = 27 ELSE E = E - 64
        defineaz(E) = typ$
        defineextaz(E) = type2symbol(typ$)
        IF Error_Happened THEN GOTO errmes
        firste = E
        l$ = l$ + sp + e$

        IF i = n THEN
            IF predefining = 1 THEN GOTO predefined
            IF asreq THEN l$ = l$ + sp + SCase$("As") + sp + typ2$
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishednonexec
        END IF

        'expects "-" or ","
        i = i + 1: e$ = getelement$(a$, i)
        IF e$ <> "-" AND e$ <> "," THEN a$ = qbnexprefix$ + "DEFINE: Expected - or ,": GOTO errmes
        IF e$ = "-" THEN
            l$ = l$ + sp2 + "-"
            IF i = n THEN a$ = qbnexprefix$ + "DEFINE: Syntax incomplete": GOTO errmes
            'expects an alphabet letter or underscore
            i = i + 1: e$ = getelement$(a$, i): E = ASC(UCASE$(e$))
            IF LEN(e$) > 1 THEN a$ = qbnexprefix$ + "DEFINE: Expected an alphabet letter or the underscore character (_)": GOTO errmes
            IF E <> 95 AND (E > 90 OR E < 65) THEN a$ = qbnexprefix$ + "DEFINE: Expected an alphabet letter or the underscore character (_)": GOTO errmes
            IF E = 95 THEN E = 27 ELSE E = E - 64
            IF firste > E THEN SWAP E, firste
            FOR e2 = firste TO E
                defineaz(e2) = typ$
                defineextaz(e2) = type2symbol(typ$)
                IF Error_Happened THEN GOTO errmes
            NEXT
            l$ = l$ + sp2 + e$
            IF i = n THEN
                IF predefining = 1 THEN GOTO predefined
                IF asreq THEN l$ = l$ + sp + SCase$("As") + sp + typ2$
                layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
                GOTO finishednonexec
            END IF
            'expects ","
            i = i + 1: e$ = getelement$(a$, i)
            IF e$ <> "," THEN a$ = qbnexprefix$ + "DEFINE: Expected ,": GOTO errmes
        END IF
        l$ = l$ + sp2 + ","
        GOTO definenext
    END IF '_DEFINE
END IF '2
IF predefining = 1 THEN GOTO predefined

IF closedmain <> 0 AND subfunc = "" THEN a$ = "Statement cannot be placed between SUB/FUNCTIONs": GOTO errmes

'executable section:

statementn = statementn + 1
IrLine2 ca$, n, firstelement$


IF n >= 1 THEN
    IF firstelement$ = "NEXT" THEN

        l$ = SCase$("Next")
        IF n = 1 THEN GOTO simplenext
        v$ = ""
        FOR i = 2 TO n
            a2$ = getelement(ca$, i)

            IF a2$ = "," THEN

                lastnextele:
                e$ = fixoperationorder(v$)
                IF Error_Happened THEN GOTO errmes
                IF LEN(l$) = 4 THEN l$ = l$ + sp + tlayout$ ELSE l$ = l$ + sp2 + "," + sp + tlayout$
                e$ = evaluate(e$, typ)
                IF Error_Happened THEN GOTO errmes
                IF (typ AND ISREFERENCE) THEN
                    getid VAL(e$)
                    IF Error_Happened THEN GOTO errmes
                    IF (id.t AND ISPOINTER) THEN
                        IF (id.t AND ISSTRING) = 0 THEN
                            IF (id.t AND ISOFFSETINBITS) = 0 THEN
                                IF (id.t AND ISARRAY) = 0 THEN
                                    GOTO fornextfoundvar2
                                END IF
                            END IF
                        END IF
                    END IF
                END IF
                a$ = "Unsupported variable after NEXT": GOTO errmes
                fornextfoundvar2:
                simplenext:
                IF controltype(controllevel) <> 2 THEN a$ = "NEXT without FOR": GOTO errmes
                IF n <> 1 AND controlvalue(controllevel) <> currentid THEN a$ = "Incorrect variable after NEXT": GOTO errmes
                IrNext controlid(controllevel)
                controllevel = controllevel - 1
                IF n = 1 THEN EXIT FOR
                v$ = ""

            ELSE

                IF LEN(v$) THEN v$ = v$ + sp + a2$ ELSE v$ = a2$
                IF i = n THEN GOTO lastnextele

            END IF

        NEXT

        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishednonexec '***no error causing code, event checking done by FOR***
    END IF
END IF


IF n >= 1 THEN
    IF firstelement$ = "WHILE" THEN

        'prevents code from being placed before 'CASE condition' in a SELECT CASE block
        IF SelectCaseCounter > 0 AND SelectCaseHasCaseBlock(SelectCaseCounter) = 0 THEN
            a$ = "Expected CASE expression": GOTO errmes
        END IF

        IF controllevel >= 1000 THEN a$ = "Too many nested blocks (the limit is 1000)": GOTO errmes
        controllevel = controllevel + 1
        controlref(controllevel) = linenumber
        controltype(controllevel) = 5
        controlid(controllevel) = uniquenumber
        IF n >= 2 THEN
            e$ = fixoperationorder(getelements$(ca$, 2, n))
            IF Error_Happened THEN GOTO errmes
            l$ = SCase$("While") + sp + tlayout$
            IrFix = e$
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            e$ = evaluate(e$, typ)
            IF Error_Happened THEN GOTO errmes
            IF (typ AND ISREFERENCE) THEN e$ = refer$(e$, typ, 0)
            IF Error_Happened THEN GOTO errmes
            IF (typ AND ISSTRING) THEN a$ = "WHILE ERROR! Cannot accept a STRING type.": GOTO errmes
            IrWhile controlid(controllevel), IrFix, 0
        ELSE
            a$ = "WHILE ERROR! Expected expression after WHILE.": GOTO errmes
        END IF

        GOTO finishedline
    END IF
END IF

IF n = 1 THEN
    IF firstelement$ = "WEND" THEN


        IF controltype(controllevel) <> 5 THEN a$ = "WEND without WHILE": GOTO errmes
        IrLoop controlid(controllevel), 0, "", -1
        controllevel = controllevel - 1
        l$ = SCase$("Wend")
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishednonexec '***no error causing code, event checking done by WHILE***
    END IF
END IF


IF n >= 1 THEN
    IF firstelement$ = "DO" THEN

        'prevents code from being placed before 'CASE condition' in a SELECT CASE block
        IF SelectCaseCounter > 0 AND SelectCaseHasCaseBlock(SelectCaseCounter) = 0 THEN
            a$ = "Expected CASE expression": GOTO errmes
        END IF

        IF controllevel >= 1000 THEN a$ = "Too many nested blocks (the limit is 1000)": GOTO errmes
        controllevel = controllevel + 1
        controlref(controllevel) = linenumber
        l$ = SCase$("Do")
        IF n >= 2 THEN
            whileuntil = 0
            IF secondelement$ = "WHILE" THEN whileuntil = 1: l$ = l$ + sp + SCase$("While")
            IF secondelement$ = "UNTIL" THEN whileuntil = 2: l$ = l$ + sp + SCase$("Until")
            IF whileuntil = 0 THEN a$ = "DO ERROR! Expected WHILE or UNTIL after DO.": GOTO errmes
            IF whileuntil > 0 AND n = 2 THEN a$ = "Condition expected after WHILE/UNTIL": GOTO errmes
            e$ = fixoperationorder(getelements$(ca$, 3, n))
            IF Error_Happened THEN GOTO errmes
            l$ = l$ + sp + tlayout$
            IrFix = e$
            e$ = evaluate(e$, typ)
            IF Error_Happened THEN GOTO errmes
            IF (typ AND ISREFERENCE) THEN e$ = refer$(e$, typ, 0)
            IF Error_Happened THEN GOTO errmes
            IF (typ AND ISSTRING) THEN a$ = "DO ERROR! Cannot accept a STRING type.": GOTO errmes
            controltype(controllevel) = 4
        ELSE
            controltype(controllevel) = 3
        END IF
        controlid(controllevel) = uniquenumber
        IrDo controlid(controllevel)
        IF controltype(controllevel) = 4 THEN IrWhile controlid(controllevel), IrFix, whileuntil - 1
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    END IF
END IF

IF n >= 1 THEN
    IF firstelement$ = "LOOP" THEN
        l$ = SCase$("Loop")
        IF controltype(controllevel) <> 3 AND controltype(controllevel) <> 4 THEN a$ = "PROGRAM FLOW ERROR!": GOTO errmes
        IF n >= 2 THEN
            IF controltype(controllevel) = 4 THEN a$ = "PROGRAM FLOW ERROR!": GOTO errmes
            whileuntil = 0
            IF secondelement$ = "WHILE" THEN whileuntil = 1: l$ = l$ + sp + SCase$("While")
            IF secondelement$ = "UNTIL" THEN whileuntil = 2: l$ = l$ + sp + SCase$("Until")
            IF whileuntil = 0 THEN a$ = "LOOP ERROR! Expected WHILE or UNTIL after LOOP.": GOTO errmes
            IF whileuntil > 0 AND n = 2 THEN a$ = "Condition expected after WHILE/UNTIL": GOTO errmes
            e$ = fixoperationorder(getelements$(ca$, 3, n))
            IF Error_Happened THEN GOTO errmes
            l$ = l$ + sp + tlayout$
            IrFix = e$
            e$ = evaluate(e$, typ)
            IF Error_Happened THEN GOTO errmes
            IF (typ AND ISREFERENCE) THEN e$ = refer$(e$, typ, 0)
            IF Error_Happened THEN GOTO errmes
            IF (typ AND ISSTRING) THEN a$ = "LOOP ERROR! Cannot accept a STRING type.": GOTO errmes
        ELSE


            IF controltype(controllevel) = 4 THEN
            END IF
        END IF
        IF n >= 2 THEN IrLoop controlid(controllevel), whileuntil, IrFix, 0 ELSE IrLoop controlid(controllevel), 0, "", (controltype(controllevel) = 4)
        controllevel = controllevel - 1
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        IF n = 1 THEN GOTO finishednonexec '***no error causing code, event checking done by DO***
        GOTO finishedline
    END IF
END IF


IF n >= 1 THEN
    IF firstelement$ = "FOR" THEN

        l$ = SCase$("For")

        'prevents code from being placed before 'CASE condition' in a SELECT CASE block
        IF SelectCaseCounter > 0 AND SelectCaseHasCaseBlock(SelectCaseCounter) = 0 THEN
            a$ = "Expected CASE expression": GOTO errmes
        END IF

        IF controllevel >= 1000 THEN a$ = "Too many nested blocks (the limit is 1000)": GOTO errmes
        controllevel = controllevel + 1
        controlref(controllevel) = linenumber
        controltype(controllevel) = 2
        controlid(controllevel) = uniquenumber

        v$ = ""
        startvalue$ = ""
        p3$ = "1": stepused = 0
        p2$ = ""
        mode = 0
        E = 0
        FOR i = 2 TO n
            e$ = getelement$(a$, i)
            IF e$ = "=" THEN
                IF mode <> 0 THEN E = 1: EXIT FOR
                mode = 1
                v$ = getelements$(ca$, 2, i - 1)
                equpos = i
            END IF
            IF e$ = "TO" THEN
                IF mode <> 1 THEN E = 1: EXIT FOR
                mode = 2
                startvalue$ = getelements$(ca$, equpos + 1, i - 1)
                topos = i
            END IF
            IF e$ = "STEP" THEN
                IF mode <> 2 THEN E = 1: EXIT FOR
                mode = 3
                stepused = 1
                p2$ = getelements$(ca$, topos + 1, i - 1)
                p3$ = getelements$(ca$, i + 1, n)
                EXIT FOR
            END IF
        NEXT
        IF mode < 2 THEN E = 1
        IF p2$ = "" THEN p2$ = getelements$(ca$, topos + 1, n)
        IF LEN(v$) = 0 OR LEN(startvalue$) = 0 OR LEN(p2$) = 0 THEN E = 1
        IF E <> 0 AND mode < 3 THEN a$ = "Expected FOR name = start TO end": GOTO errmes
        IF E THEN a$ = "Expected FOR name = start TO end STEP increment": GOTO errmes

        e$ = fixoperationorder(v$)
        IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp + tlayout$
        IrFix = e$
        e$ = evaluate(e$, typ)
        IF Error_Happened THEN GOTO errmes
        IF (typ AND ISREFERENCE) THEN
            getid VAL(e$)
            IF Error_Happened THEN GOTO errmes
            IF (id.t AND ISPOINTER) THEN
                IF (id.t AND ISSTRING) = 0 THEN
                    IF (id.t AND ISOFFSETINBITS) = 0 THEN
                        IF (id.t AND ISARRAY) = 0 THEN
                            GOTO fornextfoundvar
                        END IF
                    END IF
                END IF
            END IF
        END IF
        a$ = "Unsupported variable used in FOR statement": GOTO errmes
        fornextfoundvar:
        controlvalue(controllevel) = currentid
        v$ = e$

        'the loop works in a wider type than the variable, for range and accuracy
        ctyp = 0
        bits = typ AND 511
        IF (typ AND ISFLOAT) THEN
            IF bits = 32 THEN ctyp = 64& + ISFLOAT
            IF bits = 64 OR bits = 256 THEN ctyp = 256& + ISFLOAT
        ELSE
            IF bits = 8 THEN ctyp = 16&
            IF bits = 16 THEN ctyp = 32&
            IF bits = 32 OR bits = 64 THEN ctyp = 64&
        END IF
        IF ctyp = 0 THEN a$ = "Unsupported variable used in FOR statement": GOTO errmes
        'takes a unique number so the numbers (and QIR labels) that follow stay the same
        u = uniquenumber


        'calculate start
        e$ = fixoperationorder$(startvalue$)
        IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp + "=" + sp + tlayout$
        e$ = evaluatetotyp$(e$, ctyp)
        IF Error_Happened THEN GOTO errmes

        'final
        e$ = fixoperationorder$(p2$)
        IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp + SCase$("To") + sp + tlayout$
        e$ = evaluatetotyp(e$, ctyp)
        IF Error_Happened THEN GOTO errmes

        'step
        e$ = fixoperationorder$(p3$)
        IF Error_Happened THEN GOTO errmes
        IF stepused = 1 THEN l$ = l$ + sp + SCase$("Step") + sp + tlayout$
        e$ = evaluatetotyp(e$, ctyp)
        IF Error_Happened THEN GOTO errmes



        setrefer v$, typ, "", 1
        IF Error_Happened THEN GOTO errmes
        IrFor controlid(controllevel), IrFix, ctyp, startvalue$, p2$, p3$

        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$

        GOTO finishedline
    END IF
END IF


IF n = 1 THEN
    IF firstelement$ = "ELSE" THEN

        'Routine to add error checking for ELSE so we'll no longer be able to do things like the following:
        'IF x = 1 THEN
        '    SELECT CASE s
        '        CASE 1
        '    END SELECT ELSE y = 2
        'END IF
        'Notice the ELSE with the SELECT CASE?  Before this patch, commands like those were considered valid QBNex code.
        temp$ = UCASE$(LTRIM$(RTRIM$(wholeline)))
        DO WHILE INSTR(temp$, CHR$(9))
            ASC(temp$, INSTR(temp$, CHR$(9))) = 32
        LOOP
        goodelse = 0 'a check to see if it's a good else
        IF LEFT$(temp$, 2) = "IF" THEN goodelse = -1: GOTO skipelsecheck 'If we have an IF, the else is probably good
        IF LEFT$(temp$, 4) = "ELSE" THEN goodelse = -1: GOTO skipelsecheck 'If it's an else by itself,then we'll call it good too at this point and let the rest of the syntax checking check for us
        DO
            spacelocation = INSTR(temp$, " ")
            IF spacelocation THEN temp$ = LEFT$(temp$, spacelocation - 1) + MID$(temp$, spacelocation + 1)
        LOOP UNTIL spacelocation = 0
        IF INSTR(temp$, ":ELSE") OR INSTR(temp$, ":IF") THEN goodelse = -1: GOTO skipelsecheck 'I personally don't like the idea of a :ELSE statement, but this checks for that and validates it as well.  YUCK!  (I suppose this might be useful if there's a label where the ELSE is, like thisline: ELSE
        count = 0
        DO
            count = count + 1
            SELECT CASE MID$(temp$, count, 1)
            CASE IS = "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", ":"
            CASE ELSE: EXIT DO
            END SELECT
        LOOP UNTIL count >= LEN(temp$)
        IF MID$(temp$, count, 4) = "ELSE" OR MID$(temp$, count, 2) = "IF" THEN goodelse = -1 'We only had numbers before our else
        IF NOT goodelse THEN a$ = "Invalid Syntax for ELSE": GOTO errmes
        skipelsecheck:
        'End of ELSE Error checking
        FOR i = controllevel TO 1 STEP -1
            t = controltype(i)
            IF t = 1 THEN
                IF controlstate(controllevel) = 2 THEN a$ = "IF-THEN already contains an ELSE statement": GOTO errmes
                controlstate(controllevel) = 2
                IrElse
                IF lineelseused = 0 THEN lhscontrollevel = lhscontrollevel - 1
                l$ = SCase$("Else")
                layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
                GOTO finishednonexec '***no error causing code, event checking done by IF***
            END IF
        NEXT
        a$ = "ELSE without IF": GOTO errmes
    END IF
END IF

IF n >= 3 THEN
    IF firstelement$ = "ELSEIF" THEN
        FOR i = controllevel TO 1 STEP -1
            t = controltype(i)
            IF t = 1 THEN
                IF controlstate(controllevel) = 2 THEN a$ = "ELSEIF invalid after ELSE": GOTO errmes
                controlstate(controllevel) = 1
                controlvalue(controllevel) = controlvalue(controllevel) + 1
                e$ = getelement$(a$, n)
                IF e$ <> "THEN" THEN a$ = "Expected ELSEIF expression THEN": GOTO errmes
                e$ = fixoperationorder$(getelements$(ca$, 2, n - 1))
                IrFix = e$
                IF Error_Happened THEN GOTO errmes
                l$ = SCase$("ElseIf") + sp + tlayout$ + sp + SCase$("Then")
                layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
                e$ = evaluate(e$, typ)
                IF Error_Happened THEN GOTO errmes
                IF (typ AND ISREFERENCE) THEN e$ = refer$(e$, typ, 0)
                IF Error_Happened THEN GOTO errmes
                IF typ AND ISSTRING THEN
                    a$ = "Expected ELSEIF LEN(stringexpression) THEN": GOTO errmes
                END IF
                IrElseIf IrFix
                lhscontrollevel = lhscontrollevel - 1
                GOTO finishedline
            END IF
        NEXT
        a$ = "ELSEIF without IF": GOTO errmes
    END IF
END IF

IF n >= 3 THEN
    IF firstelement$ = "IF" THEN

        'prevents code from being placed before 'CASE condition' in a SELECT CASE block
        IF SelectCaseCounter > 0 AND SelectCaseHasCaseBlock(SelectCaseCounter) = 0 THEN
            a$ = "Expected CASE expression": GOTO errmes
        END IF

        e$ = getelement(a$, n)
        iftype = 0
        IF e$ = "THEN" THEN iftype = 1
        IF e$ = "GOTO" THEN iftype = 2
        IF iftype = 0 THEN a$ = "Expected IF expression THEN/GOTO": GOTO errmes

        IF controllevel >= 1000 THEN a$ = "Too many nested blocks (the limit is 1000)": GOTO errmes
        controllevel = controllevel + 1
        controlref(controllevel) = linenumber
        controltype(controllevel) = 1
        controlvalue(controllevel) = 0 'number of extra closing } required at END IF
        controlstate(controllevel) = 0

        e$ = fixoperationorder$(getelements(ca$, 2, n - 1))
        IrFix = e$
        IF Error_Happened THEN GOTO errmes
        l$ = SCase$("If") + sp + tlayout$
        e$ = evaluate(e$, typ)
        IF Error_Happened THEN GOTO errmes
        IF (typ AND ISREFERENCE) THEN e$ = refer$(e$, typ, 0)
        IF Error_Happened THEN GOTO errmes

        IF typ AND ISSTRING THEN
            a$ = "Expected IF LEN(stringexpression) THEN": GOTO errmes
        END IF

        IrIf IrFix

        IF iftype = 1 THEN l$ = l$ + sp + SCase$("Then") 'note: 'GOTO' will be added when iftype=2
        layoutdone = 1: IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$

        IF iftype = 2 THEN 'IF ... GOTO
        GOTO finishedline
    END IF

    THENGOTO = 1 'possible: IF a=1 THEN 10
    GOTO finishedline2
END IF
END IF

'ENDIF
IF n = 1 AND getelement(a$, 1) = "ENDIF" THEN
    IF controltype(controllevel) <> 1 THEN a$ = "END IF without IF": GOTO errmes
    layoutdone = 1
    IF impliedendif = 0 THEN
        l$ = SCase$("End If")
        IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$
    END IF

    IrEndIf

    FOR i = 1 TO controlvalue(controllevel)
    NEXT
    controllevel = controllevel - 1
    GOTO finishednonexec '***no error causing code, event checking done by IF***
END IF


'END IF
IF n = 2 THEN
    IF getelement(a$, 1) = "END" AND getelement(a$, 2) = "IF" THEN


        IF controltype(controllevel) <> 1 THEN a$ = "END IF without IF": GOTO errmes
        layoutdone = 1
        IF impliedendif = 0 THEN
            l$ = SCase$("End" + sp + "If")
            IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$
        END IF


        IrEndIf

        FOR i = 1 TO controlvalue(controllevel)
        NEXT
        controllevel = controllevel - 1
        GOTO finishednonexec '***no error causing code, event checking done by IF***
    END IF
END IF


'SELECT CASE
IF n >= 1 THEN
    IF firstelement$ = "SELECT" THEN

        'prevents code from being placed before 'CASE condition' in a SELECT CASE block
        IF SelectCaseCounter > 0 AND SelectCaseHasCaseBlock(SelectCaseCounter) = 0 THEN
            a$ = "Expected CASE expression": GOTO errmes
        END IF

        SelectCaseCounter = SelectCaseCounter + 1
        IF UBOUND(EveryCaseSet) <= SelectCaseCounter THEN REDIM _PRESERVE EveryCaseSet(SelectCaseCounter)
        IF UBOUND(SelectCaseHasCaseBlock) <= SelectCaseCounter THEN REDIM _PRESERVE SelectCaseHasCaseBlock(SelectCaseCounter)
        SelectCaseHasCaseBlock(SelectCaseCounter) = 0
        IF secondelement$ = "EVERYCASE" THEN
            EveryCaseSet(SelectCaseCounter) = -1
            IF n = 2 THEN a$ = "Expected SELECT CASE expression": GOTO errmes
            e$ = fixoperationorder(getelements$(ca$, 3, n))
            IF Error_Happened THEN GOTO errmes
            l$ = SCase$("Select EveryCase ") + tlayout$
        ELSE
            EveryCaseSet(SelectCaseCounter) = 0
            IF n = 1 OR secondelement$ <> "CASE" THEN a$ = "Expected CASE or EVERYCASE": GOTO errmes
            IF n = 2 THEN a$ = "Expected SELECT CASE expression": GOTO errmes
            e$ = fixoperationorder(getelements$(ca$, 3, n))
            IF Error_Happened THEN GOTO errmes
            l$ = SCase$("Select Case ") + tlayout$
        END IF

        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        IrFix = e$
        e$ = evaluate(e$, typ)
        IF Error_Happened THEN GOTO errmes
        u = uniquenumber

        IF controllevel >= 1000 THEN a$ = "Too many nested blocks (the limit is 1000)": GOTO errmes
        controllevel = controllevel + 1
        controlvalue(controllevel) = 0 'id

        IF (typ AND ISSTRING) THEN
            t = 0
            IF (typ AND ISUDT) = 0 AND (typ AND ISARRAY) = 0 AND (typ AND ISREFERENCE) <> 0 THEN
                controlvalue(controllevel) = VAL(e$)
            ELSE
                IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                IF Error_Happened THEN GOTO errmes
            END IF

        ELSE

            IF (typ AND ISFLOAT) THEN

                IF (typ AND 511) > 64 THEN t = 3
                IF (typ AND 511) = 32 THEN t = 4
                IF (typ AND 511) = 64 THEN t = 5
                IF (typ AND ISUDT) = 0 AND (typ AND ISARRAY) = 0 AND (typ AND ISREFERENCE) <> 0 THEN
                    controlvalue(controllevel) = VAL(e$)
                ELSE
                    IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                    IF Error_Happened THEN GOTO errmes

                END IF

            ELSE

                'non-float
                t = 1
                IF (typ AND ISUNSIGNED) THEN
                    IF (typ AND 511) <= 32 THEN t = 7
                    IF (typ AND 511) > 32 THEN t = 2
                ELSE
                    IF (typ AND 511) <= 32 THEN t = 6
                    IF (typ AND 511) > 32 THEN t = 1
                END IF
                IF (typ AND ISUDT) = 0 AND (typ AND ISARRAY) = 0 AND (typ AND ISREFERENCE) <> 0 THEN
                    controlvalue(controllevel) = VAL(e$)
                ELSE
                    IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                    IF Error_Happened THEN GOTO errmes
                END IF

            END IF
        END IF


        controlref(controllevel) = linenumber
        controltype(controllevel) = 10 + t
        controlid(controllevel) = u
        IrSelect IrFix, u
        GOTO finishedline
    END IF
END IF


'END SELECT
IF n = 2 THEN
    IF firstelement$ = "END" AND secondelement$ = "SELECT" THEN
        'complete current case if necessary
        '18=CASE (awaiting END SELECT/CASE/CASE ELSE)
        '19=CASE ELSE (awaiting END SELECT)
        IF controltype(controllevel) = 18 THEN
            everycasenewcase = everycasenewcase + 1
            controllevel = controllevel - 1
        END IF
        IF controltype(controllevel) = 19 THEN
            controllevel = controllevel - 1
        END IF

        IrEndSelect
        IF controltype(controllevel) < 10 OR controltype(controllevel) > 17 THEN a$ = "END SELECT without SELECT CASE": GOTO errmes


        IF SelectCaseCounter > 0 AND SelectCaseHasCaseBlock(SelectCaseCounter) = 0 THEN
            'warn user of empty SELECT CASE block
            IF NOT IgnoreWarnings THEN
                addWarning linenumber, inclevel, inclinenumber(inclevel), incname$(inclevel), "empty SELECT CASE block", ""
            END IF
        END IF

        controllevel = controllevel - 1
        SelectCaseCounter = SelectCaseCounter - 1
        l$ = SCase$("End" + sp + "Select")
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishednonexec '***no error causing code, event checking done by SELECT CASE***
    END IF
END IF

'prevents code from being placed before 'CASE condition' in a SELECT CASE block
IF n >= 1 AND firstelement$ <> "CASE" AND SelectCaseCounter > 0 AND SelectCaseHasCaseBlock(SelectCaseCounter) = 0 THEN
    a$ = "Expected CASE expression": GOTO errmes
END IF


'CASE
IF n >= 1 THEN
    IF firstelement$ = "CASE" THEN

        l$ = SCase$("Case")
        'complete current case if necessary
        '18=CASE (awaiting END SELECT/CASE/CASE ELSE)
        '19=CASE ELSE (awaiting END SELECT)
        IF controltype(controllevel) = 19 THEN a$ = "Expected END SELECT": GOTO errmes
        IF controltype(controllevel) = 18 THEN
            lhscontrollevel = lhscontrollevel - 1
            controllevel = controllevel - 1
            everycasenewcase = everycasenewcase + 1
            IF EveryCaseSet(SelectCaseCounter) = 0 THEN
            END IF
        END IF

        IF controltype(controllevel) < 10 OR controltype(controllevel) > 17 THEN a$ = "CASE without SELECT CASE": GOTO errmes
        IF n = 1 THEN a$ = "Expected CASE expression": GOTO errmes
        SelectCaseHasCaseBlock(SelectCaseCounter) = -1
        IrPendCase$ = getelements$(ca$, 2, n): IrPendEvery = EveryCaseSet(SelectCaseCounter): IrPendElse = (secondelement$ = "C-EL"): IrPendLevel = controllevel: IrPendCaseOn = -1 'emitted at finishedline: the CASE values may create implicit variables


        'upgrade:
        '#1: variables can be referred to directly by storing an id in 'controlref'
        '    (but not if part of an array etc.)
        'DIM controlvalue(1000) AS LONG
        '#2: more types will be available
        '    +SINGLE
        '    +DOUBLE
        '    -_FLOAT
        '    +LONG
        '    +_UNSIGNED LONG
        '14=SELECT CASE SINGLE
        '15=SELECT CASE DOUBLE
        '16=SELECT CASE LONG
        '17=SELECT CASE _UNSIGNED LONG

        '10=SELECT CASE STRING (awaiting END SELECT/CASE)
        '11=SELECT CASE _INTEGER64 (awaiting END SELECT/CASE)
        '12=SELECT CASE _UNSIGNED _INTEGER64 (awaiting END SELECT/CASE)
        '13=SELECT CASE _FLOAT (awaiting END SELECT/CASE/CASE ELSE)
        '14=SELECT CASE SINGLE
        '15=SELECT CASE DOUBLE
        '16=SELECT CASE LONG
        '17=SELECT CASE _UNSIGNED LONG

        t = controltype(controllevel) - 10

        cv = controlvalue(controllevel)
        IF cv THEN
            'checks the SELECT CASE variable still resolves (it can raise errors); the text is not used
            ignore$ = refer$(str2$(cv), 0, 0)
            IF Error_Happened THEN GOTO errmes
        END IF

        'CASE ELSE
        IF n = 2 THEN
            IF getelement$(a$, 2) = "C-EL" THEN
                IF controllevel >= 1000 THEN a$ = "Too many nested blocks (the limit is 1000)": GOTO errmes
                controllevel = controllevel + 1: controltype(controllevel) = 19
                controlref(controllevel) = controlref(controllevel - 1)
                l$ = l$ + sp + SCase$("Else")
                layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
                GOTO finishednonexec '***no error causing code, event checking done by SELECT CASE***
            END IF
        END IF




        nexp = 0
        B = 0
        e$ = ""
        FOR i = 2 TO n
            e2$ = getelement$(ca$, i)
            IF e2$ = "(" THEN B = B + 1
            IF e2$ = ")" THEN B = B - 1
            IF i = n THEN e$ = e$ + sp + e2$
            IF i = n OR (e2$ = "," AND B = 0) THEN
                IF nexp <> 0 THEN l$ = l$ + sp2 + ","
                IF e$ = "" THEN a$ = "Expected expression": GOTO errmes
                e$ = RIGHT$(e$, LEN(e$) - 1)


                'TYPE 1? ... TO ...
                n2 = numelements(e$)
                b2 = 0
                el$ = "": er$ = ""
                usedto = 0
                FOR i2 = 1 TO n2
                    e3$ = getelement$(e$, i2)
                    IF e3$ = "(" THEN b2 = b2 + 1
                    IF e3$ = ")" THEN b2 = b2 - 1
                    IF b2 = 0 AND UCASE$(e3$) = "TO" THEN
                        usedto = 1
                    ELSE
                        IF usedto = 0 THEN el$ = el$ + sp + e3$ ELSE er$ = er$ + sp + e3$
                    END IF
                NEXT
                IF usedto = 1 THEN
                    IF el$ = "" OR er$ = "" THEN a$ = "Expected expression TO expression": GOTO errmes
                    el$ = RIGHT$(el$, LEN(el$) - 1): er$ = RIGHT$(er$, LEN(er$) - 1)
                    'evaluate each side
                    FOR i2 = 1 TO 2
                        IF i2 = 1 THEN e$ = el$ ELSE e$ = er$
                        e$ = fixoperationorder(e$)
                        IF Error_Happened THEN GOTO errmes
                        IF i2 = 1 THEN l$ = l$ + sp + tlayout$ ELSE l$ = l$ + sp + SCase$("To") + sp + tlayout$
                        e$ = evaluate(e$, typ)
                        IF Error_Happened THEN GOTO errmes
                        IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                        IF Error_Happened THEN GOTO errmes
                        IF t = 0 THEN
                            IF (typ AND ISSTRING) = 0 THEN a$ = "Expected string expression": GOTO errmes
                        ELSE
                            IF (typ AND ISSTRING) THEN a$ = "Expected numeric expression": GOTO errmes
                        END IF
                    NEXT
                    GOTO addedexp
                END IF

                '10=SELECT CASE STRING (awaiting END SELECT/CASE)
                '11=SELECT CASE _INTEGER64 (awaiting END SELECT/CASE)
                '12=SELECT CASE _UNSIGNED _INTEGER64 (awaiting END SELECT/CASE)
                '13=SELECT CASE _FLOAT (awaiting END SELECT/CASE/CASE ELSE)
                '14=SELECT CASE SINGLE
                '15=SELECT CASE DOUBLE
                '16=SELECT CASE LONG
                '17=SELECT CASE _UNSIGNED LONG

                'TYPE 2?
                x$ = getelement$(e$, 1)
                IF isoperator(x$) THEN 'non-standard usage correction
                IF x$ = "=" OR x$ = "<>" OR x$ = ">" OR x$ = "<" OR x$ = ">=" OR x$ = "<=" THEN
                    e$ = "IS" + sp + e$
                    x$ = "IS"
                END IF
            END IF
            IF UCASE$(x$) = "IS" THEN
                n2 = numelements(e$)
                IF n2 < 3 THEN a$ = "Expected IS =,<>,>,<,>=,<= expression": GOTO errmes
                o$ = getelement$(e$, 2)
                o2$ = o$
                o = 0
                IF o$ = "=" THEN o = 1
                IF o$ = "<>" THEN o = 1
                IF o$ = ">" THEN o = 1
                IF o$ = "<" THEN o = 1
                IF o$ = ">=" THEN o = 1
                IF o$ = "<=" THEN o = 1
                IF o <> 1 THEN a$ = "Expected IS =,<>,>,<,>=,<= expression": GOTO errmes
                l$ = l$ + sp + SCase$("Is") + sp + o2$
                e$ = getelements$(e$, 3, n2)
                'fall through to type 3 using modified e$
            END IF

            'TYPE 3? simple expression
            e$ = fixoperationorder(e$)
            IF Error_Happened THEN GOTO errmes
            l$ = l$ + sp + tlayout$
            IrFix = e$
            e$ = evaluate(e$, typ)
            IF Error_Happened THEN GOTO errmes
            IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
            IF Error_Happened THEN GOTO errmes
            IF t = 0 THEN
                'string comparison
                IF (typ AND ISSTRING) = 0 THEN a$ = "Expected string expression": GOTO errmes
            ELSE
                'numeric
                IF (typ AND ISSTRING) THEN a$ = "Expected numeric expression": GOTO errmes
            END IF

            addedexp:
            e$ = ""
            nexp = nexp + 1
        ELSE
            e$ = e$ + sp + e2$
        END IF
    NEXT


    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    IF controllevel >= 1000 THEN a$ = "Too many nested blocks (the limit is 1000)": GOTO errmes
    controllevel = controllevel + 1
    controlref(controllevel) = controlref(controllevel - 1)
    controltype(controllevel) = 18
    GOTO finishedline
END IF
END IF


'static scope commands:



IF n > 1 THEN
    IF firstelement$ = "PALETTE" THEN
        IF secondelement$ = "USING" THEN
            l$ = SCase$("Palette" + sp + "Using" + sp)
            IF n < 3 THEN a$ = "Expected PALETTE USING array-name": GOTO errmes
            'check array
            e$ = getelement$(ca$, 3)
            IF FindArray(e$) THEN
                IF Error_Happened THEN GOTO errmes
                z = 1
                t = id.arraytype
                IF (t AND 511) <> 16 AND (t AND 511) <> 32 THEN z = 0
                IF t AND ISFLOAT THEN z = 0
                IF t AND ISOFFSETINBITS THEN z = 0
                IF t AND ISSTRING THEN z = 0
                IF t AND ISUDT THEN z = 0
                IF t AND ISUNSIGNED THEN z = 0
                IF z = 0 THEN a$ = "Array must be of type INTEGER or LONG": GOTO errmes
                bits = t AND 511
                puArrayId = currentid
                GOTO pu_gotarray
            END IF
            IF Error_Happened THEN GOTO errmes
            a$ = "Expected PALETTE USING array-name": GOTO errmes
            pu_gotarray:
            'add () if index not specified
            IF n = 3 THEN
                e$ = e$ + sp + "(" + sp + ")"
            ELSE
                IF n = 4 OR getelement$(a$, 4) <> "(" OR getelement$(a$, n) <> ")" THEN a$ = "Expected PALETTE USING array-name(...)": GOTO errmes
                e$ = e$ + sp + getelements$(ca$, 4, n)
            END IF
            e$ = fixoperationorder$(e$)
            IF Error_Happened THEN GOTO errmes
            l$ = l$ + tlayout$
            'the run time sets one attribute an element, from this element on
            '(the statement used to compile to nothing)
            puDesc$ = IrReg$: IrE "aref " + puDesc$ + " " + IrVar$(puArrayId)
            IF n = 3 THEN
                puElem$ = puDesc$
            ELSE
                puElem$ = IrAddr$(IrPlace$(e$, t))
            END IF
            IF Error_Happened THEN GOTO errmes
            IrE "rt sub_paletteusing " + puElem$ + " " + puDesc$ + " " + IrI32$(bits)
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishedline
        END IF 'using
    END IF 'palette
END IF 'n>1


IF firstelement$ = "KEY" THEN
    IF n = 1 THEN a$ = "Expected KEY ...": GOTO errmes
    l$ = SCase$("KEY") + sp
    IF secondelement$ = "OFF" THEN
        IF n > 2 THEN a$ = "Expected KEY OFF only": GOTO errmes
        l$ = l$ + SCase$("Off"): layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    END IF
    IF secondelement$ = "ON" THEN
        IF n > 2 THEN a$ = "Expected KEY ON only": GOTO errmes
        l$ = l$ + SCase$("On"): layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    END IF
    IF secondelement$ = "LIST" THEN
        IF n > 2 THEN a$ = "Expected KEY LIST only": GOTO errmes
        l$ = l$ + SCase$("List"): layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    END IF
    'search for comma to indicate assignment
    B = 0: e$ = ""
    FOR i = 2 TO n
        e2$ = getelement(ca$, i)
        IF e2$ = "(" THEN B = B + 1
        IF e2$ = ")" THEN B = B - 1
        IF e2$ = "," AND B = 0 THEN
            i = i + 1: GOTO key_assignment
        END IF
        IF LEN(e$) THEN e$ = e$ + sp + e2$ ELSE e$ = e2$
    NEXT
    'assume KEY(x) ON/OFF/STOP and handle as a sub
    GOTO key_fallthrough
    key_assignment:
    'KEY x, "string"
    'index
    e$ = fixoperationorder(e$)
    IF Error_Happened THEN GOTO errmes
    l$ = l$ + tlayout$ + sp2 + "," + sp
    e$ = evaluatetotyp(e$, 32&)
    IF Error_Happened THEN GOTO errmes
    'string
    e$ = getelements$(ca$, i, n)
    e$ = fixoperationorder(e$)
    IF Error_Happened THEN GOTO errmes
    l$ = l$ + tlayout$
    e$ = evaluatetotyp(e$, ISSTRING)
    IF Error_Happened THEN GOTO errmes
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    GOTO finishedline
END IF 'KEY
key_fallthrough:


IF firstelement$ = "FIELD" THEN

    'get filenumber
    B = 0: e$ = ""
    FOR i = 2 TO n
        e2$ = getelement(ca$, i)
        IF e2$ = "(" THEN B = B + 1
        IF e2$ = ")" THEN B = B - 1
        IF e2$ = "," AND B = 0 THEN
            i = i + 1: GOTO fieldgotfn
        END IF
        IF LEN(e$) THEN e$ = e$ + sp + e2$ ELSE e$ = e2$
    NEXT
    GOTO fielderror
    fieldgotfn:
    IF e$ = "#" OR LEN(e$) = 0 THEN GOTO fielderror
    IF LEFT$(e$, 2) = "#" + sp THEN e$ = RIGHT$(e$, LEN(e$) - 2): l$ = SCase$("Field") + sp + "#" + sp2 ELSE l$ = SCase$("Field") + sp
    e$ = fixoperationorder(e$)
    IF Error_Happened THEN GOTO errmes
    l$ = l$ + tlayout$ + sp2 + "," + sp
    e$ = evaluatetotyp(e$, 32&)
    IF Error_Happened THEN GOTO errmes

    fieldnext:

    'get fieldwidth
    IF i > n THEN GOTO fielderror
    B = 0: e$ = ""
    FOR i = i TO n
        e2$ = getelement(ca$, i)
        IF e2$ = "(" THEN B = B + 1
        IF e2$ = ")" THEN B = B - 1
        IF UCASE$(e2$) = "AS" AND B = 0 THEN
            i = i + 1: GOTO fieldgotfw
        END IF
        IF LEN(e$) THEN e$ = e$ + sp + e2$ ELSE e$ = e2$
    NEXT
    GOTO fielderror
    fieldgotfw:
    IF LEN(e$) = 0 THEN GOTO fielderror
    e$ = fixoperationorder(e$)
    IF Error_Happened THEN GOTO errmes
    l$ = l$ + tlayout$ + sp + SCase$("As") + sp
    sizee$ = evaluatetotyp(e$, 32&)
    IF Error_Happened THEN GOTO errmes

    'get variable name
    IF i > n THEN GOTO fielderror
    B = 0: e$ = ""
    FOR i = i TO n
        e2$ = getelement(ca$, i)
        IF e2$ = "(" THEN B = B + 1
        IF e2$ = ")" THEN B = B - 1
        IF (i = n OR e2$ = ",") AND B = 0 THEN
            IF e2$ = "," THEN i = i - 1
            IF i = n THEN
                IF LEN(e$) THEN e$ = e$ + sp + e2$ ELSE e$ = e2$
            END IF
            GOTO fieldgotfname
        END IF
        IF LEN(e$) THEN e$ = e$ + sp + e2$ ELSE e$ = e2$
    NEXT
    GOTO fielderror
    fieldgotfname:
    IF LEN(e$) = 0 THEN GOTO fielderror
    'evaluate it to check it is a STRING
    e$ = fixoperationorder(e$)
    IF Error_Happened THEN GOTO errmes
    l$ = l$ + tlayout$
    e$ = evaluate(e$, typ)
    IF Error_Happened THEN GOTO errmes
    IF (typ AND ISSTRING) = 0 THEN GOTO fielderror
    IF typ AND ISFIXEDLENGTH THEN a$ = "Fixed length strings cannot be used in a FIELD statement": GOTO errmes
    IF (typ AND ISREFERENCE) = 0 THEN GOTO fielderror
    e$ = refer(e$, typ, 0)
    IF Error_Happened THEN GOTO errmes

    IF i < n THEN
        i = i + 1
        e$ = getelement(a$, i)
        IF e$ <> "," THEN a$ = "Expected ,": GOTO errmes
        l$ = l$ + sp2 + "," + sp
        i = i + 1
        GOTO fieldnext
    END IF

    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    GOTO finishedline

    fielderror: a$ = "Expected FIELD #filenumber, characters AS variable$, ...": GOTO errmes
END IF


'1=IF (awaiting END IF)
'2=FOR (awaiting NEXT)
'3=DO (awaiting LOOP [UNTIL|WHILE param])
'4=DO WHILE/UNTIL (awaiting LOOP)
'5=WHILE (awaiting WEND)

IF n = 2 THEN
    IF firstelement$ = "EXIT" THEN

        l$ = SCase$("Exit") + sp

        IF secondelement$ = "DO" THEN
            'scan backwards until previous control level reached
            l$ = l$ + SCase$("Do")
            FOR i = controllevel TO 1 STEP -1
                t = controltype(i)
                IF t = 3 OR t = 4 THEN
                    IrE "jmp ~W" + str2$(controlid(i)) + ".X"
                    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
                    GOTO finishedline
                END IF
            NEXT
            a$ = "EXIT DO without DO": GOTO errmes
        END IF

        IF secondelement$ = "FOR" THEN
            'scan backwards until previous control level reached
            l$ = l$ + SCase$("For")
            FOR i = controllevel TO 1 STEP -1
                t = controltype(i)
                IF t = 2 THEN
                    IrE "jmp ~F" + str2$(controlid(i)) + ".X"
                    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
                    GOTO finishedline
                END IF
            NEXT
            a$ = "EXIT FOR without FOR": GOTO errmes
        END IF

        IF secondelement$ = "WHILE" THEN
            'scan backwards until previous control level reached
            l$ = l$ + SCase$("While")
            FOR i = controllevel TO 1 STEP -1
                t = controltype(i)
                IF t = 5 THEN
                    IrE "jmp ~W" + str2$(controlid(i)) + ".X"
                    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
                    GOTO finishedline
                END IF
            NEXT
            a$ = "EXIT WHILE without WHILE": GOTO errmes
        END IF

        IF secondelement$ = "SELECT" THEN
            'scan backwards until previous control level reached
            l$ = l$ + SCase$("Select")
            FOR i = controllevel TO 1 STEP -1
                t = controltype(i)
                IF t = 18 OR t = 19 THEN 'CASE/CASE ELSE
                IrE "jmp ~S" + str2$(controlid(i - 1)) + ".E"
                layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
                GOTO finishedline
            END IF
        NEXT
        a$ = "EXIT SELECT without SELECT": GOTO errmes
    END IF

    IF secondelement$ = "CASE" THEN
        'scan backwards until previous control level reached
        l$ = l$ + SCase$("Case")
        FOR i = controllevel TO 1 STEP -1
            t = controltype(i)
            IF t = 18 THEN 'CASE
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishedline
        ELSEIF t = 19 THEN 'CASE ELSE
            IrE "jmp ~S" + str2$(controlid(i - 1)) + ".E"
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishedline
        END IF
    NEXT
    a$ = "EXIT CASE without CASE": GOTO errmes
END IF

END IF
END IF


'ON PEN / ON UEVENT / ON COM(n) GOSUB label: a light pen, a user routine and a serial port
'raise no event here, so the statement only has to be well formed and name a label
IF n >= 2 THEN
    IF firstelement$ = "ON" AND (secondelement$ = "PEN" OR secondelement$ = "UEVENT" OR secondelement$ = "COM") THEN
        i = 3
        IF secondelement$ = "PEN" THEN l$ = SCase$("On" + sp + "Pen") + sp
        IF secondelement$ = "UEVENT" THEN l$ = SCase$("On" + sp + "UEvent") + sp
        IF secondelement$ = "COM" THEN
            IF i > n THEN a$ = "Expected (": GOTO errmes
            IF getelement$(ca$, i) <> "(" THEN a$ = "Expected (": GOTO errmes
            B = 0
            e2$ = ""
            x = i
            FOR i = x TO n
                e$ = getelement$(ca$, i)
                IF e$ = "(" THEN B = B + 1
                IF e$ = ")" THEN B = B - 1
                IF B = 0 THEN EXIT FOR
                IF i > x THEN
                    IF LEN(e2$) THEN e2$ = e2$ + sp + e$ ELSE e2$ = e$
                END IF
            NEXT
            IF B <> 0 OR e2$ = "" THEN a$ = "Expected COM(port)": GOTO errmes
            e$ = fixoperationorder$(e2$): IF Error_Happened THEN GOTO errmes
            l$ = SCase$("On" + sp + "Com") + sp2 + "(" + sp2 + tlayout$ + sp2 + ")" + sp
            e$ = evaluatetotyp(e$, 32&): IF Error_Happened THEN GOTO errmes
            i = i + 1
        END IF
        IF i > n THEN a$ = "Expected GOSUB": GOTO errmes
        IF getelement$(a$, i) <> "GOSUB" THEN a$ = "Expected GOSUB": GOTO errmes
        i = i + 1
        IF i <> n THEN a$ = "Expected linenumber/label": GOTO errmes
        a2$ = getelement$(ca$, i)
        IF validlabel(a2$) = 0 THEN a$ = "Invalid label": GOTO errmes
        tlayout$ = a2$
        v = HashFind(a2$, HASHFLAG_LABEL, ignore, r)
        x = 1
        labchk60p:
        IF v THEN
            s = Labels(r).Scope
            IF s = 0 OR s = -1 THEN 'main scope?
                IF s = -1 THEN Labels(r).Scope = 0 'acquire scope
                x = 0 'already defined
                tlayout$ = RTRIM$(Labels(r).cn)
                Labels(r).Scope_Restriction = subfuncn
                Labels(r).Error_Line = linenumber
            ELSE
                IF v = 2 THEN v = HashFindCont(ignore, r): GOTO labchk60p
            END IF
        END IF
        IF x THEN
            'not seen yet: it must be defined in the main module by the end of the program
            nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
            Labels(nLabels) = Empty_Label
            HashAdd a2$, HASHFLAG_LABEL, nLabels
            r = nLabels
            Labels(r).State = 0
            Labels(r).cn = a2$
            Labels(r).Scope = 0
            Labels(r).Error_Line = linenumber
            Labels(r).Scope_Restriction = subfuncn
        END IF
        l$ = l$ + SCase$("GoSub") + sp + tlayout$
        IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$
        layoutdone = 1
        GOTO finishedline
    END IF
END IF

IF n >= 2 THEN
    IF firstelement$ = "ON" AND secondelement$ = "STRIG" THEN
        DEPENDENCY(DEPENDENCY_DEVICEINPUT) = 1
        i = 3
        IF i > n THEN a$ = "Expected (": GOTO errmes
        a2$ = getelement$(ca$, i): i = i + 1
        IF a2$ <> "(" THEN a$ = "Expected (": GOTO errmes
        l$ = SCase$("On" + sp + "Strig" + sp2 + "(")
        IF i > n THEN a$ = "Expected ...": GOTO errmes
        B = 0
        x = 0
        e2$ = ""
        e3$ = ""
        FOR i = i TO n
            e$ = getelement$(ca$, i)
            a = ASC(e$)
            IF a = 40 THEN B = B + 1
            IF a = 41 THEN B = B - 1
            IF B = -1 THEN GOTO onstriggotarg
            IF a = 44 AND B = 0 THEN
                x = x + 1
                IF x > 1 THEN a$ = "Expected )": GOTO errmes
                IF e2$ = "" THEN a$ = "Expected ... ,": GOTO errmes
                e3$ = e2$
                e2$ = ""
            ELSE
                IF LEN(e2$) THEN e2$ = e2$ + sp + e$ ELSE e2$ = e$
            END IF
        NEXT
        a$ = "Expected )": GOTO errmes
        onstriggotarg:
        IF e2$ = "" THEN a$ = "Expected ... )": GOTO errmes

        'sort scanned results
        IF LEN(e3$) THEN
            optI$ = e3$
            optController$ = e2$
            optPassed$ = "1"
        ELSE
            optI$ = e2$
            optController$ = "0"
            optPassed$ = "0"
        END IF

        'i
        e$ = fixoperationorder$(optI$): IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp2 + tlayout$
        e$ = evaluatetotyp(e$, 32&): IF Error_Happened THEN GOTO errmes

        'controller , passed
        IF optPassed$ = "1" THEN
            e$ = fixoperationorder$(optController$): IF Error_Happened THEN GOTO errmes
            l$ = l$ + sp2 + "," + sp + tlayout$
            e$ = evaluatetotyp(e$, 32&): IF Error_Happened THEN GOTO errmes
        ELSE
            e$ = optController$
        END IF

        l$ = l$ + sp2 + ")" + sp 'close brackets

        i = i + 1
        IF i > n THEN a$ = "Expected GOSUB/sub-name": GOTO errmes
        a2$ = getelement$(a$, i): i = i + 1
        onstrigid = onstrigid + 1

        IF a2$ = "GOSUB" THEN
            IF i > n THEN a$ = "Expected linenumber/label": GOTO errmes
            a2$ = getelement$(ca$, i): i = i + 1


            IF validlabel(a2$) = 0 THEN a$ = "Invalid label": GOTO errmes

            v = HashFind(a2$, HASHFLAG_LABEL, ignore, r)
            x = 1
            labchk60z:
            IF v THEN
                s = Labels(r).Scope
                IF s = 0 OR s = -1 THEN 'main scope?
                IF s = -1 THEN Labels(r).Scope = 0 'acquire scope
                x = 0 'already defined
                tlayout$ = RTRIM$(Labels(r).cn)
                Labels(r).Scope_Restriction = subfuncn
                Labels(r).Error_Line = linenumber
            ELSE
                IF v = 2 THEN v = HashFindCont(ignore, r): GOTO labchk60z
            END IF
        END IF
        IF x THEN
            'does not exist
            nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
            Labels(nLabels) = Empty_Label
            HashAdd a2$, HASHFLAG_LABEL, nLabels
            r = nLabels
            Labels(r).State = 0
            Labels(r).cn = a2$
            Labels(r).Scope = 0
            Labels(r).Error_Line = linenumber
            Labels(r).Scope_Restriction = subfuncn
        END IF 'x
        l$ = l$ + SCase$("GoSub") + sp + tlayout$
        IrOnStrig optI$, optController$, optPassed$, a2$


        IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$
        layoutdone = 1
        GOTO finishedline

    ELSE

        'establish whether sub a2$ exists using try
        x = 0
        try = findid(a2$)
        IF Error_Happened THEN GOTO errmes
        DO WHILE try
            IF id.subfunc = 2 THEN x = 1: EXIT DO
            IF try = 2 THEN findanotherid = 1: try = findid(a2$) ELSE try = 0
            IF Error_Happened THEN GOTO errmes
        LOOP
        IF x = 0 THEN a$ = "Expected GOSUB/sub": GOTO errmes

        l$ = l$ + RTRIM$(id.cn)

        onEvSubId = currentid

        IF id.args > 1 THEN a$ = "SUB requires more than one argument": GOTO errmes

        IF i > n THEN

            IF id.args = 1 THEN a$ = "Expected argument after SUB": GOTO errmes
            IrOnEventSub IrOnStrigHead$(optI$, optController$, optPassed$), onEvSubId, ""

        ELSE

            IF id.args = 0 THEN a$ = "SUB has no arguments": GOTO errmes

            t = CVL(id.arg)
            B = t AND 511
            IF B = 0 OR (t AND ISARRAY) <> 0 OR (t AND ISFLOAT) <> 0 OR (t AND ISSTRING) <> 0 OR (t AND ISOFFSETINBITS) <> 0 THEN a$ = "Only SUB arguments of integer-type allowed": GOTO errmes

            e$ = getelements$(ca$, i, n)
            IrOnEventSub IrOnStrigHead$(optI$, optController$, optPassed$), onEvSubId, e$
            e$ = fixoperationorder$(e$)
            IF Error_Happened THEN GOTO errmes
            l$ = l$ + sp + tlayout$
            e$ = evaluatetotyp(e$, INTEGER64TYPE - ISPOINTER)
            IF Error_Happened THEN GOTO errmes

        END IF

        IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$
        layoutdone = 1
        GOTO finishedline
    END IF

END IF
END IF


'PLAY event trapping: PLAY {ON|OFF|STOP} and ON PLAY(n) GOSUB label (QBasic statements). The
'handler runs when the background music queue drops below n notes while trapping is on.
IF n = 2 AND firstelement$ = "PLAY" THEN
    IF secondelement$ = "ON" OR secondelement$ = "OFF" OR secondelement$ = "STOP" THEN
        l$ = SCase$("Play") + sp + SCase$(LEFT$(secondelement$, 1) + LCASE$(MID$(secondelement$, 2)))
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        IrPlayEvent secondelement$
        GOTO finishedline
    END IF
END IF
IF n >= 2 THEN
    IF firstelement$ = "ON" AND secondelement$ = "PLAY" THEN
        IF n < 7 THEN a$ = "Expected ON PLAY(n) GOSUB label": GOTO errmes
        IF getelement$(a$, 3) <> "(" THEN a$ = "Expected ON PLAY(n) GOSUB label": GOTO errmes
        B = 0: e$ = ""
        FOR i = 4 TO n
            e2$ = getelement$(ca$, i)
            IF e2$ = "(" THEN B = B + 1
            IF e2$ = ")" THEN
                IF B = 0 THEN EXIT FOR
                B = B - 1
            END IF
            IF LEN(e$) THEN e$ = e$ + sp + e2$ ELSE e$ = e2$
        NEXT
        IF e$ = "" OR i + 2 <> n THEN a$ = "Expected ON PLAY(n) GOSUB label": GOTO errmes
        IF getelement$(a$, i + 1) <> "GOSUB" THEN a$ = "Expected ON PLAY(n) GOSUB label": GOTO errmes
        onPlayCount$ = e$
        e$ = fixoperationorder$(e$)
        IF Error_Happened THEN GOTO errmes
        l$ = SCase$("On" + sp + "Play" + sp2 + "(") + sp2 + tlayout$ + sp2 + ")" + sp + SCase$("GoSub")
        e$ = evaluatetotyp(e$, 32&)
        IF Error_Happened THEN GOTO errmes
        a2$ = getelement$(ca$, n)
        IF validlabel(a2$) = 0 THEN a$ = "Invalid label": GOTO errmes
        v = HashFind(a2$, HASHFLAG_LABEL, ignore, r)
        x = 1
        labchkonplay:
        IF v THEN
            s = Labels(r).Scope
            IF s = 0 OR s = -1 THEN 'main scope?
                IF s = -1 THEN Labels(r).Scope = 0 'acquire scope
                x = 0 'already defined
                Labels(r).Scope_Restriction = subfuncn
                Labels(r).Error_Line = linenumber
            ELSE
                IF v = 2 THEN v = HashFindCont(ignore, r): GOTO labchkonplay
            END IF
        END IF
        IF x THEN
            'does not exist yet
            nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
            Labels(nLabels) = Empty_Label
            HashAdd a2$, HASHFLAG_LABEL, nLabels
            r = nLabels
            Labels(r).State = 0
            Labels(r).cn = a2$
            Labels(r).Scope = 0
            Labels(r).Error_Line = linenumber
            Labels(r).Scope_Restriction = subfuncn
        END IF
        l$ = l$ + sp + a2$
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        IrOnPlay onPlayCount$, a2$
        GOTO finishedline
    END IF
END IF

IF n >= 2 THEN
    IF firstelement$ = "ON" AND secondelement$ = "TIMER" THEN
        i = 3
        IF i > n THEN a$ = "Expected (": GOTO errmes
        a2$ = getelement$(ca$, i): i = i + 1
        IF a2$ <> "(" THEN a$ = "Expected (": GOTO errmes
        l$ = SCase$("On" + sp + "Timer" + sp2 + "(")
        IF i > n THEN a$ = "Expected ...": GOTO errmes
        B = 0
        x = 0
        e2$ = ""
        e3$ = ""
        FOR i = i TO n
            e$ = getelement$(ca$, i)
            a = ASC(e$)
            IF a = 40 THEN B = B + 1
            IF a = 41 THEN B = B - 1
            IF B = -1 THEN GOTO ontimgotarg
            IF a = 44 AND B = 0 THEN
                x = x + 1
                IF x > 1 THEN a$ = "Expected )": GOTO errmes
                IF e2$ = "" THEN a$ = "Expected ... ,": GOTO errmes
                e3$ = e2$
                e2$ = ""
            ELSE
                IF LEN(e2$) THEN e2$ = e2$ + sp + e$ ELSE e2$ = e$
            END IF
        NEXT
        a$ = "Expected )": GOTO errmes
        ontimgotarg:
        IF e2$ = "" THEN a$ = "Expected ... )": GOTO errmes
        'i
        IF LEN(e3$) THEN
            e$ = fixoperationorder$(e3$)
            IF Error_Happened THEN GOTO errmes
            l$ = l$ + sp2 + tlayout$ + "," + sp
            e$ = evaluatetotyp(e$, 32&)
            IF Error_Happened THEN GOTO errmes
        ELSE
            l$ = l$ + sp2
        END IF
        'sec
        e$ = fixoperationorder$(e2$)
        IF Error_Happened THEN GOTO errmes
        l$ = l$ + tlayout$ + sp2 + ")" + sp
        e$ = evaluatetotyp(e$, DOUBLETYPE - ISPOINTER)
        IF Error_Happened THEN GOTO errmes
        i = i + 1
        IF i > n THEN a$ = "Expected GOSUB/sub-name": GOTO errmes
        a2$ = getelement$(a$, i): i = i + 1
        ontimerid = ontimerid + 1

        IF a2$ = "GOSUB" THEN
            IF i > n THEN a$ = "Expected linenumber/label": GOTO errmes
            a2$ = getelement$(ca$, i): i = i + 1


            IF validlabel(a2$) = 0 THEN a$ = "Invalid label": GOTO errmes

            v = HashFind(a2$, HASHFLAG_LABEL, ignore, r)
            x = 1
            labchk60:
            IF v THEN
                s = Labels(r).Scope
                IF s = 0 OR s = -1 THEN 'main scope?
                IF s = -1 THEN Labels(r).Scope = 0 'acquire scope
                x = 0 'already defined
                tlayout$ = RTRIM$(Labels(r).cn)
                Labels(r).Scope_Restriction = subfuncn
                Labels(r).Error_Line = linenumber
            ELSE
                IF v = 2 THEN v = HashFindCont(ignore, r): GOTO labchk60
            END IF
        END IF
        IF x THEN
            'does not exist
            nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
            Labels(nLabels) = Empty_Label
            HashAdd a2$, HASHFLAG_LABEL, nLabels
            r = nLabels
            Labels(r).State = 0
            Labels(r).cn = a2$
            Labels(r).Scope = 0
            Labels(r).Error_Line = linenumber
            Labels(r).Scope_Restriction = subfuncn
        END IF 'x
        l$ = l$ + SCase$("GoSub") + sp + tlayout$
        IrOnTimer e3$, e2$, a2$


        'call validlabel (to validate the label) [see goto]
        'increment ontimerid
        'use ontimerid to generate the jumper routine
        'etc.


        IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$
        layoutdone = 1
        GOTO finishedline
    ELSE

        'establish whether sub a2$ exists using try
        x = 0
        try = findid(a2$)
        IF Error_Happened THEN GOTO errmes
        DO WHILE try
            IF id.subfunc = 2 THEN x = 1: EXIT DO
            IF try = 2 THEN findanotherid = 1: try = findid(a2$) ELSE try = 0
            IF Error_Happened THEN GOTO errmes
        LOOP
        IF x = 0 THEN a$ = "Expected GOSUB/sub": GOTO errmes

        l$ = l$ + RTRIM$(id.cn)

        onEvSubId = currentid

        IF id.args > 1 THEN a$ = "SUB requires more than one argument": GOTO errmes

        IF i > n THEN

            IF id.args = 1 THEN a$ = "Expected argument after SUB": GOTO errmes
            IrOnEventSub IrOnTimerHead$(e3$, e2$), onEvSubId, ""

        ELSE

            IF id.args = 0 THEN a$ = "SUB has no arguments": GOTO errmes

            t = CVL(id.arg)
            B = t AND 511
            IF B = 0 OR (t AND ISARRAY) <> 0 OR (t AND ISFLOAT) <> 0 OR (t AND ISSTRING) <> 0 OR (t AND ISOFFSETINBITS) <> 0 THEN a$ = "Only SUB arguments of integer-type allowed": GOTO errmes

            e$ = getelements$(ca$, i, n)
            IrOnEventSub IrOnTimerHead$(e3$, e2$), onEvSubId, e$
            e$ = fixoperationorder$(e$)
            IF Error_Happened THEN GOTO errmes
            l$ = l$ + sp + tlayout$
            e$ = evaluatetotyp(e$, INTEGER64TYPE - ISPOINTER)
            IF Error_Happened THEN GOTO errmes

        END IF

        IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$
        layoutdone = 1
        GOTO finishedline
    END IF

END IF
END IF


IF n >= 2 THEN
    IF firstelement$ = "ON" AND secondelement$ = "KEY" THEN
        i = 3
        IF i > n THEN a$ = "Expected (": GOTO errmes
        a2$ = getelement$(ca$, i): i = i + 1
        IF a2$ <> "(" THEN a$ = "Expected (": GOTO errmes
        l$ = SCase$("On" + sp + "Key" + sp2 + "(")
        IF i > n THEN a$ = "Expected ...": GOTO errmes
        B = 0
        x = 0
        e2$ = ""
        FOR i = i TO n
            e$ = getelement$(ca$, i)
            a = ASC(e$)


            IF a = 40 THEN B = B + 1
            IF a = 41 THEN B = B - 1
            IF B = -1 THEN EXIT FOR
            IF LEN(e2$) THEN e2$ = e2$ + sp + e$ ELSE e2$ = e$
        NEXT
        IF i = n + 1 THEN a$ = "Expected )": GOTO errmes
        IF e2$ = "" THEN a$ = "Expected ... )": GOTO errmes

        e$ = fixoperationorder$(e2$)
        IF Error_Happened THEN GOTO errmes
        l$ = l$ + tlayout$ + sp2 + ")" + sp
        e$ = evaluatetotyp(e$, DOUBLETYPE - ISPOINTER)
        IF Error_Happened THEN GOTO errmes

        i = i + 1
        IF i > n THEN a$ = "Expected GOSUB/sub-name": GOTO errmes
        a2$ = getelement$(a$, i): i = i + 1
        onkeyid = onkeyid + 1

        IF a2$ = "GOSUB" THEN
            IF i > n THEN a$ = "Expected linenumber/label": GOTO errmes
            a2$ = getelement$(ca$, i): i = i + 1


            IF validlabel(a2$) = 0 THEN a$ = "Invalid label": GOTO errmes

            v = HashFind(a2$, HASHFLAG_LABEL, ignore, r)
            x = 1
            labchk61:
            IF v THEN
                s = Labels(r).Scope
                IF s = 0 OR s = -1 THEN 'main scope?
                IF s = -1 THEN Labels(r).Scope = 0 'acquire scope
                x = 0 'already defined
                tlayout$ = RTRIM$(Labels(r).cn)
                Labels(r).Scope_Restriction = subfuncn
                Labels(r).Error_Line = linenumber
            ELSE
                IF v = 2 THEN v = HashFindCont(ignore, r): GOTO labchk61
            END IF
        END IF
        IF x THEN
            'does not exist
            nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
            Labels(nLabels) = Empty_Label
            HashAdd a2$, HASHFLAG_LABEL, nLabels
            r = nLabels
            Labels(r).State = 0
            Labels(r).cn = a2$
            Labels(r).Scope = 0
            Labels(r).Error_Line = linenumber
            Labels(r).Scope_Restriction = subfuncn
        END IF 'x
        l$ = l$ + SCase$("GoSub") + sp + tlayout$
        IrOnKey e2$, a2$


        IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$
        layoutdone = 1
        GOTO finishedline
    ELSE

        'establish whether sub a2$ exists using try
        x = 0
        try = findid(a2$)
        IF Error_Happened THEN GOTO errmes
        DO WHILE try
            IF id.subfunc = 2 THEN x = 1: EXIT DO
            IF try = 2 THEN findanotherid = 1: try = findid(a2$) ELSE try = 0
            IF Error_Happened THEN GOTO errmes
        LOOP
        IF x = 0 THEN a$ = "Expected GOSUB/sub": GOTO errmes

        l$ = l$ + RTRIM$(id.cn)

        onEvSubId = currentid

        IF id.args > 1 THEN a$ = "SUB requires more than one argument": GOTO errmes

        IF i > n THEN

            IF id.args = 1 THEN a$ = "Expected argument after SUB": GOTO errmes
            IrOnEventSub IrOnKeyHead$(e2$), onEvSubId, ""

        ELSE

            IF id.args = 0 THEN a$ = "SUB has no arguments": GOTO errmes

            t = CVL(id.arg)
            B = t AND 511
            IF B = 0 OR (t AND ISARRAY) <> 0 OR (t AND ISFLOAT) <> 0 OR (t AND ISSTRING) <> 0 OR (t AND ISOFFSETINBITS) <> 0 THEN a$ = "Only SUB arguments of integer-type allowed": GOTO errmes

            e$ = getelements$(ca$, i, n)
            IrOnEventSub IrOnKeyHead$(e2$), onEvSubId, e$
            e$ = fixoperationorder$(e$)
            IF Error_Happened THEN GOTO errmes
            l$ = l$ + sp + tlayout$
            e$ = evaluatetotyp(e$, INTEGER64TYPE - ISPOINTER)
            IF Error_Happened THEN GOTO errmes

        END IF

        IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$
        layoutdone = 1
        GOTO finishedline
    END IF

END IF
END IF


'SHARED (SUB)
IF n >= 1 THEN
    IF firstelement$ = "SHARED" THEN
        IF n = 1 THEN a$ = "Expected SHARED ...": GOTO errmes
        i = 2
        IF subfuncn = 0 THEN a$ = "SHARED must be used within a SUB/FUNCTION": GOTO errmes


        l$ = SCase$("Shared")
        subfuncshr:

        'get variable name
        n$ = getelement$(ca$, i): i = i + 1

        IF n$ = "" THEN a$ = "Expected SHARED variable-name or SHARED AS type variable-list": GOTO errmes

        IF UCASE$(n$) <> "AS" THEN
            'traditional dim syntax for SHARED
            newSharedSyntax = 0
            s$ = removesymbol(n$)
            IF Error_Happened THEN GOTO errmes
            l2$ = s$ 'either symbol or nothing

            'array?
            a = 0
            IF getelement$(a$, i) = "(" THEN
                IF getelement$(a$, i + 1) <> ")" THEN a$ = "Expected ()": GOTO errmes
                i = i + 2
                a = 1
                l2$ = l2$ + sp2 + "(" + sp2 + ")"
            END IF

            method = 1

            'specific type?
            t$ = ""
            ts$ = ""
            t3$ = ""
            IF getelement$(a$, i) = "AS" THEN
                l2$ = l2$ + sp + SCase$("As")
                getshrtyp:
                i = i + 1
                t2$ = getelement$(a$, i)
                IF t2$ <> "," AND t2$ <> "" THEN
                    IF t$ = "" THEN t$ = t2$ ELSE t$ = t$ + " " + t2$
                    IF t3$ = "" THEN t3$ = t2$ ELSE t3$ = t3$ + sp + t2$
                    GOTO getshrtyp
                END IF
                IF t$ = "" THEN a$ = "Expected AS type": GOTO errmes

                t = typname2typ(t$)
                IF Error_Happened THEN GOTO errmes
                IF t AND ISINCONVENTIONALMEMORY THEN t = t - ISINCONVENTIONALMEMORY
                IF t AND ISPOINTER THEN t = t - ISPOINTER
                IF t AND ISREFERENCE THEN t = t - ISREFERENCE
                tsize = typname2typsize
                method = 0
                IF (t AND ISUDT) = 0 THEN
                    ts$ = type2symbol$(t$)
                    l2$ = l2$ + sp + SCase2$(t3$)
                ELSE
                    t3$ = RTRIM$(udtxcname(t AND 511))
                    IF RTRIM$(udtxcname(t AND 511)) = "_MEM" AND UCASE$(t$) = "MEM" AND qbnexprefix_set = 1 THEN
                        t3$ = MID$(RTRIM$(udtxcname(t AND 511)), 2)
                    END IF
                    l2$ = l2$ + sp + t3$
                END IF
                IF Error_Happened THEN GOTO errmes

            END IF 'as

            IF LEN(s$) <> 0 AND LEN(t$) <> 0 THEN a$ = "Expected symbol or AS type after variable name": GOTO errmes

            'no symbol of type specified, apply default
            IF s$ = "" AND t$ = "" THEN
                IF LEFT$(n$, 1) = "_" THEN v = 27 ELSE v = ASC(UCASE$(n$)) - 64
                s$ = defineextaz(v)
            END IF

            NormalSharedBlock:
            'switch to main module
            oldsubfunc$ = subfunc$
            subfunc$ = ""

            'use 'try' to locate the variable (if it already exists)
            n2$ = n$ + s$ + ts$ 'note: either ts$ or s$ will exist unless it is a UDT
            try = findid(n2$)
            IF Error_Happened THEN GOTO errmes
            DO WHILE try
                IF a THEN
                    'an array

                    IF id.arraytype THEN
                        IF LEN(t$) = 0 THEN GOTO shrfound
                        t2 = id.arraytype: t2size = id.tsize
                        IF t2 AND ISINCONVENTIONALMEMORY THEN t2 = t2 - ISINCONVENTIONALMEMORY
                        IF t2 AND ISPOINTER THEN t2 = t2 - ISPOINTER
                        IF t2 AND ISREFERENCE THEN t2 = t2 - ISREFERENCE
                        IF t = t2 AND tsize = t2size THEN GOTO shrfound
                    END IF

                ELSE
                    'not an array

                    IF id.t THEN
                        IF LEN(t$) = 0 THEN GOTO shrfound
                        t2 = id.t: t2size = id.tsize
                        IF t2 AND ISINCONVENTIONALMEMORY THEN t2 = t2 - ISINCONVENTIONALMEMORY
                        IF t2 AND ISPOINTER THEN t2 = t2 - ISPOINTER
                        IF t2 AND ISREFERENCE THEN t2 = t2 - ISREFERENCE


                        IF t = t2 AND tsize = t2size THEN GOTO shrfound
                    END IF

                END IF

                IF try = 2 THEN findanotherid = 1: try = findid(n2$) ELSE try = 0
                IF Error_Happened THEN GOTO errmes
            LOOP
            'unknown variable
            IF a THEN a$ = "Array '" + n$ + "' not defined": GOTO errmes
            'create variable
            IF LEN(s$) THEN typ$ = s$ ELSE typ$ = t$
            IF optionexplicit THEN a$ = "Variable '" + n$ + "' (" + symbol2fulltypename$(typ$) + ") not defined": GOTO errmes
            bypassNextVariable = -1
            retval = dim2(n$, typ$, method, "")
            manageVariableList "", vWatchNewVariable$, 0, 2
            IF Error_Happened THEN GOTO errmes
            'note: variable created!

            shrfound:
            IF newSharedSyntax = 0 THEN
                l$ = l$ + sp + RTRIM$(id.cn) + l2$
            ELSE
                IF sharedAsLayoutAdded = 0 THEN
                    sharedAsLayoutAdded = -1
                    l$ = l$ + l2$ + sp$ + RTRIM$(id.cn) + l3$
                ELSE
                    l$ = l$ + sp$ + RTRIM$(id.cn) + l3$
                END IF
            END IF

            IF (ids(currentid).share AND 2) = 0 THEN tempSharedIds$ = tempSharedIds$ + MKL$(currentid)
            ids(currentid).share = ids(currentid).share OR 2: idMarkGen = idMarkGen + 1 'set as temporarily shared

            'method must apply to the current sub/function regardless of how the variable was defined in 'main'
            lmay = LEN(RTRIM$(id.mayhave)): lmust = LEN(RTRIM$(id.musthave))
            IF lmay <> 0 OR lmust <> 0 THEN
                IF (method = 1 AND lmust = 0) OR (method = 0 AND lmay = 0) THEN
                    revertmaymusthaven = revertmaymusthaven + 1
                    revertmaymusthave(revertmaymusthaven) = currentid
                    SWAP ids(currentid).musthave, ids(currentid).mayhave
                END IF
            END IF

            'switch back to sub/func
            subfunc$ = oldsubfunc$

            IF newSharedSyntax THEN RETURN

            IF getelement$(a$, i) = "," THEN i = i + 1: l$ = l$ + sp2 + ",": GOTO subfuncshr
            IF getelement$(a$, i) <> "" THEN a$ = "Expected ,": GOTO errmes

            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishedline
        ELSE
            'new dim syntax for SHARED!
            i = i - 1 'relocate back to "AS"

            'estabilish the data type:
            t$ = ""
            ts$ = ""
            t3$ = ""
            n$ = ""
            previousElement$ = ""
            l2$ = sp + SCase$("As")
            sharedAsLayoutAdded = 0
            getshrtyp2:
            i = i + 1
            t2$ = getelement$(a$, i)
            IF t2$ <> "," AND t2$ <> "(" AND t2$ <> "" THEN
                'get first variable name
                n$ = getelement$(ca$, i)

                IF LEN(previousElement$) THEN
                    IF t$ = "" THEN t$ = previousElement$ ELSE t$ = t$ + " " + previousElement$
                    IF t3$ = "" THEN t3$ = previousElement$ ELSE t3$ = t3$ + sp + previousElement$
                END IF
                previousElement$ = t2$
                GOTO getshrtyp2
            END IF
            IF t$ = "" THEN a$ = "Expected SHARED AS type variable-list or SHARED variable-name AS type": GOTO errmes

            t = typname2typ(t$)
            IF Error_Happened THEN GOTO errmes
            IF t AND ISINCONVENTIONALMEMORY THEN t = t - ISINCONVENTIONALMEMORY
            IF t AND ISPOINTER THEN t = t - ISPOINTER
            IF t AND ISREFERENCE THEN t = t - ISREFERENCE
            tsize = typname2typsize
            method = 0
            IF (t AND ISUDT) = 0 THEN
                ts$ = type2symbol$(t$)
                l2$ = l2$ + sp + SCase2$(t3$)
            ELSE
                t3$ = RTRIM$(udtxcname(t AND 511))
                IF RTRIM$(udtxcname(t AND 511)) = "_MEM" AND UCASE$(t$) = "MEM" AND qbnexprefix_set = 1 THEN
                    t3$ = MID$(RTRIM$(udtxcname(t AND 511)), 2)
                END IF
                l2$ = l2$ + sp + t3$
            END IF
            IF Error_Happened THEN GOTO errmes

            subfuncshr2:
            s$ = removesymbol(n$)
            IF Error_Happened THEN GOTO errmes
            IF s$ <> "" THEN
                a$ = "Cannot use type symbol with SHARED AS type variable-list (" + s$ + ")"
                GOTO errmes
            END IF

            'array?
            a = 0
            l3$ = ""
            IF getelement$(a$, i) = "(" THEN
                IF getelement$(a$, i + 1) <> ")" THEN a$ = "Expected ()": GOTO errmes
                i = i + 2
                a = 1
                l3$ = sp2 + "(" + sp2 + ")"
            END IF

            newSharedSyntax = -1
            GOSUB NormalSharedBlock
            newSharedSyntax = 0

            IF getelement$(a$, i) = "," THEN
                i = i + 1
                l$ = l$ + sp2 + ","

                'get next variable name
                n$ = getelement$(ca$, i): i = i + 1
                GOTO subfuncshr2
            END IF
            IF getelement$(a$, i) <> "" THEN a$ = "Expected ,": GOTO errmes

            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishedline
        END IF
    END IF
END IF

'EXIT SUB/FUNCTION
IF n = 2 THEN
    IF firstelement$ = "EXIT" THEN
        sf = 0
        IF secondelement$ = "FUNCTION" THEN sf = 1
        IF secondelement$ = "SUB" THEN sf = 2
        IF sf THEN

            IF LEN(subfunc) = 0 THEN a$ = "EXIT " + secondelement$ + " must be used within a " + secondelement$: GOTO errmes
            IF (sf = 2) <> (LEFT$(subfunc, 4) = "SUB_") THEN a$ = "EXIT " + secondelement$ + " must be used within a " + secondelement$: GOTO errmes

            IrE "jmp ~EXIT"
            IF LEFT$(subfunc, 4) = "SUB_" THEN secondelement$ = SCase$("Sub") ELSE secondelement$ = SCase$("Function")
            l$ = SCase$("Exit") + sp + secondelement$
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishedline
        END IF
    END IF
END IF


'_ECHO checking
IF firstelement$ = "_ECHO" OR (firstelement$ = "ECHO" AND qbnexprefix_set = 1) THEN
    IF Console = 0 THEN
        a$ = qbnexprefix$ + "ECHO requires $CONSOLE or $CONSOLE:ONLY to be set first": GOTO errmes
    END IF
END IF


'ASC statement (fully inline)
IF n >= 1 THEN
    IF firstelement$ = "ASC" THEN
        IF getelement$(a$, 2) <> "(" THEN a$ = "Expected ( after ASC": GOTO errmes

        'calculate 3 parts
        useposition = 0
        part = 1
        i = 3
        a3$ = ""
        stringvariable$ = ""
        position$ = ""
        B = 0
        DO

            IF i > n THEN 'got part 3
            IF part <> 3 OR LEN(a3$) = 0 THEN a$ = "Expected ASC ( ... , ... ) = ...": GOTO errmes
            expression$ = a3$
            EXIT DO
        END IF

        a2$ = getelement$(ca$, i)
        IF a2$ = "(" THEN B = B + 1
        IF a2$ = ")" THEN B = B - 1

        IF B = -1 THEN

            IF part = 1 THEN 'eg. ASC(a$)=65
            IF getelement$(a$, i + 1) <> "=" THEN a$ = "Expected =": GOTO errmes
            stringvariable$ = a3$
            position$ = "1"
            part = 3: a3$ = "": i = i + 1: GOTO ascgotpart
        END IF

        IF part = 2 THEN 'eg. ASC(a$,i)=65
        IF getelement$(a$, i + 1) <> "=" THEN a$ = "Expected =": GOTO errmes
        useposition = 1
        position$ = a3$
        part = 3: a3$ = "": i = i + 1: GOTO ascgotpart
    END IF

    'fall through, already in part 3

END IF

IF a2$ = "," AND B = 0 THEN
    IF part = 1 THEN stringvariable$ = a3$: part = 2: a3$ = "": GOTO ascgotpart
END IF

IF LEN(a3$) THEN a3$ = a3$ + sp + a2$ ELSE a3$ = a2$
ascgotpart:
i = i + 1
LOOP
IF LEN(stringvariable$) = 0 OR LEN(position$) = 0 THEN a$ = "Expected ASC ( ... , ... ) = ...": GOTO errmes

'validate stringvariable$
stringvariable$ = fixoperationorder$(stringvariable$)
IF Error_Happened THEN GOTO errmes
l$ = SCase$("Asc") + sp2 + "(" + sp2 + tlayout$

e$ = evaluate(stringvariable$, sourcetyp)
IF Error_Happened THEN GOTO errmes
IF (sourcetyp AND ISREFERENCE) = 0 OR (sourcetyp AND ISSTRING) = 0 THEN a$ = "Expected ASC ( string-variable , ...": GOTO errmes
stringvariable$ = evaluatetotyp(stringvariable$, ISSTRING)
IF Error_Happened THEN GOTO errmes


IF position$ = "1" THEN
    IF useposition THEN l$ = l$ + sp2 + "," + sp + "1" + sp2 + ")" + sp + "=" ELSE l$ = l$ + sp2 + ")" + sp + "="

    e$ = fixoperationorder$(expression$)
    IF Error_Happened THEN GOTO errmes
    l$ = l$ + sp + tlayout$
    e$ = evaluatetotyp(e$, 32&)
    IF Error_Happened THEN GOTO errmes

ELSE

    e$ = fixoperationorder$(position$)
    IF Error_Happened THEN GOTO errmes
    l$ = l$ + sp2 + "," + sp + tlayout$ + sp2 + ")" + sp + "="
    e$ = evaluatetotyp(e$, 32&)
    IF Error_Happened THEN GOTO errmes
    e$ = fixoperationorder$(expression$)
    IF Error_Happened THEN GOTO errmes
    l$ = l$ + sp + tlayout$
    e$ = evaluatetotyp(e$, 32&)
    IF Error_Happened THEN GOTO errmes

END IF
layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
GOTO finishedline
END IF
END IF


'MID$ statement
IF n >= 1 THEN
    IF firstelement$ = "MID$" THEN
        IF getelement$(a$, 2) <> "(" THEN a$ = "Expected ( after MID$": GOTO errmes
        'calculate 4 parts
        length$ = ""
        part = 1
        i = 3
        a3$ = ""
        stringvariable$ = ""
        start$ = ""
        B = 0
        DO
            IF i > n THEN
                IF part <> 4 OR a3$ = "" THEN a$ = "Expected MID$(...)=...": GOTO errmes
                stringexpression$ = a3$
                EXIT DO
            END IF
            a2$ = getelement$(ca$, i)
            IF a2$ = "(" THEN B = B + 1
            IF a2$ = ")" THEN B = B - 1
            IF B = -1 THEN
                IF part = 2 THEN
                    IF getelement$(a$, i + 1) <> "=" THEN a$ = "Expected = after )": GOTO errmes
                    start$ = a3$: part = 4: a3$ = "": i = i + 1: GOTO midgotpart
                END IF
                IF part = 3 THEN
                    IF getelement$(a$, i + 1) <> "=" THEN a$ = "Expected = after )": GOTO errmes
                    IF a3$ = "" THEN a$ = "Omit , before ) if omitting length in MID$ statement": GOTO errmes
                    length$ = a3$: part = 4: a3$ = "": i = i + 1: GOTO midgotpart
                END IF
            END IF
            IF a2$ = "," AND B = 0 THEN
                IF part = 1 THEN stringvariable$ = a3$: part = 2: a3$ = "": GOTO midgotpart
                IF part = 2 THEN start$ = a3$: part = 3: a3$ = "": GOTO midgotpart
            END IF
            IF LEN(a3$) THEN a3$ = a3$ + sp + a2$ ELSE a3$ = a2$
            midgotpart:
            i = i + 1
        LOOP
        IF stringvariable$ = "" THEN a$ = "Syntax error - first parameter must be a string variable/array-element": GOTO errmes
        IF start$ = "" THEN a$ = "Syntax error - second parameter not optional": GOTO errmes
        'check if it is a valid source string
        stringvariable$ = fixoperationorder$(stringvariable$)
        IF Error_Happened THEN GOTO errmes
        l$ = SCase$("Mid$") + sp2 + "(" + sp2 + tlayout$
        e$ = evaluate(stringvariable$, sourcetyp)
        IF Error_Happened THEN GOTO errmes
        IF (sourcetyp AND ISREFERENCE) = 0 OR (sourcetyp AND ISSTRING) = 0 THEN a$ = "MID$ expects a string variable/array-element as its first argument": GOTO errmes
        stringvariable$ = evaluatetotyp(stringvariable$, ISSTRING)
        IF Error_Happened THEN GOTO errmes

        start$ = fixoperationorder$(start$)
        IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp2 + "," + sp + tlayout$
        start$ = evaluatetotyp((start$), 32&)

        stringexpression$ = fixoperationorder$(stringexpression$)
        IF Error_Happened THEN GOTO errmes
        l2$ = tlayout$
        stringexpression$ = evaluatetotyp(stringexpression$, ISSTRING)
        IF Error_Happened THEN GOTO errmes

        IF LEN(length$) THEN
            length$ = fixoperationorder$(length$)
            IF Error_Happened THEN GOTO errmes
            l$ = l$ + sp2 + "," + sp + tlayout$
            length$ = evaluatetotyp(length$, 32&)
            IF Error_Happened THEN GOTO errmes
        END IF

        l$ = l$ + sp2 + ")" + sp + "=" + sp + l2$
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    END IF
END IF


IF n >= 2 THEN
    IF firstelement$ = "ERASE" THEN
        i = 2
        l$ = SCase$("Erase")
        erasenextarray:
        var$ = getelement$(ca$, i)
        x$ = var$: ls$ = removesymbol(x$)
        IF Error_Happened THEN GOTO errmes

        IF FindArray(var$) THEN
            IF Error_Happened THEN GOTO errmes
            l$ = l$ + sp + RTRIM$(id.cn) + ls$
            'erase the array
            GOTO erasedarray
        END IF
        IF Error_Happened THEN GOTO errmes
        a$ = "Undefined array passed to ERASE": GOTO errmes

        erasedarray:
        IF i < n THEN
            i = i + 1: n$ = getelement$(a$, i): IF n$ <> "," THEN a$ = "Expected ,": GOTO errmes
            l$ = l$ + sp2 + ","
            i = i + 1: IF i > n THEN a$ = "Expected , ...": GOTO errmes
            GOTO erasenextarray
        END IF

        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    END IF
END IF


'DIM/REDIM/STATIC
IF n >= 2 THEN
    dimoption = 0: redimoption = 0: commonoption = 0
    IF firstelement$ = "DIM" THEN l$ = SCase$("Dim"): dimoption = 1
    IF firstelement$ = "REDIM" THEN
        l$ = SCase$("ReDim")
        dimoption = 2: redimoption = 1
        IF secondelement$ = "_PRESERVE" OR (secondelement$ = "PRESERVE" AND qbnexprefix_set = 1) THEN
            redimoption = 2
            IF secondelement$ = "_PRESERVE" THEN
                l$ = l$ + sp + SCase$("_Preserve")
            ELSE
                l$ = l$ + sp + SCase$("Preserve")
            END IF
            IF n = 2 THEN a$ = "Expected REDIM " + qbnexprefix$ + "PRESERVE ...": GOTO errmes
        END IF
    END IF
    IF firstelement$ = "STATIC" THEN l$ = SCase$("Static"): dimoption = 3
    IF firstelement$ = "COMMON" THEN l$ = SCase$("Common"): dimoption = 1: commonoption = 1
    IF dimoption THEN

        IF dimoption = 3 AND subfuncn = 0 THEN a$ = "STATIC must be used within a SUB/FUNCTION": GOTO errmes
        IF commonoption = 1 AND subfuncn <> 0 THEN a$ = "COMMON cannot be used within a SUB/FUNCTION": GOTO errmes

        i = 2
        IF redimoption = 2 THEN i = 3

        IF dimoption <> 3 THEN 'shared cannot be static
        a2$ = getelement(a$, i)
        IF a2$ = "SHARED" THEN
            IF subfuncn <> 0 THEN a$ = "DIM/REDIM SHARED invalid within a SUB/FUNCTION": GOTO errmes
            dimshared = 1
            i = i + 1
            l$ = l$ + sp + SCase$("Shared")
        END IF
    END IF

    IF dimoption = 3 THEN dimstatic = 1: AllowLocalName = 1

    'look for new dim syntax: DIM AS variabletype var1, var2, etc....
    e$ = getelement$(a$, i)
    IF e$ <> "AS" THEN
        'no "AS", so this is the traditional dim syntax
        dimnext:
        newDimSyntax = 0
        notype = 0
        listarray = 0



        varname$ = getelement(ca$, i): i = i + 1
        IF varname$ = "" THEN a$ = "Expected " + firstelement$ + " variable-name or " + firstelement$ + " AS type variable-list": GOTO errmes

        'get the next element
        IF i >= n + 1 THEN e$ = "" ELSE e$ = getelement(a$, i): i = i + 1

        'check if next element is a ( to create an array
        elements$ = ""

        IF e$ = "(" THEN
            B = 1
            FOR i = i TO n
                e$ = getelement(ca$, i)
                IF e$ = "(" THEN B = B + 1
                IF e$ = ")" THEN B = B - 1
                IF B = 0 THEN EXIT FOR
                IF LEN(elements$) THEN elements$ = elements$ + sp + e$ ELSE elements$ = e$
            NEXT
            IF B <> 0 THEN a$ = "Expected )": GOTO errmes
            i = i + 1 'set i to point to the next element

            IF commonoption THEN elements$ = "?"
            'DIM [SHARED] name() declares a dynamic array whose dimensions come with a later REDIM
            IF LEN(elements$) = 0 AND dimoption = 1 AND commonoption = 0 THEN elements$ = "?"



            'arrayname() means list array to it will automatically be static when it is formally dimensioned later
            'note: listed arrays are always created in dynamic memory, but their contents are not erased
            '      this differs from static arrays from SUB...STATIC and the unique QBNex method -> STATIC arrayname(100)
            IF dimoption = 3 THEN 'STATIC used
            IF LEN(elements$) = 0 THEN 'nothing between brackets
            listarray = 1 'add to static list
        END IF
    END IF

    'last element was ")"
    'get next element
    IF i >= n + 1 THEN e$ = "" ELSE e$ = getelement(a$, i): i = i + 1
END IF 'e$="("
d$ = e$

dimmethod = 0

appendname$ = "" 'the symbol to append to name returned by dim2
appendtype$ = "" 'eg. sp+AS+spINTEGER
dim2typepassback$ = ""

'does varname have an appended symbol?
s$ = removesymbol$(varname$)
IF Error_Happened THEN GOTO errmes
IF validname(varname$) = 0 THEN a$ = "Invalid variable name": GOTO errmes

IF s$ <> "" THEN
    typ$ = s$
    dimmethod = 1
    appendname$ = typ$
    GOTO dimgottyp
END IF

IF d$ = "AS" THEN
    appendtype$ = sp + SCase$("As")
    typ$ = ""
    FOR i = i TO n
        d$ = getelement(a$, i)
        IF d$ = "," THEN i = i + 1: EXIT FOR
        typ$ = typ$ + d$ + " "
        appendtype$ = appendtype$ + sp + d$
        d$ = ""
    NEXT
    appendtype$ = SCase2$(appendtype$) 'capitalise default types (udt override this later if necessary)
    typ$ = RTRIM$(typ$)
    GOTO dimgottyp
END IF

'auto-define type based on name
notype = 1
IF LEFT$(varname$, 1) = "_" THEN v = 27 ELSE v = ASC(UCASE$(varname$)) - 64
typ$ = defineaz(v)
dimmethod = 1
GOTO dimgottyp

dimgottyp:
IF d$ <> "" AND d$ <> "," THEN a$ = "DIM: Expected ,": GOTO errmes

'In QBASIC, if no type info is given it can refer to an expeicit/formally defined array
IF notype <> 0 AND dimoption <> 3 AND dimoption <> 1 THEN 'not DIM or STATIC which only create new content
IF LEN(elements$) THEN 'an array
IF FindArray(varname$) THEN
    IF LEN(RTRIM$(id.mayhave)) THEN 'explict/formally defined
    typ$ = id2fulltypename$ 'adopt type
    dimmethod = 0 'set as formally defined
END IF
END IF
END IF
END IF

NormalDimBlock:
IF dimoption = 3 AND LEN(elements$) THEN 'eg. STATIC a(100)
'does a conflicting array exist? (use findarray) if so again this should lead to duplicate definition
typ2$ = symbol2fulltypename$(typ$)
t = typname2typ(typ2$): ts = typname2typsize
'try name without any extension
IF FindArray(varname$) THEN 'name without any symbol
IF id.insubfuncn = subfuncn THEN 'global cannot conflict with static
IF LEN(RTRIM$(id.musthave)) THEN
    'if types match then fail
    IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
        IF ts = id.tsize THEN
            a$ = "Name already in use (" + varname$ + ")": GOTO errmes
        END IF
    END IF
ELSE
    IF dimmethod = 0 THEN
        a$ = "Name already in use (" + varname$ + ")": GOTO errmes 'explicit over explicit
    ELSE
        'if types match then fail
        IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
            IF ts = id.tsize THEN
                a$ = "Name already in use (" + varname$ + ")": GOTO errmes
            END IF
        END IF
    END IF
END IF
END IF
END IF
'add extension (if possible)
IF (t AND ISUDT) = 0 THEN
    s2$ = type2symbol$(typ2$)
    IF Error_Happened THEN GOTO errmes
    IF FindArray(varname$ + s2$) THEN
        IF id.insubfuncn = subfuncn THEN 'global cannot conflict with static
        IF LEN(RTRIM$(id.musthave)) THEN
            'if types match then fail
            IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
                IF ts = id.tsize THEN
                    a$ = "Name already in use (" + varname$ + s2$ + ")": GOTO errmes
                END IF
            END IF
        ELSE
            IF dimmethod = 0 THEN
                a$ = "Name already in use (" + varname$ + s2$ + ")": GOTO errmes 'explicit over explicit
            ELSE
                'if types match then fail
                IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
                    IF ts = id.tsize THEN
                        a$ = "Name already in use (" + varname$ + s2$ + ")": GOTO errmes
                    END IF
                END IF
            END IF
        END IF
    END IF
END IF
END IF 'not a UDT
END IF

IF listarray THEN 'eg. STATIC a()
'note: list is cleared by END SUB/FUNCTION

'is a conflicting array already listed? if so this should cause a duplicate definition error
'check for conflict within list:
xi = 1
FOR x = 1 TO staticarraylistn
    varname2$ = getelement$(staticarraylist, xi): xi = xi + 1
    typ2$ = getelement$(staticarraylist, xi): xi = xi + 1
    dimmethod2 = VAL(getelement$(staticarraylist, xi)): xi = xi + 1
    'check if they are similar
    IF UCASE$(varname$) = UCASE$(varname2$) THEN
        IF dimmethod2 = 1 THEN
            'old using symbol
            IF symbol2fulltypename$(typ$) = typ2$ THEN a$ = "Name already in use (" + varname$ + ")": GOTO errmes
        ELSE
            'old using AS
            IF dimmethod = 0 THEN
                a$ = "Name already in use (" + varname$ + ")": GOTO errmes
            ELSE
                IF symbol2fulltypename$(typ$) = typ2$ THEN a$ = "Name already in use (" + varname$ + ")": GOTO errmes
            END IF
        END IF
    END IF
NEXT

'does a conflicting array exist? (use findarray) if so again this should lead to duplicate definition
typ2$ = symbol2fulltypename$(typ$)
t = typname2typ(typ2$): ts = typname2typsize
'try name without any extension
IF FindArray(varname$) THEN 'name without any symbol
IF id.insubfuncn = subfuncn THEN 'global cannot conflict with static
IF LEN(RTRIM$(id.musthave)) THEN
    'if types match then fail
    IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
        IF ts = id.tsize THEN
            a$ = "Name already in use (" + varname$ + ")": GOTO errmes
        END IF
    END IF
ELSE
    IF dimmethod = 0 THEN
        a$ = "Name already in use (" + varname$ + ")": GOTO errmes 'explicit over explicit
    ELSE
        'if types match then fail
        IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
            IF ts = id.tsize THEN
                a$ = "Name already in use (" + varname$ + ")": GOTO errmes
            END IF
        END IF
    END IF
END IF
END IF
END IF
'add extension (if possible)
IF (t AND ISUDT) = 0 THEN
    s2$ = type2symbol$(typ2$)
    IF Error_Happened THEN GOTO errmes
    IF FindArray(varname$ + s2$) THEN
        IF id.insubfuncn = subfuncn THEN 'global cannot conflict with static
        IF LEN(RTRIM$(id.musthave)) THEN
            'if types match then fail
            IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
                IF ts = id.tsize THEN
                    a$ = "Name already in use (" + varname$ + s2$ + ")": GOTO errmes
                END IF
            END IF
        ELSE
            IF dimmethod = 0 THEN
                a$ = "Name already in use (" + varname$ + s2$ + ")": GOTO errmes 'explicit over explicit
            ELSE
                'if types match then fail
                IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
                    IF ts = id.tsize THEN
                        a$ = "Name already in use (" + varname$ + s2$ + ")": GOTO errmes
                    END IF
                END IF
            END IF
        END IF
    END IF
END IF
END IF 'not a UDT

'note: static list arrays cannot be created until they are formally [or informally] (RE)DIM'd later
IF LEN(staticarraylist) THEN staticarraylist = staticarraylist + sp
staticarraylist = staticarraylist + varname$ + sp + symbol2fulltypename$(typ$) + sp + str2(dimmethod)
IF Error_Happened THEN GOTO errmes
staticarraylistn = staticarraylistn + 1
l$ = l$ + sp + varname$ + appendname$ + sp2 + "(" + sp2 + ")" + appendtype$
'note: none of the following code is run, dim2 call is also skipped

ELSE

    olddimstatic = dimstatic

    'check if varname is on the static list
    IF LEN(elements$) THEN 'it's an array
    IF subfuncn THEN 'it's in a sub/function
    xi = 1
    FOR x = 1 TO staticarraylistn
        varname2$ = getelement$(staticarraylist, xi): xi = xi + 1
        typ2$ = getelement$(staticarraylist, xi): xi = xi + 1
        dimmethod2 = VAL(getelement$(staticarraylist, xi)): xi = xi + 1
        'check if they are similar
        IF UCASE$(varname$) = UCASE$(varname2$) THEN
            IF symbol2fulltypename$(typ$) = typ2$ THEN
                IF Error_Happened THEN GOTO errmes
                IF dimmethod = dimmethod2 THEN
                    'match found!
                    varname$ = varname2$
                    dimstatic = 3
                    IF dimoption = 3 THEN a$ = "Array already listed as STATIC": GOTO errmes
                END IF
            END IF 'typ
        END IF 'varname
    NEXT
END IF
END IF

'COMMON exception
'note: COMMON alone does not imply SHARED
'      if either(or both) COMMON & later DIM have SHARED, variable becomes shared
IF commonoption THEN
    IF LEN(elements$) THEN

        'add array to list
        IF LEN(commonarraylist) THEN commonarraylist = commonarraylist + sp
        'note: dimmethod distinguishes between a%(...) vs a(...) AS INTEGER
        commonarraylist = commonarraylist + varname$ + sp + symbol2fulltypename$(typ$) + sp + str2(dimmethod) + sp + str2(dimshared)
        IF Error_Happened THEN GOTO errmes
        commonarraylistn = commonarraylistn + 1
        IF Error_Happened THEN GOTO errmes

        x = 0

        v$ = varname$
        IF dimmethod = 1 THEN v$ = v$ + typ$
        try = findid(v$)
        IF Error_Happened THEN GOTO errmes
        DO WHILE try
            IF id.arraytype THEN

                t = typname2typ(typ$)
                IF Error_Happened THEN GOTO errmes
                s = typname2typsize
                match = 1
                'note: dimmethod 2 is already matched
                IF dimmethod = 0 THEN
                    t2 = id.arraytype
                    s2 = id.tsize
                    IF (t AND ISFLOAT) <> (t2 AND ISFLOAT) THEN match = 0
                    IF (t AND ISUNSIGNED) <> (t2 AND ISUNSIGNED) THEN match = 0
                    IF (t AND ISSTRING) <> (t2 AND ISSTRING) THEN match = 0
                    IF (t AND ISFIXEDLENGTH) <> (t2 AND ISFIXEDLENGTH) THEN match = 0
                    IF (t AND ISOFFSETINBITS) <> (t2 AND ISOFFSETINBITS) THEN match = 0
                    IF (t AND ISUDT) <> (t2 AND ISUDT) THEN match = 0
                    IF (t AND 511) <> (t2 AND 511) THEN match = 0
                    IF s <> s2 THEN match = 0
                    'check for implicit/explicit declaration match
                    oldmethod = 0: IF LEN(RTRIM$(id.musthave)) THEN oldmethod = 1
                    IF oldmethod <> dimmethod THEN match = 0
                END IF

                IF match THEN
                    x = currentid
                    IF dimshared THEN ids(x).share = 1: idMarkGen = idMarkGen + 1 'share if necessary
                    tlayout$ = RTRIM$(id.cn) + sp + "(" + sp2 + ")"

                    IF dimmethod = 0 THEN
                        IF t AND ISUDT THEN
                            dim2typepassback$ = RTRIM$(udtxcname(t AND 511))
                            IF UCASE$(typ$) = "MEM" AND qbnexprefix_set = 1 AND RTRIM$(udtxcname(t AND 511)) = "_MEM" THEN
                                dim2typepassback$ = MID$(RTRIM$(udtxcname(t AND 511)), 2)
                            END IF
                        ELSE
                            dim2typepassback$ = typ$
                            DO WHILE INSTR(dim2typepassback$, " ")
                                ASC(dim2typepassback$, INSTR(dim2typepassback$, " ")) = ASC(sp)
                            LOOP
                            dim2typepassback$ = SCase2$(dim2typepassback$)
                        END IF
                    END IF 'method 0

                    EXIT DO
                END IF 'match

            END IF 'arraytype
            IF try = 2 THEN findanotherid = 1: try = findid(v$) ELSE try = 0
            IF Error_Happened THEN GOTO errmes
        LOOP

        IF x = 0 THEN x = idn + 1

        'note: the following code only adds include directives, everything else is defered
        'include directive
        'create/clear include file

        'include directive
        'create/clear include file

        'note: elements$="?"
        IF x <> idn + 1 THEN GOTO skipdim 'array already exists
        GOTO dimcommonarray

    END IF
END IF

'is varname on common list?
'******
IF LEN(elements$) THEN 'it's an array
IF subfuncn = 0 THEN 'not in a sub/function


xi = 1
FOR x = 1 TO commonarraylistn
    varname2$ = getelement$(commonarraylist, xi): xi = xi + 1
    typ2$ = getelement$(commonarraylist, xi): xi = xi + 1
    dimmethod2 = VAL(getelement$(commonarraylist, xi)): xi = xi + 1
    dimshared2 = VAL(getelement$(commonarraylist, xi)): xi = xi + 1
    'check if they are similar
    IF varname$ = varname2$ THEN
        IF symbol2fulltypename$(typ$) = typ2$ THEN
            IF Error_Happened THEN GOTO errmes
            IF dimmethod = dimmethod2 THEN

                'match found!
                'enforce shared status (if necessary)
                IF dimshared2 THEN dimshared = dimshared OR 2 'temp force SHARED


            END IF 'method
        END IF 'typ
    END IF 'varname
NEXT
END IF
END IF

dimcommonarray:
retval = dim2(varname$, typ$, dimmethod, elements$)
IF Error_Happened THEN GOTO errmes
IrDimStmt currentid, elements$, redimoption, varname$, typ$
skipdim:
IF dimshared >= 2 THEN dimshared = dimshared - 2

'COMMON array: x is its id (found above, or the one dim2 just created)
IF commonoption <> 0 AND LEN(elements$) > 0 THEN
    IrCommonArr x, dimshared
END IF

'non-array COMMON variable
IF commonoption <> 0 AND LEN(elements$) = 0 THEN
    t = id.t
    e$ = RTRIM$(id.n)
    IF (t AND ISUDT) = 0 THEN
        IF t AND ISFIXEDLENGTH THEN
            e$ = e$ + "$" + str2$(id.tsize)
        ELSE
            e$ = e$ + typevalue2symbol$(t)
            IF Error_Happened THEN GOTO errmes
        END IF
    END IF
    IrCommonVar e$, dimshared
END IF

commonarraylisted:

IF LEN(appendtype$) > 0 AND newDimSyntax = -1 THEN
    IF LEN(dim2typepassback$) THEN appendtype$ = sp + SCase$("As") + sp + dim2typepassback$
    IF newDimSyntaxTypePassBack = 0 THEN
        newDimSyntaxTypePassBack = -1
        l$ = l$ + appendtype$
    END IF
END IF

n2 = numelements(tlayout$)
l$ = l$ + sp + getelement$(tlayout$, 1) + appendname$
IF n2 > 1 THEN
    l$ = l$ + sp2 + getelements$(tlayout$, 2, n2)
END IF

IF LEN(appendtype$) > 0 AND newDimSyntax = 0 THEN
    IF LEN(dim2typepassback$) THEN appendtype$ = sp + SCase$("As") + sp + dim2typepassback$
    l$ = l$ + appendtype$
END IF

'modify first element name to include symbol

dimstatic = olddimstatic

END IF 'listarray=0

IF newDimSyntax THEN RETURN

IF d$ = "," THEN l$ = l$ + sp2 + ",": GOTO dimnext

dimoption = 0
dimshared = 0
redimoption = 0
IF dimstatic = 1 THEN dimstatic = 0
AllowLocalName = 0

layoutdone = 1
IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$

GOTO finishedline
ELSE
    'yes, this is the new dim syntax.
    i = i + 1 'skip "AS"
    newDimSyntaxTypePassBack = 0

    'estabilish the data type:
    appendname$ = ""
    appendtype$ = sp + SCase$("As")
    typ$ = ""
    varname$ = ""
    previousElement$ = ""
    FOR i = i TO n
        d$ = getelement(a$, i)
        IF d$ = "," OR d$ = "(" THEN EXIT FOR
        varname$ = getelement(ca$, i)
        IF LEN(previousElement$) THEN
            typ$ = typ$ + previousElement$ + " "
            appendtype$ = appendtype$ + sp + previousElement$
        END IF
        previousElement$ = d$
        d$ = ""
    NEXT
    appendtype$ = SCase2$(appendtype$) 'capitalise default types (udt override this later if necessary)
    typ$ = RTRIM$(typ$)

    dimnext2:
    notype = 0
    listarray = 0

    IF typ$ = "" OR varname$ = "" THEN a$ = "Expected " + firstelement$ + " AS type variable-list or " + firstelement$ + " variable-name AS type": GOTO errmes

    'get the next element
    IF i >= n + 1 THEN e$ = "" ELSE e$ = getelement(a$, i): i = i + 1

    'check if next element is a ( to create an array
    elements$ = ""

    IF e$ = "(" THEN
        B = 1
        FOR i = i TO n
            e$ = getelement(ca$, i)
            IF e$ = "(" THEN B = B + 1
            IF e$ = ")" THEN B = B - 1
            IF B = 0 THEN EXIT FOR
            IF LEN(elements$) THEN elements$ = elements$ + sp + e$ ELSE elements$ = e$
        NEXT
        IF B <> 0 THEN a$ = "Expected )": GOTO errmes
        i = i + 1 'set i to point to the next element

        IF commonoption THEN elements$ = "?"
        'DIM [SHARED] name() declares a dynamic array whose dimensions come with a later REDIM
        IF LEN(elements$) = 0 AND dimoption = 1 AND commonoption = 0 THEN elements$ = "?"



        'arrayname() means list array to it will automatically be static when it is formally dimensioned later
        'note: listed arrays are always created in dynamic memory, but their contents are not erased
        '      this differs from static arrays from SUB...STATIC and the unique QBNex method -> STATIC arrayname(100)
        IF dimoption = 3 THEN 'STATIC used
        IF LEN(elements$) = 0 THEN 'nothing between brackets
        listarray = 1 'add to static list
    END IF
END IF

'last element was ")"
'get next element
IF i >= n + 1 THEN e$ = "" ELSE e$ = getelement(a$, i): i = i + 1
END IF 'e$="("
d$ = e$

dimmethod = 0

dim2typepassback$ = ""

'does varname have an appended symbol?
s$ = removesymbol$(varname$)
IF Error_Happened THEN GOTO errmes
IF validname(varname$) = 0 THEN a$ = "Invalid variable name": GOTO errmes

IF s$ <> "" THEN
    a$ = "Cannot use type symbol with " + firstelement$ + " AS type variable-list (" + s$ + ")"
    GOTO errmes
END IF

IF d$ <> "" AND d$ <> "," THEN a$ = "DIM: Expected ,": GOTO errmes

newDimSyntax = -1
GOSUB NormalDimBlock
newDimSyntax = 0

IF d$ = "," THEN
    l$ = l$ + sp2 + ","
    varname$ = getelement(ca$, i): i = i + 1
    GOTO dimnext2
END IF

dimoption = 0
dimshared = 0
redimoption = 0
IF dimstatic = 1 THEN dimstatic = 0
AllowLocalName = 0

layoutdone = 1
IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$

GOTO finishedline
END IF
END IF
END IF


'THEN [GOTO] linenumber?
IF THENGOTO = 1 THEN
    IF n = 1 THEN
        l$ = ""
        a = ASC(LEFT$(firstelement$, 1))
        IF a = 46 OR (a >= 48 AND a <= 57) THEN a2$ = ca$: GOTO THENGOTO
    END IF
END IF

'goto
IF n = 2 THEN
    IF getelement$(a$, 1) = "GOTO" THEN
        l$ = SCase$("GoTo")
        a2$ = getelement$(ca$, 2)
        THENGOTO:
        IF validlabel(a2$) = 0 THEN a$ = "Invalid label!": GOTO errmes

        v = HashFind(a2$, HASHFLAG_LABEL, ignore, r)
        x = 1
        labchk2:
        IF v THEN
            s = Labels(r).Scope
            IF s = subfuncn OR s = -1 THEN 'same scope?
            IF s = -1 THEN Labels(r).Scope = subfuncn 'acquire scope
            x = 0 'already defined
            tlayout$ = RTRIM$(Labels(r).cn)
        ELSE
            IF v = 2 THEN v = HashFindCont(ignore, r): GOTO labchk2
        END IF
    END IF
    IF x THEN
        'does not exist
        nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
        Labels(nLabels) = Empty_Label
        HashAdd a2$, HASHFLAG_LABEL, nLabels
        r = nLabels
        Labels(r).State = 0
        Labels(r).cn = a2$
        Labels(r).Scope = subfuncn
        Labels(r).Error_Line = linenumber
    END IF 'x

    IF LEN(l$) THEN l$ = l$ + sp + tlayout$ ELSE l$ = tlayout$
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    IrGoto a2$
    GOTO finishedline
END IF
END IF

IF n = 1 THEN
    IF firstelement$ = "_CONTINUE" OR (firstelement$ = "CONTINUE" AND qbnexprefix_set = 1) THEN
        IF firstelement$ = "_CONTINUE" THEN l$ = SCase$("_Continue") ELSE l$ = SCase$("Continue")
        'scan backwards until previous control level reached
        FOR i = controllevel TO 1 STEP -1
            t = controltype(i)
            IF t = 2 THEN 'for...next
            IrE "jmp ~F" + str2$(controlid(i)) + ".C"
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishedline
        ELSEIF t = 3 OR t = 4 THEN 'do...loop
            IrE "jmp ~W" + str2$(controlid(i)) + ".C"
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishedline
        ELSEIF t = 5 THEN 'while...wend
            IrE "jmp ~W" + str2$(controlid(i)) + ".C"
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishedline
        END IF
    NEXT
    a$ = qbnexprefix$ + "CONTINUE outside DO..LOOP/FOR..NEXT/WHILE..WEND block": GOTO errmes
END IF
END IF

IF firstelement$ = "CHAIN" THEN
    IF vWatchOn THEN
        addWarning linenumber, inclevel, inclinenumber(inclevel), incname$(inclevel), "Feature incompatible with $Debug mode", "CHAIN"
    END IF
END IF

IF firstelement$ = "RUN" THEN 'RUN
IF vWatchOn THEN
    addWarning linenumber, inclevel, inclinenumber(inclevel), incname$(inclevel), "Feature incompatible with $Debug mode", "RUN"
END IF
l$ = SCase$("Run")
IF n = 1 THEN
    'no parameters
    IF LEN(subfunc$) THEN
    END IF
ELSE
    'parameter passed
    e$ = getelements$(ca$, 2, n)
    e$ = fixoperationorder$(e$)
    IF Error_Happened THEN GOTO errmes
    l2$ = tlayout$
    ignore$ = evaluate(e$, typ)
    IF Error_Happened THEN GOTO errmes
    IF n = 2 AND ((typ AND ISSTRING) = 0) THEN
        'assume it's a label or line number
        lbl$ = getelement$(ca$, 2)
        IF validlabel(lbl$) = 0 THEN a$ = "Invalid label!": GOTO errmes 'invalid label

        v = HashFind(lbl$, HASHFLAG_LABEL, ignore, r)
        x = 1
        labchk501:
        IF v THEN
            s = Labels(r).Scope
            IF s = 0 OR s = -1 THEN 'main scope?
            IF s = -1 THEN Labels(r).Scope = 0 'acquire scope
            x = 0 'already defined
            tlayout$ = RTRIM$(Labels(r).cn)
            Labels(r).Scope_Restriction = subfuncn
            Labels(r).Error_Line = linenumber
        ELSE
            IF v = 2 THEN v = HashFindCont(ignore, r): GOTO labchk501
        END IF
    END IF
    IF x THEN
        'does not exist
        nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
        Labels(nLabels) = Empty_Label
        HashAdd lbl$, HASHFLAG_LABEL, nLabels
        r = nLabels
        Labels(r).State = 0
        Labels(r).cn = lbl$
        Labels(r).Scope = 0
        Labels(r).Error_Line = linenumber
        Labels(r).Scope_Restriction = subfuncn
    END IF 'x

    l$ = l$ + sp + tlayout$
    IF LEN(subfunc$) THEN
        nextrunlineindex = nextrunlineindex + 1
    END IF
ELSE
    'assume it's a string containing a filename to execute
    e$ = evaluatetotyp(e$, ISSTRING)
    IF Error_Happened THEN GOTO errmes
    l$ = l$ + sp + l2$
END IF 'isstring
END IF 'n=1
layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
GOTO finishedline
END IF 'run


IF firstelement$ = "END" THEN
    l$ = SCase$("End")
    IF n > 1 THEN
        e$ = getelements$(ca$, 2, n)
        e$ = fixoperationorder$(e$): IF Error_Happened THEN GOTO errmes
        l2$ = tlayout$
        e$ = evaluatetotyp(e$, ISINTEGER64): IF Error_Happened THEN GOTO errmes
        inclinenump$ = ""
        IF inclinenumber(inclevel) THEN
            inclinenump$ = "," + str2$(inclinenumber(inclevel))
            thisincname$ = getfilepath$(incname$(inclevel))
            thisincname$ = MID$(incname$(inclevel), LEN(thisincname$) + 1)
            inclinenump$ = inclinenump$ + "," + CHR$(34) + thisincname$ + CHR$(34)
        END IF
        l$ = l$ + sp + l2$
        'END n: n is the exit code, as with SYSTEM n
        IrE "rt ENDCODE " + IrArgAs$(fixoperationorder$(getelements$(ca$, 2, n)), "i32")
    END IF
    IrE "end"
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    GOTO finishedline
END IF

IF firstelement$ = "SYSTEM" THEN
    l$ = SCase$("System")
    IF n > 1 THEN
        e$ = getelements$(ca$, 2, n)
        e$ = fixoperationorder$(e$): IF Error_Happened THEN GOTO errmes
        l2$ = tlayout$
        e$ = evaluatetotyp(e$, ISINTEGER64): IF Error_Happened THEN GOTO errmes
        inclinenump$ = ""
        IF inclinenumber(inclevel) THEN
            inclinenump$ = "," + str2$(inclinenumber(inclevel))
            thisincname$ = getfilepath$(incname$(inclevel))
            thisincname$ = MID$(incname$(inclevel), LEN(thisincname$) + 1)
            inclinenump$ = inclinenump$ + "," + CHR$(34) + thisincname$ + CHR$(34)
        END IF
        l$ = l$ + sp + l2$
    END IF
    IF n > 1 THEN IrE "system " + IrEvalTo$(fixoperationorder$(getelements$(ca$, 2, n)), INTEGER64TYPE - ISPOINTER) ELSE IrE "system"
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    GOTO finishedline
END IF

IF n >= 1 THEN
    IF firstelement$ = "STOP" THEN
        l$ = SCase$("Stop")
        IF n > 1 THEN
            e$ = getelements$(ca$, 2, n)
            e$ = fixoperationorder$(e$)
            IF Error_Happened THEN GOTO errmes
            l$ = SCase$("Stop") + sp + tlayout$
            e$ = evaluatetotyp(e$, 64)
            IF Error_Happened THEN GOTO errmes
            'note: this value is currently ignored but evaluated for checking reasons
        END IF
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        IrE "stop"
        GOTO finishedline
    END IF
END IF

IF n = 2 THEN
    IF firstelement$ = "GOSUB" THEN
        xgosub ca$
        IF Error_Happened THEN GOTO errmes
        'note: layout implemented in xgosub
        GOTO finishedline
    END IF
END IF

IF n >= 1 THEN
    IF firstelement$ = "RETURN" THEN
        IF n = 1 THEN
            IrE "gret"
            l$ = SCase$("Return")
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishedline
        ELSE
            'label/linenumber follows
            IF subfuncn <> 0 THEN a$ = "RETURN linelabel/linenumber invalid within a SUB/FUNCTION": GOTO errmes
            IF n > 2 THEN a$ = "Expected linelabel/linenumber after RETURN": GOTO errmes
            a2$ = getelement$(ca$, 2)
            IF validlabel(a2$) = 0 THEN a$ = "Invalid label!": GOTO errmes

            v = HashFind(a2$, HASHFLAG_LABEL, ignore, r)
            x = 1
            labchk505:
            IF v THEN
                s = Labels(r).Scope
                IF s = subfuncn OR s = -1 THEN 'same scope?
                IF s = -1 THEN Labels(r).Scope = subfuncn 'acquire scope
                x = 0 'already defined
                tlayout$ = RTRIM$(Labels(r).cn)
            ELSE
                IF v = 2 THEN v = HashFindCont(ignore, r): GOTO labchk505
            END IF
        END IF
        IF x THEN
            'does not exist
            nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
            Labels(nLabels) = Empty_Label
            HashAdd a2$, HASHFLAG_LABEL, nLabels
            r = nLabels
            Labels(r).State = 0
            Labels(r).cn = a2$
            Labels(r).Scope = subfuncn
            Labels(r).Error_Line = linenumber
        END IF 'x

        IrE "gretl " + IrLbl$(a2$)
        l$ = SCase$("Return") + sp + tlayout$
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    END IF
END IF
END IF

IF n >= 1 THEN
    IF firstelement$ = "RESUME" THEN
        l$ = SCase$("Resume")
        IF n = 1 THEN
            resumeprev:


            IrE "resume"

            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishedline
        END IF
        IF n > 2 THEN a$ = "Too many parameters": GOTO errmes
        s$ = getelement$(ca$, 2)
        IF UCASE$(s$) = "NEXT" THEN


            IrE "resume next"

            l$ = l$ + sp + SCase$("Next")
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishedline
        END IF
        IF s$ = "0" THEN l$ = l$ + sp + "0": GOTO resumeprev
        IF validlabel(s$) = 0 THEN a$ = "Invalid label passed to RESUME": GOTO errmes

        v = HashFind(s$, HASHFLAG_LABEL, ignore, r)
        x = 1
        labchk506:
        IF v THEN
            s = Labels(r).Scope
            IF s = subfuncn OR s = -1 THEN 'same scope?
            IF s = -1 THEN Labels(r).Scope = subfuncn 'acquire scope
            x = 0 'already defined
            tlayout$ = RTRIM$(Labels(r).cn)
        ELSE
            IF v = 2 THEN v = HashFindCont(ignore, r): GOTO labchk506
        END IF
    END IF
    IF x THEN
        'does not exist
        nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
        Labels(nLabels) = Empty_Label
        HashAdd s$, HASHFLAG_LABEL, nLabels
        r = nLabels
        Labels(r).State = 0
        Labels(r).cn = s$
        Labels(r).Scope = subfuncn
        Labels(r).Error_Line = linenumber
    END IF 'x

    l$ = l$ + sp + tlayout$
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    IrE "resume " + IrLbl$(s$)
    GOTO finishedline
END IF
END IF

IF n = 4 THEN
    IF getelements(a$, 1, 3) = "ON" + sp + "ERROR" + sp + "GOTO" THEN
        l$ = SCase$("On" + sp + "Error" + sp + "GoTo")
        lbl$ = getelement$(ca$, 4)
        'TRY (syntax_ext.bas): the body keeps the handler that was set before it and
        'puts it back when it is left
        IF UCASE$(lbl$) = "QBNEX_TRY_LEAVE" THEN
            IrE "rt TRYPOP"
            l$ = l$ + sp + lbl$
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishedline
        END IF
        IF LEFT$(UCASE$(lbl$), 15) = "QBNEX_TRY_ENTER" THEN
            IrE "rt TRYPUSH " + IrI32$(VAL(MID$(lbl$, 16)))
            lbl$ = "QBNEX_TRY_HANDLER"
        END IF
        IF lbl$ = "0" THEN
            IrE "onerror 0"
            l$ = l$ + sp + "0"
            layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
            GOTO finishedline
        END IF
        IF validlabel(lbl$) = 0 THEN a$ = "Invalid label": GOTO errmes

        v = HashFind(lbl$, HASHFLAG_LABEL, ignore, r)
        x = 1
        labchk6:
        IF v THEN
            s = Labels(r).Scope
            IF s = 0 OR s = -1 THEN 'main scope?
            IF s = -1 THEN Labels(r).Scope = 0 'acquire scope
            x = 0 'already defined
            tlayout$ = RTRIM$(Labels(r).cn)
            Labels(r).Scope_Restriction = subfuncn
            Labels(r).Error_Line = linenumber
        ELSE
            IF v = 2 THEN v = HashFindCont(ignore, r): GOTO labchk6
        END IF
    END IF
    IF x THEN
        'does not exist
        nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
        Labels(nLabels) = Empty_Label
        HashAdd lbl$, HASHFLAG_LABEL, nLabels
        r = nLabels
        Labels(r).State = 0
        Labels(r).cn = lbl$
        Labels(r).Scope = 0
        Labels(r).Error_Line = linenumber
        Labels(r).Scope_Restriction = subfuncn
    END IF 'x


    l$ = l$ + sp + tlayout$
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    errorlabels = errorlabels + 1
    IrE "onerror " + IrLbl$(lbl$)
    GOTO finishedline
END IF
END IF

IF n >= 1 THEN
    IF firstelement$ = "RESTORE" THEN
        l$ = SCase$("Restore")
        IF n = 1 THEN
            IrE "restore"
        ELSE
            IF n > 2 THEN a$ = "Syntax error - too many parameters (expected RESTORE label/line number)": GOTO errmes
            lbl$ = getelement$(ca$, 2)
            IF validlabel(lbl$) = 0 THEN a$ = "Invalid label": GOTO errmes

            'rule: a RESTORE label has no scope, therefore, only one instance of that label may exist
            'how: enforced by a post check for duplicates
            v = HashFind(lbl$, HASHFLAG_LABEL, ignore, r)
            x = 1
            IF v THEN 'already defined
            x = 0
            tlayout$ = RTRIM$(Labels(r).cn)
            Labels(r).Data_Referenced = 1 'make sure the data referenced flag is set
            IF Labels(r).Error_Line = 0 THEN Labels(r).Error_Line = linenumber
        END IF
        IF x THEN
            nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
            Labels(nLabels) = Empty_Label
            HashAdd lbl$, HASHFLAG_LABEL, nLabels
            r = nLabels
            Labels(r).State = 0
            Labels(r).cn = lbl$
            Labels(r).Scope = -1 'modifyable scope
            Labels(r).Error_Line = linenumber
            Labels(r).Data_Referenced = 1
        END IF 'x

        l$ = l$ + sp + tlayout$
        IrE "restore " + IrLbl$(lbl$)
    END IF
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    GOTO finishedline
END IF
END IF


'ON ... GOTO/GOSUB
IF n >= 1 THEN
    IF firstelement$ = "ON" THEN
        xongotogosub a$, ca$, n
        IF Error_Happened THEN GOTO errmes
        GOTO finishedline
    END IF
END IF


'(_MEM) _MEMPUT _MEMGET
IF n >= 1 THEN
    IF firstelement$ = "_MEMGET" OR (firstelement$ = "MEMGET" AND qbnexprefix_set = 1) THEN
        'get expressions
        e$ = ""
        B = 0
        ne = 0
        FOR i2 = 2 TO n
            e2$ = getelement$(ca$, i2)
            IF e2$ = "(" THEN B = B + 1
            IF e2$ = ")" THEN B = B - 1
            IF e2$ = "," AND B = 0 THEN
                ne = ne + 1
                IF ne = 1 THEN blk$ = e$: e$ = ""
                IF ne = 2 THEN offs$ = e$: e$ = ""
                IF ne = 3 THEN a$ = "Syntax error - too many parameters (Expected " + qbnexprefix$ + "MEMGET mem-reference, offset, variable)": GOTO errmes
            ELSE
                IF LEN(e$) = 0 THEN e$ = e2$ ELSE e$ = e$ + sp + e2$
            END IF
        NEXT
        var$ = e$
        IF e$ = "" OR ne <> 2 THEN a$ = "Expected " + qbnexprefix$ + "MEMGET mem-reference, offset, variable": GOTO errmes

        IF firstelement$ = "_MEMGET" THEN l$ = SCase$("_MemGet") + sp ELSE l$ = SCase$("MemGet") + sp

        e$ = fixoperationorder$(blk$): IF Error_Happened THEN GOTO errmes
        l$ = l$ + tlayout$

        test$ = evaluate(e$, typ): IF Error_Happened THEN GOTO errmes
        IF (typ AND ISUDT) = 0 OR (typ AND 511) <> 1 THEN a$ = "Expected " + qbnexprefix$ + "MEM type": GOTO errmes
        'the evaluatetotyp calls below only check the operands (they can raise errors); their text is not used
        test$ = evaluatetotyp(e$, -6)

        e$ = fixoperationorder$(offs$): IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp2 + "," + sp + tlayout$
        test$ = evaluatetotyp(e$, OFFSETTYPE - ISPOINTER): IF Error_Happened THEN GOTO errmes

        e$ = fixoperationorder$(var$): IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp2 + "," + sp + tlayout$
        test$ = evaluatetotyp(e$, -5): IF Error_Happened THEN GOTO errmes
        test$ = evaluatetotyp(e$, -6): IF Error_Happened THEN GOTO errmes

        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline

    END IF
END IF


IF n >= 1 THEN
    IF firstelement$ = "_MEMPUT" OR (firstelement$ = "MEMPUT" AND qbnexprefix_set = 1) THEN
        'get expressions
        typ$ = ""
        e$ = ""
        B = 0
        ne = 0
        FOR i2 = 2 TO n
            e2$ = getelement$(ca$, i2)
            IF e2$ = "(" THEN B = B + 1
            IF e2$ = ")" THEN B = B - 1
            IF (e2$ = "," OR UCASE$(e2$) = "AS") AND B = 0 THEN
                ne = ne + 1
                IF ne = 1 THEN blk$ = e$: e$ = ""
                IF ne = 2 THEN offs$ = e$: e$ = ""
                IF ne = 3 THEN var$ = e$: e$ = ""
                IF (UCASE$(e2$) = "AS" AND ne <> 3) OR (ne = 3 AND UCASE$(e2$) <> "AS") OR ne = 4 THEN a$ = "Expected _MEMPUT mem-reference,offset,variable|value[AS type]": GOTO errmes
            ELSE
                IF LEN(e$) = 0 THEN e$ = e2$ ELSE e$ = e$ + sp + e2$
            END IF
        NEXT
        IF ne < 2 OR e$ = "" THEN a$ = "Expected " + qbnexprefix$ + "MEMPUT mem-reference, offset, variable|value[AS type]": GOTO errmes
        IF ne = 2 THEN var$ = e$ ELSE typ$ = UCASE$(e$)

        IF firstelement$ = "_MEMPUT" THEN l$ = SCase$("_MemPut") + sp ELSE l$ = SCase$("MemPut") + sp

        e$ = fixoperationorder$(blk$): IF Error_Happened THEN GOTO errmes
        l$ = l$ + tlayout$

        test$ = evaluate(e$, typ): IF Error_Happened THEN GOTO errmes
        IF (typ AND ISUDT) = 0 OR (typ AND 511) <> 1 THEN a$ = "Expected " + qbnexprefix$ + "MEM type": GOTO errmes
        'the evaluatetotyp calls below only check the operands (they can raise errors); their text is not used
        test$ = evaluatetotyp(e$, -6)

        e$ = fixoperationorder$(offs$): IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp2 + "," + sp + tlayout$
        test$ = evaluatetotyp(e$, OFFSETTYPE - ISPOINTER): IF Error_Happened THEN GOTO errmes

        IF ne = 2 THEN
            e$ = fixoperationorder$(var$): IF Error_Happened THEN GOTO errmes
            l$ = l$ + sp2 + "," + sp + tlayout$

            test$ = evaluate(e$, t): IF Error_Happened THEN GOTO errmes
            'a string value (not a variable) is passed as it is
            IF (t AND ISREFERENCE) <> 0 OR (t AND ISSTRING) = 0 THEN
                test$ = evaluatetotyp(e$, -5): IF Error_Happened THEN GOTO errmes
                test$ = evaluatetotyp(e$, -6): IF Error_Happened THEN GOTO errmes
            END IF

        ELSE

            '... AS type method
            'FUNCTION typname2typ& (t2$)
            'typname2typsize = 0 'the default
            t = typname2typ(typ$)
            IF t = 0 THEN a$ = "Invalid type": GOTO errmes
            IF (t AND ISOFFSETINBITS) <> 0 OR (t AND ISUDT) <> 0 OR (t AND ISSTRING) THEN a$ = qbnexprefix$ + "MEMPUT requires numeric type": GOTO errmes
            IF (t AND ISPOINTER) THEN t = t - ISPOINTER
            'attempt conversion...
            e$ = fixoperationorder$(var$): IF Error_Happened THEN GOTO errmes
            l$ = l$ + sp2 + "," + sp + tlayout$ + sp + SCase$("As") + sp + typ$
            e$ = evaluatetotyp(e$, t): IF Error_Happened THEN GOTO errmes

        END IF

        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline

    END IF
END IF


IF n >= 1 THEN
    IF firstelement$ = "_MEMFILL" OR (firstelement$ = "MEMFILL" AND qbnexprefix_set = 1) THEN
        'get expressions
        typ$ = ""
        e$ = ""
        B = 0
        ne = 0
        FOR i2 = 2 TO n
            e2$ = getelement$(ca$, i2)
            IF e2$ = "(" THEN B = B + 1
            IF e2$ = ")" THEN B = B - 1
            IF (e2$ = "," OR UCASE$(e2$) = "AS") AND B = 0 THEN
                ne = ne + 1
                IF ne = 1 THEN blk$ = e$: e$ = ""
                IF ne = 2 THEN offs$ = e$: e$ = ""
                IF ne = 3 THEN bytes$ = e$: e$ = ""
                IF ne = 4 THEN var$ = e$: e$ = ""
                IF (UCASE$(e2$) = "AS" AND ne <> 4) OR (ne = 4 AND UCASE$(e2$) <> "AS") OR ne = 5 THEN a$ = "Expected _MEMFILL mem-reference,offset,bytes,variable|value[AS type]": GOTO errmes
            ELSE
                IF LEN(e$) = 0 THEN e$ = e2$ ELSE e$ = e$ + sp + e2$
            END IF
        NEXT
        IF ne < 3 OR e$ = "" THEN a$ = "Expected " + qbnexprefix$ + "MEMFILL mem-reference, offset, bytes, variable|value[AS type]": GOTO errmes
        IF ne = 3 THEN var$ = e$ ELSE typ$ = UCASE$(e$)

        IF firstelement$ = "_MEMFILL" THEN l$ = SCase$("_MemFill") + sp ELSE l$ = SCase$("MemFill") + sp

        e$ = fixoperationorder$(blk$): IF Error_Happened THEN GOTO errmes
        l$ = l$ + tlayout$

        test$ = evaluate(e$, typ): IF Error_Happened THEN GOTO errmes
        IF (typ AND ISUDT) = 0 OR (typ AND 511) <> 1 THEN a$ = "Expected " + qbnexprefix$ + "MEM type": GOTO errmes
        'the evaluatetotyp calls below only check the operands (they can raise errors); their text is not used
        test$ = evaluatetotyp(e$, -6)

        e$ = fixoperationorder$(offs$): IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp2 + "," + sp + tlayout$
        test$ = evaluatetotyp(e$, OFFSETTYPE - ISPOINTER): IF Error_Happened THEN GOTO errmes

        e$ = fixoperationorder$(bytes$): IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp2 + "," + sp + tlayout$
        test$ = evaluatetotyp(e$, OFFSETTYPE - ISPOINTER): IF Error_Happened THEN GOTO errmes

        IF ne = 3 THEN 'no AS
        e$ = fixoperationorder$(var$): IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp2 + "," + sp + tlayout$
        test$ = evaluate(e$, t)
        'a value that is not a variable (an extension) fills with its bytes in its own type
        IF (t AND ISREFERENCE) THEN
            test$ = evaluatetotyp(e$, -5): IF Error_Happened THEN GOTO errmes
            test$ = evaluatetotyp(e$, -6): IF Error_Happened THEN GOTO errmes
        END IF


    ELSE

        '... AS type method
        t = typname2typ(typ$)
        IF t = 0 THEN a$ = "Invalid type": GOTO errmes
        IF (t AND ISOFFSETINBITS) <> 0 OR (t AND ISUDT) <> 0 OR (t AND ISSTRING) THEN a$ = qbnexprefix$ + "MEMFILL requires numeric type": GOTO errmes
        IF (t AND ISPOINTER) THEN t = t - ISPOINTER
        'attempt conversion...
        e$ = fixoperationorder$(var$): IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp2 + "," + sp + tlayout$ + sp + SCase$("As") + sp + typ$
        e$ = evaluatetotyp(e$, t): IF Error_Happened THEN GOTO errmes
    END IF

    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    GOTO finishedline

END IF
END IF


'note: ABSOLUTE cannot be used without CALL
cispecial = 0
IF n > 1 THEN
    IF firstelement$ = "INTERRUPT" OR firstelement$ = "INTERRUPTX" THEN
        a$ = "CALL" + sp + firstelement$ + sp + "(" + sp + getelements$(a$, 2, n) + sp + ")"
        ca$ = "CALL" + sp + firstelement$ + sp + "(" + sp + getelements$(ca$, 2, n) + sp + ")"
        n = n + 3
        firstelement$ = "CALL"
        cispecial = 1
        'fall through
    END IF
END IF

usecall = 0
IF firstelement$ = "CALL" THEN
    usecall = 1
    IF n = 1 THEN a$ = "Expected CALL sub-name [(...)]": GOTO errmes
    cn$ = getelement$(ca$, 2): n$ = UCASE$(cn$)

    IF n > 2 THEN

        IF n <= 4 THEN a$ = "Expected CALL sub-name (...)": GOTO errmes
        IF getelement$(a$, 3) <> "(" OR getelement$(a$, n) <> ")" THEN a$ = "Expected CALL sub-name (...)": GOTO errmes
        a$ = n$ + sp + getelements$(a$, 4, n - 1)
        ca$ = cn$ + sp + getelements$(ca$, 4, n - 1)


        IF n$ = "INTERRUPT" OR n$ = "INTERRUPTX" THEN 'assume CALL INTERRUPT[X] request
        'print "CI: call interrupt command reached":sleep 1
        argn = 0
        n = numelements(a$)
        B = 0
        e$ = ""
        FOR i = 2 TO n
            e2$ = getelement$(ca$, i)
            IF e2$ = "(" THEN B = B + 1
            IF e2$ = ")" THEN B = B - 1
            IF (e2$ = "," AND B = 0) OR i = n THEN
                IF i = n THEN
                    IF e$ = "" THEN e$ = e2$ ELSE e$ = e$ + sp + e2$
                END IF
                argn = argn + 1
                IF argn = 1 THEN 'interrupt number
                e$ = fixoperationorder$(e$)
                IF Error_Happened THEN GOTO errmes
                l$ = SCase$("Call") + sp + n$ + sp2 + "(" + sp2 + tlayout$
                IF cispecial = 1 THEN l$ = n$ + sp + tlayout$
                e$ = evaluatetotyp(e$, 64&)
                IF Error_Happened THEN GOTO errmes
                'print "CI: evaluated interrupt number as ["+e$+"]":sleep 1
            END IF
            IF argn = 2 OR argn = 3 THEN 'inregs, outregs
            e$ = fixoperationorder$(e$)
            IF Error_Happened THEN GOTO errmes
            l$ = l$ + sp2 + "," + sp + tlayout$
            e2$ = e$
            e$ = evaluatetotyp(e$, -2) 'offset+size
            IF Error_Happened THEN GOTO errmes
            'print "CI: evaluated in/out regs ["+e2$+"] as ["+e$+"]":sleep 1
        END IF
        e$ = ""
    ELSE
        IF e$ = "" THEN e$ = e2$ ELSE e$ = e$ + sp + e2$
    END IF
NEXT
IF argn <> 3 THEN a$ = "Expected CALL INTERRUPT (interrupt-no, inregs, outregs)": GOTO errmes
IF cispecial = 0 THEN l$ = l$ + sp2 + ")"
layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
'print "CI: done":sleep 1
GOTO finishedline
END IF 'call interrupt


'call to CALL ABSOLUTE beyond reasonable doubt
IF n$ = "ABSOLUTE" THEN
    l$ = SCase$("Call" + sp + "Absolute" + sp2 + "(" + sp2)
    argn = 0
    n = numelements(a$)
    B = 0
    e$ = ""
    FOR i = 2 TO n
        e2$ = getelement$(ca$, i)
        IF e2$ = "(" THEN B = B + 1
        IF e2$ = ")" THEN B = B - 1
        IF (e2$ = "," AND B = 0) OR i = n THEN
            IF i < n THEN
                IF e$ = "" THEN a$ = "Expected expression before , or )": GOTO errmes
                '1. variable or value?
                e$ = fixoperationorder$(e$)
                IF Error_Happened THEN GOTO errmes
                l$ = l$ + tlayout$ + sp2 + "," + sp
                ignore$ = evaluate(e$, typ)
                IF Error_Happened THEN GOTO errmes

                IF (typ AND ISPOINTER) <> 0 AND (typ AND ISREFERENCE) <> 0 THEN

                    'assume standard variable
                    'assume not string/array/udt/etc
                    e$ = "VARPTR" + sp + "(" + sp + e$ + sp + ")"
                    e$ = evaluatetotyp(e$, UINTEGERTYPE - ISPOINTER)
                    IF Error_Happened THEN GOTO errmes

                ELSE

                    'assume not string
                    'single, double or integer64?
                    IF typ AND ISFLOAT THEN
                        IF (typ AND 511) = 32 THEN
                            e$ = evaluatetotyp(e$, SINGLETYPE - ISPOINTER)
                        ELSE
                            e$ = evaluatetotyp(e$, DOUBLETYPE - ISPOINTER)
                        END IF
                    ELSE
                        e$ = evaluatetotyp(e$, INTEGER64TYPE - ISPOINTER)
                    END IF
                    IF Error_Happened THEN GOTO errmes
                    'takes a unique number, as the value's temporary once did, so the
                    'numbers (and QIR labels) that follow stay the same
                    u = uniquenumber

                END IF

            ELSE
                IF e$ = "" THEN e$ = e2$ ELSE e$ = e$ + sp + e2$
                e$ = fixoperationorder(e$)
                IF Error_Happened THEN GOTO errmes
                l$ = l$ + tlayout$ + sp2 + ")"
                e$ = evaluatetotyp(e$, UINTEGERTYPE - ISPOINTER)
                IF Error_Happened THEN GOTO errmes
            END IF
            argn = argn + 1
            e$ = ""
        ELSE
            IF e$ = "" THEN e$ = e2$ ELSE e$ = e$ + sp + e2$
        END IF
    NEXT
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    GOTO finishedline
END IF

ELSE 'n>2

    a$ = n$
    ca$ = cn$
    usecall = 2

END IF 'n>2

n = numelements(a$)
firstelement$ = getelement$(a$, 1)

'valid SUB name
validsub = 0
findidsecondarg = "": IF n >= 2 THEN findidsecondarg = getelement$(a$, 2)
try = findid(firstelement$)
IF Error_Happened THEN GOTO errmes
DO WHILE try
    IF id.subfunc = 2 THEN validsub = 1: EXIT DO
    IF try = 2 THEN
        findidsecondarg = "": IF n >= 2 THEN findidsecondarg = getelement$(a$, 2)
        findanotherid = 1
        try = findid(firstelement$)
        IF Error_Happened THEN GOTO errmes
    ELSE
        try = 0
    END IF
LOOP
IF validsub = 0 THEN a$ = "Expected CALL sub-name [(...)]": GOTO errmes
END IF

'sub?
IF n >= 1 THEN

    IF firstelement$ = "?" THEN firstelement$ = "PRINT"

    findidsecondarg = "": IF n >= 2 THEN findidsecondarg = getelement$(a$, 2)
    try = findid(firstelement$)
    IF Error_Happened THEN GOTO errmes
    DO WHILE try
        IF id.subfunc = 2 THEN

            'check symbol
            s$ = removesymbol$(firstelement$ + "")
            IF Error_Happened THEN GOTO errmes
            IF ASC(id.musthave) = 36 THEN '="$"
            IF s$ <> "$" THEN GOTO notsubcall 'missing musthave "$"
        ELSE
            IF LEN(s$) THEN GOTO notsubcall 'unrequired symbol added
        END IF
        'check for variable assignment
        IF n > 1 THEN
            IF ASC(id.specialformat) <> 61 THEN '<>"="
            IF ASC(getelement$(a$, 2)) = 61 THEN GOTO notsubcall 'assignment, not sub call
        END IF
    END IF
    'check for array assignment
    IF n > 2 THEN
        IF firstelement$ <> "PRINT" AND firstelement$ <> "LPRINT" THEN
            IF getelement$(a$, 2) = "(" THEN
                B = 1
                FOR i = 3 TO n
                    e$ = getelement$(a$, i)
                    IF e$ = "(" THEN B = B + 1
                    IF e$ = ")" THEN
                        B = B - 1
                        IF B = 0 THEN
                            IF i = n THEN EXIT FOR
                            IF getelement$(a$, i + 1) = "=" THEN GOTO notsubcall
                        END IF
                    END IF
                NEXT
            END IF
        END IF
    END IF


    'generate error on driect _GL call
    IF firstelement$ = "_GL" THEN
        a$ = "Cannot call SUB _GL directly": GOTO errmes
    END IF

    IF firstelement$ = "VWATCH" THEN
        a$ = "Cannot call SUB VWATCH directly": GOTO errmes
    END IF

    IF firstelement$ = "OPEN" THEN
        'gwbasic or qbasic version?
        B = 0
        FOR x = 2 TO n
            a2$ = getelement$(a$, x)
            IF a2$ = "(" THEN B = B + 1
            IF a2$ = ")" THEN B = B - 1
            IF a2$ = "FOR" OR a2$ = "AS" THEN EXIT FOR 'qb style open verified
            IF B = 0 AND a2$ = "," THEN 'the gwbasic version includes a comma after the first string expression
            findanotherid = 1
            try = findid(firstelement$) 'id of sub_open_gwbasic
            IF Error_Happened THEN GOTO errmes
            EXIT FOR
        END IF
    NEXT
END IF


'IF findid(firstelement$) THEN
'IF id.subfunc = 2 THEN


IF firstelement$ = "CLOSE" OR firstelement$ = "RESET" THEN
    IF firstelement$ = "RESET" THEN
        IF n > 1 THEN a$ = "Syntax error - RESET takes no parameters": GOTO errmes
        l$ = SCase$("Reset")
    ELSE
        l$ = SCase$("Close")
    END IF

    IF n = 1 THEN
    ELSE
        l$ = l$ + sp
        B = 0
        s = 0
        a3$ = ""
        FOR x = 2 TO n
            a2$ = getelement$(ca$, x)
            IF a2$ = "(" THEN B = B + 1
            IF a2$ = ")" THEN B = B - 1
            IF a2$ = "#" AND B = 0 THEN
                IF s = 0 THEN s = 1 ELSE a$ = "Unexpected #": GOTO errmes
                l$ = l$ + "#" + sp2
                GOTO closenexta
            END IF

            IF a2$ = "," AND B = 0 THEN
                IF s = 2 THEN
                    e$ = fixoperationorder$(a3$)
                    IF Error_Happened THEN GOTO errmes
                    l$ = l$ + tlayout$ + sp2 + "," + sp
                    e$ = evaluatetotyp(e$, 64&)
                    IF Error_Happened THEN GOTO errmes
                    a3$ = ""
                    s = 0
                    GOTO closenexta
                ELSE
                    a$ = "Expected expression before ,": GOTO errmes
                END IF
            END IF

            s = 2
            IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$

            closenexta:
        NEXT

        IF s = 2 THEN
            e$ = fixoperationorder$(a3$)
            IF Error_Happened THEN GOTO errmes
            l$ = l$ + tlayout$
            e$ = evaluatetotyp(e$, 64&)
            IF Error_Happened THEN GOTO errmes
        ELSE
            l$ = LEFT$(l$, LEN(l$) - 1)
        END IF

    END IF
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    GOTO finishedline
END IF 'close


'data, restore, read
IF firstelement$ = "READ" THEN 'file input
xread ca$, n
IF Error_Happened THEN GOTO errmes
'note: layout done in xread sub
GOTO finishedline
END IF 'read


lineinput = 0
IF n >= 2 THEN
    IF firstelement$ = "LINE" AND secondelement$ = "INPUT" THEN
        lineinput = 1
        a$ = RIGHT$(a$, LEN(a$) - 5): ca$ = RIGHT$(ca$, LEN(ca$) - 5): n = n - 1 'remove "LINE"
        firstelement$ = "INPUT"
    END IF
END IF

IF firstelement$ = "INPUT" THEN 'file input
IF n > 1 THEN
    IF getelement$(a$, 2) = "#" THEN
        l$ = SCase$("Input") + sp + "#": IF lineinput THEN l$ = SCase$("Line") + sp + l$

        u$ = str2$(uniquenumber)
        'which file?
        IF n = 2 THEN a$ = "Expected # ... , ...": GOTO errmes
        a3$ = ""
        B = 0
        FOR i = 3 TO n
            a2$ = getelement$(ca$, i)
            IF a2$ = "(" THEN B = B + 1
            IF a2$ = ")" THEN B = B - 1
            IF a2$ = "," AND B = 0 THEN
                IF a3$ = "" THEN a$ = "Expected # ... , ...": GOTO errmes
                GOTO inputgotfn
            END IF
            IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
        NEXT
        inputgotfn:
        e$ = fixoperationorder$(a3$)
        IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp2 + tlayout$
        e$ = evaluatetotyp(e$, 64&)
        IF Error_Happened THEN GOTO errmes
        i = i + 1
        IF i > n THEN a$ = "Expected , ...": GOTO errmes
        a3$ = ""
        B = 0
        FOR i = i TO n
            a2$ = getelement$(ca$, i)
            IF a2$ = "(" THEN B = B + 1
            IF a2$ = ")" THEN B = B - 1
            IF i = n THEN
                IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
                a2$ = ",": B = 0
            END IF
            IF a2$ = "," AND B = 0 THEN
                IF a3$ = "" THEN a$ = "Expected , ...": GOTO errmes
                e$ = fixoperationorder$(a3$)
                IF Error_Happened THEN GOTO errmes
                l$ = l$ + sp2 + "," + sp + tlayout$
                e$ = evaluate(e$, t)
                IF Error_Happened THEN GOTO errmes
                IF (t AND ISREFERENCE) = 0 THEN a$ = "Expected variable-name": GOTO errmes
                IF (t AND ISSTRING) THEN
                    e$ = refer(e$, t, 0)
                    IF Error_Happened THEN GOTO errmes
                ELSE
                    IF lineinput THEN a$ = "Expected string-variable": GOTO errmes

                    'numeric variable: setrefer checks the target (the value comes from the runtime)
                    setrefer e$, t, "", 1
                    IF Error_Happened THEN GOTO errmes
                END IF
                IF i = n THEN EXIT FOR
                IF lineinput THEN a$ = "Too many variables": GOTO errmes
                a3$ = "": a2$ = ""
            END IF
            IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
        NEXT
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    END IF
END IF
END IF 'input#


IF firstelement$ = "INPUT" THEN
    l$ = SCase$("Input"): IF lineinput THEN l$ = SCase$("Line") + sp + l$
    commaneeded = 0
    i = 2

    IF getelement$(a$, i) = ";" THEN i = i + 1: l$ = l$ + sp + ";"

    a2$ = getelement$(ca$, i)
    IF LEFT$(a2$, 1) = CHR$(34) THEN
        e$ = fixoperationorder$(a2$): l$ = l$ + sp + tlayout$
        IF Error_Happened THEN GOTO errmes
        i = i + 1
        'MUST be followed by a ; or ,
        a2$ = getelement$(ca$, i)
        i = i + 1
        l$ = l$ + sp2 + a2$
        IF a2$ = ";" THEN
            IF lineinput THEN GOTO finishedpromptstring
            GOTO finishedpromptstring
        END IF
        IF a2$ = "," THEN
            GOTO finishedpromptstring
        END IF
        a$ = "Syntax error - Reference: INPUT [;] " + CHR$(34) + "[Question or statement text]" + CHR$(34) + "{,|;} variable[, ...] or INPUT ; variable[, ...]": GOTO errmes
    END IF
    'there was no promptstring, so print a ?
    finishedpromptstring:
    numvar = 0
    FOR i = i TO n
        IF commaneeded = 1 THEN
            a2$ = getelement$(ca$, i)
            IF a2$ <> "," THEN a$ = "Syntax error - comma expected": GOTO errmes
        ELSE

            B = 0
            e$ = ""
            FOR i2 = i TO n
                e2$ = getelement$(ca$, i2)
                IF e2$ = "(" THEN B = B + 1
                IF e2$ = ")" THEN B = B - 1
                IF e2$ = "," AND B = 0 THEN i2 = i2 - 1: EXIT FOR
                e$ = e$ + sp + e2$
            NEXT
            i = i2: IF i > n THEN i = n
            IF e$ = "" THEN a$ = "Expected variable": GOTO errmes
            e$ = RIGHT$(e$, LEN(e$) - 1)
            e$ = fixoperationorder$(e$)
            IF Error_Happened THEN GOTO errmes
            l$ = l$ + sp + tlayout$: IF i <> n THEN l$ = l$ + sp2 + ","
            e$ = evaluate(e$, t)
            IF Error_Happened THEN GOTO errmes
            IF (t AND ISREFERENCE) = 0 THEN a$ = "Expected variable": GOTO errmes

            IF (t AND ISSTRING) THEN
                e$ = refer(e$, t, 0)
                IF Error_Happened THEN GOTO errmes
                numvar = numvar + 1
                GOTO gotinputvar
            END IF

            IF lineinput THEN a$ = "Expected string variable": GOTO errmes
            IF (t AND ISARRAY) THEN
                IF (t AND ISOFFSETINBITS) THEN
                    a$ = "INPUT cannot handle BIT array elements": GOTO errmes
                END IF
            END IF
            e$ = refer(e$, t, 0)
            IF Error_Happened THEN GOTO errmes

            'assume it is a regular variable
            numvar = numvar + 1
            GOTO gotinputvar

        END IF
        gotinputvar:
        commaneeded = commaneeded + 1: IF commaneeded = 2 THEN commaneeded = 0
    NEXT
    IF numvar = 0 THEN a$ = "Syntax error - Reference: INPUT [;] " + CHR$(34) + "[Question or statement text]" + CHR$(34) + "{,|;} variable[, ...] or INPUT ; variable[, ...]": GOTO errmes
    IF lineinput = 1 AND numvar > 1 THEN a$ = "Too many variables": GOTO errmes
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    GOTO finishedline
END IF


IF firstelement$ = "WRITE" THEN 'file write
IF n > 1 THEN
    IF getelement$(a$, 2) = "#" THEN
        xfilewrite ca$, n
        IF Error_Happened THEN GOTO errmes
        GOTO finishedline
    END IF '#
END IF 'n>1
END IF '"write"

IF firstelement$ = "WRITE" THEN 'write
xwrite ca$, n
IF Error_Happened THEN GOTO errmes
GOTO finishedline
END IF '"write"

IF firstelement$ = "PRINT" THEN 'file print
IF n > 1 THEN
    IF getelement$(a$, 2) = "#" THEN
        xfileprint a$, ca$, n
        IF Error_Happened THEN GOTO errmes
        l$ = tlayout$
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    END IF '#
END IF 'n>1
END IF '"print"

IF firstelement$ = "PRINT" OR firstelement$ = "LPRINT" THEN
    IF secondelement$ <> "USING" THEN 'check to see if we need to auto-add semicolons
    elementon = 2
    redosemi:
    FOR i = elementon TO n - 1
        nextchar$ = getelement$(a$, i + 1)
        temp1$ = getelement$(a$, i)
        'no implied ; next to a relational/logical operator: PRINT a$ < "K", PRINT "abc" = "abc"
        IF INSTR(" = < > <> <= >= => =< AND OR XOR EQV IMP MOD NOT ", " " + nextchar$ + " ") THEN GOTO redosemi_next
        IF INSTR(" = < > <> <= >= => =< AND OR XOR EQV IMP MOD NOT * / \ ^ ", " " + temp1$ + " ") THEN GOTO redosemi_next
        IF nextchar$ <> ";" AND nextchar$ <> "," AND nextchar$ <> "+" AND nextchar$ <> ")" THEN
            beginpoint = INSTR(beginpoint, temp1$, CHR$(34))
            endpoint = INSTR(beginpoint + 1, temp1$, CHR$(34) + ",")
            IF beginpoint <> 0 AND endpoint <> 0 THEN 'if we have both positions
            'Quote without semicolon check (like PRINT "abc"123)
            textlength = endpoint - beginpoint - 1
            textvalue$ = MID$(temp1$, endpoint + 2, LEN(LTRIM$(STR$(textlength))))
            IF VAL(textvalue$) = textlength THEN
                insertelements a$, i, ";"
                insertelements ca$, i, ";"
                n = n + 1
                elementon = i + 2 'just a easy way to reduce redundant calls to the routine
                GOTO redosemi
            END IF
        END IF
        IF temp1$ <> "USING" THEN
            IF LEFT$(LTRIM$(nextchar$), 1) = CHR$(34) THEN
                IF temp1$ <> ";" AND temp1$ <> "," AND temp1$ <> "+" AND temp1$ <> "(" THEN
                    insertelements a$, i, ";"
                    insertelements ca$, i, ";"
                    n = n + 1
                    elementon = i + 2 'just a easy way to reduce redundant calls to the routine
                    GOTO redosemi
                END IF
            END IF
        END IF
    END IF
    redosemi_next:
NEXT
END IF

xprint a$, ca$, n
IF Error_Happened THEN GOTO errmes
l$ = tlayout$
layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
GOTO finishedline
END IF


IF firstelement$ = "CLEAR" THEN
    IF subfunc$ <> "" THEN a$ = "CLEAR cannot be used inside a SUB/FUNCTION": GOTO errmes
END IF

'LSET/RSET
IF firstelement$ = "LSET" OR firstelement$ = "RSET" THEN
    IF n = 1 THEN a$ = "Expected " + firstelement$ + " ...": GOTO errmes
    IF firstelement$ = "LSET" THEN l$ = SCase$("LSet") ELSE l$ = SCase$("RSet")
    dest$ = ""
    source$ = ""
    part = 1
    i = 2
    a3$ = ""
    B = 0
    DO
        IF i > n THEN
            IF part <> 2 OR a3$ = "" THEN a$ = "Expected LSET/RSET stringvariable=string": GOTO errmes
            source$ = a3$
            EXIT DO
        END IF
        a2$ = getelement$(ca$, i)
        IF a2$ = "(" THEN B = B + 1
        IF a2$ = ")" THEN B = B - 1
        IF a2$ = "=" AND B = 0 THEN
            IF part = 1 THEN dest$ = a3$: part = 2: a3$ = "": GOTO lrsetgotpart
        END IF
        IF LEN(a3$) THEN a3$ = a3$ + sp + a2$ ELSE a3$ = a2$
        lrsetgotpart:
        i = i + 1
    LOOP
    IF dest$ = "" THEN a$ = "Expected LSET/RSET stringvariable=string": GOTO errmes
    'check if it is a valid source string
    f$ = fixoperationorder$(dest$)
    IF Error_Happened THEN GOTO errmes
    l$ = l$ + sp + tlayout$ + sp + "="
    e$ = evaluate(f$, sourcetyp)
    IF Error_Happened THEN GOTO errmes
    IF LSetRecord&(e$, sourcetyp) THEN
        'record = record (QBasic): the bytes of the source TYPE, aligned and padded with spaces
        IF udtxvariable(LSetRecord&(e$, sourcetyp)) THEN a$ = "LSET/RSET cannot copy a TYPE that has a variable-length STRING field": GOTO errmes
        source$ = fixoperationorder$(source$)
        IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp + tlayout$
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        e$ = evaluate(source$, sourcetyp)
        IF Error_Happened THEN GOTO errmes
        IF LSetRecord&(e$, sourcetyp) = 0 THEN a$ = "LSET/RSET of a TYPE variable expects a TYPE variable after =": GOTO errmes
        IF udtxvariable(LSetRecord&(e$, sourcetyp)) THEN a$ = "LSET/RSET cannot copy a TYPE that has a variable-length STRING field": GOTO errmes
        GOTO finishedline
    END IF
    IF (sourcetyp AND ISREFERENCE) = 0 OR (sourcetyp AND ISSTRING) = 0 THEN a$ = "LSET/RSET expects a string variable/array-element as its first argument": GOTO errmes
    dest$ = evaluatetotyp(f$, ISSTRING)
    IF Error_Happened THEN GOTO errmes
    source$ = fixoperationorder$(source$)
    IF Error_Happened THEN GOTO errmes
    l$ = l$ + sp + tlayout$
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    source$ = evaluatetotyp(source$, ISSTRING)
    IF Error_Happened THEN GOTO errmes
    GOTO finishedline
END IF

'SWAP
IF firstelement$ = "SWAP" THEN
    IF n < 4 THEN a$ = "Expected SWAP ... , ...": GOTO errmes
    B = 0
    ele = 1
    e1$ = ""
    e2$ = ""
    FOR i = 2 TO n
        e$ = getelement$(ca$, i)
        IF e$ = "(" THEN B = B + 1
        IF e$ = ")" THEN B = B - 1
        IF e$ = "," AND B = 0 THEN
            IF ele = 2 THEN a$ = "Expected SWAP ... , ...": GOTO errmes
            ele = 2
        ELSE
            IF ele = 1 THEN e1$ = e1$ + sp + e$ ELSE e2$ = e2$ + sp + e$
        END IF
    NEXT
    IF e2$ = "" THEN a$ = "Expected SWAP ... , ...": GOTO errmes
    e1$ = RIGHT$(e1$, LEN(e1$) - 1): e2$ = RIGHT$(e2$, LEN(e2$) - 1)

    e1$ = fixoperationorder(e1$)
    IF Error_Happened THEN GOTO errmes
    e1l$ = tlayout$
    e2$ = fixoperationorder(e2$)
    IF Error_Happened THEN GOTO errmes
    e2l$ = tlayout$
    e1$ = evaluate(e1$, e1typ): e2$ = evaluate(e2$, e2typ)
    IF Error_Happened THEN GOTO errmes
    IF (e1typ AND ISREFERENCE) = 0 OR (e2typ AND ISREFERENCE) = 0 THEN a$ = "Expected variable": GOTO errmes

    layoutdone = 1
    l$ = SCase$("Swap") + sp + e1l$ + sp2 + "," + sp + e2l$
    IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$

    'swap strings?
    IF (e1typ AND ISSTRING) THEN
        IF (e2typ AND ISSTRING) = 0 THEN a$ = "Type mismatch": GOTO errmes
        e1$ = refer(e1$, e1typ, 0): e2$ = refer(e2$, e2typ, 0)
        IF Error_Happened THEN GOTO errmes
        GOTO finishedline
    END IF

    'swap UDT?
    'note: entire UDTs, unlike thier elements cannot be swapped like standard variables
    '      as UDT sizes may vary, and to avoid a malloc operation, QBNex should allocate a buffer
    '      in global.txt for the purpose of swapping each UDT type

    IF e1typ AND ISUDT THEN
        a$ = e1$
        'retrieve ID
        i = INSTR(a$, sp3)
        IF i THEN
            idnumber = VAL(LEFT$(a$, i - 1)): a$ = RIGHT$(a$, LEN(a$) - i)
            getid idnumber
            IF Error_Happened THEN GOTO errmes
            u = VAL(a$)
            i = INSTR(a$, sp3): a$ = RIGHT$(a$, LEN(a$) - i): E = VAL(a$)
            i = INSTR(a$, sp3): o$ = RIGHT$(a$, LEN(a$) - i)
            n$ = "UDT_" + RTRIM$(id.n): IF id.t = 0 THEN n$ = "ARRAY_" + n$ + "[0]"
            IF E = 0 THEN 'not an element of UDT u
            lhsscope$ = scope$
            e$ = e2$: t2 = e2typ
            IF (t2 AND ISUDT) = 0 THEN a$ = "Expected SWAP with similar user defined type": GOTO errmes
            idnumber2 = VAL(e$)
            getid idnumber2
            IF Error_Happened THEN GOTO errmes
            n2$ = "UDT_" + RTRIM$(id.n): IF id.t = 0 THEN n2$ = "ARRAY_" + n2$ + "[0]"
            i = INSTR(e$, sp3): e$ = RIGHT$(e$, LEN(e$) - i): u2 = VAL(e$)
            i = INSTR(e$, sp3): e$ = RIGHT$(e$, LEN(e$) - i): e2 = VAL(e$)

            i = INSTR(e$, sp3): o2$ = RIGHT$(e$, LEN(e$) - i)
            'WARNING: u2 may need minor modifications based on e to see if they are the same
            IF u <> u2 OR e2 <> 0 THEN a$ = "Expected SWAP with similar user defined type": GOTO errmes
            GOTO finishedline
        END IF 'e=0
    END IF 'i
END IF 'isudt

'cull irrelavent flags to make comparison possible
e1typc = e1typ
IF e1typc AND ISPOINTER THEN e1typc = e1typc - ISPOINTER
IF e1typc AND ISINCONVENTIONALMEMORY THEN e1typc = e1typc - ISINCONVENTIONALMEMORY
IF e1typc AND ISARRAY THEN e1typc = e1typc - ISARRAY
IF e1typc AND ISUNSIGNED THEN e1typc = e1typc - ISUNSIGNED
IF e1typc AND ISUDT THEN e1typc = e1typc - ISUDT
e2typc = e2typ
IF e2typc AND ISPOINTER THEN e2typc = e2typc - ISPOINTER
IF e2typc AND ISINCONVENTIONALMEMORY THEN e2typc = e2typc - ISINCONVENTIONALMEMORY
IF e2typc AND ISARRAY THEN e2typc = e2typc - ISARRAY
IF e2typc AND ISUNSIGNED THEN e2typc = e2typc - ISUNSIGNED
IF e2typc AND ISUDT THEN e2typc = e2typc - ISUDT
IF e1typc <> e2typc THEN a$ = "Type mismatch": GOTO errmes
t = e1typ
IF t AND ISOFFSETINBITS THEN a$ = "Cannot SWAP bit-length variables": GOTO errmes
B = t AND 511
t$ = str2$(B): IF B > 64 THEN t$ = "float80"
e1$ = refer(e1$, e1typ, 0): e2$ = refer(e2$, e2typ, 0)
IF Error_Happened THEN GOTO errmes
GOTO finishedline
END IF

IF firstelement$ = "OPTION" THEN
    IF optionexplicit = 0 THEN e$ = " or OPTION " + qbnexprefix$ + "EXPLICIT" ELSE e$ = ""
    IF optionexplicitarray = 0 THEN e$ = e$ + " or OPTION " + qbnexprefix$ + "EXPLICITARRAY"
    IF n = 1 THEN a$ = "Expected OPTION BASE" + e$: GOTO errmes
    e$ = getelement$(a$, 2)
    SELECT CASE e$
    CASE "BASE"
        l$ = getelement$(a$, 3)
        IF l$ <> "0" AND l$ <> "1" THEN a$ = "Expected OPTION BASE 0 or 1": GOTO errmes
        IF l$ = "1" THEN optionbase = 1 ELSE optionbase = 0
        l$ = SCase$("Option" + sp + "Base") + sp + l$
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    CASE "EXPLICIT", "_EXPLICIT"
        IF e$ = "EXPLICIT" AND qbnexprefix$ = "_" THEN
            IF optionexplicit = 0 THEN e$ = " or OPTION " + qbnexprefix$ + "EXPLICIT" ELSE e$ = ""
            IF optionexplicitarray = 0 THEN e$ = e$ + " or OPTION " + qbnexprefix$ + "EXPLICITARRAY"
            a$ = "Expected OPTION BASE" + e$: GOTO errmes
        END IF

        opex_desiredState = -1
        IF optionexplicit = 0 THEN
            IF opex_recompileAttempts = 0 THEN
                opex_recompileAttempts = opex_recompileAttempts + 1
                GOTO do_recompile
            END IF
        END IF

        l$ = SCase$("Option") + sp
        IF e$ = "EXPLICIT" THEN l$ = l$ + SCase$("Explicit") ELSE l$ = l$ + SCase$("_Explicit")
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    CASE "EXPLICITARRAY", "_EXPLICITARRAY"
        IF e$ = "EXPLICITARRAY" AND qbnexprefix$ = "_" THEN
            IF optionexplicit = 0 THEN e$ = " or OPTION " + qbnexprefix$ + "EXPLICIT" ELSE e$ = ""
            IF optionexplicitarray = 0 THEN e$ = e$ + " or OPTION " + qbnexprefix$ + "EXPLICITARRAY"
            a$ = "Expected OPTION BASE" + e$: GOTO errmes
        END IF

        opexarray_desiredState = -1
        IF optionexplicitarray = 0 THEN
            IF opexarray_recompileAttempts = 0 THEN
                opexarray_recompileAttempts = opexarray_recompileAttempts + 1
                GOTO do_recompile
            END IF
        END IF

        l$ = SCase$("Option") + sp
        IF e$ = "EXPLICITARRAY" THEN l$ = l$ + SCase$("ExplicitArray") ELSE l$ = l$ + SCase$("_ExplicitArray")
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    CASE ELSE
        IF optionexplicit = 0 THEN e$ = " or OPTION " + qbnexprefix$ + "EXPLICIT" ELSE e$ = ""
        IF optionexplicitarray = 0 THEN e$ = e$ + " or OPTION " + qbnexprefix$ + "EXPLICITARRAY"
        a$ = "Expected OPTION BASE" + e$: GOTO errmes
    END SELECT
END IF

'any other "unique" subs can be processed above

id2 = id

targetid = currentid

IF AutoConsoleOnlyEligible THEN
    IF RequiresGuiCore%(RTRIM$(id2.n)) THEN AutoConsoleOnlyEligible = 0
END IF

IF RTRIM$(id2.callname) = "sub_stub" THEN a$ = "Command not implemented": GOTO errmes

IF n > 1 THEN
    IF id2.args = 0 THEN a$ = "SUB does not require any arguments": GOTO errmes
END IF

SetDependency id2.Dependency

seperateargs_error = 0
passedneeded = seperateargs(getelements(a$, 2, n), getelements(ca$, 2, n), passed&)
IF seperateargs_error THEN a$ = seperateargs_error_message: GOTO errmes

'backup args to local string array space before calling evaluate
FOR i = 1 TO id2.args
    separgs_local$(i) = separgs$(i)
NEXT
FOR i = 1 TO id2.args + 1
    separgslayout_local$(i) = separgslayout$(i)
NEXT




'note: seperateargs finds the arguments to pass and sets passed& as necessary
'      FIXOPERTIONORDER is not called on these args yet
'      what we need it to do is build a second array of layout info at the same time
'   ref:DIM SHARED separgslayout(100) AS STRING
'   the above array stores what layout info (if any) goes BEFORE the arg in question
'       it has one extra index which is the arg after

IF usecall THEN
    IF id.internal_subfunc THEN
        IF usecall = 1 THEN l$ = SCase$("Call") + sp + SCase$(RTRIM$(id.cn)) + RTRIM$(id.musthave) + sp2 + "(" + sp2
        IF usecall = 2 THEN l$ = SCase$("Call") + sp + SCase$(RTRIM$(id.cn)) + RTRIM$(id.musthave) + sp 'sp at end for easy parsing
    ELSE
        IF usecall = 1 THEN l$ = SCase$("Call") + sp + RTRIM$(id.cn) + RTRIM$(id.musthave) + sp2 + "(" + sp2
        IF usecall = 2 THEN l$ = SCase$("Call") + sp + RTRIM$(id.cn) + RTRIM$(id.musthave) + sp 'sp at end for easy parsing
    END IF
ELSE
    IF id.internal_subfunc THEN
        l$ = SCase$(RTRIM$(id.cn)) + RTRIM$(id.musthave) + sp
    ELSE
        l$ = RTRIM$(id.cn) + RTRIM$(id.musthave) + sp
    END IF
END IF

addedlayout = 0

fieldcall = 0
'GET/PUT field exception
IF RTRIM$(id2.callname) = "sub_get" OR RTRIM$(id2.callname) = "sub_put" THEN
    IF passed AND 2 THEN
        'regular GET/PUT call with variable provided
        passed = passed - 2 'for complience with existing methods, remove 'passed' flag for the passing of a variable
    ELSE
        'FIELD GET/PUT call with variable omited
        IF RTRIM$(id2.callname) = "sub_get" THEN fieldcall = 1 ELSE fieldcall = 2
    END IF
END IF 'field exception

IF RTRIM$(id2.callname) = "sub_timer" OR RTRIM$(id2.callname) = "sub_key" THEN 'spacing exception
IF usecall = 0 THEN
    l$ = LEFT$(l$, LEN(l$) - 1) + sp2
END IF
END IF

FOR i = 1 TO id2.args
    targettyp = CVL(MID$(id2.arg, -3 + i * 4, 4))
    nele = ASC(MID$(id2.nele, i, 1))
    nelereq = ASC(MID$(id2.nelereq, i, 1))

    addlayout = 1 'omits option values in layout (eg. BINARY="2")
    convertspacing = 0 'if an 'equation' is next, it will be preceeded by a space
    x$ = separgslayout_local$(i)
    DO WHILE LEN(x$)
        x = ASC(x$)
        IF x THEN
            convertspacing = 0
            x2$ = MID$(x$, 2, x)
            x$ = RIGHT$(x$, LEN(x$) - x - 1)

            s = 0
            an = 0
            x3$ = RIGHT$(l$, 1)
            IF x3$ = sp THEN s = 1
            IF x3$ = sp2 THEN
                s = 2
                IF alphanumeric(ASC(RIGHT$(l$, 2))) THEN an = 1
            ELSE
                IF alphanumeric(ASC(x3$)) THEN an = 1
            END IF
            s1 = s

            IF alphanumeric(ASC(x2$)) THEN convertspacing = 1


            IF x2$ = "LPRINT" THEN

                'x2$="LPRINT"
                'x$=CHR$(0)
                'x3$=[sp] from WIDTH[sp]
                'therefore...
                's=1
                'an=0
                'convertspacing=1



            END IF


            IF (an = 1 OR addedlayout = 1) AND alphanumeric(ASC(x2$)) <> 0 THEN


                s = 1 'force space
                x2$ = x2$ + sp2
                GOTO customlaychar
            END IF

            IF x2$ = "=" THEN
                s = 1
                x2$ = x2$ + sp
                GOTO customlaychar
            END IF

            IF x2$ = "#" THEN
                s = 1
                x2$ = x2$ + sp2
                GOTO customlaychar
            END IF

            IF x2$ = "," THEN x2$ = x2$ + sp: GOTO customlaychar


            IF x$ = CHR$(0) THEN 'substitution
            IF x2$ = "STEP" THEN x2$ = x2$ + sp2: GOTO customlaychar
            x2$ = x2$ + sp: GOTO customlaychar
        END IF

        'default solution sp2+?+sp2
        x2$ = x2$ + sp2


        customlaychar:
        IF s = 0 THEN s = 2
        IF s <> s1 THEN
            IF s1 THEN l$ = LEFT$(l$, LEN(l$) - 1)
            IF s = 1 THEN l$ = l$ + sp
            IF s = 2 THEN l$ = l$ + sp2
        END IF

        IF (RTRIM$(id2.callname) = "sub_timer" OR RTRIM$(id2.callname) = "sub_key") AND i = id2.args THEN 'spacing exception
        IF x2$ <> ")" + sp2 THEN
            l$ = LEFT$(l$, LEN(l$) - 1) + sp
        END IF
    END IF

    l$ = l$ + x2$

ELSE
    addlayout = 0
    x$ = RIGHT$(x$, LEN(x$) - 1)
END IF
addedlayout = 0
LOOP


'---better sub syntax checking begins here---


IF targettyp = -3 THEN
    IF separgs_local$(i) = "N-LL" THEN a$ = "Expected array name": GOTO errmes
    'names of numeric arrays have ( ) automatically appended (nothing else)
    e$ = separgs_local$(i)

    IF INSTR(e$, sp) = 0 THEN 'one element only
    try_string$ = e$
    try = findid(try_string$)
    IF Error_Happened THEN GOTO errmes
    DO
        IF try THEN
            IF id.arraytype THEN
                IF (id.arraytype AND ISSTRING) = 0 THEN
                    e$ = e$ + sp + "(" + sp + ")"
                    EXIT DO
                END IF
            END IF
            '---
            IF try = 2 THEN findanotherid = 1: try = findid(try_string$) ELSE try = 0
            IF Error_Happened THEN GOTO errmes
        END IF 'if try
        IF try = 0 THEN 'add symbol?
        IF LEN(removesymbol$(try_string$)) = 0 THEN
            IF Error_Happened THEN GOTO errmes
            a = ASC(try_string$)
            IF a >= 97 AND a <= 122 THEN a = a - 32
            IF a = 95 THEN a = 91
            a = a - 64
            'only a name (A-Z or _) has a DEFtype suffix; a number written where the array belongs has none
            IF a >= 1 AND a <= 27 THEN
                IF LEN(defineextaz(a)) THEN try_string$ = try_string$ + defineextaz(a): try = findid(try_string$)
            END IF
            IF Error_Happened THEN GOTO errmes
        END IF
    END IF 'try=0
LOOP UNTIL try = 0
END IF 'one element only


e$ = fixoperationorder$(e$)
IF Error_Happened THEN GOTO errmes
IF convertspacing = 1 AND addlayout = 1 THEN l$ = LEFT$(l$, LEN(l$) - 1) + sp
IF addlayout THEN l$ = l$ + tlayout$: addedlayout = 1
e$ = evaluatetotyp(e$, -2)
IF Error_Happened THEN GOTO errmes
GOTO sete
END IF '-3


IF targettyp = -2 THEN
    e$ = fixoperationorder$(e$)
    IF Error_Happened THEN GOTO errmes
    IF convertspacing = 1 AND addlayout = 1 THEN l$ = LEFT$(l$, LEN(l$) - 1) + sp
    IF addlayout THEN l$ = l$ + tlayout$: addedlayout = 1
    e$ = evaluatetotyp(e$, -2)
    IF Error_Happened THEN GOTO errmes
    GOTO sete
END IF '-2

IF targettyp = -4 THEN

    IF fieldcall THEN
        i = id2.args + 1
        EXIT FOR
    END IF

    IF separgs_local$(i) = "N-LL" THEN a$ = "Expected variable name/array element": GOTO errmes
    e$ = fixoperationorder$(separgs_local$(i))
    IF Error_Happened THEN GOTO errmes
    IF convertspacing = 1 AND addlayout = 1 THEN l$ = LEFT$(l$, LEN(l$) - 1) + sp
    IF addlayout THEN l$ = l$ + tlayout$: addedlayout = 1

    'GET/PUT RANDOM-ACCESS override
    IF firstelement$ = "GET" OR firstelement$ = "PUT" THEN
        e2$ = e$ 'backup
        e$ = evaluate(e$, sourcetyp)
        IF Error_Happened THEN GOTO errmes
        IF (sourcetyp AND ISSTRING) THEN
            IF (sourcetyp AND ISFIXEDLENGTH) = 0 THEN
                'GET into a variable-length string takes the string itself; PUT falls through,
                'except for a whole array, which both take element by element
                IF firstelement$ = "GET" OR ((sourcetyp AND ISARRAY) <> 0 AND RIGHT$(e$, 2) = sp3 + "0") THEN
                    e$ = refer(e$, sourcetyp, 0)
                    IF Error_Happened THEN GOTO errmes
                    GOTO sete
                END IF
            END IF
        END IF
        e$ = e2$ 'restore
    END IF 'override

    e$ = evaluatetotyp(e$, -4)
    IF Error_Happened THEN GOTO errmes
    GOTO sete
END IF '-4

IF separgs_local$(i) <> "N-LL" THEN 'an omitted argument needs no checks

    e2$ = fixoperationorder$(separgs_local$(i))
    IF Error_Happened THEN GOTO errmes
    IF convertspacing = 1 AND addlayout = 1 THEN l$ = LEFT$(l$, LEN(l$) - 1) + sp
    IF addlayout THEN l$ = l$ + tlayout$: addedlayout = 1

    e$ = evaluate(e2$, sourcetyp)
    IF Error_Happened THEN GOTO errmes

    IF sourcetyp AND ISOFFSET THEN
        IF (targettyp AND ISOFFSET) = 0 THEN
            IF id2.internal_subfunc = 0 THEN a$ = "Cannot convert _OFFSET type to other types": GOTO errmes
        END IF
    END IF

    IF RTRIM$(id2.callname) = "sub_paint" THEN
        IF i = 3 THEN
            IF (sourcetyp AND ISSTRING) THEN
                targettyp = ISSTRING
            END IF
        END IF
    END IF

    IF LEFT$(separgs_local$(i), 2) = "(" + sp THEN dereference = 1 ELSE dereference = 0

    'pass by reference
    IF (targettyp AND ISPOINTER) THEN
        IF dereference = 0 THEN 'check deferencing wasn't used

        'note: array pointer
        IF (targettyp AND ISARRAY) THEN
            IF (sourcetyp AND ISREFERENCE) = 0 THEN a$ = "Expected arrayname()": GOTO errmes
            IF (sourcetyp AND ISARRAY) = 0 THEN a$ = "Expected arrayname()": GOTO errmes

            'check arrays are of same type
            targettyp2 = targettyp: sourcetyp2 = sourcetyp
            targettyp2 = targettyp2 AND (511 + ISOFFSETINBITS + ISUDT + ISSTRING + ISFIXEDLENGTH + ISFLOAT)
            sourcetyp2 = sourcetyp2 AND (511 + ISOFFSETINBITS + ISUDT + ISSTRING + ISFIXEDLENGTH + ISFLOAT)
            IF sourcetyp2 <> targettyp2 THEN a$ = "Incorrect array type passed to sub": GOTO errmes

            'check arrayname was followed by '()'
            IF targettyp AND ISUDT THEN
                'get UDT info
                udtrefid = VAL(e$)
                getid udtrefid
                IF Error_Happened THEN GOTO errmes
                udtrefi = INSTR(e$, sp3) 'end of id
                udtrefi2 = INSTR(udtrefi + 1, e$, sp3) 'end of u
                udtrefu = VAL(MID$(e$, udtrefi + 1, udtrefi2 - udtrefi - 1))
                udtrefi3 = INSTR(udtrefi2 + 1, e$, sp3) 'skip e
                udtrefe = VAL(MID$(e$, udtrefi2 + 1, udtrefi3 - udtrefi2 - 1))
                o$ = RIGHT$(e$, LEN(e$) - udtrefi3)
                'note: most of the UDT info above is not required
                IF LEFT$(o$, 4) <> "(0)*" THEN a$ = "Expected arrayname()": GOTO errmes
            ELSE
                IF RIGHT$(e$, 2) <> sp3 + "0" THEN a$ = "Expected arrayname()": GOTO errmes
            END IF

            idnum = VAL(e$)
            getid idnum
            IF Error_Happened THEN GOTO errmes

            IF targettyp AND ISFIXEDLENGTH THEN
                targettypsize = CVL(MID$(id2.argsize, i * 4 - 4 + 1, 4))
                IF id.tsize <> targettypsize THEN a$ = "Incorrect array type passed to sub": GOTO errmes
            END IF

            IF MID$(sfcmemargs(targetid), i, 1) = CHR$(1) THEN 'cmem required?
            IF cmemlist(idnum) = 0 THEN
                cmemlist(idnum) = 1
                recompile = 1
            END IF
        END IF

        IF id.linkid = 0 THEN
            'if id.linkid is 0, it means the number of array elements is definietly
            'known of the array being passed, this is not some "fake"/unknown array.
            'using the numer of array elements of a fake array would be dangerous!


            IF nelereq = 0 THEN
                'only continue if the number of array elements required is unknown
                'and it needs to be set

                IF id.arrayelements > 0 THEN '2009

                nelereq = id.arrayelements
                MID$(id2.nelereq, i, 1) = CHR$(nelereq)

            END IF

            'print rtrim$(id2.n)+">nelereq=";nelereq

            ids(targetid) = id2: idMarkGen = idMarkGen + 1

        ELSE

            'the number of array elements required is known AND
            'the number of elements in the array to be passed is known

            IF id.arrayelements <> nelereq THEN a$ = "Passing arrays with a differing number of elements to a SUB/FUNCTION is not supported": GOTO errmes


        END IF
    END IF

    e$ = refer(e$, sourcetyp, 1)
    IF Error_Happened THEN GOTO errmes
    GOTO sete

END IF 'target is an array

'note: not an array...
'target is not an array

IF (targettyp AND ISSTRING) = 0 THEN
    IF (sourcetyp AND ISREFERENCE) THEN
        idnum = VAL(e$) 'id# of sourcetyp

        targettyp2 = targettyp: sourcetyp2 = sourcetyp

        'get info about source/target
        arr = 0: IF (sourcetyp2 AND ISARRAY) THEN arr = 1
        passudtelement = 0: IF (targettyp2 AND ISUDT) = 0 AND (sourcetyp2 AND ISUDT) <> 0 THEN passudtelement = 1: sourcetyp2 = sourcetyp2 - ISUDT

        'remove flags irrelevant for comparison... ISPOINTER,ISREFERENCE,ISINCONVENTIONALMEMORY,ISARRAY
        targettyp2 = targettyp2 AND (511 + ISOFFSETINBITS + ISUDT + ISFLOAT + ISSTRING)
        sourcetyp2 = sourcetyp2 AND (511 + ISOFFSETINBITS + ISUDT + ISFLOAT + ISSTRING)

        'compare types
        IF sourcetyp2 = targettyp2 THEN

            IF sourcetyp AND ISUDT THEN
                'udt/udt array
                getid VAL(e$)
                IF Error_Happened THEN GOTO errmes
            ELSE
                'not a udt
                IF arr THEN
                    IF (sourcetyp2 AND ISOFFSETINBITS) THEN a$ = "Cannot pass BIT array offsets": GOTO errmes
                    e$ = refer(e$, sourcetyp, 0)
                    IF Error_Happened THEN GOTO errmes
                ELSE
                    e$ = refer(e$, sourcetyp, 1)
                    IF Error_Happened THEN GOTO errmes
                END IF
            END IF 'udt?

            IF MID$(sfcmemargs(targetid), i, 1) = CHR$(1) THEN 'cmem required?
            IF cmemlist(idnum) = 0 THEN
                cmemlist(idnum) = 1
                recompile = 1
            END IF
        END IF

        GOTO sete
    END IF 'similar
END IF 'reference
ELSE 'not a string
    'its a string
    IF (sourcetyp AND ISREFERENCE) THEN
        idnum = VAL(e$) 'id# of sourcetyp
        IF MID$(sfcmemargs(targetid), i, 1) = CHR$(1) THEN 'cmem required?
        IF cmemlist(idnum) = 0 THEN
            cmemlist(idnum) = 1
            recompile = 1
        END IF
    END IF
END IF 'reference
END IF 'its a string

END IF 'dereference check
END IF 'target is a pointer

'note: Target is not a pointer...

'String-numeric mismatch?
IF targettyp AND ISSTRING THEN
    IF (sourcetyp AND ISSTRING) = 0 THEN
        nth = i
        IF ids(targetid).args = 1 THEN a$ = "String required for sub": GOTO errmes
        a$ = str_nth$(nth) + " sub argument requires a string": GOTO errmes
    END IF
END IF
IF (targettyp AND ISSTRING) = 0 THEN
    IF sourcetyp AND ISSTRING THEN
        nth = i
        IF ids(targetid).args = 1 THEN a$ = "Number required for sub": GOTO errmes
        a$ = str_nth$(nth) + " sub argument requires a number": GOTO errmes
    END IF
END IF

'change to "non-pointer" value
IF (sourcetyp AND ISREFERENCE) THEN
    e$ = refer(e$, sourcetyp, 0)
    IF Error_Happened THEN GOTO errmes
END IF

IF explicitreference = 0 THEN
    IF targettyp AND ISUDT THEN
        nth = i
        IF qbnexprefix_set AND udtxcname(targettyp AND 511) = "_MEM" THEN
            x$ = "'" + MID$(RTRIM$(udtxcname(targettyp AND 511)), 2) + "'"
        ELSE
            x$ = "'" + RTRIM$(udtxcname(targettyp AND 511)) + "'"
        END IF
        IF ids(targetid).args = 1 THEN a$ = "TYPE " + x$ + " required for sub": GOTO errmes
        a$ = str_nth$(nth) + " sub argument requires TYPE " + x$: GOTO errmes
    END IF
ELSE
    IF sourcetyp AND ISUDT THEN a$ = "Number required for sub": GOTO errmes
END IF

IF (targettyp AND ISPOINTER) THEN 'pointer required
    'a numeric value passed by reference takes a unique number, as its temporary once did,
    'so the numbers (and QIR labels) that follow stay the same
    IF (targettyp AND ISSTRING) = 0 THEN u = uniquenumber
END IF

END IF 'not "NULL"

sete:
NEXT

'note: i=id.args+1
x$ = separgslayout_local$(i)
DO WHILE LEN(x$)
    x = ASC(x$)
    IF x THEN
        x2$ = MID$(x$, 2, x)
        x$ = RIGHT$(x$, LEN(x$) - x - 1)

        s = 0
        an = 0
        x3$ = RIGHT$(l$, 1)
        IF x3$ = sp THEN s = 1
        IF x3$ = sp2 THEN
            s = 2
            IF alphanumeric(ASC(RIGHT$(l$, 2))) THEN an = 1
            'if asc(right$(l$,2))=34 then an=1
        ELSE
            IF alphanumeric(ASC(x3$)) THEN an = 1
            'if asc(x3$)=34 then an=1
        END IF
        s1 = s

        IF (an = 1 OR addedlayout = 1) AND alphanumeric(ASC(x2$)) <> 0 THEN
            s = 1 'force space
            x2$ = x2$ + sp2
            GOTO customlaychar2
        END IF

        IF x2$ = "=" THEN
            s = 1
            x2$ = x2$ + sp
            GOTO customlaychar2
        END IF

        IF x2$ = "#" THEN
            s = 1
            x2$ = x2$ + sp2
            GOTO customlaychar2
        END IF

        IF x2$ = "," THEN x2$ = x2$ + sp: GOTO customlaychar2

        IF x$ = CHR$(0) THEN 'substitution
        IF x2$ = "STEP" THEN x2$ = SCase$("Step") + sp2: GOTO customlaychar2
        x2$ = x2$ + sp: GOTO customlaychar2
    END IF

    'default solution sp2+?+sp2
    x2$ = x2$ + sp2
    customlaychar2:
    IF s = 0 THEN s = 2
    IF s <> s1 THEN
        IF s1 THEN l$ = LEFT$(l$, LEN(l$) - 1)
        IF s = 1 THEN l$ = l$ + sp
        IF s = 2 THEN l$ = l$ + sp2
    END IF
    l$ = l$ + x2$

ELSE
    addlayout = 0
    x$ = RIGHT$(x$, LEN(x$) - 1)
END IF
addedlayout = 0
LOOP


FOR i = 1 TO id2.args: IrArgs(i) = separgs_local$(i): NEXT
IrSubCall targetid, id2.args, passed&

layoutdone = 1
x$ = RIGHT$(l$, 1): IF x$ = sp OR x$ = sp2 THEN l$ = LEFT$(l$, LEN(l$) - 1)
IF usecall = 1 THEN l$ = l$ + sp2 + ")"
IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$
GOTO finishedline


END IF

IF try = 2 THEN
    findidsecondarg = "": IF n >= 2 THEN findidsecondarg = getelement$(a$, 2)
    findanotherid = 1
    try = findid(firstelement$)
    IF Error_Happened THEN GOTO errmes
ELSE
    try = 0
END IF
LOOP

END IF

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
    IF EOF(fh) = 0 AND (incRangeEnd(inclevel) = 0 OR inclinenumber(inclevel) < incRangeEnd(inclevel)) THEN
        LINE INPUT #fh, x$
        IF LEN(defFnBodyText$) THEN x$ = DefFn_IncludeLine$(x$) 'its DEF FN became a FUNCTION (deffn.bas)
        x$ = StdLib_HideLocals$(incname(inclevel), inclinenumber(inclevel) + 1, x$) 'a library module's own variables (imports.bas)
        a3$ = ClassSyntax_ProcessLine$(x$)
        'counted first: TopLevelRuntime_ProcessLine$ records this line's number
        inclinenumber(inclevel) = inclinenumber(inclevel) + 1
        a3$ = TopLevelRuntime_ProcessLine$(a3$)
        continuelinefrom = 0
        'create extended error string 'incerror$'
        errorLineInInclude = inclinenumber(inclevel)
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
    a3$ = ClassSyntax_DequeueDeferredLine$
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

'check for open controls (copy #1)
IF controllevel THEN
    a$ = "Unidentified open control block"
    SELECT CASE controltype(controllevel)
    CASE 1: a$ = "IF without END IF"
    CASE 2: a$ = "FOR without NEXT"
    CASE 3, 4: a$ = "DO without LOOP"
    CASE 5: a$ = "WHILE without WEND"
    CASE 10 TO 19: a$ = "SELECT CASE without END SELECT"
    CASE 32: a$ = "SUB/FUNCTION without END SUB/FUNCTION"
    END SELECT
    linenumber = controlref(controllevel)
    GOTO errmes
END IF
IF ExecCounter > 0 THEN linenumber = ExecRef(ExecCounter): a$ = "$IF without $END IF": GOTO errmes

IF ideindentsubs = 0 THEN
    IF LEN(subfunc) THEN a$ = "SUB/FUNCTION without END SUB/FUNCTION": GOTO errmes
END IF


'close the error handler (cannot be put in 'closemain' because subs/functions can also add error jumps to this file)



'Set cmem flags for subs/functions requiring data passed in cmem
FOR i = 1 TO idn
    IF cmemlist(i) THEN 'must be in cmem

    getid i
    IF Error_Happened THEN GOTO errmes


    IF id.sfid THEN 'it is an argument of a sub/function


    i2 = id.sfid
    x = id.sfarg


    'check if cmem flag is set, if not then set it & force recompile
    IF MID$(sfcmemargs(i2), x, 1) <> CHR$(1) THEN
        MID$(sfcmemargs(i2), x, 1) = CHR$(1)




        recompile = 1
    END IF
END IF
END IF
NEXT i

unresolved = 0
FOR i = 1 TO idn
    getid i
    IF Error_Happened THEN GOTO errmes


    IF id.subfunc THEN
        FOR i2 = 1 TO id.args
            t = CVL(MID$(id.arg, i2 * 4 - 3, 4))
            IF t > 0 THEN
                IF (t AND ISPOINTER) THEN
                    IF (t AND ISARRAY) THEN


                        nele = ASC(MID$(id.nele, i2, 1))
                        nelereq = ASC(MID$(id.nelereq, i2, 1))


                        IF nele <> nelereq THEN


                            unresolved = unresolved + 1
                            sflistn = sflistn + 1
                            IF sflistn > UBOUND(sfidlist) THEN
                                REDIM _PRESERVE sfidlist(sflistn * 2) AS LONG
                                REDIM _PRESERVE sfarglist(sflistn * 2) AS INTEGER
                                REDIM _PRESERVE sfelelist(sflistn * 2) AS INTEGER
                            END IF
                            sfidlist(sflistn) = i
                            sfarglist(sflistn) = i2
                            sfelelist(sflistn) = nelereq '0 means still unknown
                        END IF
                    END IF
                END IF
            END IF
        NEXT
    END IF
NEXT

'is recompilation required to resolve this?
'The program's code is the same whether or not the number of dimensions of an array
'parameter is known: another pass only finds a procedure that uses its parameter with
'another number of dimensions than it is given, to report it at its line. So it is worth
'one only when a call told a number the procedure did not find out itself. Every
'procedure with an array parameter that the program does not call (most of a package)
'used to cost a whole second pass.
learned = 0
IF unresolved > 0 THEN
    FOR i = 1 TO idn
        IF ids(i).sfid > 0 AND ids(i).sfarg > 0 AND ids(i).arraytype <> 0 THEN
            nelereq = ASC(ids(ids(i).sfid).nelereq, ids(i).sfarg)
            IF nelereq <> 0 AND nelereq <> arrayelementslist(i) AND nelereq <> ASC(ids(ids(i).sfid).nele, ids(i).sfarg) THEN learned = -1: EXIT FOR
        END IF
    NEXT
END IF
IF learned THEN
    IF lastunresolved = -1 THEN
        'first pass
        recompile = 1
    ELSE
        'not first pass
        IF unresolved < lastunresolved THEN
            recompile = 1
        END IF
    END IF
END IF 'unresolved
lastunresolved = unresolved

'IDEA!
'have a flag to record if anything gets resolved in a pass
'if not then it's time to stop
'the problem is the same amount of new problems may be created by a
'resolve as those that get fixed
'also/or.. could it be that previous fixes are overridden in a recompile
'          by a new fix? if so, it would give these effects



xi = 1
FOR x = 1 TO commonarraylistn
    varname$ = getelement$(commonarraylist, xi): xi = xi + 1
    typ$ = getelement$(commonarraylist, xi): xi = xi + 1
    dimmethod2 = VAL(getelement$(commonarraylist, xi)): xi = xi + 1
    dimshared2 = VAL(getelement$(commonarraylist, xi)): xi = xi + 1
    'find the array ID (try method)
    t = typname2typ(typ$)
    IF Error_Happened THEN GOTO errmes
    IF (t AND ISUDT) = 0 THEN varname$ = varname$ + type2symbol$(typ$)
    IF Error_Happened THEN GOTO errmes


    try = findid(varname$)
    IF Error_Happened THEN GOTO errmes
    DO WHILE try
        IF id.arraytype THEN GOTO foundcommonarray2
        IF try = 2 THEN findanotherid = 1: try = findid(varname$) ELSE try = 0
        IF Error_Happened THEN GOTO errmes
    LOOP
    foundcommonarray2:


    IF id.arrayelements = -1 THEN
        IF arrayelementslist(currentid) <> 0 THEN recompile = 1
    END IF
NEXT

IF vWatchDesiredState <> vWatchOn THEN
    vWatchRecompileAttempts = vWatchRecompileAttempts + 1
    recompile = 1
END IF

IF recompile THEN
    do_recompile:
    recompile = 0
    FOR closeall = 1 TO 255
        IF closeall <> 26 THEN CLOSE closeall 'keep the temp folder lock (#26): closing it lets a parallel qb take the folder
    NEXT
        'temp folder lock #26 stays held (no close/relock window)
        GOTO recompile
    END IF

    labelValidationResult = ValidatePendingLabels%
    IF labelValidationResult = 1 THEN GOTO do_recompile
    IF labelValidationResult = 2 THEN a$ = ModuleError$: GOTO errmes

    IF AutoConsoleOnlyEligible THEN
        IF DEPENDENCY(DEPENDENCY_CONSOLE_ONLY) = 0 THEN
            DEPENDENCY(DEPENDENCY_CONSOLE_ONLY) = 1
            AutoConsoleOnlyActive = -1
            Console = 1
        END IF
    END IF






    'return to 'main'
    subfunc$ = ""


    IF vWatchOn = 1 THEN
        vWatchVariable "", 1
    END IF




    FOR closeall = 1 TO 255
        IF closeall <> 26 THEN CLOSE closeall 'keep the temp folder lock (#26): closing it lets a parallel qb take the folder
    NEXT
        'temp folder lock #26 stays held (no close/relock window)

        ReportUnusedVariableWarnings
        HaltOnPromotedWarnings

        FinishCompilerProgress

        'the program is written after every check (labels, DATA, warnings) that can end the build;
        'IrFinish packs the QIR with the runner and ends the compiler
        IF HasErrors% THEN ExitCompilerProcess
        IrFinish CMDLineFile, outputfile_cmd$

        qberror_test:
        E = 1
        RESUME NEXT

        qberror:
        '_CONSOLE ON
        '_ECHO "A QB error has occurred (and you have compiled in debugging support)."
        '_ECHO "Some key information (qbnex.bas):"
        '_ECHO "Error" + STR$(ERR)
        '_ECHO "Description: " + _ERRORMESSAGE$
        '_ECHO "Line" + STR$(_ERRORLINE)
        'IF _INCLERRORLINE THEN
        '    _ECHO "Included line" + STR$(_INCLERRORLINE)
        '    _ECHO "Included file " + _INCLERRORFILE$
        'END IF
        '_ECHO ""
        '_ECHO "Loaded source file details:"
        '_ECHO "qberrorhappened =" + STR$(qberrorhappened) + "; qberrorhappenedvalue =" + STR$(qberrorhappenedvalue) + "; linenumber =" + STR$(linenumber)
        '_ECHO "ca$ = {" + ca$ + "}"
        '_ECHO "linefragment = {" + linefragment+ "}"

        IF Debug THEN ShowQbErrorDebugDisplay
        'not for the source file or an $INCLUDE file that cannot be opened (qberrorhappened
        '-1 is the probe that opens the source, -2 and -3 open an include; 53 file not found,
        '76 path not found, 75 access denied): "Cannot locate source file" or "File ... cannot
        'be read" follows
        IF NOT ((ERR = 53 OR ERR = 75 OR ERR = 76) AND qberrorhappened < 0) THEN PRINT "QIR: internal error"; ERR; "at line"; _ERRORLINE; _INCLERRORLINE; _INCLERRORFILE$

        qberrorhappenedvalue = qberrorhappened
        qberrorhappened = 1

        LogQbErrorDetails

        IF qberrorhappenedvalue >= 0 THEN
            a$ = "UNEXPECTED INTERNAL COMPILER ERROR! (error" + STR$(ERR) + " at compiler line" + STR$(_ERRORLINE) + ")": GOTO errmes 'internal comiler error
        END IF


        qberrorcode = ERR
        qberrorline = ERL
        IF qberrorhappenedvalue = -1 THEN RESUME qberrorhappened1
        IF qberrorhappenedvalue = -2 THEN RESUME qberrorhappened2
        IF qberrorhappenedvalue = -3 THEN RESUME qberrorhappened3
        END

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

        FUNCTION isoperator (a2$)
            'most elements are names and numbers: reject them before the comparisons
            'below (no operator is longer than _ANDALSO or starts with a digit, a
            'bracket, a quote, a comma, a period or another letter than A E I M N O X)
            ln = LEN(a2$)
            IF ln = 0 OR ln > 8 THEN EXIT FUNCTION
            c = ASC(a2$)
            IF c >= 48 AND c <= 57 THEN EXIT FUNCTION
            IF c = 34 OR c = 40 OR c = 41 OR c = 44 OR c = 46 THEN EXIT FUNCTION
            IF (c >= 65 AND c <= 90) OR (c >= 97 AND c <= 122) THEN
                SELECT CASE c AND 223
                    CASE 65, 69, 73, 77, 78, 79, 88
                    CASE ELSE: EXIT FUNCTION
                END SELECT
            END IF
            a$ = UCASE$(a2$)
            l = 0
            l = l + 1: IF a$ = "IMP" THEN GOTO opfound
            l = l + 1: IF a$ = "EQV" THEN GOTO opfound
            l = l + 1: IF a$ = "XOR" THEN GOTO opfound
            l = l + 1: IF a$ = "OR" OR a$ = "_ORELSE" THEN GOTO opfound
            l = l + 1: IF a$ = "AND" OR a$ = "_ANDALSO" THEN GOTO opfound
            l = l + 1: IF a$ = "NOT" THEN GOTO opfound
            l = l + 1
            IF a$ = "=" THEN GOTO opfound
            IF a$ = ">" THEN GOTO opfound
            IF a$ = "<" THEN GOTO opfound
            IF a$ = "<>" THEN GOTO opfound
            IF a$ = "<=" THEN GOTO opfound
            IF a$ = ">=" THEN GOTO opfound
            l = l + 1
            IF a$ = "+" THEN GOTO opfound
            IF a$ = "-" THEN GOTO opfound '!CAREFUL! could be negation
            l = l + 1: IF a$ = "MOD" THEN GOTO opfound
            l = l + 1: IF a$ = "\" THEN GOTO opfound
            l = l + 1
            IF a$ = "*" THEN GOTO opfound
            IF a$ = "/" THEN GOTO opfound
            'NEGATION LEVEL (MUST BE SET AFTER CALLING ISOPERATOR BY CONTEXT)
            l = l + 1: IF a$ = CHR$(241) THEN GOTO opfound
            l = l + 1: IF a$ = "^" THEN GOTO opfound
            EXIT FUNCTION
            opfound:
            isoperator = l
        END FUNCTION

        FUNCTION isuinteger (i$)
            IF LEN(i$) = 0 THEN EXIT FUNCTION
            IF ASC(i$, 1) = 48 AND LEN(i$) > 1 THEN EXIT FUNCTION
            FOR c = 1 TO LEN(i$)
                v = ASC(i$, c)
                IF v < 48 OR v > 57 THEN EXIT FUNCTION
            NEXT
            isuinteger = -1
        END FUNCTION

        FUNCTION isvalidvariable (a$)
            FOR i = 1 TO LEN(a$)
                c = ASC(a$, i)
                t = 0
                IF c >= 48 AND c <= 57 THEN t = 1 'numeric
                IF c >= 65 AND c <= 90 THEN t = 2 'uppercase
                IF c >= 97 AND c <= 122 THEN t = 2 'lowercase
                IF c = 95 THEN t = 2 '_ underscore
                IF t = 2 OR (t = 1 AND i > 1) THEN
                    'valid (continue)
                ELSE
                    IF i = 1 THEN isvalidvariable = 0: EXIT FUNCTION
                    EXIT FOR
                END IF
            NEXT

            'All characters matched base identifier rules (letters, digits after first, underscore).
            IF i > LEN(a$) THEN
                isvalidvariable = 1
                EXIT FUNCTION
            END IF

            'Typed suffix begins at the first character that failed the loop (e.g. "name$" at "$").
            e$ = MID$(a$, i)
            IF e$ = "%%" OR e$ = "~%%" THEN isvalidvariable = 1: EXIT FUNCTION
            IF e$ = "%" OR e$ = "~%" THEN isvalidvariable = 1: EXIT FUNCTION
            IF e$ = "&" OR e$ = "~&" THEN isvalidvariable = 1: EXIT FUNCTION
            IF e$ = "&&" OR e$ = "~&&" THEN isvalidvariable = 1: EXIT FUNCTION
            IF e$ = "!" OR e$ = "#" OR e$ = "##" THEN isvalidvariable = 1: EXIT FUNCTION
            IF e$ = "$" THEN isvalidvariable = 1: EXIT FUNCTION
            IF e$ = "`" THEN isvalidvariable = 1: EXIT FUNCTION
            IF LEFT$(e$, 1) <> "$" AND LEFT$(e$, 1) <> "`" THEN isvalidvariable = 0: EXIT FUNCTION
            e$ = RIGHT$(e$, LEN(e$) - 1)
            IF isuinteger(e$) THEN isvalidvariable = 1: EXIT FUNCTION
            isvalidvariable = 0
        END FUNCTION

        '$INCLUDE:'utilities\tokens.bas'
        '$INCLUDE:'utilities\imports.bas'
        '$INCLUDE:'utilities\deffn.bas'
        '$INCLUDE:'utilities\classes.bas'
        '$INCLUDE:'utilities\syntax_ext.bas'


        SUB makeidrefer (ref$, typ AS LONG)
            ref$ = str2$(currentid)
            typ = id.t + ISREFERENCE
        END SUB

        FUNCTION operatorusage (operator$, typ AS LONG, info$, lhs AS LONG, rhs AS LONG, result AS LONG)
            lhs = 7: rhs = 7: result = 0
            'return values
            '1 = use info$ as the operator without any other changes
            '2 = use the function returned in info$ to apply this operator
            '    upon left and right side of equation
            '3=  bracket left and right side with negation and change operator to info$
            '4=  BINARY NOT l.h.s, then apply operator in info$
            '5=  UNARY, bracket up rhs, apply operator info$ to left, rebracket again

            'lhs & rhs bit-field values
            '1=integeral
            '2=floating point
            '4=string
            '8=bool

            'string operator
            IF (typ AND ISSTRING) THEN
                lhs = 4: rhs = 4
                result = 4
                IF operator$ = "+" THEN info$ = "qbs_add": operatorusage = 2: EXIT FUNCTION
                result = 8
                IF operator$ = "=" THEN info$ = "qbs_equal": operatorusage = 2: EXIT FUNCTION
                IF operator$ = "<>" THEN info$ = "qbs_notequal": operatorusage = 2: EXIT FUNCTION
                IF operator$ = ">" THEN info$ = "qbs_greaterthan": operatorusage = 2: EXIT FUNCTION
                IF operator$ = "<" THEN info$ = "qbs_lessthan": operatorusage = 2: EXIT FUNCTION
                IF operator$ = ">=" THEN info$ = "qbs_greaterorequal": operatorusage = 2: EXIT FUNCTION
                IF operator$ = "<=" THEN info$ = "qbs_lessorequal": operatorusage = 2: EXIT FUNCTION
                            END IF

            'assume numeric operator
            lhs = 1 + 2: rhs = 1 + 2
            IF operator$ = "^" THEN result = 2: info$ = "pow2": operatorusage = 2: EXIT FUNCTION
            IF operator$ = CHR$(241) THEN info$ = "-": operatorusage = 5: EXIT FUNCTION
            IF operator$ = "/" THEN
                info$ = "/ ": operatorusage = 1
                'for / division, either the lhs or the rhs must be a float so the
                'result is in floating point form
                IF (typ AND ISFLOAT) THEN
                    'lhs is a float
                    lhs = 2
                    rhs = 1 + 2
                ELSE
                    'lhs isn't a float!
                    lhs = 1 + 2
                    rhs = 2
                END IF
                result = 2
                EXIT FUNCTION
            END IF
            IF operator$ = "*" THEN info$ = "*": operatorusage = 1: EXIT FUNCTION
            IF operator$ = "+" THEN info$ = "+": operatorusage = 1: EXIT FUNCTION
            IF operator$ = "-" THEN info$ = "-": operatorusage = 1: EXIT FUNCTION

            result = 8
            IF operator$ = "=" THEN info$ = "==": operatorusage = 3: EXIT FUNCTION
            IF operator$ = ">" THEN info$ = ">": operatorusage = 3: EXIT FUNCTION
            IF operator$ = "<" THEN info$ = "<": operatorusage = 3: EXIT FUNCTION
            IF operator$ = "<>" THEN info$ = "!=": operatorusage = 3: EXIT FUNCTION
            IF operator$ = "<=" THEN info$ = "<=": operatorusage = 3: EXIT FUNCTION
            IF operator$ = ">=" THEN info$ = ">=": operatorusage = 3: EXIT FUNCTION
            'short-circuit: && / || give 1/0, usage 3 negates to the BASIC -1/0
            IF UCASE$(operator$) = "_ANDALSO" THEN info$ = "&&": operatorusage = 3: EXIT FUNCTION
            IF UCASE$(operator$) = "_ORELSE" THEN info$ = "||": operatorusage = 3: EXIT FUNCTION

            lhs = 1: rhs = 1: result = 1
            operator$ = UCASE$(operator$)
            IF operator$ = "MOD" THEN info$ = "%": operatorusage = 1: EXIT FUNCTION
            IF operator$ = "\" THEN info$ = "/ ": operatorusage = 1: EXIT FUNCTION
            IF operator$ = "IMP" THEN info$ = "|": operatorusage = 4: EXIT FUNCTION
            IF operator$ = "EQV" THEN info$ = "^": operatorusage = 4: EXIT FUNCTION
            IF operator$ = "XOR" THEN info$ = "^": operatorusage = 1: EXIT FUNCTION
            IF operator$ = "OR" THEN info$ = "|": operatorusage = 1: EXIT FUNCTION
            IF operator$ = "AND" THEN info$ = "&": operatorusage = 1: EXIT FUNCTION

            lhs = 7
            IF operator$ = "NOT" THEN info$ = "~": operatorusage = 5: EXIT FUNCTION

            
        END FUNCTION

        FUNCTION refer$ (a2$, typ AS LONG, method AS LONG)
            typbak = typ
            'method: 0 resolve the reference to the value it holds: typ becomes the
            '          value's type and the result is a placeholder
            '        1 return the variable's internal name (the key of the used-variable
            '          list), typ is left unchanged

            a$ = a2$

            'retrieve ID
            i = INSTR(a$, sp3)
            IF i THEN
                idnumber = VAL(LEFT$(a$, i - 1)): a$ = RIGHT$(a$, LEN(a$) - i)
            ELSE
                idnumber = VAL(a$)
            END IF
            getid idnumber
            IF Error_Happened THEN EXIT FUNCTION

            'UDT?
            IF typ AND ISUDT THEN
                IF method = 1 THEN
                    n$ = "UDT_" + RTRIM$(id.n)
                    IF id.t = 0 THEN n$ = "ARRAY_" + n$
                    refer$ = scope$ + n$
                    EXIT FUNCTION
                END IF
                u = VAL(a$)
                i = INSTR(a$, sp3): a$ = RIGHT$(a$, LEN(a$) - i): E = VAL(a$)
                IF E = 0 THEN Give_Error "User defined types in expressions are invalid": EXIT FUNCTION
                IF typ AND ISOFFSETINBITS THEN Give_Error "Cannot resolve bit-length variables inside user defined types": EXIT FUNCTION
                IF typ AND ISSTRING THEN
                    IF typ AND ISFIXEDLENGTH THEN
                        typ = STRINGTYPE + ISFIXEDLENGTH 'ISPOINTER retained, it is still a pointer!
                    ELSE
                        typ = STRINGTYPE
                    END IF
                ELSE
                    typ = typ - ISUDT - ISREFERENCE - ISPOINTER
                    IF typ AND ISARRAY THEN typ = typ - ISARRAY
                    t$ = typkind$(typ, "")
                    IF Error_Happened THEN EXIT FUNCTION
                END IF
                refer$ = "@"
                EXIT FUNCTION
            END IF

            'array?
            IF id.arraytype THEN
                IF method = 1 THEN
                    refer$ = RTRIM$(id.callname)
                    typ = typbak
                    EXIT FUNCTION
                END IF
                typ = typ - ISPOINTER - ISREFERENCE 'typ now looks like a regular value
                IF (typ AND ISSTRING) = 0 AND (typ AND ISOFFSETINBITS) = 0 THEN
                    'the element's type: typkind$ has no value form for the array flag
                    IF typkind$(typ AND NOT ISARRAY, "") <> "num" THEN Give_Error "Unsupported array element type": EXIT FUNCTION
                END IF
                refer$ = "@"
                EXIT FUNCTION
            END IF 'array

            'variable?
            IF id.t THEN
                r$ = RTRIM$(id.n)
                t = id.t
                'remove irrelavant flags
                IF (t AND ISINCONVENTIONALMEMORY) THEN t = t - ISINCONVENTIONALMEMORY
                IF (t AND ISSTRING) THEN
                    IF (t AND ISFIXEDLENGTH) THEN
                        r$ = scope$ + "STRING" + str2(id.tsize) + "_" + r$
                    ELSE
                        r$ = scope$ + "STRING_" + r$
                    END IF
                ELSEIF (t AND ISOFFSETINBITS) THEN
                    IF (t AND ISUNSIGNED) THEN r$ = scope$ + "UBIT" + str2(t AND 511) + "_" + r$ ELSE r$ = scope$ + "BIT" + str2(t AND 511) + "_" + r$
                ELSE
                    n$ = ""
                    IF t = BYTETYPE THEN n$ = "BYTE_"
                    IF t = UBYTETYPE THEN n$ = "UBYTE_"
                    IF t = INTEGERTYPE THEN n$ = "INTEGER_"
                    IF t = UINTEGERTYPE THEN n$ = "UINTEGER_"
                    IF t = LONGTYPE THEN n$ = "LONG_"
                    IF t = ULONGTYPE THEN n$ = "ULONG_"
                    IF t = INTEGER64TYPE THEN n$ = "INTEGER64_"
                    IF t = UINTEGER64TYPE THEN n$ = "UINTEGER64_"
                    IF t = SINGLETYPE THEN n$ = "SINGLE_"
                    IF t = DOUBLETYPE THEN n$ = "DOUBLE_"
                    IF t = FLOATTYPE THEN n$ = "FLOAT_"
                    IF t = OFFSETTYPE THEN n$ = "OFFSET_"
                    IF t = UOFFSETTYPE THEN n$ = "UOFFSET_"
                    IF LEN(n$) THEN r$ = scope$ + n$ + r$
                END IF
                IF (t AND ISPOINTER) THEN t = t - ISPOINTER
                typ = t
                IF method = 1 THEN
                    typ = typbak
                    refer$ = r$
                ELSE
                    refer$ = "@"
                END IF
                EXIT FUNCTION
            END IF 'variable

        END FUNCTION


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


        SUB setrefer (a2$, typ2 AS LONG, e2$, method AS LONG)
            'Checks an assignment of e2$ to the reference a2$ (and declares what the
            'evaluation needs); the QIR for it comes from the IrRhs* state set here.
            'method: 0 evaluate e$ to the reference's type
            '        1 only check the reference (the value comes from elsewhere; e2$ is not used)
            a$ = a2$: typ = typ2: e$ = e2$
            IF method <> 1 THEN e$ = fixoperationorder$(e$)
            IF Error_Happened THEN EXIT SUB
            tl$ = tlayout$
            IrRhsState = ""
            IF method <> 1 THEN IrRhsSrc = e2$: IrRhsFixed = e$: IrRhsLayout = tl$: IrRhsState = IrSymState$

            'retrieve ID
            i = INSTR(a$, sp3)
            IF i THEN
                idnumber = VAL(LEFT$(a$, i - 1)): a$ = RIGHT$(a$, LEN(a$) - i)
            ELSE
                idnumber = VAL(a$)
            END IF
            getid idnumber
            IF Error_Happened THEN EXIT SUB

            'UDT?
            IF typ AND ISUDT THEN
                u = VAL(a$)
                i = INSTR(a$, sp3): a$ = RIGHT$(a$, LEN(a$) - i): E = VAL(a$)

                IF E <> 0 AND u = 1 THEN 'Setting _MEM type elements is not allowed!
                Give_Error "Cannot set read-only element of _MEM TYPE": EXIT SUB
            END IF

            IF E = 0 THEN
                'the whole UDT: the right side must be the same type
                IF method <> 0 THEN Give_Error "Unexpected internal code reference to UDT": EXIT SUB
                lhsscope$ = scope$
                e$ = evaluate(e$, t2)
                IF Error_Happened THEN EXIT SUB
                IF (t2 AND ISUDT) = 0 THEN Give_Error "Expected = similar user defined type": EXIT SUB

                IF (t2 AND ISREFERENCE) = 0 THEN
                    e2 = 0: u2 = t2 AND 511
                ELSE
                    idnumber2 = VAL(e$)
                    getid idnumber2
                    IF Error_Happened THEN EXIT SUB
                    i = INSTR(e$, sp3): e$ = RIGHT$(e$, LEN(e$) - i): u2 = VAL(e$)
                    i = INSTR(e$, sp3): e$ = RIGHT$(e$, LEN(e$) - i): e2 = VAL(e$)
                END IF
                IF u <> u2 OR e2 <> 0 THEN Give_Error "Expected = similar user defined type": EXIT SUB
                tlayout$ = tl$
                EXIT SUB
            END IF 'e=0

            IF typ AND ISOFFSETINBITS THEN Give_Error "Cannot resolve bit-length variables inside user defined types": EXIT SUB
            IF typ AND ISSTRING THEN
                IF method = 0 THEN e$ = evaluatetotyp(e$, STRINGTYPE - ISPOINTER)
                IF Error_Happened THEN EXIT SUB
            ELSE
                typ = typ - ISUDT - ISREFERENCE - ISPOINTER
                IF typ AND ISARRAY THEN typ = typ - ISARRAY
                IF method = 0 THEN e$ = evaluatetotyp(e$, typ)
                IF Error_Happened THEN EXIT SUB
            END IF
            tlayout$ = tl$
            EXIT SUB
        END IF

        'array?
        IF id.arraytype THEN
            typ = typ - ISPOINTER - ISREFERENCE 'typ now looks like a regular value
            IF (typ AND ISSTRING) = 0 AND (typ AND ISOFFSETINBITS) = 0 THEN
                'a numeric element must be one of the stored sizes
                b = typ AND 511: ok = 0
                IF typ AND ISFLOAT THEN
                    IF b = 32 OR b = 64 OR b = 256 THEN ok = 1
                ELSE
                    IF b = 8 OR b = 16 OR b = 32 OR b = 64 THEN ok = 1
                    IF typ AND ISOFFSET THEN ok = 1
                END IF
                IF ok = 0 THEN Give_Error "Unsupported array element type": EXIT SUB
            END IF
            IF method = 0 THEN
                e$ = evaluatetotyp(e$, typ)
                IF Error_Happened THEN EXIT SUB
            END IF
            tlayout$ = tl$
            EXIT SUB
        END IF 'array

        'variable?
        IF id.t THEN
            t = id.t
            'remove irrelavant flags
            IF (t AND ISINCONVENTIONALMEMORY) THEN t = t - ISINCONVENTIONALMEMORY
            typ = t
            IF method = 0 THEN
                IF (t AND ISSTRING) THEN
                    e$ = evaluatetotyp(e$, ISSTRING)
                ELSEIF (t AND ISOFFSETINBITS) THEN
                    IF (t AND ISUNSIGNED) THEN e$ = evaluatetotyp(e$, 64& + ISUNSIGNED) ELSE e$ = evaluatetotyp(e$, 64&)
                ELSE
                    e$ = evaluatetotyp(e$, t - ISPOINTER)
                END IF
                IF Error_Happened THEN EXIT SUB
            END IF
            tlayout$ = tl$
            EXIT SUB
        END IF 'variable

        tlayout$ = tl$
    END SUB

    FUNCTION str2$ (v AS LONG)
        str2$ = _TRIM$(STR$(v))
    END FUNCTION

    FUNCTION str2u64$ (v~&&)
        str2u64$ = LTRIM$(RTRIM$(STR$(v~&&)))
    END FUNCTION


    SUB xfileprint (a$, ca$, n)
        u$ = str2$(uniquenumber)
        IF n = 2 THEN Give_Error "Expected # ... , ...": EXIT SUB
        a3$ = ""
        b = 0
        FOR i = 3 TO n
            a2$ = getelement$(ca$, i)
            IF a2$ = "(" THEN b = b + 1
            IF a2$ = ")" THEN b = b - 1
            IF a2$ = "," AND b = 0 THEN
                IF a3$ = "" THEN Give_Error "Expected # ... , ...": EXIT SUB
                GOTO printgotfn
            END IF
            IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
        NEXT
        Give_Error "Expected # ... ,": EXIT SUB
        printgotfn:
        e$ = fixoperationorder$(a3$)
        IF Error_Happened THEN EXIT SUB
        l$ = SCase$("Print") + sp + "#" + sp2 + tlayout$ + sp2 + ","
        e$ = evaluatetotyp(e$, 64&)
        IF Error_Happened THEN EXIT SUB
        i = i + 1

        'PRINT USING? (file)
        IF n >= i THEN
            IF getelement(a$, i) = "USING" THEN
                'get format string
                fpujump:
                l$ = l$ + sp + SCase$("Using")
                e$ = "": b = 0: puformat$ = ""
                FOR i = i + 1 TO n
                    a2$ = getelement(ca$, i)
                    IF a2$ = "(" THEN b = b + 1
                    IF a2$ = ")" THEN b = b - 1
                    IF b = 0 THEN
                        IF a2$ = "," THEN Give_Error "Expected PRINT USING #filenumber, formatstring ; ...": EXIT SUB
                        IF a2$ = ";" THEN
                            e$ = fixoperationorder$(e$)
                            IF Error_Happened THEN EXIT SUB
                            l$ = l$ + sp + tlayout$ + sp2 + ";"
                            e$ = evaluate(e$, typ)
                            IF Error_Happened THEN EXIT SUB
                            IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                            IF Error_Happened THEN EXIT SUB
                            IF (typ AND ISSTRING) = 0 THEN Give_Error "Expected PRINT USING #filenumber, formatstring ; ...": EXIT SUB
                            puformat$ = e$
                            EXIT FOR
                        END IF ';
                    END IF 'b
                    IF LEN(e$) THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
                NEXT
                IF puformat$ = "" THEN Give_Error "Expected PRINT USING #filenumber, formatstring ; ...": EXIT SUB
                IF i = n THEN Give_Error "Expected PRINT USING #filenumber, formatstring ; ...": EXIT SUB
                'print expressions
                b = 0
                e$ = ""
                last = 0
                FOR i = i + 1 TO n
                    a2$ = getelement(ca$, i)
                    IF a2$ = "(" THEN b = b + 1
                    IF a2$ = ")" THEN b = b - 1
                    IF b = 0 THEN
                        IF a2$ = ";" OR a2$ = "," THEN
                            fprintulast:
                            e$ = fixoperationorder$(e$)
                            IF Error_Happened THEN EXIT SUB
                            IF last THEN l$ = l$ + sp + tlayout$ ELSE l$ = l$ + sp + tlayout$ + sp2 + a2$
                            e$ = evaluate(e$, typ)
                            IF Error_Happened THEN EXIT SUB
                            IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                            IF Error_Happened THEN EXIT SUB
                            e$ = ""
                            IF last THEN EXIT FOR
                            GOTO fprintunext
                        END IF
                    END IF
                    IF LEN(e$) THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
                    fprintunext:
                NEXT
                IF e$ <> "" THEN a2$ = "": last = 1: GOTO fprintulast
                tlayout$ = l$
                EXIT SUB
            END IF
        END IF
        'end of print using code

        IF i > n THEN
            GOTO printblankline
        END IF
        b = 0
        e$ = ""
        last = 0
        FOR i = i TO n
            a2$ = getelement(ca$, i)
            IF a2$ = "(" THEN b = b + 1
            IF a2$ = ")" THEN b = b - 1
            IF b = 0 THEN
                IF a2$ = ";" OR a2$ = "," OR UCASE$(a2$) = "USING" THEN
                    printfilelast:

                    IF UCASE$(a2$) = "USING" THEN
                        IF e$ <> "" THEN gotofpu = 1 ELSE GOTO fpujump
                    END IF

                    IF LEN(e$) THEN
                        ebak$ = e$
                        pnrtnum = 0
                        printfilenumber:
                        e$ = fixoperationorder$(e$)
                        IF Error_Happened THEN EXIT SUB
                        IF pnrtnum = 0 THEN
                            IF last THEN l$ = l$ + sp + tlayout$ ELSE l$ = l$ + sp + tlayout$ + sp2 + a2$
                        END IF
                        e$ = evaluate(e$, typ)
                        IF Error_Happened THEN EXIT SUB
                        IF (typ AND ISSTRING) = 0 THEN
                            e$ = "STR$" + sp + "(" + sp + ebak$ + sp + ")"
                            pnrtnum = 1
                            GOTO printfilenumber 'force re-evaluation
                        END IF
                        IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                        IF Error_Happened THEN EXIT SUB
                    ELSE 'len(e$)=0
                        IF a2$ = "," THEN l$ = l$ + sp + a2$
                        IF a2$ = ";" THEN
                            IF RIGHT$(l$, 1) <> ";" THEN l$ = l$ + sp + a2$ 'concat ;; to ;
                        END IF
                    END IF 'len(e$)

                    e$ = ""
                    IF gotofpu THEN GOTO fpujump
                    IF last THEN EXIT FOR
                    GOTO printfilenext
                END IF ', or ;
            END IF 'b=0
            IF e$ <> "" THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
            printfilenext:
        NEXT
        IF e$ <> "" THEN a2$ = "": last = 1: GOTO printfilelast
        printblankline:
        tlayout$ = l$
    END SUB

    SUB xfilewrite (ca$, n)
        l$ = SCase$("Write") + sp + "#"
        u$ = str2$(uniquenumber)
        IF n = 2 THEN Give_Error "Expected # ...": EXIT SUB
        a3$ = ""
        b = 0
        FOR i = 3 TO n
            a2$ = getelement$(ca$, i)
            IF a2$ = "(" THEN b = b + 1
            IF a2$ = ")" THEN b = b - 1
            IF a2$ = "," AND b = 0 THEN
                IF a3$ = "" THEN Give_Error "Expected # ... , ...": EXIT SUB
                GOTO writegotfn
            END IF
            IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
        NEXT
        Give_Error "Expected # ... ,": EXIT SUB
        writegotfn:
        e$ = fixoperationorder$(a3$)
        IF Error_Happened THEN EXIT SUB
        l$ = l$ + sp2 + tlayout$ + sp2 + ","
        e$ = evaluatetotyp(e$, 64&)
        IF Error_Happened THEN EXIT SUB
        i = i + 1
        IF i > n THEN
            GOTO writeblankline
        END IF
        b = 0
        e$ = ""
        last = 0
        FOR i = i TO n
            a2$ = getelement(ca$, i)
            IF a2$ = "(" THEN b = b + 1
            IF a2$ = ")" THEN b = b - 1
            IF b = 0 THEN
                IF a2$ = "," THEN
                    writefilelast:
                    ebak$ = e$
                    reevaled = 0
                    writefilenumber:
                    e$ = fixoperationorder$(e$)
                    IF Error_Happened THEN EXIT SUB
                    IF reevaled = 0 THEN
                        l$ = l$ + sp + tlayout$
                        IF last = 0 THEN l$ = l$ + sp2 + ","
                    END IF
                    e$ = evaluate(e$, typ)
                    IF Error_Happened THEN EXIT SUB
                    IF reevaled = 0 THEN
                        IF (typ AND ISSTRING) = 0 THEN
                            e$ = "LTRIM$" + sp + "(" + sp + "STR$" + sp + "(" + sp + ebak$ + sp + ")" + sp + ")"
                            IF last = 0 THEN e$ = e$ + sp + "+" + sp + CHR$(34) + "," + CHR$(34) + ",1"
                            reevaled = 1
                            GOTO writefilenumber 'force re-evaluation
                        ELSE
                            e$ = CHR$(34) + "\042" + CHR$(34) + ",1" + sp + "+" + sp + ebak$ + sp + "+" + sp + CHR$(34) + "\042" + CHR$(34) + ",1"
                            IF last = 0 THEN e$ = e$ + sp + "+" + sp + CHR$(34) + "," + CHR$(34) + ",1"
                            reevaled = 1
                            GOTO writefilenumber 'force re-evaluation
                        END IF
                    END IF
                    IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                    IF Error_Happened THEN EXIT SUB
                    e$ = ""
                    IF last THEN EXIT FOR
                    GOTO writefilenext
                END IF ',
            END IF 'b=0
            IF e$ <> "" THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
            writefilenext:
        NEXT
        IF e$ <> "" THEN a2$ = ",": last = 1: GOTO writefilelast
        writeblankline:
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    END SUB

    SUB xgosub (ca$)
        a2$ = getelement(ca$, 2)
        IF validlabel(a2$) = 0 THEN Give_Error "Invalid label": EXIT SUB

        v = HashFind(a2$, HASHFLAG_LABEL, ignore, r)
        x = 1
        labchk200:
        IF v THEN
            s = Labels(r).Scope
            IF s = subfuncn OR s = -1 THEN 'same scope?
            IF s = -1 THEN Labels(r).Scope = subfuncn 'acquire scope
            x = 0 'already defined
            tlayout$ = RTRIM$(Labels(r).cn)
        ELSE
            IF v = 2 THEN v = HashFindCont(ignore, r): GOTO labchk200
        END IF
    END IF
    IF x THEN
        'does not exist
        nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
        Labels(nLabels) = Empty_Label
        HashAdd a2$, HASHFLAG_LABEL, nLabels
        r = nLabels
        Labels(r).State = 0
        Labels(r).cn = a2$
        Labels(r).Scope = subfuncn
        Labels(r).Error_Line = linenumber
    END IF 'x

    l$ = SCase$("GoSub") + sp + tlayout$
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    'note: This code fragment also used by ON ... GOTO/GOSUB
    'assume label is reachable (revise)
    IrGosub a2$
    'add return point jump
    gosubid = gosubid + 1
END SUB

SUB xongotogosub (a$, ca$, n)
    IF n < 4 THEN Give_Error "Expected ON expression GOTO/GOSUB label,label,...": EXIT SUB
    l$ = SCase$("On")
    b = 0
    FOR i = 2 TO n
        e2$ = getelement$(a$, i)
        IF e2$ = "(" THEN b = b + 1
        IF e2$ = ")" THEN b = b - 1
        IF e2$ = "GOTO" OR e2$ = "GOSUB" THEN EXIT FOR
    NEXT
    IF i >= n OR i = 2 THEN Give_Error "Expected ON expression GOTO/GOSUB label,label,...": EXIT SUB
    e$ = getelements$(ca$, 2, i - 1)

    g = 0: IF e2$ = "GOSUB" THEN g = 1
    e$ = fixoperationorder(e$)
    IF Error_Happened THEN EXIT SUB
    l$ = l$ + sp + tlayout$
    IrFix = e$
    e$ = evaluate(e$, typ)
    IF Error_Happened THEN EXIT SUB
    IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
    IF Error_Happened THEN EXIT SUB
    IF (typ AND ISSTRING) THEN Give_Error "Expected numeric expression": EXIT SUB
    l$ = l$ + sp + e2$
    u$ = str2$(uniquenumber)
    IrOnStart IrFix
    ln = 1
    labelwaslast = 0
    FOR i = i + 1 TO n
        e$ = getelement$(ca$, i)
        IF e$ = "," THEN
            l$ = l$ + sp2 + ","
            IF i = n THEN Give_Error "Trailing , invalid": EXIT SUB
            ln = ln + 1
            labelwaslast = 0
        ELSE
            IF labelwaslast THEN Give_Error "Expected ,": EXIT SUB
            IF validlabel(e$) = 0 THEN Give_Error "Invalid label!": EXIT SUB

            v = HashFind(e$, HASHFLAG_LABEL, ignore, r)
            x = 1
            labchk507:
            IF v THEN
                s = Labels(r).Scope
                IF s = subfuncn OR s = -1 THEN 'same scope?
                IF s = -1 THEN Labels(r).Scope = subfuncn 'acquire scope
                x = 0 'already defined
                tlayout$ = RTRIM$(Labels(r).cn)
            ELSE
                IF v = 2 THEN v = HashFindCont(ignore, r): GOTO labchk507
            END IF
        END IF
        IF x THEN
            'does not exist
            nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
            Labels(nLabels) = Empty_Label
            HashAdd e$, HASHFLAG_LABEL, nLabels
            r = nLabels
            Labels(r).State = 0
            Labels(r).cn = e$
            Labels(r).Scope = subfuncn
            Labels(r).Error_Line = linenumber
        END IF 'x

        l$ = l$ + sp + tlayout$
        IF g THEN 'gosub
        lb$ = e$
        IrOnItem 1, ln, lb$, u$
        'note: This code fragment also used by ON ... GOTO/GOSUB
        'assume label is reachable (revise)
        'add return point jump
        gosubid = gosubid + 1
    ELSE 'goto
        IrOnItem 0, ln, e$, u$
    END IF
    labelwaslast = 1
END IF
NEXT
IrOnEnd g, u$
layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
END SUB

SUB xprint (a$, ca$, n)
    u$ = str2$(uniquenumber)

    l$ = SCase$("Print")
    IF ASC(a$) = 76 THEN lp = 1: l$ = SCase$("LPrint"): DEPENDENCY(DEPENDENCY_PRINTER) = 1 '"L"

    'PRINT USING?
    IF n >= 2 THEN
        IF getelement(a$, 2) = "USING" THEN
            'get format string
            i = 3
            pujump:
            l$ = l$ + sp + SCase$("Using")
            e$ = "": b = 0: puformat$ = ""
            FOR i = i TO n
                a2$ = getelement(ca$, i)
                IF a2$ = "(" THEN b = b + 1
                IF a2$ = ")" THEN b = b - 1
                IF b = 0 THEN
                    IF a2$ = "," THEN Give_Error "Expected PRINT USING formatstring ; ...": EXIT SUB
                    IF a2$ = ";" THEN
                        e$ = fixoperationorder$(e$)
                        IF Error_Happened THEN EXIT SUB
                        IrFix2 = e$
                        l$ = l$ + sp + tlayout$ + sp2 + ";"
                        e$ = evaluate(e$, typ)
                        IF Error_Happened THEN EXIT SUB
                        IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                        IF Error_Happened THEN EXIT SUB
                        IF (typ AND ISSTRING) = 0 THEN Give_Error "Expected PRINT USING formatstring ; ...": EXIT SUB
                        puformat$ = e$
                        EXIT FOR
                    END IF ';
                END IF 'b
                IF LEN(e$) THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
            NEXT
            IF puformat$ = "" THEN Give_Error "Expected PRINT USING formatstring ; ...": EXIT SUB
            IF i = n THEN Give_Error "Expected PRINT USING formatstring ; ...": EXIT SUB
            IrE "rt USINGBEGIN " + IrI32$(-lp) + " " + IrEvalTo$(IrFix2, ISSTRING)

            'print expressions
            b = 0
            e$ = ""
            last = 0
            FOR i = i + 1 TO n
                a2$ = getelement(ca$, i)
                IF a2$ = "(" THEN b = b + 1
                IF a2$ = ")" THEN b = b - 1
                IF b = 0 THEN
                    IF a2$ = ";" OR a2$ = "," THEN
                        printulast:
                        e$ = fixoperationorder$(e$)
                        IF Error_Happened THEN EXIT SUB
                        IrUsingItem e$
                        IF last THEN l$ = l$ + sp + tlayout$ ELSE l$ = l$ + sp + tlayout$ + sp2 + a2$
                        e$ = evaluate(e$, typ)
                        IF Error_Happened THEN EXIT SUB
                        IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                        IF Error_Happened THEN EXIT SUB
                        e$ = ""
                        IF last THEN EXIT FOR
                        GOTO printunext
                    END IF
                END IF
                IF LEN(e$) THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
                printunext:
            NEXT
            IF e$ <> "" THEN a2$ = "": last = 1: GOTO printulast
            IrE "rt USINGEND"
            IF a2$ <> "," AND a2$ <> ";" THEN IrRtCh "PRINTNL", str2$(-lp)
            tlayout$ = l$
            EXIT SUB
        END IF
    END IF
    'end of print using code

    b = 0
    e$ = ""
    last = 0
    FOR i = 2 TO n
        a2$ = getelement(ca$, i)
        IF a2$ = "(" THEN b = b + 1
        IF a2$ = ")" THEN b = b - 1
        IF b = 0 THEN
            IF a2$ = ";" OR a2$ = "," OR UCASE$(a2$) = "USING" THEN
                printlast:

                IF UCASE$(a2$) = "USING" THEN
                    IF e$ <> "" THEN gotopu = 1 ELSE i = i + 1: GOTO pujump
                END IF

                IF LEN(e$) THEN
                    ebak$ = e$
                    pnrtnum = 0
                    printnumber:
                    e$ = fixoperationorder$(e$)
                    IF Error_Happened THEN EXIT SUB
                    IrFix = e$
                    IF pnrtnum = 0 THEN
                        IF last THEN l$ = l$ + sp + tlayout$ ELSE l$ = l$ + sp + tlayout$ + sp2 + a2$
                    END IF
                    e$ = evaluate(e$, typ)
                    IF Error_Happened THEN EXIT SUB
                    IF (typ AND ISSTRING) = 0 THEN
                        'not a string expresion!
                        e$ = "STR$" + sp + "(" + sp + ebak$ + sp + ")" + sp + "+" + sp + CHR$(34) + " " + CHR$(34)
                        pnrtnum = 1
                        GOTO printnumber
                    END IF
                    IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                    IF Error_Happened THEN EXIT SUB
                    IrPrintStr str2$(-lp), IrFix
                ELSE
                    IF a2$ = "," THEN l$ = l$ + sp + a2$
                    IF a2$ = ";" THEN
                        IF RIGHT$(l$, 1) <> ";" THEN l$ = l$ + sp + a2$ 'concat ;; to ;
                    END IF
                END IF 'len(e$)
                IF a2$ = "," THEN IrRtCh "PRINTZONE", str2$(-lp)
                e$ = ""

                IF gotopu THEN i = i + 1: GOTO pujump

                IF last THEN
                    IrRtCh "PRINTNL", str2$(-lp)
                    EXIT FOR
                END IF

                GOTO printnext
            END IF 'a2$
        END IF 'b=0

        IF LEN(e$) THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
        printnext:
    NEXT
    IF LEN(e$) THEN a2$ = "": last = 1: GOTO printlast
    IF n = 1 THEN IrRtCh "PRINTNL", str2$(-lp)
    tlayout$ = l$
END SUB


SUB xread (ca$, n)
    l$ = SCase$("Read")
    IF n = 1 THEN Give_Error "Expected variable": EXIT SUB
    i = 2
    IF i > n THEN Give_Error "Expected , ...": EXIT SUB
    a3$ = ""
    b = 0
    FOR i = i TO n
        a2$ = getelement$(ca$, i)
        IF a2$ = "(" THEN b = b + 1
        IF a2$ = ")" THEN b = b - 1
        IF (a2$ = "," AND b = 0) OR i = n THEN
            IF i = n THEN
                IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
            END IF
            IF a3$ = "" THEN Give_Error "Expected , ...": EXIT SUB
            e$ = fixoperationorder$(a3$)
            IF Error_Happened THEN EXIT SUB
            IrFix = e$
            l$ = l$ + sp + tlayout$: IF i <> n THEN l$ = l$ + sp2 + ","
            e$ = evaluate(e$, t)
            IF Error_Happened THEN EXIT SUB
            IF (t AND ISREFERENCE) = 0 THEN Give_Error "Expected variable": EXIT SUB

            IF (t AND ISSTRING) THEN
                e$ = refer(e$, t, 0)
                IF Error_Happened THEN EXIT SUB
            ELSE
                'numeric variable: setrefer checks the target (the value comes from the runtime)
                setrefer e$, t, "", 1
                IF Error_Happened THEN EXIT SUB
            END IF 'string/numeric
            IrRead IrFix
            IF i = n THEN EXIT FOR
            a3$ = "": a2$ = ""
        END IF
        IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
    NEXT
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
END SUB

SUB xwrite (ca$, n)
    l$ = SCase$("Write")
    u$ = str2$(uniquenumber)
    IF n = 1 THEN
        GOTO writeblankline2
    END IF
    b = 0
    e$ = ""
    last = 0
    FOR i = 2 TO n
        a2$ = getelement(ca$, i)
        IF a2$ = "(" THEN b = b + 1
        IF a2$ = ")" THEN b = b - 1
        IF b = 0 THEN
            IF a2$ = "," THEN
                writelast:
                ebak$ = e$
                reevaled = 0
                writechecked:
                e$ = fixoperationorder$(e$)
                IF Error_Happened THEN EXIT SUB
                IF reevaled = 0 THEN
                    l$ = l$ + sp + tlayout$
                    IF last = 0 THEN l$ = l$ + sp2 + ","
                END IF
                e$ = evaluate(e$, typ)
                IF Error_Happened THEN EXIT SUB
                IF reevaled = 0 THEN
                    IF (typ AND ISSTRING) = 0 THEN
                        e$ = "LTRIM$" + sp + "(" + sp + "STR$" + sp + "(" + sp + ebak$ + sp + ")" + sp + ")"
                        IF last = 0 THEN e$ = e$ + sp + "+" + sp + CHR$(34) + "," + CHR$(34) + ",1"
                        reevaled = 1
                        GOTO writechecked 'force re-evaluation
                    ELSE
                        e$ = CHR$(34) + "\042" + CHR$(34) + ",1" + sp + "+" + sp + ebak$ + sp + "+" + sp + CHR$(34) + "\042" + CHR$(34) + ",1"
                        IF last = 0 THEN e$ = e$ + sp + "+" + sp + CHR$(34) + "," + CHR$(34) + ",1"
                        reevaled = 1
                        GOTO writechecked 'force re-evaluation
                    END IF
                END IF
                IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                IF Error_Happened THEN EXIT SUB
                e$ = ""
                IF last THEN EXIT FOR
                GOTO writenext
            END IF ',
        END IF 'b=0
        IF e$ <> "" THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
        writenext:
    NEXT
    IF e$ <> "" THEN a2$ = ",": last = 1: GOTO writelast
    writeblankline2:
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
END SUB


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

FUNCTION EvalPreIF (text$, err$)
    temp$ = text$ 'so we don't corrupt the string sent to us for evaluation
    err$ = "" 'null the err message to begin with
    'an empty condition ($IF THEN) is a mistake, not a false condition
    IF LEN(_TRIM$(temp$)) = 0 THEN err$ = "Expected $IF condition THEN": EXIT FUNCTION
    'first order of business is to solve for <>=
    DIM PC_Op(3) AS STRING
    PC_Op(1) = "="
    PC_Op(2) = "<"
    PC_Op(3) = ">"
    DO
        'look for the existence of the first symbol if there is any
        firstsymbol$ = "": first = 0
        FOR i = 1 TO UBOUND(PC_Op)
            temp = INSTR(temp$, PC_Op(i))
            IF first = 0 THEN first = temp: firstsymbol$ = PC_Op(i)
            IF temp <> 0 AND temp < first THEN first = temp: firstsymbol$ = PC_Op(i)
        NEXT
        IF firstsymbol$ <> "" THEN 'we've got = < >; let's see if we have a combination of them
        secondsymbol = 0: second = 0
        FOR i = first + 1 TO LEN(temp$)
            a$ = MID$(temp$, i, 1)
            SELECT CASE a$
            CASE " " 'ignore spaces
            CASE "=", "<", ">"
                IF a$ = firstsymbol$ THEN err$ = "Duplicate operator (" + a$ + ")": EXIT FUNCTION
                second = i: secondsymbol$ = a$
            CASE ELSE 'we found a symbol we don't recognize
                EXIT FOR
            END SELECT
        NEXT
    END IF
    IF first THEN 'we found a symbol
    l$ = RTRIM$(LEFT$(temp$, first - 1))
    IF second THEN rightstart = second + 1 ELSE rightstart = first + 1

    r$ = LTRIM$(MID$(temp$, rightstart))
    symbol$ = MID$(temp$, first, 1) + MID$(temp$, second, 1)
    'now we check for spaces to separate this segment from any other AND/OR conditions and such
    FOR i = LEN(l$) TO 1 STEP -1
        IF ASC(l$, i) = 32 THEN EXIT FOR
    NEXT
    leftside$ = RTRIM$(LEFT$(temp$, i))
    l$ = LTRIM$(RTRIM$(MID$(temp$, i + 1, LEN(l$) - i)))
    IF validname(l$) = 0 THEN err$ = "Invalid flag name": EXIT FUNCTION
    rightstop = LEN(r$)
    FOR i = 1 TO LEN(r$)
        IF ASC(r$, i) = 32 THEN EXIT FOR
    NEXT
    rightside$ = LTRIM$(MID$(r$, i + 1))
    r$ = LTRIM$(RTRIM$(LEFT$(r$, i - 1)))
    IF symbol$ = "=<" THEN symbol$ = "<="
    IF symbol$ = "=>" THEN symbol$ = ">="
    IF symbol$ = "><" THEN symbol$ = "<>"
    result$ = " 0 "
    IF symbol$ = "<>" THEN 'check to see if we're NOT equal in any case with <>
    FOR i = 0 TO UserDefineCount
        IF UserDefineName$(i) = l$ AND UserDefineValue$(i) <> r$ THEN result$ = " -1 ": GOTO finishedcheck
    NEXT
END IF
IF INSTR(symbol$, "=") THEN 'check to see if we're equal in any case with =
UserFound = 0
FOR i = 0 TO UserDefineCount
    IF UserDefineName$(i) = l$ THEN
        UserFound = -1
        IF UserDefineValue$(i) = r$ THEN result$ = " -1 ": GOTO finishedcheck
    END IF
NEXT
IF UserFound = 0 AND LTRIM$(RTRIM$(r$)) = "UNDEFINED" THEN result$ = " -1 ": GOTO finishedcheck
IF UserFound = -1 AND LTRIM$(RTRIM$(r$)) = "DEFINED" THEN result$ = " -1 ": GOTO finishedcheck
END IF

IF INSTR(symbol$, ">") THEN 'check to see if we're greater than in any case with >
FOR i = 0 TO UserDefineCount
    IF VerifyNumber(r$) AND VerifyNumber(UserDefineValue$(i)) THEN 'we're comparing numeric values
    IF UserDefineName$(i) = l$ AND VAL(UserDefineValue$(i)) > VAL(r$) THEN result$ = " -1 ": GOTO finishedcheck
ELSE
    IF UserDefineName$(i) = l$ AND UserDefineValue$(i) > r$ THEN result$ = " -1 ": GOTO finishedcheck
END IF
NEXT
END IF
IF INSTR(symbol$, "<") THEN 'check to see if we're less than in any case with <
FOR i = 0 TO UserDefineCount
    IF VerifyNumber(r$) AND VerifyNumber(UserDefineValue$(i)) THEN 'we're comparing numeric values
    IF UserDefineName$(i) = l$ AND VAL(UserDefineValue$(i)) < VAL(r$) THEN result$ = " -1 ": GOTO finishedcheck
ELSE
    IF UserDefineName$(i) = l$ AND UserDefineValue$(i) < r$ THEN result$ = " -1 ": GOTO finishedcheck
END IF
NEXT
END IF


finishedcheck:
temp$ = leftside$ + result$ + rightside$
END IF
LOOP UNTIL first = 0

'And at this point we should now be down to a statement with nothing but AND/OR/XORS in it

PC_Op(1) = " AND "
PC_Op(2) = " OR "
PC_Op(3) = " XOR "

DO
    first = 0
    FOR i = 1 TO UBOUND(PC_Op)
        IF PC_Op(i) <> "" THEN
            t = INSTR(temp$, PC_Op(i))
            IF first <> 0 THEN
                IF t < first AND t <> 0 THEN first = t: firstsymbol = i
            ELSE
                first = t: firstsymbol = i
            END IF
        END IF
    NEXT
    IF first = 0 THEN EXIT DO
    leftside$ = RTRIM$(LEFT$(temp$, first - 1))
    symbol$ = MID$(temp$, first, LEN(PC_Op(firstsymbol)))
    t$ = MID$(temp$, first + LEN(PC_Op(firstsymbol)))
    t = INSTR(t$, " ") 'the first space we come to
    IF t THEN
        m$ = LTRIM$(RTRIM$(LEFT$(t$, t - 1)))
        rightside$ = LTRIM$(MID$(t$, t))
    ELSE
        m$ = LTRIM$(MID$(t$, t))
        rightside$ = ""
    END IF
    leftresult = 0
    IF VerifyNumber(leftside$) THEN
        IF VAL(leftside$) <> 0 THEN leftresult = -1
    ELSE
        FOR i = 0 TO UserDefineCount
            IF UserDefineName$(i) = leftside$ THEN
                t$ = LTRIM$(RTRIM$(UserDefineValue$(i)))
                IF t$ <> "0" AND t$ <> "" THEN leftresult = -1: EXIT FOR
            END IF
        NEXT
    END IF
    rightresult = 0
    IF VerifyNumber(m$) THEN
        IF VAL(m$) <> 0 THEN rightresult = -1
    ELSE
        FOR i = 0 TO UserDefineCount
            IF UserDefineName$(i) = m$ THEN
                t$ = LTRIM$(RTRIM$(UserDefineValue$(i)))
                IF t$ <> "0" AND t$ <> "" THEN rightresult = -1: EXIT FOR
            END IF
        NEXT
    END IF
    SELECT CASE LTRIM$(RTRIM$(symbol$))
    CASE "AND"
        IF leftresult <> 0 AND rightresult <> 0 THEN result$ = " -1 " ELSE result$ = " 0 "
    CASE "OR"
        IF leftresult <> 0 OR rightresult <> 0 THEN result$ = " -1 " ELSE result$ = " 0 "
    CASE "XOR"
        IF leftresult <> rightresult THEN result$ = " -1 " ELSE result$ = " 0 "
    END SELECT
    temp$ = result$ + rightside$
LOOP

IF VerifyNumber(temp$) THEN
    EvalPreIF = VAL(temp$)
ELSE
    IF INSTR(temp$, " ") THEN err$ = "Invalid Resolution of $IF; check statements" 'If we've got more than 1 statement, it's invalid
    FOR i = 0 TO UserDefineCount
        IF UserDefineName$(i) = temp$ THEN
            t$ = LTRIM$(RTRIM$(UserDefineValue$(i)))
            IF t$ <> "0" AND t$ <> "" THEN EvalPreIF = -1: EXIT FOR
        END IF
    NEXT
END IF

END FUNCTION

FUNCTION VerifyNumber (text$)
    t$ = LTRIM$(RTRIM$(text$))
    v = VAL(t$)
    t1$ = LTRIM$(STR$(v))
    IF t$ = t1$ THEN VerifyNumber = -1
END FUNCTION

'$INCLUDE:'utilities\udts.bas'
'$INCLUDE:'utilities\ir_emit.bas'
'$INCLUDE:'utilities\ir_stmt.bas'
'$INCLUDE:'utilities\ir_mem.bas'
'$INCLUDE:'utilities\ir_ext.bas'
'$INCLUDE:'utilities\icon.bas'

SUB manageVariableList (__name$, __cname$, localIndex AS LONG, action AS _BYTE)
    DIM findItem AS LONG, cname$, i AS LONG, j AS LONG, name$, temp$, vlHash AS LONG
    name$ = RTRIM$(__name$)
    cname$ = RTRIM$(__cname$)

    IF LEN(cname$) = 0 THEN EXIT SUB

    findItem = INSTR(cname$, "[")
    IF findItem THEN
        cname$ = LEFT$(cname$, findItem - 1)
    END IF

    'the list was emptied (totalVariablesCreated = 0): forget the chains
    IF totalVariablesCreated = 0 AND varListHeadCount <> 0 THEN
        FOR i = 0 TO 4095: varListHead(i) = 0: NEXT
        varListHeadCount = 0
    END IF
    vlHash = 0
    FOR i = 1 TO LEN(cname$)
        vlHash = (vlHash * 31 + ASC(cname$, i)) AND 1048575
    NEXT
    vlHash = vlHash AND 4095

    found = 0
    i = varListHead(vlHash)
    DO WHILE i
        IF usedVariableList(i).cname = cname$ THEN found = -1: EXIT DO
        i = varListNext(i)
    LOOP

    SELECT CASE action
    CASE 0 'add
        IF found = 0 THEN
            i = totalVariablesCreated + 1
            IF i > UBOUND(usedVariableList) THEN
                REDIM _PRESERVE usedVariableList(UBOUND(usedVariableList) + 999) AS usedVarList
            END IF
            IF i > UBOUND(varListNext) THEN REDIM _PRESERVE varListNext(i + 999) AS LONG
            varListNext(i) = varListHead(vlHash): varListHead(vlHash) = i: varListHeadCount = varListHeadCount + 1
            idMarkGen = idMarkGen + 1

            usedVariableList(i).id = currentid
            usedVariableList(i).used = 0
            usedVariableList(i).watch = 0
            usedVariableList(i).displayFormat = 0
            usedVariableList(i).storage = ""
            usedVariableList(i).linenumber = linenumber
            usedVariableList(i).includeLevel = inclevel
            IF inclevel > 0 THEN
                usedVariableList(i).includedLine = inclinenumber(inclevel)
                thisincname$ = getfilepath$(incname$(inclevel))
                thisincname$ = MID$(incname$(inclevel), LEN(thisincname$) + 1)
                usedVariableList(i).includedFile = thisincname$
            ELSE
                totalMainVariablesCreated = totalMainVariablesCreated + 1
                usedVariableList(i).includedLine = 0
                usedVariableList(i).includedFile = ""
            END IF
            usedVariableList(i).scope = subfuncn
            usedVariableList(i).subfunc = subfunc
            usedVariableList(i).varType = id2fulltypename$
            usedVariableList(i).cname = cname$
            usedVariableList(i).localIndex = localIndex

            'remove eventual instances of fix046$ in name$
            DO WHILE INSTR(name$, fix046$)
                x = INSTR(name$, fix046$): name$ = LEFT$(name$, x - 1) + "." + RIGHT$(name$, LEN(name$) - x + 1 - LEN(fix046$))
            LOOP

            IF LEN(RTRIM$(id.musthave)) > 0 THEN
                usedVariableList(i).NAME = name$ + RTRIM$(id.musthave)
            ELSEIF LEN(RTRIM$(id.mayhave)) > 0 THEN
                usedVariableList(i).NAME = name$ + RTRIM$(id.mayhave)
            ELSE
                usedVariableList(i).NAME = name$
            END IF

            IF (id.arrayelements > 0) THEN
                usedVariableList(i).isarray = -1
                usedVariableList(i).NAME = usedVariableList(i).NAME + "()"
            ELSE
                usedVariableList(i).isarray = 0
            END IF
            usedVariableList(i).watchRange = ""
            usedVariableList(i).arrayElementSize = 0
            usedVariableList(i).indexes = ""
            usedVariableList(i).elements = ""
            usedVariableList(i).elementTypes = ""
            usedVariableList(i).elementOffset = ""
            totalVariablesCreated = totalVariablesCreated + 1

            temp$ = MKL$(-1) + MKL$(LEN(cname$)) + cname$
            found = INSTR(backupVariableWatchList$, temp$)
            IF found THEN
                'this variable existed in a previous edit of this program
                'in this same session; let's preselect it.
                j = CVL(MID$(backupVariableWatchList$, found + LEN(temp$), 4))
            END IF
        END IF
    CASE ELSE 'find and mark as used
        IF found THEN
            usedVariableList(i).used = -1
        END IF
    END SELECT
END SUB

SUB addWarning (whichLineNumber AS LONG, includeLevel AS LONG, incLineNumber AS LONG, incFileName$, header$, text$)
    DIM warningContext AS STRING
    DIM warningSecondary AS STRING
    DIM warningFile AS STRING
    DIM warningLine AS LONG
    DIM warningLocation AS STRING
    DIM warningCode AS INTEGER
    DIM warningMessage AS STRING
    DIM activePhase AS STRING
    DIM flowText AS STRING
    DIM suggestionText AS STRING
    DIM causeText AS STRING
    DIM exampleText AS STRING
    DIM locationText AS STRING
    DIM lineStr AS STRING
    totalWarnings = totalWarnings + 1

    IF WarningsAsErrors THEN
        warningFile = sourcefile$
        warningLine = whichLineNumber
        IF includeLevel > 0 THEN
            IF RTRIM$(incFileName$) <> "" THEN warningFile = incFileName$
            IF incLineNumber > 0 THEN warningLine = incLineNumber
            warningLocation = "Triggered while compiling an included module."
        ELSE
            warningLocation = ""
        END IF

        'the line the warning is about, read from its file: a warning found at the end of
        'the compile (an unused variable) showed the last line compiled, not its own
        warningContext = ""
        IF warningLine > 0 AND _FILEEXISTS(warningFile) THEN
            warningText$ = StdLib_ReadText$(warningFile)
            warningPos& = 1
            FOR warningScan& = 2 TO warningLine
                warningPos& = INSTR(warningPos&, warningText$, CHR$(10)) + 1
                IF warningPos& = 1 THEN EXIT FOR
            NEXT
            IF warningPos& > 1 OR warningLine = 1 THEN
                warningEnd& = INSTR(warningPos&, warningText$, CHR$(10))
                IF warningEnd& = 0 THEN warningEnd& = LEN(warningText$) + 1
                warningContext = MID$(warningText$, warningPos&, warningEnd& - warningPos&)
                IF RIGHT$(warningContext, 1) = CHR$(13) THEN warningContext = LEFT$(warningContext, LEN(warningContext) - 1)
                warningContext = CleanDiagnosticContext$(warningContext)
            END IF
            warningText$ = ""
        END IF
        IF RTRIM$(warningContext) = "" THEN warningContext = CleanDiagnosticContext$(diagnosticSourceLine)
        IF RTRIM$(warningContext) = "" THEN warningContext = CleanDiagnosticContext$(wholeline$)
        IF RTRIM$(warningContext) = "" THEN warningContext = CleanDiagnosticContext$(linefragment)
        warningSecondary = CleanDiagnosticContext$(text$)

        warningCode = WARN_GENERIC
        warningMessage = RTRIM$(header$)
        SELECT CASE LCASE$(RTRIM$(header$))
        CASE "unused variable"
            warningCode = WARN_UNUSED_VARIABLE
        CASE "duplicate constant definition"
            warningCode = WARN_DUPLICATE_CONSTANT
        CASE "empty select case block"
            warningCode = WARN_EMPTY_SELECT_CASE
        CASE "feature incompatible with $debug mode"
            warningCode = WARN_DEBUG_INCOMPATIBLE_FEATURE
        END SELECT
        IF warningCode = WARN_DEBUG_INCOMPATIBLE_FEATURE AND RTRIM$(warningSecondary) <> "" THEN
            warningMessage = warningMessage + ": " + RTRIM$(warningSecondary)
        END IF

        activePhase = GetErrorPhase$
        IF RTRIM$(activePhase) = "" THEN activePhase = "Warning Analysis"
        flowText = activePhase + " :: warning evaluation"
        IF RTRIM$(warningFile) <> "" THEN flowText = flowText + " :: file: " + RTRIM$(warningFile)

        suggestionText = GetDetailedSuggestion$(warningCode, warningMessage, warningContext)
        causeText = GetErrorCause$(warningCode, warningMessage, warningContext)
        exampleText = GetFixExample$(warningCode, warningMessage, warningContext)
        locationText = FormatDiagnosticLocation$(RTRIM$(warningFile), warningLine, FindErrorColumn%(warningCode, warningMessage, warningContext))
        lineStr = LTRIM$(STR$(warningLine))
        IF lineStr = "" THEN lineStr = "?"

        _DEST _CONSOLE
        HideCompilerProgress
        PRINT
        PRINT "[x] QBNex :: Error [" + GetDiagnosticCodeTag$(ERR_WARNING, warningCode) + "]  "; GetDiagnosticHeadline$(warningCode, warningMessage, warningContext)
        IF RTRIM$(locationText) <> "" THEN PRINT "  [@] " + RTRIM$(locationText)
        IF RTRIM$(warningContext) <> "" THEN
            PRINT "  [#] source"
            IF DiagnosticNeighborLines > 0 AND warningLine > 0 THEN
                warningNumWidth& = LEN(LTRIM$(STR$(warningLine + DiagnosticNeighborLines)))
                lineStr = SPACE$(warningNumWidth& - LEN(lineStr)) + lineStr
                PrintDiagnosticNeighborLines RTRIM$(warningFile), warningLine - DiagnosticNeighborLines, warningLine - 1, warningNumWidth&
            END IF
            PRINT "    " + lineStr + " | " + RTRIM$(warningContext)
            IF DiagnosticNeighborLines > 0 AND warningLine > 0 THEN
                PrintDiagnosticNeighborLines RTRIM$(warningFile), warningLine + 1, warningLine + DiagnosticNeighborLines, warningNumWidth&
            END IF
        END IF
        IF RTRIM$(suggestionText) <> "" THEN PRINT "  [>] next     " + RTRIM$(suggestionText)
        IF RTRIM$(flowText) <> "" THEN PRINT "  [::] flow    " + RTRIM$(flowText)
        PRINT "  [*] config   warning promoted to blocking diagnostic"
        '-k (compact diagnostics) leaves out the notes below, as it does for errors
        IF VerboseMode THEN
            IF RTRIM$(warningMessage) <> "" THEN PRINT "  [.] detail   " + RTRIM$(warningMessage)
            IF RTRIM$(warningLocation) <> "" THEN PRINT "  [^] where    " + RTRIM$(warningLocation)
            IF RTRIM$(warningSecondary) <> "" THEN PRINT "  [>>] while   " + RTRIM$(warningSecondary)
            IF RTRIM$(causeText) <> "" THEN PRINT "  [!] cause    " + RTRIM$(causeText)
            IF RTRIM$(exampleText) <> "" THEN PRINT "  [+] example  " + RTRIM$(exampleText)
        END IF
        'the build goes on, so every warning is shown; it halts after the last check
        '(HaltOnPromotedWarnings), before the program is written
        EXIT SUB
    END IF

    IF ShowWarnings AND NOT IgnoreWarnings THEN
        thissource$ = getfilepath$(CMDLineFile)
        thissource$ = MID$(CMDLineFile, LEN(thissource$) + 1)
        thisincname$ = getfilepath$(incFileName$)
        thisincname$ = MID$(incFileName$, LEN(thisincname$) + 1)

        'the warnings are listed in place of the progress bar
        HideCompilerProgress
        TuiColor 152
        IF includeLevel > 0 AND incLineNumber > 0 THEN
            PRINT thisincname$; ":";
            PRINT str2$(incLineNumber); ": ";
        ELSE
            PRINT thissource$; ":";
            PRINT str2$(whichLineNumber); ": ";
        END IF

        TuiColor 222
        PRINT "warning: ";
        TuiDefault
        PRINT header$
        TuiDefault

        IF LEN(text$) > 0 THEN
            TuiColor 248
            PRINT SPACE$(4); text$
            TuiDefault
        END IF
    END IF
    EXIT SUB
    increaseWarningCount:
    warningListItems = warningListItems + 1
    IF warningListItems > UBOUND(warning$) THEN
        REDIM _PRESERVE warning$(warningListItems + 999)
        REDIM _PRESERVE warningLines(warningListItems + 999) AS LONG
        REDIM _PRESERVE warningIncLines(warningListItems + 999) AS LONG
        REDIM _PRESERVE warningIncFiles(warningListItems + 999) AS STRING
    END IF
    RETURN
END SUB

'The build screen: a banner, a progress bar redrawn in place on its own line (a carriage
'return, no cursor addressing, so it works the same in every terminal and in a log), and
'colors. -m or the NO_COLOR environment variable give the plain ASCII form.
SUB TuiColor (c AS LONG)
    'COLOR for the compiler's own output; -m and NO_COLOR leave the colors alone
    IF MonochromeLoggingMode THEN EXIT SUB
    COLOR c
    IF c > 15 THEN tuiVT = -1 'the console now takes VT sequences
END SUB

SUB TuiTitle (t$)
    'the product name: bold, in a stronger sky blue than the soft colors around it
    TuiColor 75
    IF tuiVT AND MonochromeLoggingMode = 0 THEN PRINT CHR$(27) + "[1m" + t$ + CHR$(27) + "[22m"; ELSE PRINT t$;
END SUB

SUB TuiDefault
    'back to the terminal's own text color (light on a dark background, dark on a
    'light one); a 16-color console without VT gets light gray
    IF MonochromeLoggingMode THEN EXIT SUB
    IF tuiVT THEN PRINT CHR$(27) + "[39m"; ELSE COLOR 7
END SUB

FUNCTION U8$ (cp AS LONG)
    'UTF-8 bytes of the Unicode code point cp
    IF cp < 128 THEN U8$ = CHR$(cp): EXIT FUNCTION
    IF cp < 2048 THEN U8$ = CHR$(192 + cp \ 64) + CHR$(128 + (cp AND 63)): EXIT FUNCTION
    IF cp < 65536 THEN U8$ = CHR$(224 + cp \ 4096) + CHR$(128 + ((cp \ 64) AND 63)) + CHR$(128 + (cp AND 63)): EXIT FUNCTION
    U8$ = CHR$(240 + cp \ 262144) + CHR$(128 + ((cp \ 4096) AND 63)) + CHR$(128 + ((cp \ 64) AND 63)) + CHR$(128 + (cp AND 63))
END FUNCTION

FUNCTION TuiRepeat$ (cp AS LONG, n AS LONG)
    c$ = U8$(cp)
    r$ = ""
    FOR i = 1 TO n
        r$ = r$ + c$
    NEXT
    TuiRepeat$ = r$
END FUNCTION

SUB TuiLogoLine (a$, row AS LONG)
    'One row of the shaded logo. In a$: # full block, _ lower half, ^ upper half (the
    'letter faces) and r l = | j L (the shadow: corners and double lines). The faces
    'shade diagonally through seven soft colors of the 256-color palette, periwinkle
    'to sky blue to mint to light green; the shadow is a muted slate.
    PRINT "  ";
    lastc = -1
    FOR i = 1 TO LEN(a$)
        ch$ = MID$(a$, i, 1)
        IF INSTR("#_^", ch$) THEN
            k = ((i + row - 2) * 7) \ (LEN(a$) + 6)
            c = VAL(MID$("105111117116115114150", k * 3 + 1, 3))
        ELSE
            c = 60
        END IF
        IF ch$ <> " " AND c <> lastc THEN TuiColor c: lastc = c
        SELECT CASE ch$
            CASE "#": PRINT U8$(9608);
            CASE "_": PRINT U8$(9604);
            CASE "^": PRINT U8$(9600);
            CASE "r": PRINT U8$(9559);
            CASE "l": PRINT U8$(9556);
            CASE "=": PRINT U8$(9552);
            CASE "|": PRINT U8$(9553);
            CASE "j": PRINT U8$(9565);
            CASE "L": PRINT U8$(9562);
            CASE ELSE: PRINT ch$;
        END SELECT
    NEXT
    PRINT
    TuiDefault
END SUB

SUB TuiBanner
    '       Q        B        N         E       X
    TuiLogoLine " ######r ######r ###r   ##r#######r##r  ##r", 1
    TuiLogoLine "##l===##r##l==##r####r  ##|##l====jL##r##lj", 2
    TuiLogoLine "##|   ##|######lj##l##r ##|#####r   L###lj ", 3
    TuiLogoLine "##|__ ##|##l==##r##|L##r##|##l==j   ##l##r ", 4
    TuiLogoLine "L######lj######lj##| L####|#######r##lj ##r", 5
    TuiLogoLine " L==^^=j L=====j L=j  L===jL======jL=j  L=j", 6
    PRINT
    PRINT "  " + U8$(9889) + " ";
    TuiTitle "QBNex Compiler "
    TuiColor 114: PRINT "v" + Version$;
    TuiColor 248: PRINT "  " + U8$(183) + "  BASIC " + U8$(8594) + " QIR " + U8$(8594) + " executable"
    PRINT "  " + U8$(128196) + " ";
    TuiDefault: PRINT "Source  ";
    'one kind of separator, the system's own (the path is joined from parts)
    s$ = sourcefile
    IF INSTR(s$, "\") THEN
        FOR i = 1 TO LEN(s$)
            IF MID$(s$, i, 1) = "/" THEN MID$(s$, i, 1) = "\"
        NEXT
    END IF
    TuiColor 152: PRINT s$
    o$ = ActiveOptionsText$("  " + U8$(183) + "  ")
    IF LEN(o$) THEN
        PRINT "  " + U8$(9881) + " ";
        TuiDefault: PRINT "Options ";
        TuiColor 222: PRINT o$
    END IF
    TuiDefault
END SUB

SUB DrawCompilerProgress (percentage AS LONG)
    p = percentage
    IF p < 0 THEN p = 0
    IF p > 100 THEN p = 100
    IF MonochromeLoggingMode THEN
        x = (p * 40) \ 100
        PRINT CHR$(13) + "Preparing build files... [" + STRING$(x, "#") + STRING$(40 - x, ".") + "] " + str2$(p) + "%";
        EXIT SUB
    END IF
    'a solid indigo-blue bar of 32 cells (a color of the logo), filled in eighths
    'of a cell: full blocks, one partial block, then a dark shaded track
    e = (p * 32 * 8) \ 100
    x = e \ 8
    part = e MOD 8
    n$ = str2$(p) + "%"
    PRINT CHR$(13);
    PRINT "  " + U8$(128296) + " ";
    TuiDefault: PRINT "Building  ";
    TuiColor 105: PRINT TuiRepeat$(9608, x);
    rest = 32 - x
    IF part > 0 THEN
        PRINT U8$(9616 - part);
        rest = rest - 1
    END IF
    TuiColor 240: PRINT TuiRepeat$(9617, rest);
    TuiColor 114: PRINT SPACE$(5 - LEN(n$)) + n$;
    TuiDefault
END SUB

FUNCTION TuiElapsed$
    'build time so far, e.g. "0.8 s"
    t# = TIMER(.001) - compilerStartTime
    IF t# < 0 THEN t# = t# + 86400
    t& = INT(t# * 10 + .5)
    TuiElapsed$ = str2$(t& \ 10) + "." + str2$(t& MOD 10) + " s"
END FUNCTION

SUB FinishCompilerProgress
    IF compilerProgressVisible THEN
        IF compilerProgressLastPercentage <> 100 THEN DrawCompilerProgress 100
        IF MonochromeLoggingMode = 0 THEN
            TuiColor 248: PRINT "  " + str2$(totallinenumber) + " lines";
            TuiDefault
        END IF
        PRINT
        compilerProgressLastPercentage = -1
        compilerProgressVisible = 0
    END IF
END SUB

SUB ShowBuildComplete (outPath$)
    PRINT
    IF MonochromeLoggingMode THEN
        PRINT "Build complete: " + outPath$
        ShowRunHint outPath$
    ELSE
        PRINT "  " + U8$(9989) + " ";
        TuiColor 114: PRINT "Build complete: ";
        TuiColor 152: PRINT outPath$;
        TuiColor 248: PRINT "  (" + TuiElapsed$ + ")"
        ShowRunHint outPath$
        TuiDefault
        PRINT
    END IF
    ShowWarningSummary
    ShowUpdateNotice
END SUB

'how to start the program just built: its path from the folder qb was started in
'(--run starts it, so then nothing is shown)
SUB ShowRunHint (outPath$)
    DIM r$, s$
    IF RunAfterBuild THEN EXIT SUB
    r$ = outPath$
    s$ = _STARTDIR$
    IF RIGHT$(s$, 1) <> pathsep$ THEN s$ = s$ + pathsep$
    IF os$ = "WIN" THEN
        IF LCASE$(LEFT$(r$, LEN(s$))) = LCASE$(s$) THEN r$ = "." + pathsep$ + MID$(r$, LEN(s$) + 1)
    ELSE
        IF LEFT$(r$, LEN(s$)) = s$ THEN r$ = "." + pathsep$ + MID$(r$, LEN(s$) + 1)
    END IF
    IF INSTR(r$, " ") THEN r$ = CHR$(34) + r$ + CHR$(34)
    IF MonochromeLoggingMode THEN
        PRINT "Run it: " + r$
    ELSE
        PRINT "  " + U8$(9654) + " ";
        TuiColor 248: PRINT "Run it  ";
        TuiColor 152: PRINT r$
    END IF
END SUB

SUB ShowWarningSummary
    'how many warnings: -w printed them above; without it they are only counted.
    '-q keeps the count (it is about warnings) but drops "No warnings."
    IF IgnoreWarnings = 0 THEN
        IF ShowWarnings THEN
            IF totalWarnings = 0 THEN
                IF QuietMode THEN EXIT SUB
                TuiColor 114: PRINT "No warnings."
            ELSE
                TuiColor 222: PRINT str2$(totalWarnings) + " warning(s) shown above."
            END IF
            TuiDefault
        ELSEIF totalWarnings > 0 THEN
            TuiColor 222: PRINT str2$(totalWarnings) + " warning(s) not shown; add -w to see them."
            TuiDefault
        END IF
    END IF
END SUB

SUB CancelCompilerProgress
    'ends the progress line, so the diagnostics start on a line of their own
    IF compilerProgressVisible THEN
        PRINT
        PRINT
        compilerProgressLastPercentage = -1
        compilerProgressVisible = 0
    END IF
END SUB

'a warning or a -Werror diagnostic is printed: the progress line is cleared and not drawn
'again, so the warnings read as one list (it was drawn again after each one)
SUB HideCompilerProgress
    IF compilerProgressVisible THEN
        PRINT CHR$(13) + SPACE$(79) + CHR$(13);
        compilerProgressVisible = 0
        compilerProgressLastPercentage = -1
    END IF
    compilerProgressHidden = -1
END SUB

'-Werror: every warning was shown as a blocking diagnostic; the build stops here, before
'the program is written
SUB HaltOnPromotedWarnings
    IF WarningsAsErrors = 0 OR IgnoreWarnings OR totalWarnings = 0 THEN EXIT SUB
    _DEST _CONSOLE
    PRINT
    PRINT "[x] QBNex :: Build Halted  " + str2$(totalWarnings) + " blocking diagnostic(s) (" + str2$(totalWarnings) + " warning(s) promoted)"
    WarnIfStaleOutputBinary
    CleanupErrorHandler
    SYSTEM 1
END SUB

SUB ShowCompilerBanner
    IF compilerBannerShown = 0 THEN
        compilerStartTime = TIMER(.001)
        IF MonochromeLoggingMode THEN
            PRINT "  QQQQ    BBBB    N   N   EEEEE   X   X"
            PRINT " Q    Q   B   B   NN  N   E        X X"
            PRINT " Q  QQ    BBBB    N N N   EEEE      X"
            PRINT " Q   Q    B   B   N  NN   E        X X"
            PRINT "  QQQQ    BBBB    N   N   EEEEE   X   X"
            PRINT
            PRINT "QBNex Compiler"
            o$ = ActiveOptionsText$(", ")
            IF LEN(o$) THEN PRINT "Options: " + o$
        ELSE
            PRINT
            TuiBanner
        END IF
        PRINT
        compilerBannerShown = -1
    ELSEIF compilerProgressVisible OR compilerProgressHidden THEN
        EXIT SUB
    END IF

    compilerProgressVisible = -1
    compilerProgressLastPercentage = -1
    UpdateCompilerProgress 0
END SUB

FUNCTION SCase$ (t$)
    SCase$ = t$
END FUNCTION

SUB UpdateCompilerProgress (percentage AS LONG)
    IF compilerProgressVisible = 0 THEN EXIT SUB
    IF percentage <= compilerProgressLastPercentage THEN EXIT SUB
    DrawCompilerProgress percentage
    compilerProgressLastPercentage = percentage
END SUB

FUNCTION SCase2$ (t$)
    separator$ = sp
    newWord = -1
    temp$ = ""
    FOR i = 1 TO LEN(t$)
        s$ = MID$(t$, i, 1)
        IF newWord THEN
            IF s$ = "_" OR s$ = separator$ THEN
                temp$ = temp$ + s$
            ELSE
                temp$ = temp$ + UCASE$(s$)
                newWord = 0
            END IF
        ELSE
            IF s$ = separator$ THEN
                temp$ = temp$ + separator$
                newWord = -1
            ELSE
                temp$ = temp$ + LCASE$(s$)
            END IF
        END IF
    NEXT
    SCase2$ = temp$
END FUNCTION

' Generic method (can be used outside of QBNex) includes:

'$INCLUDE:'includes\runtime.bas'

DEFLNG A-Z

'-------- Optional layout component (2/2) --------
