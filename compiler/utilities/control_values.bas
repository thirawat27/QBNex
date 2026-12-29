' The expressions of FOR, NEXT, DO, LOOP, WHILE, IF and CASE (part of qbnex.bas)

'The condition text$ in operation order; notString$ is the error for a STRING one.
FUNCTION CheckedCondition$ (text$, notString$)
    DIM fixed$, typ AS LONG
    fixed$ = CheckedItem$(text$, typ)
    IF Error_Happened THEN EXIT FUNCTION
    IF (typ AND ISSTRING) THEN Give_Error notString$: EXIT FUNCTION
    CheckedCondition$ = fixed$
END FUNCTION

'The value text$ of a CASE in operation order, of the kind SELECT CASE has (selectType 0: STRING).
FUNCTION CaseValue$ (text$, selectType)
    DIM typ AS LONG
    CaseValue$ = CheckedItem$(text$, typ)
    IF Error_Happened THEN EXIT FUNCTION
    IF selectType = 0 THEN
        IF (typ AND ISSTRING) = 0 THEN Give_Error "Expected string expression"
    ELSE
        IF (typ AND ISSTRING) THEN Give_Error "Expected numeric expression"
    END IF
END FUNCTION

'The reference to the plain numeric variable name$ of a FOR or NEXT, whose id becomes the
'current one; unsupported$ is the error for anything else.
FUNCTION LoopVariable$ (name$, typ, unsupported$)
    DIM e$
    e$ = fixoperationorder$(name$)
    IF Error_Happened THEN EXIT FUNCTION
    e$ = evaluate(e$, typ)
    IF Error_Happened THEN EXIT FUNCTION
    IF (typ AND ISREFERENCE) = 0 THEN Give_Error unsupported$: EXIT FUNCTION
    getid VAL(e$)
    IF Error_Happened THEN EXIT FUNCTION
    IF (id.t AND ISPOINTER) = 0 OR (id.t AND ISSTRING) <> 0 OR (id.t AND ISOFFSETINBITS) <> 0 OR (id.t AND ISARRAY) <> 0 THEN Give_Error unsupported$: EXIT FUNCTION
    LoopVariable$ = e$
END FUNCTION
