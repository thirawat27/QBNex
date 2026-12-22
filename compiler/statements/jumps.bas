' GOTO, GOSUB, RETURN, RUN, END, SYSTEM, RESUME, ON ERROR, RESTORE (part of qbnex.bas)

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
        'in the handler of TRY: what the body called is left before RESUME NEXT goes on there
        IF UCASE$(lbl$) = "QBNEX_TRY_CAUGHT" THEN
            IrE "rt TRYCATCH"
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


