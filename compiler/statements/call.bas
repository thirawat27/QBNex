' CALL and CALL ABSOLUTE (part of qbnex.bas)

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

