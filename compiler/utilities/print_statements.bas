' PRINT, WRITE and READ, to the screen and to files; GOSUB and ON ... GOTO (part of qbnex.bas)

SUB xfileprint (ca$, n)
    IF n = 2 THEN Give_Error "Expected # ... , ...": EXIT SUB
    i = OutputFileNumber&(ca$, n)
    IF Error_Happened THEN EXIT SUB
    PrintItems ca$, i, n, "Expected PRINT USING #filenumber, formatstring ; ...", 0, 0
END SUB

SUB xfilewrite (ca$, n)
    IF n = 2 THEN Give_Error "Expected # ...": EXIT SUB
    i = OutputFileNumber&(ca$, n)
    IF Error_Happened THEN EXIT SUB
    WriteItems ca$, i, n
END SUB

'Checks the number after the # of a PRINT or WRITE; gives the element after its comma.
FUNCTION OutputFileNumber& (ca$, n)
    i = 3
    e$ = ItemUpTo$(ca$, i, n, ",")
    IF i > n THEN Give_Error "Expected # ... ,": EXIT FUNCTION
    IF e$ = "" THEN Give_Error "Expected # ... , ...": EXIT FUNCTION
    e$ = fixoperationorder$(e$)
    IF Error_Happened THEN EXIT FUNCTION
    e$ = evaluatetotyp(e$, 64&)
    OutputFileNumber& = i + 1
END FUNCTION

'Adds the ; that a PRINT may leave out next to a string literal (PRINT "x is"x"!"), but none
'next to a relational or logical operator: PRINT a$ < "K", PRINT "abc" = "abc".
SUB AddImpliedSemicolons (a$, ca$, n)
    DIM i AS LONG, needed AS LONG, this$, after$, relations$
    relations$ = " = < > <> <= >= => =< AND OR XOR EQV IMP MOD NOT _ANDALSO _ORELSE "
    i = 2
    DO WHILE i < n
        this$ = getelement$(a$, i)
        after$ = getelement$(a$, i + 1)
        needed = 0
        IF INSTR(relations$ + "; , + ) ", " " + after$ + " ") = 0 AND INSTR(relations$ + "* / \ ^ ", " " + this$ + " ") = 0 THEN
            IF LEFT$(this$, 1) = CHR$(34) THEN
                needed = -1
            ELSEIF LEFT$(after$, 1) = CHR$(34) THEN
                needed = (INSTR(" USING ; , + ( ", " " + this$ + " ") = 0)
            END IF
        END IF
        IF needed THEN
            insertelements a$, i, ";"
            insertelements ca$, i, ";"
            n = n + 1
            i = i + 1
        END IF
        i = i + 1
    LOOP
END SUB

'The items of a PRINT from element first on: they are checked, and variables they create
'are made. With emit the code is made here too (lp = 1: for LPRINT); a PRINT # makes its own
'with IrPrintItems.
SUB PrintItems (ca$, first, n, usingExpected$, emit, lp)
    b = 0
    e$ = ""
    FOR i = first TO n + 1
        a2$ = ""
        IF i <= n THEN a2$ = getelement(ca$, i) ELSE IF e$ = "" THEN EXIT FOR
        IF a2$ = "(" THEN b = b + 1
        IF a2$ = ")" THEN b = b - 1
        isUsing = (UCASE$(a2$) = "USING")
        IF i > n OR (b = 0 AND (a2$ = ";" OR a2$ = "," OR isUsing)) THEN
            IF LEN(e$) THEN
                fixed$ = CheckedItem$(e$, typ)
                IF Error_Happened THEN EXIT SUB
                'a number is printed as text with a space after it
                IF (typ AND ISSTRING) = 0 THEN fixed$ = CheckedItem$("STR$" + sp + "(" + sp + e$ + sp + ")" + sp + "+" + sp + CHR$(34) + " " + CHR$(34), typ)
                IF Error_Happened THEN EXIT SUB
                IF emit THEN IrPrintStr str2$(-lp), fixed$
            END IF
            e$ = ""
            IF isUsing THEN PrintUsingItems ca$, i + 1, n, usingExpected$, emit, lp: EXIT SUB
            IF emit <> 0 AND a2$ = "," THEN IrRtCh "PRINTZONE", str2$(-lp)
            IF emit <> 0 AND i > n THEN IrRtCh "PRINTNL", str2$(-lp)
        ELSE
            IF LEN(e$) THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
        END IF
    NEXT
END SUB

'The format string and the values after USING, as PrintItems does the plain items.
SUB PrintUsingItems (ca$, first, n, expected$, emit, lp)
    b = 0
    e$ = ""
    format$ = ""
    FOR i = first TO n + 1
        a2$ = ""
        IF i <= n THEN a2$ = getelement(ca$, i) ELSE IF format$ = "" THEN Give_Error expected$: EXIT SUB ELSE IF e$ = "" THEN EXIT FOR
        IF a2$ = "(" THEN b = b + 1
        IF a2$ = ")" THEN b = b - 1
        IF i > n OR (b = 0 AND (a2$ = ";" OR a2$ = ",")) THEN
            IF format$ = "" THEN
                IF a2$ = "," THEN Give_Error expected$: EXIT SUB
                format$ = CheckedItem$(e$, typ)
                IF Error_Happened THEN EXIT SUB
                IF (typ AND ISSTRING) = 0 OR i = n THEN Give_Error expected$: EXIT SUB
                IF emit THEN IrE "rt USINGBEGIN " + IrI32$(-lp) + " " + IrEvalTo$(format$, ISSTRING)
            ELSE
                IF emit THEN
                    e$ = fixoperationorder$(e$)
                    IF Error_Happened THEN EXIT SUB
                    IrUsingItem e$
                    e$ = evaluate(e$, typ)
                    IF Error_Happened THEN EXIT SUB
                    IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                ELSE
                    ignore$ = CheckedItem$(e$, typ)
                END IF
                IF Error_Happened THEN EXIT SUB
            END IF
            e$ = ""
        ELSE
            IF LEN(e$) THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
        END IF
    NEXT
    IF emit = 0 THEN EXIT SUB
    IrE "rt USINGEND"
    a2$ = getelement(ca$, n)
    IF a2$ <> "," AND a2$ <> ";" THEN IrRtCh "PRINTNL", str2$(-lp)
END SUB

'The items of a WRITE from element first on (the code is made by the caller).
SUB WriteItems (ca$, first, n)
    b = 0
    e$ = ""
    FOR i = first TO n + 1
        a2$ = ""
        IF i <= n THEN a2$ = getelement(ca$, i) ELSE IF e$ = "" THEN EXIT FOR
        IF a2$ = "(" THEN b = b + 1
        IF a2$ = ")" THEN b = b - 1
        IF i > n OR (b = 0 AND a2$ = ",") THEN
            ignore$ = CheckedItem$(e$, typ)
            IF Error_Happened THEN EXIT SUB
            IF (typ AND ISSTRING) = 0 THEN ignore$ = CheckedItem$("STR$" + sp + "(" + sp + e$ + sp + ")", typ)
            IF Error_Happened THEN EXIT SUB
            e$ = ""
        ELSE
            IF LEN(e$) THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
        END IF
    NEXT
END SUB

'The expression item$ in operation order and its type, after a check that it can be evaluated.
FUNCTION CheckedItem$ (item$, typ)
    fixed$ = fixoperationorder$(item$)
    IF Error_Happened THEN EXIT FUNCTION
    e$ = evaluate(fixed$, typ)
    IF Error_Happened THEN EXIT FUNCTION
    IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
    CheckedItem$ = fixed$
END FUNCTION

SUB xgosub (ca$)
    a2$ = getelement(ca$, 2)
    IF validlabel(a2$) = 0 THEN Give_Error "Invalid label": EXIT SUB

    LabelReference a2$, 0

    'note: This code fragment also used by ON ... GOTO/GOSUB
    'assume label is reachable (revise)
    IrGosub a2$
    'add return point jump
END SUB

SUB xongotogosub (a$, ca$, n)
    IF n < 4 THEN Give_Error "Expected ON expression GOTO/GOSUB label,label,...": EXIT SUB
    FOR i = 2 TO n
        e2$ = getelement$(a$, i)
        IF e2$ = "GOTO" OR e2$ = "GOSUB" THEN EXIT FOR
    NEXT
    IF i >= n OR i = 2 THEN Give_Error "Expected ON expression GOTO/GOSUB label,label,...": EXIT SUB
    e$ = getelements$(ca$, 2, i - 1)

    g = 0: IF e2$ = "GOSUB" THEN g = 1
    e$ = fixoperationorder(e$)
    IF Error_Happened THEN EXIT SUB
    IrFix = e$
    e$ = evaluate(e$, typ)
    IF Error_Happened THEN EXIT SUB
    IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
    IF Error_Happened THEN EXIT SUB
    IF (typ AND ISSTRING) THEN Give_Error "Expected numeric expression": EXIT SUB
    u$ = str2$(uniquenumber)
    IrOnStart IrFix
    ln = 1
    labelwaslast = 0
    FOR i = i + 1 TO n
        e$ = getelement$(ca$, i)
        IF e$ = "," THEN
            IF i = n THEN Give_Error "Trailing , invalid": EXIT SUB
            ln = ln + 1
            labelwaslast = 0
        ELSE
            IF labelwaslast THEN Give_Error "Expected ,": EXIT SUB
            IF validlabel(e$) = 0 THEN Give_Error "Invalid label!": EXIT SUB

            LabelReference e$, 0

            IF g THEN 'gosub
                lb$ = e$
                IrOnItem 1, ln, lb$, u$
                'note: This code fragment also used by ON ... GOTO/GOSUB
                'assume label is reachable (revise)
                'add return point jump
            ELSE 'goto
                IrOnItem 0, ln, e$, u$
            END IF
            labelwaslast = 1
        END IF
    NEXT
    IrOnEnd u$
END SUB

SUB xprint (a$, ca$, n)
    lp = 0
    IF ASC(a$) = 76 THEN lp = 1 'LPRINT
    PrintItems ca$, 2, n, "Expected PRINT USING formatstring ; ...", -1, lp
    IF n = 1 THEN IrRtCh "PRINTNL", str2$(-lp)
END SUB

SUB xread (ca$, n)
    IF n = 1 THEN Give_Error "Expected variable": EXIT SUB
    i = 2
    IF i > n THEN Give_Error "Expected , ...": EXIT SUB
    a3$ = ""
    b = 0
    FOR i = i TO n
        a2$ = getelement$(ca$, i)
        IF a2$ = "(" THEN b = b + 1
        IF a2$ = ")" THEN b = b - 1
        IF (a2$ = "," AND b = 0) OR i = n THEN
            IF i = n THEN
                IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
            END IF
            IF a3$ = "" THEN Give_Error "Expected , ...": EXIT SUB
            e$ = fixoperationorder$(a3$)
            IF Error_Happened THEN EXIT SUB
            IrFix = e$
            e$ = evaluate(e$, t)
            IF Error_Happened THEN EXIT SUB
            IF (t AND ISREFERENCE) = 0 THEN Give_Error "Expected variable": EXIT SUB

            IF (t AND ISSTRING) THEN
                e$ = refer(e$, t, 0)
                IF Error_Happened THEN EXIT SUB
            ELSE
                'numeric variable: setrefer checks the target (the value comes from the runtime)
                setrefer e$, t, "", 1
                IF Error_Happened THEN EXIT SUB
            END IF 'string/numeric
            IrRead IrFix
            IF i = n THEN EXIT FOR
            a3$ = "": a2$ = ""
        END IF
        IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
    NEXT
END SUB

SUB xwrite (ca$, n)
    WriteItems ca$, 2, n
END SUB
