' Start of a pass over the program: everything the last one left is cleared (part of qbnex.bas)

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
            addmetainclude$ = ""
            importedModules$ = "@"
            classSyntaxQueue$ = ""
            classSyntaxDeferredQueue$ = ""
            SyntaxExt_Reset
            defFnIncInDef = 0
            syntaxExtTryLabels$ = "|": syntaxExtMainPass = 0 'labels inside TRY bodies: built in the prepass, used in the main pass
            syntaxExtOptional$ = "" 'OPTIONAL defaults: built in the prepass, used in the main pass
            syntaxExtArrays$ = "" 'array ranks for FOR EACH, same lifetime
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
                DIM SHARED udtenext(1000) AS LONG
                DIM SHARED usedVariableList(1000) AS usedVarList
                DIM SHARED warning$(1000)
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
            qberrorhappened = 0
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

