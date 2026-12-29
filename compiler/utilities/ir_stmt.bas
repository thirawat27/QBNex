' QIR emitter: statements lowered when they reach finishedline (the statement
' handler has created every symbol by then). IrLine2 records the statement.
' See utilities/ir_emit.bas.

SUB IrLine2 (ca$, n AS LONG, first$)
    IrStmt = ca$: IrStmtN = n: IrStmtFirst = first$
    IrLine
END SUB

FUNCTION IrEl$ (k AS LONG)
    IF k > IrStmtN THEN IrEl$ = "": EXIT FUNCTION
    IrEl$ = getelement$(IrStmt, k)
END FUNCTION

FUNCTION IrEls$ (a AS LONG, b AS LONG)
    IF b < a THEN IrEls$ = "": EXIT FUNCTION
    IrEls$ = getelements$(IrStmt, a, b)
END FUNCTION

'next top-level element index >= k equal to one of the separators ("|;|,|"), or n+1
FUNCTION IrFindSep& (k AS LONG, seps$)
    DIM i AS LONG, b AS LONG, e$
    FOR i = k TO IrStmtN
        e$ = UCASE$(IrEl$(i))
        IF e$ = "(" THEN b = b + 1
        IF e$ = ")" THEN b = b - 1
        IF b = 0 THEN
            IF INSTR(seps$, "|" + e$ + "|") THEN IrFindSep& = i: EXIT FUNCTION
        END IF
    NEXT
    IrFindSep& = IrStmtN + 1
END FUNCTION

FUNCTION IrExprAt$ (a AS LONG, b AS LONG, t AS LONG)
    IrExprAt$ = IrEval$(fixoperationorder$(IrEls$(a, b)), t)
END FUNCTION

FUNCTION IrPlaceAtRaw$ (a AS LONG, b AS LONG, t AS LONG)
    IrPlaceAtRaw$ = IrPlace$(fixoperationorder$(IrEls$(a, b)), t)
END FUNCTION

'file number at elements a..b (optional leading #) -> i32 register
FUNCTION IrChan$ (a0 AS LONG, b AS LONG)
    DIM t AS LONG, r$, a AS LONG
    a = a0
    IF IrEl$(a) = "#" THEN a = a + 1
    r$ = IrExprAt$(a, b, t)
    IrChan$ = IrCvt$(r$, IrT, "i32")
END FUNCTION

SUB IrStmtEnd
    DIM f$, s2$, n AS LONG, i AS LONG, j AS LONG, k AS LONG, t AS LONG, t2 AS LONG, p$, q$, x$, y$, z$, w$, ch$, m$
    DIM mv(1 TO 8) AS STRING
    IrFlushCase

    f$ = IrMemName$(UCASE$(IrStmtFirst)): IrStmtFirst = ""
    IF f$ = "" OR IrFnCur = 0 THEN EXIT SUB
    n = IrStmtN
    s2$ = UCASE$(IrEl$(2))
    SELECT CASE f$
        CASE "MID$"
            j = IrMatch(IrStmt, 2, n)
            k = IrSplitArgs(IrEls$(3, j - 1))
            FOR i = 1 TO k: mv(i) = IrArgs(i): NEXT
            p$ = IrPlace$(fixoperationorder$(mv(1)), t)
            IF p$ = "" THEN EXIT SUB
            x$ = IrLoad$(p$)
            y$ = IrArgAs$(fixoperationorder$(mv(2)), "i32")
            z$ = IrEvalTo$(fixoperationorder$(IrEls$(j + 2, n)), ISSTRING)
            IF k >= 3 THEN
                w$ = IrArgAs$(fixoperationorder$(mv(3)), "i32")
                m$ = IrRt$("MIDSET.n", " " + x$ + " " + y$ + " " + w$ + " " + z$, "str")
            ELSE
                m$ = IrRt$("MIDSET", " " + x$ + " " + y$ + " " + z$, "str")
            END IF
            IrStore p$, m$
        CASE "CALL"
            IF s2$ = "ABSOLUTE" THEN IrCallAbsolute
            IF s2$ = "INTERRUPT" OR s2$ = "INTERRUPTX" THEN IrInterrupt -1
        CASE "ASC"
            'ASC(s$[, position]) = code
            j = IrMatch(IrStmt, 2, n)
            k = IrSplitArgs(IrEls$(3, j - 1))
            FOR i = 1 TO k: mv(i) = IrArgs(i): NEXT
            p$ = IrPlace$(fixoperationorder$(mv(1)), t)
            IF p$ = "" THEN EXIT SUB
            x$ = IrLoad$(p$)
            IF k >= 2 THEN y$ = IrArgAs$(fixoperationorder$(mv(2)), "i32") ELSE y$ = IrI32$(1)
            z$ = IrArgAs$(fixoperationorder$(IrEls$(j + 2, n)), "i32")
            m$ = IrRt$("ASCSET", " " + x$ + " " + y$ + " " + z$, "str")
            IrStore p$, m$
        CASE "LSET", "RSET"
            j = IrFindSep(2, "|=|")
            p$ = IrPlaceAtRaw$(2, j - 1, t)
            IF p$ = "" THEN EXIT SUB
            IF LEFT$(IrPlaceSTy$(p$), 4) = "udt:" THEN
                'record = record: both TYPEs are read and written as fixed-length strings of
                'their size, so the source bytes are aligned and padded with spaces like a string
                q$ = IrPlaceAtRaw$(j + 1, n, t2)
                IF q$ = "" THEN EXIT SUB
                x$ = "P" + CHR$(2) + IrAddr$(p$) + CHR$(2) + "0" + CHR$(2) + "fstr:" + str2$(IrSize&(IrPlaceSTy$(p$)))
                y$ = "P" + CHR$(2) + IrAddr$(q$) + CHR$(2) + "0" + CHR$(2) + "fstr:" + str2$(IrSize&(IrPlaceSTy$(q$)))
                w$ = IrLoad$(x$)
                z$ = IrLoad$(y$)
                m$ = IrRt$(f$, " " + w$ + " " + z$, "str")
                IrStore x$, m$
                EXIT SUB
            END IF
            x$ = IrLoad$(p$)
            z$ = IrEvalTo$(fixoperationorder$(IrEls$(j + 1, n)), ISSTRING)
            m$ = IrRt$(f$, " " + x$ + " " + z$, "str")
            IF IrPlaceSTy$(p$) = "str" THEN IrE "rt LSETVAR " + IrAddr$(p$) + " " + m$ ELSE IrStore p$, m$
        CASE "SWAP"
            j = IrFindSep(2, "|,|")
            p$ = IrPlaceAtRaw$(2, j - 1, t)
            q$ = IrPlaceAtRaw$(j + 1, n, t2)
            IF p$ = "" OR q$ = "" THEN EXIT SUB
            IF LEFT$(IrPlaceSTy$(p$), 4) = "udt:" THEN
                k = IrSize&(IrPlaceSTy$(p$))
                w$ = IrTemp$(IrPlaceSTy$(p$))
                z$ = "V" + CHR$(2) + w$ + CHR$(2) + IrPlaceSTy$(p$)
                IrE "copy " + IrAddr$(z$) + " " + IrAddr$(p$) + " " + str2$(k)
                IrE "copy " + IrAddr$(p$) + " " + IrAddr$(q$) + " " + str2$(k)
                IrE "copy " + IrAddr$(q$) + " " + IrAddr$(z$) + " " + str2$(k)
                EXIT SUB
            END IF
            x$ = IrLoad$(p$): y$ = IrLoad$(q$)
            IrStore p$, y$: IrStore q$, x$
        CASE "ERASE"
            i = 2
            DO WHILE i <= n
                j = IrFindSep(i, "|,|")
                p$ = IrTryPlace$(fixoperationorder$(IrEls$(i, j - 1) + sp + "(" + sp + ")"), t)
                IF LEFT$(p$, 1) = "A" THEN IrErase IrPart$(p$, 2) ELSE IrNotSup "ERASE argument"
                i = j + 1
            LOOP
        CASE "CLOSE", "RESET"
            IF n = 1 THEN
                IrE "rt CLOSEALL"
            ELSE
                i = 2
                DO WHILE i <= n
                    j = IrFindSep(i, "|,|")
                    IrE "rt CLOSE " + IrChan$(i, j - 1)
                    i = j + 1
                LOOP
            END IF
        CASE "OPEN"
            IrOpen
        CASE "PRINT"
            IF IrEl$(2) = "#" THEN IrFilePrint
        CASE "WRITE"
            IrWrite
        CASE "INPUT"
            IrInput 0
        CASE "LINE"
            IF s2$ = "INPUT" THEN IrInput 1 'graphics LINE: generic call (IrSubCall)
        CASE "GET", "PUT"
            IrGetPut f$
        CASE "SEEK"
            j = IrFindSep(2, "|,|")
            ch$ = IrChan$(2, j - 1)
            x$ = IrExprAt$(j + 1, n, t)
            IrE "rt SEEKSET " + ch$ + " " + IrCvt$(x$, IrT, "i64")
        CASE "NAME"
            j = IrFindSep(2, "|AS|")
            x$ = IrEvalTo$(fixoperationorder$(IrEls$(2, j - 1)), ISSTRING)
            y$ = IrEvalTo$(fixoperationorder$(IrEls$(j + 1, n)), ISSTRING)
            IrE "rt NAME " + x$ + " " + y$
        CASE "DEF"
            IF s2$ = "SEG" THEN
                IF n > 2 THEN IrE "rt DEFSEG " + IrCvt$(IrExprAt$(4, n, t), IrT, "i32") ELSE IrE "rt DEFSEG.d"
            END IF
        CASE "_MEMFILL", "_MEMPUT", "_MEMGET", "_MEMCOPY", "_MEMFREE"
            IrMemStmt f$
        CASE "FIELD"
            j = IrFindSep(2, "|,|")
            ch$ = IrChan$(2, j - 1)
            IrE "rt FIELDNEW " + ch$
            i = j + 1
            DO WHILE i <= n
                j = IrFindSep(i, "|,|")
                k = IrFindSep(i, "|AS|")
                x$ = IrCvt$(IrExprAt$(i, k - 1, t), IrT, "i32")
                p$ = IrPlaceAtRaw$(k + 1, j - 1, t)
                IF p$ = "" THEN EXIT SUB
                IF IrPlaceSTy$(p$) <> "str" THEN IrNotSup "FIELD of a non-STRING variable": EXIT SUB
                IrE "rt FIELD " + ch$ + " " + x$ + " " + IrAddr$(p$)
                i = j + 1
            LOOP
        CASE "RUN"
            IrRun
        CASE "INTERRUPT", "INTERRUPTX"
            IrInterrupt 0
        CASE "ON"
            'ON KEY / ON STRIG / ON PLAY: lowered by their handlers (IrOnKey, IrOnStrig, IrOnPlay);
            'ON expr GOTO/GOSUB: the selector may start with "(" (element 2)
            IF s2$ <> "ERROR" AND s2$ <> "KEY" AND s2$ <> "STRIG" AND s2$ <> "PLAY" AND s2$ <> "TIMER" THEN
                IF IrFindSep(2, "|GOTO|GOSUB|") > n THEN IrNotSup "ON " + s2$
            END IF
    END SELECT
END SUB

'CALL INTERRUPT[X](intno, inregs, outregs) or INTERRUPT[X] intno, inregs, outregs: the
'registers are RegType (ax, bx, cx, dx, bp, si, di, flags) or RegTypeX (+ ds, es), all
'INTEGER; outregs gets inregs as the interrupt leaves them (INT 33h answers the mouse)
SUB IrInterrupt (callForm AS LONG)
    DIM n AS LONG, j AS LONG, k AS LONG, i AS LONG, t AS LONG, nm$, a$, intNo$, p$
    DIM av(1 TO 3) AS STRING, pa(1 TO 2) AS STRING
    n = IrStmtN
    IF callForm THEN
        nm$ = UCASE$(IrEl$(2))
        IF IrEl$(3) <> "(" THEN IrNotSup "CALL " + nm$: EXIT SUB
        j = IrMatch(IrStmt, 3, n)
        a$ = IrEls$(4, j - 1)
    ELSE
        nm$ = UCASE$(IrEl$(1))
        a$ = IrEls$(2, n)
    END IF
    k = IrSplitArgs(a$)
    IF k <> 3 THEN IrNotSup "CALL " + nm$ + " without 3 arguments": EXIT SUB
    FOR i = 1 TO 3: av(i) = IrArgs(i): NEXT
    intNo$ = IrArgAs$(fixoperationorder$(av(1)), "i32")
    FOR i = 1 TO 2
        p$ = IrPlace$(fixoperationorder$(av(i + 1)), t)
        IF p$ = "" THEN EXIT SUB
        pa(i) = IrAddr$(p$)
    NEXT
    IrE "rt INTERRUPT " + intNo$ + " " + pa(1) + " " + pa(2) + " " + IrI32$(-(nm$ = "INTERRUPTX"))
END SUB

'RUN | RUN label/line | RUN file$ (as the statement handler: a single non-string element is a label)
SUB IrRun
    DIM n AS LONG, e$, t AS LONG, p$, k AS LONG, isstr AS LONG
    n = IrStmtN
    IF n = 1 THEN IrE "rt RUN " + IrI32$(0): EXIT SUB
    e$ = IrEl$(2)
    IF n = 2 THEN
        isstr = (LEFT$(e$, 1) = CHR$(34)) OR (RIGHT$(e$, 1) = "$")
        IF isstr = 0 THEN
            p$ = IrTryPlace$(e$, t)
            IF LEN(p$) THEN isstr = (IrPlaceSTy$(p$) = "str")
        END IF
        IF isstr = 0 THEN
            k = IrRunTarget&(IrLbl$(UCASE$(e$)))
            IrE "rt RUN " + IrI32$(k)
            EXIT SUB
        END IF
    END IF
    IrE "rt RUNFILE " + IrEvalTo$(fixoperationorder$(IrEls$(2, n)), ISSTRING)
END SUB

'OPEN f$ FOR mode [ACCESS ...] [LOCK ...] AS [#]n [LEN = r]   |   OPEN mode$, [#]n, f$[, r]
SUB IrOpen
    DIM n AS LONG, i AS LONG, j AS LONG, k AS LONG, a AS LONG, f$, mode AS LONG, ch$, ln$, md$, e$
    DIM gv(1 TO 8) AS STRING, acc AS LONG, shr AS LONG, rw AS LONG
    n = IrStmtN
    j = IrFindSep(2, "|FOR|AS|")
    IF j > n THEN
        k = IrSplitArgs(IrEls$(2, n))
        FOR i = 1 TO k: gv(i) = IrArgs(i): NEXT
        md$ = IrEvalTo$(fixoperationorder$(gv(1)), ISSTRING)
        e$ = gv(2): IF LEFT$(e$, 1) = "#" THEN e$ = MID$(e$, 3)
        ch$ = IrArgAs$(fixoperationorder$(e$), "i32")
        f$ = IrEvalTo$(fixoperationorder$(gv(3)), ISSTRING)
        IF k >= 4 THEN
            'OPEN mode$, #n, file$, reclen
            IrE "rt OPENOLDL " + f$ + " " + ch$ + " " + md$ + " " + IrArgAs$(fixoperationorder$(gv(4)), "i32")
        ELSE
            IrE "rt OPENOLD " + f$ + " " + ch$ + " " + md$
        END IF
        EXIT SUB
    END IF
    j = IrFindSep(2, "|FOR|ACCESS|SHARED|LOCK|AS|")
    f$ = IrEvalTo$(fixoperationorder$(IrEls$(2, j - 1)), ISSTRING)
    mode = 5 'RANDOM
    a = IrFindSep(j, "|AS|")
    'ACCESS {READ|WRITE|READ WRITE} -> 2/3/1; SHARED -> 1, LOCK {READ WRITE|READ|WRITE} -> 2/3/4
    acc = 0: shr = 0
    FOR i = j TO a - 1
        SELECT CASE UCASE$(IrEl$(i))
            CASE "FOR"
                SELECT CASE UCASE$(IrEl$(i + 1))
                    CASE "INPUT": mode = 1
                    CASE "OUTPUT": mode = 2
                    CASE "APPEND": mode = 3
                    CASE "BINARY": mode = 4
                    CASE "RANDOM": mode = 5
                END SELECT
            CASE "ACCESS", "LOCK"
                rw = 0
                IF UCASE$(IrEl$(i + 1)) = "READ" THEN
                    rw = 1
                    IF UCASE$(IrEl$(i + 2)) = "WRITE" THEN rw = 3
                END IF
                IF UCASE$(IrEl$(i + 1)) = "WRITE" THEN rw = 2
                'rw: 1 READ, 2 WRITE, 3 READ WRITE
                IF UCASE$(IrEl$(i)) = "ACCESS" THEN
                    IF rw = 3 THEN acc = 1
                    IF rw = 1 THEN acc = 2
                    IF rw = 2 THEN acc = 3
                ELSE
                    IF rw = 3 THEN shr = 2
                    IF rw = 1 THEN shr = 3
                    IF rw = 2 THEN shr = 4
                END IF
            CASE "SHARED"
                shr = 1
        END SELECT
    NEXT
    k = IrFindSep(a + 1, "|LEN|")
    ch$ = IrChan$(a + 1, k - 1)
    IF k <= n THEN ln$ = IrArgAs$(fixoperationorder$(IrEls$(k + 2, n)), "i32") ELSE ln$ = IrI32$(0)
    IF k <= n THEN
        'LEN = is written: the runtime reports LEN = 0 as an error (in OPEN/OPENX 0 means "no LEN")
        IrE "rt OPENL " + f$ + " " + IrI32$(mode) + " " + ch$ + " " + ln$ + " " + IrI32$(acc) + " " + IrI32$(shr)
    ELSEIF acc = 0 AND shr = 0 THEN
        IrE "rt OPEN " + f$ + " " + IrI32$(mode) + " " + ch$ + " " + ln$
    ELSE
        IrE "rt OPENX " + f$ + " " + IrI32$(mode) + " " + ch$ + " " + ln$ + " " + IrI32$(acc) + " " + IrI32$(shr)
    END IF
END SUB

'PRINT #n, items
SUB IrFilePrint
    DIM j AS LONG
    j = IrFindSep(3, "|,|")
    IrPrintItems IrChan$(3, j - 1), j + 1
END SUB

'the items of PRINT #n / LPRINT from element i0 on, to channel ch$
SUB IrPrintItems (ch$, i0 AS LONG)
    DIM n AS LONG, i AS LONG, j AS LONG, e$, last$, sep$, usng AS LONG
    n = IrStmtN
    i = i0
    last$ = ""
    DO WHILE i <= n
        'USING can come after other items: PRINT #1, "total "; USING "##.#"; x
        IF usng = 0 AND UCASE$(IrEl$(i)) = "USING" THEN
            j = IrFindSep(i + 1, "|;|")
            IrE "rt USINGBEGIN " + ch$ + " " + IrEvalTo$(fixoperationorder$(IrEls$(i + 1, j - 1)), ISSTRING)
            i = j + 1: usng = -1
        END IF
        IF usng THEN j = IrFindSep(i, "|;|,|") ELSE j = IrFindSep(i, "|;|,|USING|")
        IF j > i THEN
            e$ = fixoperationorder$(IrEls$(i, j - 1))
            IF usng THEN IrUsingItem e$ ELSE IrPrintValue ch$, e$
        END IF
        sep$ = IrEl$(j)
        IF sep$ = "," AND usng = 0 THEN IrE "rt PRINTZONE " + ch$
        last$ = sep$
        IF UCASE$(sep$) = "USING" THEN i = j ELSE i = j + 1
    LOOP
    IF usng THEN IrE "rt USINGEND"
    IF last$ = "" THEN IrE "rt PRINTNL " + ch$
END SUB

'one PRINT item to channel ch$ (numbers as STR$ + " ")
SUB IrPrintValue (ch$, e$)
    DIM r$, t AS LONG, sx$, u$
    u$ = UCASE$(getelement$(e$, 1))
    IF (u$ = "TAB" OR u$ = "SPC") AND getelement$(e$, 2) = "(" THEN
        r$ = IrEval$(getelements$(e$, 3, numelements(e$) - 1), t)
        r$ = IrCvt$(r$, IrT, "i64")
        IrE "rt PRINT" + u$ + " " + ch$ + " " + r$
        EXIT SUB
    END IF
    r$ = IrEval$(e$, t)
    IF t AND ISSTRING THEN
        IrE "rt PRINTS " + ch$ + " " + r$
    ELSE
        sx$ = IrNumSfx$(t)
        r$ = IrCvt$(r$, IrT, sx$)
        IrE "rt PRINTN." + sx$ + " " + ch$ + " " + r$
    END IF
END SUB

'WRITE [#n,] items
SUB IrWrite
    DIM n AS LONG, i AS LONG, j AS LONG, ch$, t AS LONG, r$, first AS LONG, sx$
    n = IrStmtN
    i = 2
    IF IrEl$(2) = "#" THEN
        j = IrFindSep(3, "|,|")
        ch$ = IrChan$(3, j - 1)
        i = j + 1
    ELSE
        ch$ = IrI32$(0)
    END IF
    first = -1
    DO WHILE i <= n
        j = IrFindSep(i, "|,|")
        IF first = 0 THEN IrE "rt WRITESEP " + ch$
        first = 0
        r$ = IrExprAt$(i, j - 1, t)
        IF t AND ISSTRING THEN
            IrE "rt WRITES " + ch$ + " " + r$
        ELSE
            sx$ = IrNumSfx$(t)
            r$ = IrCvt$(r$, IrT, sx$)
            IrE "rt WRITEN." + sx$ + " " + ch$ + " " + r$
        END IF
        i = j + 1
    LOOP
    IrE "rt PRINTNL " + ch$
END SUB

'ERASE of one array. A static array (dimensioned by "dims", IrDimStmt) is
'only cleared, as in QBasic; any other array is freed.
'qb-exec decides at run time, so this also holds for an array passed as a().
SUB IrErase (nm$)
    IrE "erase " + nm$
END SUB

'INPUT [#n,] [prompt;|,] vars   /   LINE INPUT [#n,] [prompt;] var
SUB IrInput (lineinput AS LONG)
    DIM n AS LONG, i AS LONG, j AS LONG, ch$, t AS LONG, p$, r$, st$, e$, pr$, ty$, saved$, k AS LONG
    n = IrStmtN
    i = 2 + lineinput
    IF IrEl$(i) = "#" THEN
        j = IrFindSep(i + 1, "|,|")
        ch$ = IrChan$(i + 1, j - 1)
        i = j + 1
    ELSE
        ch$ = IrI32$(0)
        IF IrEl$(i) = ";" THEN i = i + 1
        e$ = IrEl$(i)
        pr$ = "? ": IF lineinput THEN pr$ = ""
        IF LEFT$(e$, 1) = CHR$(34) AND (IrEl$(i + 1) = ";" OR IrEl$(i + 1) = ",") THEN
            pr$ = IrStrLit$(e$)
            IF IrEl$(i + 1) = ";" AND lineinput = 0 THEN pr$ = pr$ + "? "
            i = i + 2
        END IF
        'INPUT: the storage types of the variables (code of their places discarded,
        'each place is evaluated again before its value is stored), so that qb-exec
        'checks the whole answer and asks again ("Redo from start")
        ty$ = ""
        IF lineinput = 0 THEN
            IrFlush
            saved$ = IrFnBody(IrFnCur): IrFnBody(IrFnCur) = ""
            k = i
            DO WHILE k <= n
                j = IrFindSep(k, "|,|")
                p$ = IrTryPlace$(fixoperationorder$(IrEls$(k, j - 1)), t)
                IF p$ = "" THEN ty$ = "": EXIT DO
                ty$ = ty$ + " " + IrRegOf$(IrPlaceSTy$(p$))
                k = j + 1
            LOOP
            IrFlush
            IrFnBody(IrFnCur) = saved$
        END IF
        IF LEN(ty$) THEN
            IrE "rt INPUTPROMPT.t " + IrConstStr$(pr$) + " " + ch$ + " " + IrConstStr$(MID$(ty$, 2))
        ELSE
            IrE "rt INPUTPROMPT " + IrConstStr$(pr$) + " " + ch$
        END IF
    END IF
    DO WHILE i <= n
        j = IrFindSep(i, "|,|")
        p$ = IrPlaceAtRaw$(i, j - 1, t)
        IF p$ = "" THEN EXIT SUB
        st$ = IrRegOf$(IrPlaceSTy$(p$))
        IF lineinput THEN
            r$ = IrRt$("LINEINPUT", " " + ch$, "str")
        ELSEIF st$ = "str" THEN
            r$ = IrRt$("INPUTITEM.s", " " + ch$, "str")
        ELSE
            IF st$ = "i64" OR st$ = "u64" THEN
                'a DOUBLE holds 53 bits: 64-bit integers are read as integers
                r$ = IrRt$("INPUTITEM.i", " " + ch$, "i64")
                r$ = IrCvt$(r$, "i64", st$)
            ELSEIF st$ = "f80" THEN
                r$ = IrRt$("INPUTITEM.x", " " + ch$, "f80")
            ELSE
                r$ = IrRt$("INPUTITEM.n", " " + ch$, "f64")
                r$ = IrCvt$(r$, "f64", st$)
            END IF
            'a _BIT variable holds what its bits can (as an assignment makes it)
            IF t AND ISOFFSETINBITS THEN r$ = IrBitWrap$(r$, t)
        END IF
        IrStore p$, r$
        i = j + 1
    LOOP
END SUB

'GET/PUT #n, [pos], var
SUB IrGetPut (f$)
    DIM n AS LONG, j AS LONG, k AS LONG, ch$, t AS LONG, p$, pos$, st$, r$, sz AS LONG
    n = IrStmtN
    IF IrEl$(2) = "(" OR UCASE$(IrEl$(2)) = "STEP" THEN EXIT SUB 'graphics: generic call (IrSubCall)
    j = IrFindSep(2, "|,|")
    ch$ = IrChan$(2, j - 1)
    k = IrFindSep(j + 1, "|,|")
    IF k > j + 1 THEN
        r$ = IrExprAt$(j + 1, k - 1, t)
        pos$ = IrCvt$(r$, IrT, "i64")
    ELSE
        pos$ = IrConst$("i64", "-1")
    END IF
    IF k > n THEN IrE "rt " + f$ + "FIELD " + ch$ + " " + pos$: EXIT SUB
    p$ = IrPlaceAtRaw$(k + 1, n, t)
    IF p$ = "" THEN EXIT SUB
    IF LEFT$(p$, 1) = "A" THEN
        'variable-length strings each have their own length: every element in turn, as
        'PUT/GET of that string would; any other array as one block of bytes
        IF (t AND ISSTRING) <> 0 AND (t AND ISFIXEDLENGTH) = 0 THEN
            IrE "rt " + f$ + "STRARR " + ch$ + " " + pos$ + " " + IrAddr$(p$)
        ELSE
            IrE "rt " + f$ + "ARR " + ch$ + " " + pos$ + " " + IrAddr$(p$)
        END IF
        EXIT SUB
    END IF
    st$ = IrPlaceSTy$(p$)
    IF st$ = "str" THEN
        IF f$ = "PUT" THEN
            IrE "rt PUTSTR " + ch$ + " " + pos$ + " " + IrLoad$(p$)
        ELSE
            r$ = IrLoad$(p$)
            r$ = IrRt$("LEN", " " + r$, "i32")
            r$ = IrRt$("GETSTR", " " + ch$ + " " + pos$ + " " + r$, "str")
            IrStore p$, r$
        END IF
        EXIT SUB
    END IF
    sz = IrSize&(st$)
    'operands first: the order of the emitted registers must not depend on the evaluation order of +
    q$ = IrAddr$(p$): r$ = IrI32$(sz)
    IrE "rt " + f$ + "REC " + ch$ + " " + pos$ + " " + q$ + " " + r$
END SUB

'ON KEY(n) GOSUB label (raw key expression, label as written)
SUB IrOnKey (k$, lbl$)
    IrE "onkey " + IrArgAs$(fixoperationorder$(k$), "i32") + " " + IrLbl$(UCASE$(lbl$))
END SUB

'ON PLAY(n) GOSUB label (raw count expression, label as written)
SUB IrOnPlay (n$, lbl$)
    IrE "onplay " + IrArgAs$(fixoperationorder$(n$), "i32") + " " + IrLbl$(UCASE$(lbl$))
END SUB

'PLAY ON|OFF|STOP
SUB IrPlayEvent (opt$)
    DIM o AS LONG
    SELECT CASE opt$
        CASE "ON": o = 1
        CASE "OFF": o = 2
        CASE ELSE: o = 3
    END SELECT
    IrE "rt PLAYEVENT " + IrI32$(o)
END SUB

'ON STRIG(n[, controller]) GOSUB label (raw expressions, label as written)
SUB IrOnStrig (i$, c$, passed$, lbl$)
    IrE IrOnStrigHead$(i$, c$, passed$) + " " + IrLbl$(UCASE$(lbl$))
END SUB

'onstrig instruction without its label; a statement that names no controller passes the
'value the runner knows as "none"
FUNCTION IrOnStrigHead$ (i$, c$, passed$)
    DIM n$, ctl$
    n$ = IrArgAs$(fixoperationorder$(i$), "i32")
    IF passed$ = "1" THEN ctl$ = IrArgAs$(fixoperationorder$(c$), "i32") ELSE ctl$ = IrConst$("i32", "-2147483648")
    IrOnStrigHead$ = "onstrig " + n$ + " " + ctl$
END FUNCTION

'ON TIMER([slot,] secs) GOSUB label (raw slot/secs expressions, label as written)
SUB IrOnTimer (slot$, secs$, lbl$)
    DIM a$, b$
    IF LEN(slot$) THEN a$ = IrArgAs$(fixoperationorder$(slot$), "i32") ELSE a$ = IrI32$(0)
    b$ = IrArgAs$(fixoperationorder$(secs$), "f64")
    IrE "ontimer " + a$ + " " + b$ + " " + IrLbl$(lbl$)
END SUB

'onkey / ontimer instruction without its label (the operands are evaluated here)
FUNCTION IrOnKeyHead$ (k$)
    IrOnKeyHead$ = "onkey " + IrArgAs$(fixoperationorder$(k$), "i32")
END FUNCTION

FUNCTION IrOnTimerHead$ (slot$, secs$)
    DIM a$, b$
    IF LEN(slot$) THEN a$ = IrArgAs$(fixoperationorder$(slot$), "i32") ELSE a$ = IrI32$(0)
    b$ = IrArgAs$(fixoperationorder$(secs$), "f64")
    IrOnTimerHead$ = "ontimer " + a$ + " " + b$
END FUNCTION

'ON KEY(n) / ON STRIG(n) / ON TIMER(...) with a SUB name: a stub in main calls the SUB (with
'its optional argument) and returns like a GOSUB handler; head$ is IrOnKeyHead$ /
'IrOnStrigHead$ / IrOnTimerHead$
SUB IrOnEventSub (head$, idn AS LONG, arg$)
    DIM u$, x$, here AS LONG, g$
    'the argument is worked out when the ON statement runs, as QB64 does, and kept in a
    'hidden module variable that the handler passes: the handler runs at module level,
    'where the variables of a SUB or FUNCTION holding the ON statement are out of reach
    IF LEN(arg$) THEN g$ = IrOnEventArg$(idn, arg$)
    'events run as module-level GOSUBs: the stub that calls the SUB goes into main, also
    'when the ON statement is inside a SUB or FUNCTION
    here = IrFnCur
    IrFnCur = 1
    u$ = str2$(IrNew)
    IrE "jmp ~EVS" + u$
    IrE "label ~EV" + u$
    IF LEN(g$) THEN
        IrE "call " + LTRIM$(RTRIM$(removecast$(RTRIM$(ids(idn).callname)))) + " " + IrAddr$(g$)
    ELSEIF LEN(arg$) THEN
        'a SUB that does not take exactly one argument: the call reports it
        IrArgs(1) = fixoperationorder$(arg$)
        x$ = IrUserCall$(idn, 1)
    ELSE
        x$ = IrUserCall$(idn, 0)
    END IF
    IrE "gret"
    IrE "label ~EVS" + u$
    IrFnCur = here
    IrE head$ + " ~EV" + u$
END SUB

'ON ... sub argument: evaluates arg$ here into a new hidden module variable of the type
'of the only parameter of SUB idn and returns its place; "" when the SUB does not take
'exactly one plain (not array, not user type, not DECLARE LIBRARY) parameter
FUNCTION IrOnEventArg$ (idn AS LONG, arg$)
    DIM pt AS LONG, ps AS LONG, st$, g$, p$, r$
    IF ids(idn).args <> 1 OR ids(idn).ccall <> 0 THEN EXIT FUNCTION
    pt = CVL(MID$(ids(idn).arg, 1, 4))
    ps = CVL(MID$(ids(idn).argsize, 1, 4))
    IF pt AND ISARRAY THEN EXIT FUNCTION
    st$ = IrSTy$(pt, ps)
    IF LEFT$(st$, 4) = "udt:" THEN EXIT FUNCTION
    g$ = "$~EVA" + str2$(IrNew)
    IrModDecls = IrModDecls + g$ + "|"
    IrMod = IrMod + "global " + g$ + " " + st$ + CHR$(10)
    p$ = "V" + CHR$(2) + g$ + CHR$(2) + st$
    r$ = IrEvalTo$(fixoperationorder$(arg$), pt)
    IF pt AND ISOFFSETINBITS THEN r$ = IrBitWrap$(r$, pt)
    IrStore p$, r$
    IrOnEventArg$ = p$
END FUNCTION

'CALL ABSOLUTE([args,] offset): numeric arguments are copied into DBLOCK slots (variables
'are copied back after the call), then the x86 code at DEF SEG:offset runs (rt/cpu.rs)
SUB IrCallAbsolute
    DIM n AS LONG, j AS LONG, k AS LONG, i AS LONG, t AS LONG, p$, ty$, x$, o$
    DIM av(1 TO 64) AS STRING, ap(1 TO 64) AS STRING, ao(1 TO 64) AS STRING, at(1 TO 64) AS STRING
    n = IrStmtN
    IF IrEl$(3) <> "(" THEN IrNotSup "CALL ABSOLUTE": EXIT SUB
    j = IrMatch(IrStmt, 3, n)
    k = IrSplitArgs(IrEls$(4, j - 1))
    FOR i = 1 TO k: av(i) = IrArgs(i): NEXT
    FOR i = 1 TO k - 1
        p$ = IrTryPlace$(fixoperationorder$(av(i)), t)
        IF LEN(p$) AND LEFT$(p$, 1) <> "A" THEN
            ty$ = IrPlaceSTy$(p$)
        ELSE
            p$ = ""
            x$ = IrEval$(fixoperationorder$(av(i)), t)
            ty$ = IrT
        END IF
        SELECT CASE ty$
            CASE "i16", "i32", "i64", "f32", "f64"
            CASE "f80": ty$ = "f64"
            CASE "i8", "u8", "u16": ty$ = "i16"
            CASE "u32": ty$ = "i32"
            CASE "u64": ty$ = "i64"
            CASE ELSE: IrNotSup "CALL ABSOLUTE argument": EXIT SUB
        END SELECT
        IF LEN(p$) THEN x$ = IrLoad$(p$): x$ = IrCvt$(x$, IrT, ty$) ELSE x$ = IrCvt$(x$, IrT, ty$)
        o$ = IrReg$: IrE "rt " + o$ + " ABSARG." + ty$ + " " + x$
        ap(i) = p$: ao(i) = o$: at(i) = ty$
    NEXT
    IrE "rt ABSCALL " + IrArgAs$(fixoperationorder$(av(k)), "i32")
    FOR i = 1 TO k - 1
        IF LEN(ap(i)) THEN
            x$ = IrReg$: IrE "rt " + x$ + " ABSGET." + at(i) + " " + ao(i)
            IrStore ap(i), IrCvt$(x$, at(i), IrRegOf$(IrPlaceSTy$(ap(i))))
        END IF
    NEXT
END SUB

'a CASE waits until its values were seen by the main pass (implicit variables); it is emitted
'before the next statement or at the end of its own
SUB IrFlushCase
    DIM k AS LONG
    IF IrPendCaseOn = 0 THEN EXIT SUB
    IrPendCaseOn = 0: k = controllevel: controllevel = IrPendLevel
    IrCase IrPendCase$, IrPendEvery, IrPendElse
    controllevel = k
END SUB