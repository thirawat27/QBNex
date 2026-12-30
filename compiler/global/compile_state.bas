' Variables of the compiler shared by its passes and modules (part of qbnex.bas)

    DIM SHARED labelname AS STRING 'the label validlabel has just accepted, as it is written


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



    DIM SHARED lineinput3buffer AS STRING
    DIM SHARED lineinput3index AS LONG
    DIM SHARED classSyntaxQueue AS STRING
    DIM SHARED sourceJoinedLines AS LONG 'lines added with "_" to the main-file line just read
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

    DIM SHARED redimoption AS INTEGER
    DIM SHARED dimoption AS INTEGER
    DIM SHARED arraydesc AS INTEGER
    DIM SHARED qberrorhappened AS INTEGER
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
    DIM SHARED linenumber AS LONG, reallinenumber AS LONG, totallinenumber AS LONG, definingtypeerror AS LONG, declaringlibraryline AS LONG
    DIM SHARED wholeline AS STRING
    DIM SHARED diagnosticSourceLine AS STRING
    DIM SHARED linefragment AS STRING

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
DIM SHARED defFnIncInDef AS LONG 'deffn.bas: inside DEF FN ... END DEF of an included file
DIM SHARED defFnOnceScanned AS STRING 'deffn.bas: the $INCLUDEONCE files already scanned for DEF FN
DIM SHARED syntaxExtEnumActive AS LONG, syntaxExtEnumLine AS LONG, syntaxExtEnumLevel AS LONG, syntaxExtEnumNext AS STRING, syntaxExtForStack AS STRING, syntaxExtTryStack AS STRING, syntaxExtTryLines AS STRING, syntaxExtCounter AS LONG, syntaxExtOptional AS STRING, syntaxExtArrays AS STRING, syntaxExtLocalArrays AS STRING, syntaxExtUsesTry AS LONG, syntaxExtLoopStack AS STRING, syntaxExtTryLabels AS STRING, syntaxExtMainPass AS LONG 'syntax_ext.bas
DIM SHARED incRangeFrom AS LONG, incRangeTo AS LONG, incRangeEnd(100) AS LONG 'include of a line range: 'file|from|to'
    DIM SHARED topLevelRuntimeProcDepth AS LONG
    DIM SHARED topLevelRuntimeTypeDepth AS LONG
    DIM SHARED topLevelRuntimeDeclareDepth AS LONG
    DIM SHARED topLevelRuntimeSeenProc AS LONG
    'Module code with labels after the SUBs is moved before the first SUB (classes.bas)
    DIM SHARED topLevelHoist AS STRING, topLevelHoistScan AS STRING, topLevelHoistReady AS LONG
    DIM SHARED topLevelHoistWanted AS LONG, topLevelHoistInjected AS LONG
    DIM SHARED topLevelHoistSubSeen AS LONG, topLevelHoistFromMain AS LONG
    DIM SHARED topLevelHoistSrcFile AS STRING, topLevelHoistSrcLine AS LONG
    'DATA is not moved: a label of a moved line marks the DATA at its own place (IrLabelDef)
    DIM SHARED topLevelHoistLines AS LONG 'moved lines still to be fed
    DIM SHARED topLevelHoistFed AS LONG 'moved lines fed so far
    DIM SHARED topLevelHoistIndex AS LONG 'which of them the line being compiled is; 0 = none
    DIM SHARED topLevelHoistPassed AS LONG 'places of moved lines passed so far
    DIM SHARED topLevelDataLabels AS STRING '"number of the moved line:label", a line each

    DIM SHARED closedmain AS INTEGER
    DIM SHARED module AS STRING

    DIM SHARED subfunc AS STRING
    DIM SHARED subfuncn AS LONG
    DIM SHARED closedsubfunc AS _BYTE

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
    DIM SHARED controlid(1000) AS LONG
    DIM controlvalue(1000) AS LONG
    DIM controlstate(1000) AS INTEGER
    DIM SHARED controlref(1000) AS LONG 'the line number the control was created on
    DIM SHARED controlinc(1000) AS LONG 'and the level of included files it is in (0: the main file)

