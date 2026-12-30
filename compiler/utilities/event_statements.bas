' EXIT, ON STRIG, ON TIMER and ON KEY (part of qbnex.bas)

'Where EXIT DO, FOR, WHILE, SELECT or CASE goes: the end of the innermost block of its kind,
'"" outside of one.
FUNCTION ExitBlockLabel$ (block$)
    DIM i AS LONG, t AS LONG, part$
    FOR i = controllevel TO 1 STEP -1
        t = controltype(i)
        SELECT CASE block$
            CASE "DO"
                IF t = 3 OR t = 4 THEN ExitBlockLabel$ = "~W" + str2$(controlid(i)) + ".X": EXIT FUNCTION
            CASE "FOR"
                IF t = 2 THEN ExitBlockLabel$ = "~F" + str2$(controlid(i)) + ".X": EXIT FUNCTION
            CASE "WHILE"
                IF t = 5 THEN ExitBlockLabel$ = "~W" + str2$(controlid(i)) + ".X": EXIT FUNCTION
            CASE "SELECT", "CASE"
                IF t = 18 OR t = 19 THEN 'CASE/CASE ELSE
                    part$ = "E"
                    'SELECT EVERYCASE goes on with its next CASE, a plain SELECT CASE is over
                    IF block$ = "CASE" THEN IF EveryCaseSet(SelectCaseCounter) THEN part$ = str2$(IrCtlPart(i - 1))
                    ExitBlockLabel$ = "~S" + str2$(controlid(i - 1)) + "." + part$
                    EXIT FUNCTION
                END IF
        END SELECT
    NEXT
END FUNCTION

'ON STRIG(button[,controller]), ON TIMER([number,] seconds) or ON KEY(n), then GOSUB label or
'the name of a SUB and its argument.
SUB OnEventStatement (event$, a$, ca$, n)
    DIM i AS LONG, first$, second$, target$
    i = EventArguments&(ca$, n, event$ <> "KEY", first$, second$)
    IF Error_Happened THEN EXIT SUB
    CheckEventArguments event$, first$, second$
    IF Error_Happened THEN EXIT SUB

    IF i > n THEN Give_Error "Expected GOSUB/sub-name": EXIT SUB
    target$ = getelement$(a$, i): i = i + 1
    IF target$ <> "GOSUB" THEN OnEventCall event$, first$, second$, target$, ca$, i, n: EXIT SUB
    IF i > n THEN Give_Error "Expected linenumber/label": EXIT SUB
    target$ = getelement$(ca$, i)
    IF validlabel(target$) = 0 THEN Give_Error "Invalid label": EXIT SUB
    LabelReference target$, -1
    IrE IrOnEventHead$(event$, first$, second$) + " " + IrLbl$(UCASE$(target$))
END SUB

'The one or two arguments in brackets from element 3 on; gives the element after the bracket.
FUNCTION EventArguments& (ca$, n, twoAllowed, first$, second$)
    DIM i AS LONG, depth AS LONG, e$, arg$, isLast AS LONG
    IF n < 3 THEN Give_Error "Expected (": EXIT FUNCTION
    IF getelement$(ca$, 3) <> "(" THEN Give_Error "Expected (": EXIT FUNCTION
    IF n < 4 THEN Give_Error "Expected ...": EXIT FUNCTION
    FOR i = 4 TO n
        e$ = getelement$(ca$, i)
        IF e$ = "(" THEN depth = depth + 1
        IF e$ = ")" THEN depth = depth - 1
        IF depth = -1 THEN
            IF arg$ = "" THEN Give_Error "Expected ... )": EXIT FUNCTION
            IF isLast THEN second$ = arg$ ELSE first$ = arg$
            EventArguments& = i + 1
            EXIT FUNCTION
        END IF
        IF e$ = "," AND depth = 0 AND twoAllowed <> 0 THEN
            IF isLast THEN Give_Error "Expected )": EXIT FUNCTION
            IF arg$ = "" THEN Give_Error "Expected ... ,": EXIT FUNCTION
            first$ = arg$: arg$ = "": isLast = -1
        ELSE
            IF LEN(arg$) THEN arg$ = arg$ + sp + e$ ELSE arg$ = e$
        END IF
    NEXT
    Give_Error "Expected )"
END FUNCTION

SUB CheckEventArguments (event$, first$, second$)
    DIM e$, t AS LONG
    'KEY(n) and the seconds of TIMER, which come last, are DOUBLE; the others are LONG
    t = 32
    IF event$ = "KEY" OR (event$ = "TIMER" AND second$ = "") THEN t = DOUBLETYPE - ISPOINTER
    e$ = fixoperationorder$(first$): IF Error_Happened THEN EXIT SUB
    e$ = evaluatetotyp(e$, (t)): IF Error_Happened THEN EXIT SUB
    IF second$ = "" THEN EXIT SUB
    IF event$ = "TIMER" THEN t = DOUBLETYPE - ISPOINTER
    e$ = fixoperationorder$(second$): IF Error_Happened THEN EXIT SUB
    e$ = evaluatetotyp(e$, (t))
END SUB

'The event calls the SUB target$ with the argument from element i on, if it takes one.
SUB OnEventCall (event$, first$, second$, target$, ca$, i AS LONG, n)
    DIM try AS LONG, found AS LONG, subId AS LONG, t AS LONG, e$
    try = findid(target$)
    IF Error_Happened THEN EXIT SUB
    DO WHILE try
        IF id.subfunc = 2 THEN found = -1: EXIT DO
        try = findnextid&(try, target$)
        IF Error_Happened THEN EXIT SUB
    LOOP
    IF found = 0 THEN Give_Error "Expected GOSUB/sub": EXIT SUB
    subId = currentid
    IF id.args > 1 THEN Give_Error "SUB requires more than one argument": EXIT SUB

    IF i > n THEN
        IF id.args = 1 THEN Give_Error "Expected argument after SUB": EXIT SUB
        IrOnEventSub IrOnEventHead$(event$, first$, second$), subId, ""
        EXIT SUB
    END IF
    IF id.args = 0 THEN Give_Error "SUB has no arguments": EXIT SUB
    t = CVL(id.arg)
    IF (t AND 511) = 0 OR (t AND (ISARRAY OR ISFLOAT OR ISSTRING OR ISOFFSETINBITS)) <> 0 THEN Give_Error "Only SUB arguments of integer-type allowed": EXIT SUB
    e$ = getelements$(ca$, i, n)
    IrOnEventSub IrOnEventHead$(event$, first$, second$), subId, e$
    e$ = fixoperationorder$(e$)
    IF Error_Happened THEN EXIT SUB
    e$ = evaluatetotyp(e$, INTEGER64TYPE - ISPOINTER)
END SUB
