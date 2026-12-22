' PUT and GET of files, KEY, FIELD and ON ... GOSUB events (part of qbnex.bas)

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


