' SUB, FUNCTION, their END, CONST and DEFINT... (part of qbnex.bas)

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
        ControlBlock_ReportAt
        GOTO errmes
    END IF

    IF ideindentsubs THEN
        IF controllevel >= 1000 THEN a$ = "Too many nested blocks (the limit is 1000)": GOTO errmes
        controllevel = controllevel + 1
        controltype(controllevel) = 32
        ControlBlock_Opened
    END IF

    subfunc = RTRIM$(id.callname) 'SUB_..."
    IrBeginFn LTRIM$(RTRIM$(removecast$(RTRIM$(id.callname)))), ""
    IF id.subfunc = 1 THEN subfuncoriginalname$ = "FUNCTION " ELSE subfuncoriginalname$ = "SUB "
    subfuncoriginalname$ = subfuncoriginalname$ + RTRIM$(id.cn)
    subfuncn = subfuncn + 1
    closedsubfunc = 0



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
            ControlBlock_ReportAt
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

