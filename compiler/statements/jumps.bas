' GOTO, GOSUB, RETURN, RUN, END, SYSTEM, RESUME, ON ERROR, RESTORE (part of qbnex.bas)

'THEN [GOTO] linenumber?
IF THENGOTO = 1 THEN
    IF n = 1 THEN
        a = ASC(LEFT$(firstelement$, 1))
        IF a = 46 OR (a >= 48 AND a <= 57) THEN a2$ = ca$: GOTO THENGOTO
    END IF
END IF

'goto
IF n = 2 THEN
    IF getelement$(a$, 1) = "GOTO" THEN
        a2$ = getelement$(ca$, 2)
THENGOTO:
        IF validlabel(a2$) = 0 THEN a$ = "Invalid label!": GOTO errmes

        LabelReference a2$, 0

        IrGoto a2$
        GOTO finishedline
    END IF
END IF

IF n = 1 THEN
    IF firstelement$ = "_CONTINUE" OR (firstelement$ = "CONTINUE" AND qbnexprefix_set = 1) THEN
        'scan backwards until previous control level reached
        FOR i = controllevel TO 1 STEP -1
            t = controltype(i)
            IF t = 2 THEN 'for...next
                IrE "jmp ~F" + str2$(controlid(i)) + ".C"
                GOTO finishedline
            ELSEIF t = 3 OR t = 4 THEN 'do...loop
                IrE "jmp ~W" + str2$(controlid(i)) + ".C"
                GOTO finishedline
            ELSEIF t = 5 THEN 'while...wend
                IrE "jmp ~W" + str2$(controlid(i)) + ".C"
                GOTO finishedline
            END IF
        NEXT
        a$ = qbnexprefix$ + "CONTINUE outside DO..LOOP/FOR..NEXT/WHILE..WEND block": GOTO errmes
    END IF
END IF

IF firstelement$ = "RUN" THEN 'RUN
    IF n = 1 THEN
        'no parameters
    ELSE
        'parameter passed
        lbl$ = getelement$(ca$, 2)
        'with OPTION _EXPLICIT a name that is no variable, function or constant is a label:
        'evaluating it is the error of an undeclared variable
        IrRunLabel = 0
        IF n = 2 AND optionexplicit <> 0 THEN
            IF validlabel(lbl$) THEN IrRunLabel = (findid(lbl$) = 0 AND visibleconstant(UCASE$(lbl$)) < 0)
            IF Error_Happened THEN GOTO errmes
        END IF
        IF IrRunLabel = 0 THEN
            e$ = getelements$(ca$, 2, n)
            e$ = fixoperationorder$(e$)
            IF Error_Happened THEN GOTO errmes
            ignore$ = evaluate(e$, typ)
            IF Error_Happened THEN GOTO errmes
            IF n = 2 AND (typ AND ISSTRING) = 0 THEN IrRunLabel = -1 'a line number
        END IF
        IF IrRunLabel THEN
            IF validlabel(lbl$) = 0 THEN a$ = "Invalid label!": GOTO errmes 'invalid label

            LabelReference lbl$, -1

        ELSE
            'assume it's a string containing a filename to execute
            e$ = evaluatetotyp(e$, ISSTRING)
            IF Error_Happened THEN GOTO errmes
        END IF 'isstring
    END IF 'n=1
    GOTO finishedline
END IF 'run


IF firstelement$ = "END" THEN
    IF n > 1 THEN
        e$ = getelements$(ca$, 2, n)
        e$ = fixoperationorder$(e$): IF Error_Happened THEN GOTO errmes
        e$ = evaluatetotyp(e$, ISINTEGER64): IF Error_Happened THEN GOTO errmes
        'END n: n is the exit code, as with SYSTEM n
        IrE "rt ENDCODE " + IrArgAs$(fixoperationorder$(getelements$(ca$, 2, n)), "i32")
    END IF
    IrE "end"
    GOTO finishedline
END IF

IF firstelement$ = "SYSTEM" THEN
    IF n > 1 THEN
        e$ = getelements$(ca$, 2, n)
        e$ = fixoperationorder$(e$): IF Error_Happened THEN GOTO errmes
        e$ = evaluatetotyp(e$, ISINTEGER64): IF Error_Happened THEN GOTO errmes
    END IF
    IF n > 1 THEN IrE "system " + IrEvalTo$(fixoperationorder$(getelements$(ca$, 2, n)), INTEGER64TYPE - ISPOINTER) ELSE IrE "system"
    GOTO finishedline
END IF

IF n >= 1 THEN
    IF firstelement$ = "STOP" THEN
        IF n > 1 THEN
            e$ = getelements$(ca$, 2, n)
            e$ = fixoperationorder$(e$)
            IF Error_Happened THEN GOTO errmes
            e$ = evaluatetotyp(e$, 64)
            IF Error_Happened THEN GOTO errmes
            'note: this value is currently ignored but evaluated for checking reasons
        END IF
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
            GOTO finishedline
        ELSE
            'label/linenumber follows
            IF subfuncn <> 0 THEN a$ = "RETURN linelabel/linenumber invalid within a SUB/FUNCTION": GOTO errmes
            IF n > 2 THEN a$ = "Expected linelabel/linenumber after RETURN": GOTO errmes
            a2$ = getelement$(ca$, 2)
            IF validlabel(a2$) = 0 THEN a$ = "Invalid label!": GOTO errmes

            LabelReference a2$, 0

            IrE "gretl " + IrLbl$(a2$)
            GOTO finishedline
        END IF
    END IF
END IF

IF n >= 1 THEN
    IF firstelement$ = "RESUME" THEN
        IF n = 1 THEN
resumeprev:


            IrE "resume"

            GOTO finishedline
        END IF
        IF n > 2 THEN a$ = "Too many parameters": GOTO errmes
        s$ = getelement$(ca$, 2)
        IF UCASE$(s$) = "NEXT" THEN


            IrE "resume next"

            GOTO finishedline
        END IF
        IF s$ = "0" THEN GOTO resumeprev
        IF validlabel(s$) = 0 THEN a$ = "Invalid label passed to RESUME": GOTO errmes

        LabelReference s$, 0

        IrE "resume " + IrLbl$(s$)
        GOTO finishedline
    END IF
END IF

IF n = 4 THEN
    IF getelements(a$, 1, 3) = "ON" + sp + "ERROR" + sp + "GOTO" THEN
        lbl$ = getelement$(ca$, 4)
        'TRY (syntax_ext.bas): the body keeps the handler that was set before it and
        'puts it back when it is left
        IF UCASE$(lbl$) = "QBNEX_TRY_LEAVE" THEN
            IrE "rt TRYPOP"
            GOTO finishedline
        END IF
        'in the handler of TRY: what the body called is left before RESUME NEXT goes on there
        IF UCASE$(lbl$) = "QBNEX_TRY_CAUGHT" THEN
            IrE "rt TRYCATCH"
            GOTO finishedline
        END IF
        IF LEFT$(UCASE$(lbl$), 15) = "QBNEX_TRY_ENTER" THEN
            IrE "rt TRYPUSH " + IrI32$(VAL(MID$(lbl$, 16)))
            lbl$ = "QBNEX_TRY_HANDLER"
        END IF
        IF lbl$ = "0" THEN
            IrE "onerror 0"
            GOTO finishedline
        END IF
        IF validlabel(lbl$) = 0 THEN a$ = "Invalid label": GOTO errmes

        LabelReference lbl$, -1


        IrE "onerror " + IrLbl$(lbl$)
        GOTO finishedline
    END IF
END IF

IF n >= 1 THEN
    IF firstelement$ = "RESTORE" THEN
        IF n = 1 THEN
            IrE "restore"
        ELSE
            IF n > 2 THEN a$ = "Syntax error - too many parameters (expected RESTORE label/line number)": GOTO errmes
            lbl$ = getelement$(ca$, 2)
            IF validlabel(lbl$) = 0 THEN a$ = "Invalid label": GOTO errmes

            'rule: a RESTORE label has no scope, therefore, only one instance of that label may exist
            'how: enforced by a post check for duplicates
            IF HashFind(lbl$, HASHFLAG_LABEL, ignore, r) THEN
                IF Labels(r).Error_Line = 0 THEN Labels(r).Error_Line = linenumber
            ELSE
                r = NewLabel(lbl$, lbl$, -1) 'modifiable scope
                Labels(r).Error_Line = linenumber
            END IF
            Labels(r).Data_Referenced = 1

            IrE "restore " + IrLbl$(lbl$)
        END IF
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


IF n >= 1 THEN
    e$ = firstelement$
    IF LEFT$(e$, 1) = "_" THEN e$ = MID$(e$, 2) ELSE IF qbnexprefix_set <> 1 THEN e$ = ""
    IF e$ = "MEMGET" OR e$ = "MEMPUT" OR e$ = "MEMFILL" THEN
        CheckMemStatement e$, ca$, n
        IF Error_Happened THEN GOTO errmes
        GOTO finishedline
    END IF
END IF


