' FOR, WHILE, DO, IF, SELECT CASE and what ends them (part of qbnex.bas)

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
        ControlBlock_Opened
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
        ControlBlock_Opened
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
        ControlBlock_Opened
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
        ControlBlock_Opened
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


        ControlBlock_Opened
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
                controlref(controllevel) = controlref(controllevel - 1): controlinc(controllevel) = controlinc(controllevel - 1)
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
    controlref(controllevel) = controlref(controllevel - 1): controlinc(controllevel) = controlinc(controllevel - 1)
    controltype(controllevel) = 18
    GOTO finishedline
END IF
END IF


