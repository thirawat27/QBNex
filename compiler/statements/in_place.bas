' EXIT SUB, _ECHO, ASC and MID$ as statements, ERASE (part of qbnex.bas)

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


