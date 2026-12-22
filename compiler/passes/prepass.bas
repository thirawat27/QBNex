' First pass: TYPE, CONST, SUB and FUNCTION headers, $ commands, included files (part of qbnex.bas)

                    DO

                        '### STEVE EDIT FOR CONST EXPANSION 10/11/2013

                        wholeline$ = NextMainFileLine$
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
                            linenumber = linenumber + 1 + sourceJoinedLines
                            reallinenumber = reallinenumber + 1 + sourceJoinedLines
                        END IF
                        IF Error_Happened THEN GOTO errmes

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
                                                    'a bit has no address of its own, and memory is counted in bytes
                                                    IF typ AND ISOFFSETINBITS THEN a$ = "Cannot use _BIT inside a TYPE": GOTO errmes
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
                                    IF IncludeHasLine% THEN
                                        wholeline$ = TopLevelRuntime_ProcessLine$(ClassSyntax_ProcessLine$(NextIncludeLine$))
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


                                    GOTO prepassline
                                END IF
                                IF LEN(classSyntaxDeferredQueue$) THEN
                                    wholeline$ = NextDeferredLine$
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

