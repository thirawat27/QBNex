' QIR of GOTO, IF, the loops and SELECT CASE (part of qbnex.bas)

SUB IrGoto (l$)
    IrE "jmp " + IrLbl$(l$)
END SUB

'RUN label / CLEAR: main label l$ where the restarted program continues -> its RUNFROM number
FUNCTION IrRunTarget& (l$)
    IrRunN = IrRunN + 1
    IrRunTo = IrRunTo + l$ + CHR$(10)
    IrRunTarget& = IrRunN
END FUNCTION

'first statements of main when RUN label / CLEAR exist: continue where the restart asked
FUNCTION IrRunDispatch$
    DIM saved$, code$, k AS LONG, p AS LONG, rest$, r$, c$, savecur AS LONG
    savecur = IrFnCur: IrFnCur = 1
    IrFlush
    saved$ = IrFnBody(1): IrFnBody(1) = ""
    r$ = IrRt$("RUNFROM", "", "i32")
    rest$ = IrRunTo
    FOR k = 1 TO IrRunN
        p = INSTR(rest$, CHR$(10))
        c$ = IrCmp$("eq", r$, "i32", IrI32$(k), "i32")
        IrE "jnz " + c$ + " " + LEFT$(rest$, p - 1)
        rest$ = MID$(rest$, p + 1)
    NEXT
    IrFlush
    code$ = IrFnBody(1)
    IrFnBody(1) = saved$: IrFnCur = savecur
    IrRunDispatch$ = code$
END FUNCTION

SUB IrGosub (l$)
    IrE "gosub " + IrLbl$(l$)
END SUB

'--- IF
SUB IrIf (e$)
    DIM c$, bid AS LONG
    bid = IrNew
    IrCtlId(controllevel) = bid: IrCtlPart(controllevel) = 1
    c$ = IrCond$(e$)
    IrE "jz " + c$ + " ~I" + str2$(bid) + ".1"
END SUB

SUB IrElseIf (e$)
    DIM c$, bid AS LONG, p AS LONG
    bid = IrCtlId(controllevel): p = IrCtlPart(controllevel)
    IrE "jmp ~I" + str2$(bid) + ".E"
    IrE "label ~I" + str2$(bid) + "." + str2$(p)
    p = p + 1: IrCtlPart(controllevel) = p
    c$ = IrCond$(e$)
    IrE "jz " + c$ + " ~I" + str2$(bid) + "." + str2$(p)
END SUB

SUB IrElse
    DIM bid AS LONG
    bid = IrCtlId(controllevel)
    IrE "jmp ~I" + str2$(bid) + ".E"
    IrE "label ~I" + str2$(bid) + "." + str2$(IrCtlPart(controllevel))
    IrCtlPart(controllevel) = 0
END SUB

SUB IrEndIf
    DIM bid AS LONG
    bid = IrCtlId(controllevel)
    IF IrCtlPart(controllevel) THEN IrE "label ~I" + str2$(bid) + "." + str2$(IrCtlPart(controllevel))
    IrE "label ~I" + str2$(bid) + ".E"
END SUB

'--- loops (labels use controlid)
SUB IrWhile (cid AS LONG, e$, untl AS LONG)
    DIM c$
    IrE "label ~W" + str2$(cid) + ".C"
    c$ = IrCond$(e$)
    IF untl THEN IrE "jnz " + c$ + " ~W" + str2$(cid) + ".X" ELSE IrE "jz " + c$ + " ~W" + str2$(cid) + ".X"
END SUB

SUB IrDo (cid AS LONG)
    IrE "label ~W" + str2$(cid) + ".T"
END SUB

'LOOP [WHILE|UNTIL] (kind 0 none, 1 while, 2 until); pre = DO had the test
SUB IrLoop (cid AS LONG, kind AS LONG, e$, pre AS LONG)
    DIM c$
    IF pre THEN
        IrE "jmp ~W" + str2$(cid) + ".C"
    ELSE
        IrE "label ~W" + str2$(cid) + ".C"
        IF kind = 0 THEN
            IrE "jmp ~W" + str2$(cid) + ".T"
        ELSE
            c$ = IrCond$(e$)
            IF kind = 1 THEN IrE "jnz " + c$ + " ~W" + str2$(cid) + ".T" ELSE IrE "jz " + c$ + " ~W" + str2$(cid) + ".T"
        END IF
    END IF
    IrE "label ~W" + str2$(cid) + ".X"
END SUB

'the start or final value e$ of a FOR loop over an _UNSIGNED _INTEGER64, as u64. exact$ gets it as
'f80, which holds every 64-bit integer, negative ones too
FUNCTION IrForBound$ (e$, exact$)
    DIM r$, t AS LONG, from$
    r$ = IrEval$(fixoperationorder$(e$), t)
    IF IrTy$(t) = "u64" THEN
        from$ = "u64"
    ELSE
        from$ = "i64": r$ = IrValueTo$(r$, t, 64&)
    END IF
    exact$ = IrCvt$(r$, from$, "f80")
    IrForBound$ = IrCvt$(r$, from$, "u64")
END FUNCTION

'--- FOR: var$ fixed variable, ctyp loop type (a type value), raw start/final/step; wraps: the
'loop type is no wider than the variable, so adding the step can pass the end of its range
SUB IrFor (cid AS LONG, var$, ctyp AS LONG, st$, fi$, sp$, wraps AS LONG)
    DIM p$, t AS LONG, ct$, vv$, ff$, ss$, r$, x$, z$, c$, n$, sx$, fx$, zero$, steptype$, s$, up AS LONG, i AS LONG
    p$ = IrPlace$(var$, t)
    IF p$ = "" THEN EXIT SUB
    ct$ = IrTy$(ctyp)
    IF ct$ = "u64" THEN steptype$ = "i64" ELSE steptype$ = ct$
    n$ = str2$(cid)
    vv$ = IrTemp$(ct$): ff$ = IrTemp$(ct$): ss$ = IrTemp$(steptype$)
    IrCtlVar(controllevel) = p$ + CHR$(3) + vv$ + CHR$(3) + ff$ + CHR$(3) + ss$ + CHR$(3) + ct$
    IF ct$ = "u64" THEN
        sx$ = IrTemp$("f80"): fx$ = IrTemp$("f80")
        r$ = IrForBound$(st$, x$): IrE "store.u64 " + vv$ + " " + r$: IrE "store.f80 " + sx$ + " " + x$
        r$ = IrForBound$(fi$, x$): IrE "store.u64 " + ff$ + " " + r$: IrE "store.f80 " + fx$ + " " + x$
    ELSE
        r$ = IrEvalTo$(fixoperationorder$(st$), ctyp): IrE "store." + ct$ + " " + vv$ + " " + r$
        r$ = IrEvalTo$(fixoperationorder$(fi$), ctyp): IrE "store." + ct$ + " " + ff$ + " " + r$
    END IF
    r$ = IrEvalTo$(fixoperationorder$(sp$), ctyp AND NOT ISUNSIGNED): IrE "store." + steptype$ + " " + ss$ + " " + r$
    IF ct$ = "u64" THEN
        'whether the loop begins is decided with the exact values: FOR u = 0 TO -1, u = -1 TO 0 STEP -1
        r$ = IrReg$: IrE "load.u64 " + r$ + " " + vv$
        IrStore p$, IrTrunc$(r$, ct$, IrRegOf$(IrPlaceSTy$(p$)))
        r$ = IrReg$: IrE "load.f80 " + r$ + " " + sx$
        x$ = IrReg$: IrE "load.f80 " + x$ + " " + fx$
        z$ = IrReg$: IrE "load.i64 " + z$ + " " + ss$
        zero$ = IrConst$("i64", "0")
        c$ = IrReg$: IrE "lt.i64 " + c$ + " " + z$ + " " + zero$
        IrE "jz " + c$ + " ~F" + n$ + ".U"
        c$ = IrReg$: IrE "lt.f80 " + c$ + " " + r$ + " " + x$
        IrE "jnz " + c$ + " ~F" + n$ + ".X"
        'down to a negative number is down to 0
        zero$ = IrConst$("f80", "0")
        c$ = IrReg$: IrE "lt.f80 " + c$ + " " + x$ + " " + zero$
        IrE "jz " + c$ + " ~F" + n$ + ".E"
        zero$ = IrConst$("u64", "0")
        IrE "store.u64 " + ff$ + " " + zero$
        IrE "jmp ~F" + n$ + ".E"
        IrE "label ~F" + n$ + ".U"
        c$ = IrReg$: IrE "gt.f80 " + c$ + " " + r$ + " " + x$
        IrE "jnz " + c$ + " ~F" + n$ + ".X"
    END IF
    IrE "jmp ~F" + n$ + ".E"
    IrE "label ~F" + n$ + ".T"
    x$ = IrLoad$(p$)
    x$ = IrCvt$(x$, IrT, ct$)
    r$ = IrReg$: IrE "load." + steptype$ + " " + r$ + " " + ss$
    s$ = r$
    r$ = IrCvt$(r$, steptype$, ct$)
    z$ = IrReg$: IrE "add." + ct$ + " " + z$ + " " + r$ + " " + x$
    IF wraps THEN
        up = LEN(sp$) > 0 AND LEN(sp$) < 10 'a small number without a sign
        FOR i = 1 TO LEN(sp$)
            IF INSTR("0123456789", MID$(sp$, i, 1)) = 0 THEN up = 0
        NEXT
        IF up = 0 THEN
            zero$ = IrConst$(steptype$, "0")
            c$ = IrReg$: IrE "lt." + steptype$ + " " + c$ + " " + s$ + " " + zero$
            IrE "jz " + c$ + " ~F" + n$ + ".W"
            c$ = IrReg$: IrE "gt." + ct$ + " " + c$ + " " + z$ + " " + x$
            IrE "jnz " + c$ + " ~F" + n$ + ".X"
            IrE "jmp ~F" + n$ + ".A"
            IrE "label ~F" + n$ + ".W"
        END IF
        c$ = IrReg$: IrE "lt." + ct$ + " " + c$ + " " + z$ + " " + x$
        IrE "jnz " + c$ + " ~F" + n$ + ".X"
        IF up = 0 THEN IrE "label ~F" + n$ + ".A"
    END IF
    IrE "store." + ct$ + " " + vv$ + " " + z$
    IrE "label ~F" + n$ + ".E"
    r$ = IrReg$: IrE "load." + ct$ + " " + r$ + " " + vv$
    IrStore p$, IrTrunc$(r$, ct$, IrRegOf$(IrPlaceSTy$(p$)))
    x$ = IrReg$: IrE "load." + steptype$ + " " + x$ + " " + ss$
    z$ = IrConst$(steptype$, "0")
    c$ = IrReg$: IrE "lt." + steptype$ + " " + c$ + " " + x$ + " " + z$
    IrE "jz " + c$ + " ~F" + n$ + ".P"
    x$ = IrReg$: IrE "load." + ct$ + " " + x$ + " " + ff$
    c$ = IrReg$: IrE "lt." + ct$ + " " + c$ + " " + r$ + " " + x$
    IrE "jnz " + c$ + " ~F" + n$ + ".X"
    IrE "jmp ~F" + n$ + ".B"
    IrE "label ~F" + n$ + ".P"
    x$ = IrReg$: IrE "load." + ct$ + " " + x$ + " " + ff$
    c$ = IrReg$: IrE "gt." + ct$ + " " + c$ + " " + r$ + " " + x$
    IrE "jnz " + c$ + " ~F" + n$ + ".X"
    IrE "label ~F" + n$ + ".B"
END SUB

SUB IrNext (cid AS LONG)
    IrE "label ~F" + str2$(cid) + ".C"
    IrE "jmp ~F" + str2$(cid) + ".T"
    IrE "label ~F" + str2$(cid) + ".X"
END SUB

'--- SELECT CASE. $~SM<id> of a SELECT EVERYCASE notes that a CASE matched, for its CASE ELSE;
'it is cleared here, as the statement can run again in a loop
SUB IrSelect (e$, cid AS LONG, everycase AS LONG)
    DIM r$, t AS LONG, nm$, bid AS LONG
    bid = cid
    IrCtlId(controllevel) = bid: IrCtlPart(controllevel) = 0
    r$ = IrEval$(e$, t)
    nm$ = IrTemp$(IrT)
    IrE "store." + IrT + " " + nm$ + " " + r$
    IrCtlVar(controllevel) = nm$ + CHR$(3) + IrT + CHR$(3) + str2$(t)
    IF everycase THEN
        IrHead "local $~SM" + str2$(bid) + " i32"
        r$ = IrI32$(0): IrE "store.i32 $~SM" + str2$(bid) + " " + r$
    END IF
END SUB

'CASE: raw text after CASE (comma separated items)
SUB IrCase (raw$, everycase AS LONG, iselse AS LONG)
    DIM bid AS LONG, p AS LONG, nm$, st$, c AS LONG, k AS LONG, it$, acc$, one$, x$, y$, t AS LONG, op$, i AS LONG, n AS LONG
    REDIM sv(1 TO 100) AS STRING
    bid = IrCtlId(controllevel): p = IrCtlPart(controllevel)
    nm$ = LEFT$(IrCtlVar(controllevel), INSTR(IrCtlVar(controllevel), CHR$(3)) - 1)
    st$ = MID$(IrCtlVar(controllevel), LEN(nm$) + 2)
    st$ = LEFT$(st$, INSTR(st$, CHR$(3)) - 1)
    IF p > 0 THEN
        IF everycase = 0 THEN IrE "jmp ~S" + str2$(bid) + ".E"
        IrE "label ~S" + str2$(bid) + "." + str2$(p)
    END IF
    p = p + 1: IrCtlPart(controllevel) = p
    IF iselse THEN
        IF everycase THEN
            x$ = IrReg$: IrE "load.i32 " + x$ + " $~SM" + str2$(bid)
            IrE "jnz " + x$ + " ~S" + str2$(bid) + "." + str2$(p)
        END IF
        EXIT SUB
    END IF
    c = IrSplitArgs(raw$)
    IF c > UBOUND(sv) THEN REDIM sv(1 TO c) AS STRING
    FOR k = 1 TO c: sv(k) = IrArgs(k): NEXT
    acc$ = ""
    FOR k = 1 TO c
        it$ = sv(k)
        n = numelements(it$)
        one$ = ""
        IF UCASE$(getelement$(it$, 1)) = "IS" THEN
            op$ = getelement$(it$, 2)
            SELECT CASE op$
                CASE "=": op$ = "eq"
                CASE "<>": op$ = "ne"
                CASE "<": op$ = "lt"
                CASE ">": op$ = "gt"
                CASE "<=": op$ = "le"
                CASE ">=": op$ = "ge"
            END SELECT
            x$ = IrReg$: IrE "load." + st$ + " " + x$ + " " + nm$
            y$ = IrCaseValue$(IrEval$(fixoperationorder$(getelements$(it$, 3, n)), t), st$)
            one$ = IrCmp$(op$, x$, st$, y$, IrT)
        ELSE
            i = 0
            FOR k2 = 1 TO n
                IF UCASE$(getelement$(it$, k2)) = "TO" THEN i = k2: EXIT FOR
            NEXT
            IF i THEN
                x$ = IrReg$: IrE "load." + st$ + " " + x$ + " " + nm$
                y$ = IrCaseValue$(IrEval$(fixoperationorder$(getelements$(it$, 1, i - 1)), t), st$)
                one$ = IrCmp$("ge", x$, st$, y$, IrT)
                x$ = IrReg$: IrE "load." + st$ + " " + x$ + " " + nm$
                y$ = IrCaseValue$(IrEval$(fixoperationorder$(getelements$(it$, i + 1, n)), t), st$)
                y$ = IrCmp$("le", x$, st$, y$, IrT)
                x$ = IrReg$: IrE "and.i32 " + x$ + " " + one$ + " " + y$
                one$ = x$
            ELSE
                x$ = IrReg$: IrE "load." + st$ + " " + x$ + " " + nm$
                y$ = IrCaseValue$(IrEval$(fixoperationorder$(it$), t), st$)
                one$ = IrCmp$("eq", x$, st$, y$, IrT)
            END IF
        END IF
        IF acc$ = "" THEN
            acc$ = one$
        ELSE
            x$ = IrReg$: IrE "or.i32 " + x$ + " " + acc$ + " " + one$: acc$ = x$
        END IF
    NEXT
    IrE "jz " + acc$ + " ~S" + str2$(bid) + "." + str2$(p)
    IF everycase THEN
        x$ = IrI32$(-1): IrE "store.i32 $~SM" + str2$(bid) + " " + x$
    END IF
END SUB

SUB IrEndSelect
    DIM bid AS LONG, p AS LONG
    bid = IrCtlId(controllevel): p = IrCtlPart(controllevel)
    IF p > 0 THEN IrE "label ~S" + str2$(bid) + "." + str2$(p)
    IrE "label ~S" + str2$(bid) + ".E"
END SUB
