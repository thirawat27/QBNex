' CALL and CALL ABSOLUTE (part of qbnex.bas)

'note: ABSOLUTE cannot be used without CALL
IF n > 1 THEN
    IF firstelement$ = "INTERRUPT" OR firstelement$ = "INTERRUPTX" THEN
        a$ = "CALL" + sp + firstelement$ + sp + "(" + sp + getelements$(a$, 2, n) + sp + ")"
        ca$ = "CALL" + sp + firstelement$ + sp + "(" + sp + getelements$(ca$, 2, n) + sp + ")"
        n = n + 3
        firstelement$ = "CALL"
        'fall through
    END IF
END IF

IF firstelement$ = "CALL" THEN
    IF n = 1 THEN a$ = "Expected CALL sub-name [(...)]": GOTO errmes
    cn$ = getelement$(ca$, 2): n$ = UCASE$(cn$)

    IF n > 2 THEN

        IF n <= 4 THEN a$ = "Expected CALL sub-name (...)": GOTO errmes
        IF getelement$(a$, 3) <> "(" OR getelement$(a$, n) <> ")" THEN a$ = "Expected CALL sub-name (...)": GOTO errmes
        a$ = n$ + sp + getelements$(a$, 4, n - 1)
        ca$ = cn$ + sp + getelements$(ca$, 4, n - 1)


        IF n$ = "INTERRUPT" OR n$ = "INTERRUPTX" THEN 'assume CALL INTERRUPT[X] request
            n = numelements(a$)
            i = 2
            FOR argn = 1 TO 3
                IF i > n THEN EXIT FOR
                e$ = fixoperationorder$(CallArgument$(ca$, i, n))
                IF Error_Happened THEN GOTO errmes
                IF argn = 1 THEN 'interrupt number
                    e$ = evaluatetotyp(e$, 64&)
                ELSE 'inregs, outregs
                    e$ = evaluatetotyp(e$, -2) 'offset+size
                END IF
                IF Error_Happened THEN GOTO errmes
            NEXT
            IF argn <> 4 OR i <= n THEN a$ = "Expected CALL INTERRUPT (interrupt-no, inregs, outregs)": GOTO errmes
            GOTO finishedline
        END IF 'call interrupt

        'call to CALL ABSOLUTE beyond reasonable doubt
        IF n$ = "ABSOLUTE" THEN
            n = numelements(a$)
            i = 2
            DO WHILE i <= n
                e$ = CallArgument$(ca$, i, n)
                IF e$ = "" THEN a$ = "Expected expression before , or )": GOTO errmes
                e$ = fixoperationorder$(e$)
                IF Error_Happened THEN GOTO errmes
                IF i > n THEN 'the last argument is the offset of the code
                    e$ = evaluatetotyp(e$, UINTEGERTYPE - ISPOINTER)
                    IF Error_Happened THEN GOTO errmes
                    EXIT DO
                END IF

                '1. variable or value?
                ignore$ = evaluate(e$, typ)
                IF Error_Happened THEN GOTO errmes
                IF (typ AND ISPOINTER) <> 0 AND (typ AND ISREFERENCE) <> 0 THEN
                    'assume standard variable
                    'assume not string/array/udt/etc
                    e$ = evaluatetotyp("VARPTR" + sp + "(" + sp + e$ + sp + ")", UINTEGERTYPE - ISPOINTER)
                ELSEIF (typ AND ISFLOAT) = 0 THEN
                    'assume not string
                    e$ = evaluatetotyp(e$, INTEGER64TYPE - ISPOINTER)
                ELSEIF (typ AND 511) = 32 THEN
                    e$ = evaluatetotyp(e$, SINGLETYPE - ISPOINTER)
                ELSE
                    e$ = evaluatetotyp(e$, DOUBLETYPE - ISPOINTER)
                END IF
                IF Error_Happened THEN GOTO errmes
            LOOP
            GOTO finishedline
        END IF

    ELSE 'n>2

    a$ = n$
    ca$ = cn$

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
IF validsub = 0 THEN a$ = "'" + cn$ + "' is not a SUB of this program": GOTO errmes
END IF

