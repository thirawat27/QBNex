' _MEMGET, _MEMPUT and _MEMFILL (part of qbnex.bas)

'Checks the operands of a _MEM statement (word$ is its name without the underscore); IrMemStmt
'makes the code. The evaluatetotyp calls can raise errors, their text is not used.
SUB CheckMemStatement (word$, ca$, n)
    DIM count AS LONG, given AS LONG, depth AS LONG, i AS LONG, t AS LONG, bad AS LONG
    DIM e$, part$, expected$, ignore$
    DIM operand(1 TO 5) AS STRING

    count = 3 'the block, the offset and the value or variable
    SELECT CASE word$
        CASE "MEMGET": expected$ = "variable"
        CASE "MEMPUT": expected$ = "variable|value[AS type]"
        CASE ELSE: expected$ = "bytes, variable|value[AS type]": count = 4
    END SELECT
    expected$ = "Expected " + qbnexprefix$ + word$ + " mem-reference, offset, " + expected$

    given = 1
    FOR i = 2 TO n
        e$ = getelement$(ca$, i)
        IF e$ = "(" THEN depth = depth + 1
        IF e$ = ")" THEN depth = depth - 1
        IF depth = 0 AND (e$ = "," OR (UCASE$(e$) = "AS" AND word$ <> "MEMGET")) THEN
            operand(given) = part$: part$ = ""
            given = given + 1
            'AS type follows the last operand and nothing else does
            bad = (given > count)
            IF UCASE$(e$) = "AS" THEN bad = (given <> count + 1)
            IF bad <> 0 AND word$ = "MEMGET" THEN Give_Error "Syntax error - too many parameters (" + expected$ + ")": EXIT SUB
            IF bad THEN Give_Error expected$: EXIT SUB
        ELSE
            IF LEN(part$) THEN part$ = part$ + sp + e$ ELSE part$ = e$
        END IF
    NEXT
    IF given < count OR part$ = "" THEN Give_Error expected$: EXIT SUB
    operand(given) = part$

    e$ = fixoperationorder$(operand(1)): IF Error_Happened THEN EXIT SUB
    ignore$ = evaluate(e$, t): IF Error_Happened THEN EXIT SUB
    IF (t AND ISUDT) = 0 OR (t AND 511) <> 1 THEN Give_Error "Expected " + qbnexprefix$ + "MEM type": EXIT SUB
    ignore$ = evaluatetotyp(e$, -6)
    FOR i = 2 TO count - 1
        e$ = fixoperationorder$(operand(i)): IF Error_Happened THEN EXIT SUB
        ignore$ = evaluatetotyp(e$, OFFSETTYPE - ISPOINTER): IF Error_Happened THEN EXIT SUB
    NEXT

    IF given > count THEN
        t = typname2typ(UCASE$(operand(given)))
        IF t = 0 THEN Give_Error "Invalid type": EXIT SUB
        IF (t AND ISOFFSETINBITS) <> 0 OR (t AND ISUDT) <> 0 OR (t AND ISSTRING) <> 0 THEN Give_Error qbnexprefix$ + word$ + " requires numeric type": EXIT SUB
        IF (t AND ISPOINTER) THEN t = t - ISPOINTER
        e$ = fixoperationorder$(operand(count)): IF Error_Happened THEN EXIT SUB
        ignore$ = evaluatetotyp(e$, t)
        EXIT SUB
    END IF

    e$ = fixoperationorder$(operand(count)): IF Error_Happened THEN EXIT SUB
    IF word$ <> "MEMGET" THEN
        'a value that is no variable is passed as it is: a string to _MEMPUT, anything to _MEMFILL
        ignore$ = evaluate(e$, t): IF Error_Happened THEN EXIT SUB
        IF (t AND ISREFERENCE) = 0 AND (word$ = "MEMFILL" OR (t AND ISSTRING) <> 0) THEN EXIT SUB
    END IF
    ignore$ = evaluatetotyp(e$, -5): IF Error_Happened THEN EXIT SUB
    ignore$ = evaluatetotyp(e$, -6)
END SUB
