' QIR emitter (`qb --ir file.bas`). Spec: docs/dev/qir.md
'
' Runs inside the real compiler pipeline: the main pass still does all of its
' usual work (symbol table, types, UDTs, $INCLUDE, $IF, CONST, DEFxxx) and
' statement handlers call the Ir* routines below to emit QIR. Expressions are
' lowered by IrEval$, which walks the same element strings evaluate$ gets (after
' fixoperationorder) and applies the same operator rules (operatorusage), so
' values carry the same numeric type QB64 gives them. At the end the QIR is
' packaged with the prebuilt runner
' crates/engine/exec/bin/<os>/qb-exec.

'================================================================ output

SUB IrInit
    'start of every main pass: a recompile (labels, $DYNAMIC...) emits the program again from scratch
    REDIM IrFnName(1 TO 16) AS STRING, IrFnRet(1 TO 16) AS STRING
    REDIM IrFnHead(1 TO 16) AS STRING, IrFnBody(1 TO 16) AS STRING
    REDIM IrFnDecls(1 TO 16) AS STRING, IrFnRetVar(1 TO 16) AS STRING
    REDIM IrFnRegs(1 TO 16) AS LONG
    REDIM IrFnPro(1 TO 16) AS STRING
    REDIM IrCtlId(0 TO 1000) AS LONG, IrCtlPart(0 TO 1000) AS LONG, IrCtlVar(0 TO 1000) AS STRING
    IrFnN = 1: IrFnName(1) = "main": IrFnCur = 1
    IrMod = "": IrModDecls = "|": IrUdtDone = "|": IrFailMsg = ""
    IrExtMeta = "": IrLibSpec = "": IrLibOf = "": IrPendLL = 0
    IrPendCase$ = "": IrPendEvery = 0: IrPendElse = 0: IrPendCaseOn = 0: IrPendLevel = 0
    IrStmt = "": IrStmtN = 0: IrStmtFirst = "": IrFix = "": IrFix2 = "": IrFix3 = ""
    IrRunN = 0: IrRunTo = ""
    IrPendBody = "": IrPendFn = 0
    IrChainVars = ""
    IrSrcFiles = CHR$(1): IrSrcFileN = 0: IrSrcLastName = "": IrSrcLastIndex = 0
END SUB

'COMMON variable e$ (main module, after its DIM): it takes the value the program that
'CHAINed here passed at the same position, and CHAIN passes it on (rt/dosx.rs).
'Its place is kept as resolved here: module-level variables are QIR globals, so CHAIN
'inside a SUB or FUNCTION reaches them by the same names, SHARED or not
SUB IrCommonVar (e$, isShared AS LONG)
    DIM p$, t AS LONG, l$
    l$ = tlayout$
    p$ = IrPlace$(fixoperationorder$(e$), t)
    tlayout$ = l$
    IF p$ = "" THEN EXIT SUB
    IrChainVars = IrChainVars + IrSwapSep$(p$) + CHR$(1) + LTRIM$(STR$(isShared)) + CHR$(2)
    IrChainVal "CHAINGET", p$
END SUB

'a place with its CHR$(2) separators as CHR$(4) and back (IrChainVars uses CHR$(2) between entries)
FUNCTION IrSwapSep$ (a$)
    DIM r$, i AS LONG
    r$ = a$
    FOR i = 1 TO LEN(r$)
        IF ASC(r$, i) = 2 THEN
            MID$(r$, i, 1) = CHR$(4)
        ELSEIF ASC(r$, i) = 4 THEN
            MID$(r$, i, 1) = CHR$(2)
        END IF
    NEXT
    IrSwapSep$ = r$
END FUNCTION

'COMMON array with id aid (main module, after its DIM if any): it takes the array the program
'that CHAINed here passed at the same position, with its bounds, and CHAIN passes it on
SUB IrCommonArr (aid AS LONG, isShared AS LONG)
    DIM nm$, st$, sz AS LONG
    IF aid < 1 OR aid > idn THEN IrNotSup "COMMON array not found": EXIT SUB
    IF ids(aid).arraytype = 0 THEN IrNotSup "COMMON array not found": EXIT SUB
    nm$ = IrVar$(aid)
    st$ = IrSTy$(ids(aid).arraytype, ids(aid).tsize)
    sz = -1 'variable-length STRING elements go one by one
    IF st$ <> "str" THEN sz = IrSize&(st$)
    IrChainVars = IrChainVars + CHR$(3) + nm$ + CHR$(3) + LTRIM$(STR$(sz)) + CHR$(3) + RTRIM$(ids(aid).n) + CHR$(1) + LTRIM$(STR$(isShared)) + CHR$(2)
    IrChainArr "CHAINGETA", nm$, sz
END SUB

'CHAINGETA/CHAINPUTA of the array nm$: elements of sz bytes, or STRINGs when sz < 0
SUB IrChainArr (op$, nm$, sz AS LONG)
    DIM d$
    d$ = IrReg$: IrE "aref " + d$ + " " + nm$
    IF sz < 0 THEN
        IrE "rt " + op$ + "S " + d$
    ELSE
        IrE "rt " + op$ + " " + d$ + " " + IrI32$(sz)
    END IF
END SUB

'CHAINGET/CHAINPUT of the variable at place p$: a STRING by value, anything else as its bytes
SUB IrChainVal (op$, p$)
    DIM st$
    st$ = IrPlaceSTy$(p$)
    IF st$ = "str" THEN
        IrE "rt " + op$ + "S " + IrAddr$(p$)
    ELSE
        IrE "rt " + op$ + " " + IrAddr$(p$) + " " + IrI32$(IrSize&(st$))
    END IF
END SUB

'CHAIN: every COMMON variable and array, in order, for the next program. The places were
'resolved in the main module (IrCommonVar / IrCommonArr), so this also works inside a SUB
'or FUNCTION where a COMMON variable is not SHARED
SUB IrChainPut
    DIM i AS LONG, j AS LONG, k AS LONG, e$, m AS LONG
    i = 1
    DO
        j = INSTR(i, IrChainVars, CHR$(2))
        IF j = 0 THEN EXIT DO
        k = INSTR(i, IrChainVars, CHR$(1))
        e$ = MID$(IrChainVars, i, k - i)
        i = j + 1
        m = 0
        IF LEFT$(e$, 1) = CHR$(3) THEN m = INSTR(2, e$, CHR$(3)) 'array: CHR$(3) name CHR$(3) element size CHR$(3) source name
        IF m THEN
            IrChainArr "CHAINPUTA", MID$(e$, 2, m - 2), VAL(MID$(e$, m + 1))
        ELSE
            IrChainVal "CHAINPUT", IrSwapSep$(e$)
        END IF
    LOOP
END SUB

SUB IrNotSup (w$)
    IF IrFailMsg = "" THEN IrFailMsg = "line" + STR$(linenumber) + ": " + w$
END SUB

SUB IrE (s$)
    IF IrFnCur = 0 THEN EXIT SUB
    'Collect lines in a small buffer; IrFlush appends it to the body
    IF IrPendFn <> IrFnCur THEN IrFlush: IrPendFn = IrFnCur
    IrPendBody = IrPendBody + s$ + CHR$(10)
    IF LEN(IrPendBody) > 8192 THEN IrFlush
END SUB

'appends the lines IrE collected to their function body; call it before
'reading or replacing IrFnBody()
SUB IrFlush
    IF IrPendFn THEN IrFnBody(IrPendFn) = IrFnBody(IrPendFn) + IrPendBody
    IrPendBody = "": IrPendFn = 0
END SUB

SUB IrHead (s$)
    IF IrFnCur = 0 THEN EXIT SUB
    IrFnHead(IrFnCur) = IrFnHead(IrFnCur) + s$ + CHR$(10)
END SUB

FUNCTION IrReg$
    IF IrFnCur = 0 THEN IrReg$ = "%0": EXIT FUNCTION
    IrReg$ = "%" + str2$(IrFnRegs(IrFnCur))
    IrFnRegs(IrFnCur) = IrFnRegs(IrFnCur) + 1
END FUNCTION

FUNCTION IrNew& ()
    IrUniq = IrUniq + 1
    IrNew& = IrUniq
END FUNCTION

FUNCTION IrHex$ (s$)
    'x and two upper-case hex digits per byte, written in place: every string
    'constant and DATA item goes through here, so no string is made per byte
    DIM i AS LONG, n AS LONG, h$
    IF LEN(IrHexTab) = 0 THEN IrHexTables
    n = LEN(s$)
    h$ = SPACE$(n * 2 + 1)
    ASC(h$, 1) = 120
    FOR i = 1 TO n
        MID$(h$, i * 2, 2) = MID$(IrHexTab, ASC(s$, i) * 2 + 1, 2)
    NEXT
    IrHex$ = h$
END FUNCTION

SUB IrHexTables
    'the two hex digits of each byte value, high one first (IrHexTab) and low one
    'first (IrHexTabR, the order of DATA in lineformat): a byte is one copy, not
    'two divisions and four tests
    DIM v AS LONG, h$
    IrHexTab = SPACE$(512): IrHexTabR = SPACE$(512)
    FOR v = 0 TO 255
        h$ = RIGHT$("0" + HEX$(v), 2)
        MID$(IrHexTab, v * 2 + 1, 2) = h$
        MID$(IrHexTabR, v * 2 + 1, 2) = RIGHT$(h$, 1) + LEFT$(h$, 1)
    NEXT
END SUB

FUNCTION IrFindFn& (nm$)
    STATIC lastFn AS LONG
    DIM i AS LONG
    'every local variable reference looks up its SUB: try the last answer before the
    'scan over all procedures (names are unique, so a match is the same answer)
    IF lastFn >= 1 AND lastFn <= IrFnN THEN
        IF IrFnName(lastFn) = nm$ THEN IrFindFn& = lastFn: EXIT FUNCTION
    END IF
    FOR i = 1 TO IrFnN
        IF IrFnName(i) = nm$ THEN IrFindFn& = i: lastFn = i: EXIT FUNCTION
    NEXT
    lastFn = IrFnN + 1
    IrFnN = IrFnN + 1
    IF IrFnN > UBOUND(IrFnName) THEN
        i = UBOUND(IrFnName) * 2
        REDIM _PRESERVE IrFnName(1 TO i) AS STRING, IrFnRet(1 TO i) AS STRING
        REDIM _PRESERVE IrFnHead(1 TO i) AS STRING, IrFnBody(1 TO i) AS STRING
        REDIM _PRESERVE IrFnDecls(1 TO i) AS STRING, IrFnRetVar(1 TO i) AS STRING
        REDIM _PRESERVE IrFnRegs(1 TO i) AS LONG
        REDIM _PRESERVE IrFnPro(1 TO i) AS STRING
    END IF
    IrFnName(IrFnN) = nm$
    IrFindFn& = IrFnN
END FUNCTION

'called at SUB/FUNCTION (after the return variable exists)
SUB IrBeginFn (nm$, ret$)
    IrFnCur = IrFindFn(nm$)
    IrFnRet(IrFnCur) = ret$
END SUB

'END SUB / END FUNCTION
SUB IrEndFn
    DIM r$
    IF IrFnCur <= 1 THEN EXIT SUB
    IrE "label ~EXIT"
    IF LEN(IrFnRet(IrFnCur)) THEN
        r$ = IrReg$
        IrE "load." + IrFnRet(IrFnCur) + " " + r$ + " " + IrFnRetVar(IrFnCur)
        IrE "ret " + r$
    ELSE
        IrE "ret"
    END IF
    IrFnCur = 0
END SUB

'main module code ends where the first SUB/FUNCTION starts
SUB IrCloseMain
    IF IrFnCur = 1 THEN IrFnCur = 0
END SUB

SUB IrLine
    IrFlushCase
    IrE "line " + str2$(linenumber)
    'a statement of an $INCLUDE file also names its line there (runtime errors report it);
    'module code moved in front of the first SUB keeps the place it came from
    IF LEN(topLevelHoistSrcFile) THEN
        IrE "incline " + str2$(topLevelHoistSrcLine) + " " + str2$(IrSrcFileIndex&(topLevelHoistSrcFile))
    ELSEIF inclevel > 0 AND topLevelHoistFromMain = 0 THEN
        IF inclinenumber(inclevel) > 0 THEN IrE "incline " + str2$(inclinenumber(inclevel)) + " " + str2$(IrSrcFileIndex&(incname$(inclevel)))
    END IF
    IF IrPendLL THEN IrE "rt LASTLINE " + IrI32$(IrPendLL): IrPendLL = 0
END SUB

'index of an $INCLUDE file in the module's "srcfile" table (added on first use); the name is
'relative to the main source's folder when it lies below it, so the QIR does not depend on
'where the source tree is
FUNCTION IrSrcFileIndex& (fileName$)
    DIM nm$, p$, at AS LONG
    nm$ = fileName$
    p$ = getfilepath$(sourcefile$)
    IF LEN(p$) THEN
        IF LCASE$(LEFT$(nm$, LEN(p$))) = LCASE$(p$) THEN nm$ = MID$(nm$, LEN(p$) + 1)
    END IF
    IF nm$ = IrSrcLastName THEN IrSrcFileIndex& = IrSrcLastIndex: EXIT FUNCTION
    at = INSTR(IrSrcFiles, CHR$(1) + nm$ + CHR$(2))
    IF at THEN
        at = at + LEN(nm$) + 2
        IrSrcLastIndex = VAL(MID$(IrSrcFiles, at, INSTR(at, IrSrcFiles, CHR$(1)) - at))
    ELSE
        IrSrcLastIndex = IrSrcFileN
        IrSrcFiles = IrSrcFiles + nm$ + CHR$(2) + str2$(IrSrcFileN) + CHR$(1)
        IrMod = IrMod + "srcfile " + str2$(IrSrcFileN) + " " + IrHex$(nm$) + CHR$(10)
        IrSrcFileN = IrSrcFileN + 1
    END IF
    IrSrcLastName = nm$
    IrSrcFileIndex& = IrSrcLastIndex
END FUNCTION

FUNCTION IrLbl$ (l$)
    IrLbl$ = "L_" + l$
END FUNCTION

SUB IrLabelDef (l$)
    IrE "label " + IrLbl$(l$)
    IrMod = IrMod + "datalabel " + IrLbl$(l$) + CHR$(10)
END SUB

'DATA statement: raw text of the items
SUB IrData (t$)
    'items are split at commas outside quotes; the quotes are dropped. The text
    'between quotes and commas is copied a run at a time, not a character at a time.
    DIM i AS LONG, n AS LONG, c AS LONG, q AS LONG, runat AS LONG, item$, started AS LONG
    n = LEN(t$)
    i = 1
    DO
        item$ = "": q = 0: started = 0: runat = i
        DO WHILE i <= n
            c = ASC(t$, i)
            IF c = 34 THEN
                item$ = item$ + MID$(t$, runat, i - runat): runat = i + 1
                q = 1 - q: started = 1
            ELSEIF c = 44 AND q = 0 THEN
                EXIT DO
            END IF
            i = i + 1
        LOOP
        item$ = item$ + MID$(t$, runat, i - runat)
        IF started = 0 THEN item$ = LTRIM$(RTRIM$(item$))
        'the line is made first: the runner appends at most two parts in place, and with
        'a call among them it copied the whole of IrMod for every item
        item$ = "data " + IrHex$(item$)
        IrMod = IrMod + item$ + CHR$(10)
        IF i > LEN(t$) THEN EXIT DO
        i = i + 1
    LOOP
END SUB

'================================================================ types

FUNCTION IrTy$ (t AS LONG)
    DIM b AS LONG, r$
    IF t AND ISSTRING THEN IrTy$ = "str": EXIT FUNCTION
    IF t AND ISUDT THEN IrTy$ = "ptr": EXIT FUNCTION
    'a _BIT * n value lives in a whole i64 (u64); stores wrap it to n bits (IrBitWrap$)
    IF t AND ISOFFSETINBITS THEN
        IF t AND ISUNSIGNED THEN IrTy$ = "u64" ELSE IrTy$ = "i64"
        EXIT FUNCTION
    END IF
    b = t AND 511
    IF t AND ISFLOAT THEN
        IF b = 32 THEN r$ = "f32" ELSE IF b = 64 THEN r$ = "f64" ELSE r$ = "f80"
        IrTy$ = r$: EXIT FUNCTION
    END IF
    IF b <= 8 THEN
        r$ = "8"
    ELSEIF b <= 16 THEN
        r$ = "16"
    ELSEIF b <= 32 THEN
        r$ = "32"
    ELSE
        r$ = "64"
    END IF
    IF t AND ISUNSIGNED THEN r$ = "u" + r$ ELSE r$ = "i" + r$
    IrTy$ = r$
END FUNCTION

FUNCTION IrSTy$ (t AS LONG, tsize AS LONG)
    IF (t AND ISSTRING) <> 0 AND (t AND ISFIXEDLENGTH) <> 0 THEN IrSTy$ = "fstr:" + str2$(tsize): EXIT FUNCTION
    IF t AND ISUDT THEN IrSTy$ = "udt:" + IrUdt$(t AND 511): EXIT FUNCTION
    IrSTy$ = IrTy$(t)
END FUNCTION

FUNCTION IrUdt$ (u AS LONG)
    DIM nm$, s$, o AS LONG, e AS LONG, ft AS LONG, fty$
    nm$ = "T_" + RTRIM$(udtxname(u))
    IrUdt$ = nm$
    IF INSTR(IrUdtDone, "|" + nm$ + "|") THEN EXIT FUNCTION
    IrUdtDone = IrUdtDone + nm$ + "|"
    s$ = "type " + nm$ + " " + str2$((udtxsize(u) + 7) \ 8) + CHR$(10)
    o = 0: e = udtxnext(u)
    DO WHILE e
        IF udtebytealign(e) THEN
            IF o MOD 8 THEN o = o + (8 - (o MOD 8))
        END IF
        ft = udtetype(e)
        IF ft AND ISUDT THEN
            fty$ = "udt:" + IrUdt$(ft AND 511)
        ELSEIF (ft AND ISSTRING) <> 0 AND (ft AND ISFIXEDLENGTH) <> 0 THEN
            fty$ = "fstr:" + str2$(udtetypesize(e))
        ELSEIF ft AND ISSTRING THEN
            'a string handle in memory (assignment copies it field by field: IrCopyUdt)
            fty$ = "str"
        ELSE
            fty$ = IrTy$(ft)
        END IF
        fn$ = RTRIM$(udtename(e)): DO WHILE INSTR(fn$, "$"): MID$(fn$, INSTR(fn$, "$"), 1) = "_": LOOP
        s$ = s$ + "field " + fn$ + " " + fty$ + " " + str2$(o \ 8) + CHR$(10)
        o = o + udtesize(e)
        e = udtenext(e)
    LOOP
    IrMod = IrMod + s$ + "endtype" + CHR$(10)
END FUNCTION

FUNCTION IrUdtIdx& (st$)
    DIM i AS LONG
    DIM nm$
    IF LEFT$(st$, 6) <> "udt:T_" THEN EXIT FUNCTION
    nm$ = UdtPadded$(MID$(st$, 7))
    FOR i = 1 TO lasttype
        IF udtxname(i) = nm$ THEN IrUdtIdx& = i: EXIT FUNCTION
    NEXT
END FUNCTION

'the TYPE (storage type "udt:...") has a variable-length STRING field, also nested
FUNCTION IrUdtHasStr% (st$)
    DIM u AS LONG, e AS LONG, ft AS LONG
    u = IrUdtIdx&(st$): IF u = 0 THEN EXIT FUNCTION
    e = udtxnext(u)
    DO WHILE e
        ft = udtetype(e)
        IF ft AND ISUDT THEN
            IF IrUdtHasStr%("udt:T_" + RTRIM$(udtxname(ft AND 511))) THEN IrUdtHasStr% = -1: EXIT FUNCTION
        ELSEIF (ft AND ISSTRING) <> 0 AND (ft AND ISFIXEDLENGTH) = 0 THEN
            IrUdtHasStr% = -1: EXIT FUNCTION
        END IF
        e = udtenext(e)
    LOOP
END FUNCTION

'TYPE assignment with string fields: strings by value (ld.str/st.str), the rest by bytes;
'd$/s$ are the ptr registers of the whole values, off0 the byte offset of this TYPE in them
SUB IrCopyUdt (d$, s$, st$, off0 AS LONG)
    DIM u AS LONG, e AS LONG, ft AS LONG, o AS LONG, x$, a$, b$, nb AS LONG, fo AS LONG
    u = IrUdtIdx&(st$): IF u = 0 THEN EXIT SUB
    o = 0: e = udtxnext(u)
    DO WHILE e
        IF udtebytealign(e) THEN
            IF o MOD 8 THEN o = o + (8 - (o MOD 8))
        END IF
        ft = udtetype(e)
        fo = off0 + o \ 8
        IF (ft AND ISUDT) <> 0 AND IrUdtHasStr%("udt:T_" + RTRIM$(udtxname(ft AND 511))) THEN
            IrCopyUdt d$, s$, "udt:T_" + RTRIM$(udtxname(ft AND 511)), fo
        ELSEIF (ft AND ISSTRING) <> 0 AND (ft AND ISFIXEDLENGTH) = 0 AND (ft AND ISUDT) = 0 THEN
            x$ = IrReg$: IrE "ld.str " + x$ + " " + s$ + " " + str2$(fo)
            IrE "st.str " + d$ + " " + str2$(fo) + " " + x$
        ELSE
            nb = (udtesize(e) + 7) \ 8
            IF nb > 0 THEN
                a$ = IrReg$: IrE "padd " + a$ + " " + d$ + " " + IrConst$("i64", str2$(fo))
                b$ = IrReg$: IrE "padd " + b$ + " " + s$ + " " + IrConst$("i64", str2$(fo))
                IrE "copy " + a$ + " " + b$ + " " + str2$(nb)
            END IF
        END IF
        o = o + udtesize(e)
        e = udtenext(e)
    LOOP
END SUB

FUNCTION IrIsFloat% (t$)
    IrIsFloat% = (LEFT$(t$, 1) = "f")
END FUNCTION

FUNCTION IrIsInt% (t$)
    IrIsInt% = (LEFT$(t$, 1) = "i" OR LEFT$(t$, 1) = "u")
END FUNCTION

'integer promotion (types narrower than LONG widen to LONG)
FUNCTION IrPromote$ (t$)
    SELECT CASE t$
        CASE "i8", "u8", "i16", "u16": IrPromote$ = "i32"
        CASE ELSE: IrPromote$ = t$
    END SELECT
END FUNCTION

'usual arithmetic conversions (the common type of two operands)
FUNCTION IrCommon$ (a$, b$)
    DIM pa$, pb$
    IF IrIsFloat(a$) OR IrIsFloat(b$) THEN
        IF a$ = "f80" OR b$ = "f80" THEN IrCommon$ = "f80": EXIT FUNCTION
        IF a$ = "f64" OR b$ = "f64" THEN IrCommon$ = "f64": EXIT FUNCTION
        IrCommon$ = "f32": EXIT FUNCTION
    END IF
    pa$ = IrPromote$(a$): pb$ = IrPromote$(b$)
    IF pa$ = pb$ THEN IrCommon$ = pa$: EXIT FUNCTION
    IF pa$ = "u64" OR pb$ = "u64" THEN IrCommon$ = "u64": EXIT FUNCTION
    IF pa$ = "i64" OR pb$ = "i64" THEN IrCommon$ = "i64": EXIT FUNCTION
    IF pa$ = "u32" OR pb$ = "u32" THEN IrCommon$ = "u32": EXIT FUNCTION
    IrCommon$ = "i32"
END FUNCTION

'numeric conversion (float->int rounds half to even, like qbr)
FUNCTION IrCvt$ (r$, from$, to$)
    DIM d$
    IF from$ = to$ OR to$ = "" THEN IrCvt$ = r$: EXIT FUNCTION
    IF from$ = "str" OR to$ = "str" OR from$ = "ptr" OR to$ = "ptr" THEN
        IrNotSup "type mismatch (" + from$ + " -> " + to$ + ")": IrCvt$ = r$: EXIT FUNCTION
    END IF
    d$ = IrReg$
    IrE "cvt." + to$ + "." + from$ + " " + d$ + " " + r$
    IrCvt$ = d$
END FUNCTION

'truncating conversion (float->int drops the fraction)
FUNCTION IrTrunc$ (r$, from$, to$)
    DIM d$
    IF from$ = to$ THEN IrTrunc$ = r$: EXIT FUNCTION
    d$ = IrReg$
    IF IrIsFloat(from$) AND IrIsInt(to$) THEN
        IrE "trunc." + to$ + "." + from$ + " " + d$ + " " + r$
    ELSE
        IrE "cvt." + to$ + "." + from$ + " " + d$ + " " + r$
    END IF
    IrTrunc$ = d$
END FUNCTION

FUNCTION IrConst$ (t$, v$)
    DIM d$
    d$ = IrReg$
    IrE "const." + t$ + " " + d$ + " " + v$
    IrConst$ = d$
END FUNCTION

FUNCTION IrConstStr$ (s$)
    IrConstStr$ = IrConst$("str", IrHex$(s$))
END FUNCTION

FUNCTION IrI32$ (v AS LONG)
    IrI32$ = IrConst$("i32", str2$(v))
END FUNCTION

'================================================================ variables

FUNCTION IrVar$ (idn AS LONG)
    DIM nm$, sc$, st$, f AS LONG, kw$
    nm$ = "$" + LTRIM$(RTRIM$(removecast$(RTRIM$(ids(idn).callname))))
    IrVar$ = nm$
    IF ids(idn).sfarg > 0 THEN EXIT FUNCTION 'parameter: declared with its SUB
    IF ids(idn).arraytype THEN
        st$ = "array " + IrSTy$(ids(idn).arraytype, ids(idn).tsize)
    ELSE
        st$ = IrSTy$(ids(idn).t, ids(idn).tsize)
    END IF
    sc$ = RTRIM$(ids(idn).insubfunc)
    IF sc$ = "" THEN
        IF INSTR(IrModDecls, "|" + nm$ + "|") = 0 THEN
            IrModDecls = IrModDecls + nm$ + "|"
            IrMod = IrMod + "global " + nm$ + " " + st$ + CHR$(10)
        END IF
    ELSE
        f = IrFindFn(sc$)
        IF INSTR(IrFnDecls(f), "|" + nm$ + "|") = 0 THEN
            IrFnDecls(f) = IrFnDecls(f) + "|" + nm$ + "|"
            kw$ = "local": IF ids(idn).staticscope THEN kw$ = "static"
            IrFnHead(f) = IrFnHead(f) + kw$ + " " + nm$ + " " + st$ + CHR$(10)
        END IF
    END IF
END FUNCTION

'a SUB/FUNCTION parameter, in order
SUB IrParam (idn AS LONG)
    DIM nm$, st$
    nm$ = "$" + LTRIM$(RTRIM$(removecast$(RTRIM$(ids(idn).callname))))
    IF ids(idn).arraytype THEN
        st$ = "array " + IrSTy$(ids(idn).arraytype, ids(idn).tsize) + " byref"
    ELSE
        st$ = IrSTy$(ids(idn).t, ids(idn).tsize) + " byref"
    END IF
    IrHead "param " + nm$ + " " + st$
    IrFnDecls(IrFnCur) = IrFnDecls(IrFnCur) + "|" + nm$ + "|"
END SUB

'temporary local of a storage type, returns its name
FUNCTION IrTemp$ (st$)
    DIM nm$
    nm$ = "$~T" + str2$(IrNew)
    IrHead "local " + nm$ + " " + st$
    IrTemp$ = nm$
END FUNCTION

'================================================================ places
' "V" sep name sep storagetype        (scalar variable)
' "P" sep ptrreg sep offset sep stype (memory)
' "A" sep name                        (whole array, for passing)

FUNCTION IrPart$ (p$, k AS LONG)
    DIM i AS LONG, j AS LONG, n AS LONG
    i = 1
    FOR n = 1 TO k - 1
        i = INSTR(i, p$, CHR$(2)) + 1
    NEXT
    j = INSTR(i, p$, CHR$(2)): IF j = 0 THEN j = LEN(p$) + 1
    IrPart$ = MID$(p$, i, j - i)
END FUNCTION

FUNCTION IrPlaceSTy$ (p$)
    IF LEFT$(p$, 1) = "V" THEN IrPlaceSTy$ = IrPart$(p$, 3) ELSE IrPlaceSTy$ = IrPart$(p$, 4)
END FUNCTION

'register type used for the value of a storage type
FUNCTION IrRegOf$ (st$)
    IF LEFT$(st$, 5) = "fstr:" THEN IrRegOf$ = "str": EXIT FUNCTION
    IF LEFT$(st$, 4) = "udt:" THEN IrRegOf$ = "": EXIT FUNCTION
    IrRegOf$ = st$
END FUNCTION

FUNCTION IrLoad$ (p$)
    DIM st$, d$
    st$ = IrPlaceSTy$(p$)
    IrT = IrRegOf$(st$)
    IF IrT = "" THEN IrNotSup "user defined type used as a value": IrT = "i32": IrLoad$ = IrI32$(0): EXIT FUNCTION
    d$ = IrReg$
    IF LEFT$(p$, 1) = "V" THEN
        IrE "load." + IrT + " " + d$ + " " + IrPart$(p$, 2)
    ELSEIF LEFT$(st$, 5) = "fstr:" THEN
        IrE "ldfs " + d$ + " " + IrPart$(p$, 2) + " " + IrPart$(p$, 3) + " " + MID$(st$, 6)
    ELSE
        IrE "ld." + IrT + " " + d$ + " " + IrPart$(p$, 2) + " " + IrPart$(p$, 3)
    END IF
    IrLoad$ = d$
END FUNCTION

'stores r$ (already of the place's register type)
SUB IrStore (p$, r$)
    DIM st$, t$
    st$ = IrPlaceSTy$(p$)
    t$ = IrRegOf$(st$)
    IF LEFT$(p$, 1) = "V" THEN
        IrE "store." + t$ + " " + IrPart$(p$, 2) + " " + r$
    ELSEIF LEFT$(st$, 5) = "fstr:" THEN
        IrE "stfs " + IrPart$(p$, 2) + " " + IrPart$(p$, 3) + " " + MID$(st$, 6) + " " + r$
    ELSE
        IrE "st." + t$ + " " + IrPart$(p$, 2) + " " + IrPart$(p$, 3) + " " + r$
    END IF
END SUB

FUNCTION IrAddr$ (p$)
    DIM d$, o$
    IF LEFT$(p$, 1) = "V" THEN
        d$ = IrReg$: IrE "addr " + d$ + " " + IrPart$(p$, 2): IrAddr$ = d$: EXIT FUNCTION
    END IF
    IF LEFT$(p$, 1) = "A" THEN
        d$ = IrReg$: IrE "aref " + d$ + " " + IrPart$(p$, 2): IrAddr$ = d$: EXIT FUNCTION
    END IF
    IF IrPart$(p$, 3) = "0" THEN IrAddr$ = IrPart$(p$, 2): EXIT FUNCTION
    o$ = IrConst$("i64", IrPart$(p$, 3))
    d$ = IrReg$: IrE "padd " + d$ + " " + IrPart$(p$, 2) + " " + o$
    IrAddr$ = d$
END FUNCTION

'size in bytes of a storage type
FUNCTION IrSize& (st$)
    DIM i AS LONG
    IF LEFT$(st$, 5) = "fstr:" THEN IrSize& = VAL(MID$(st$, 6)): EXIT FUNCTION
    IF LEFT$(st$, 4) = "udt:" THEN
        i = IrUdtIdx&(st$)
        IF i THEN IrSize& = (udtxsize(i) + 7) \ 8: EXIT FUNCTION
    END IF
    SELECT CASE st$
        CASE "i8", "u8": IrSize& = 1
        CASE "i16", "u16": IrSize& = 2
        CASE "i32", "u32", "f32": IrSize& = 4
        CASE "f80": IrSize& = 32
        CASE ELSE: IrSize& = 8
    END SELECT
END FUNCTION

'index of the matching ")" for the "(" at element i
FUNCTION IrMatch& (a$, i AS LONG, n AS LONG)
    DIM b AS LONG, j AS LONG, e$
    FOR j = i TO n
        e$ = getelement$(a$, j)
        IF e$ = "(" OR e$ = "{" THEN b = b + 1
        IF e$ = ")" OR e$ = "}" THEN
            b = b - 1
            IF b = 0 THEN IrMatch& = j: EXIT FUNCTION
        END IF
    NEXT
    IrMatch& = n
END FUNCTION

'splits a$ at top-level commas into IrArgs(); returns count
FUNCTION IrSplitArgs& (a$)
    DIM n AS LONG, i AS LONG, b AS LONG, e$, c AS LONG, cur$
    n = numelements(a$)
    IF n = 0 THEN IrSplitArgs& = 0: EXIT FUNCTION
    c = 1: cur$ = ""
    FOR i = 1 TO n
        e$ = getelement$(a$, i)
        IF e$ = "(" OR e$ = "{" THEN b = b + 1
        IF e$ = ")" OR e$ = "}" THEN b = b - 1
        IF e$ = "," AND b = 0 THEN
            'more arguments than the list holds (CASE with over 100 values)
            IF c >= UBOUND(IrArgs) THEN REDIM _PRESERVE IrArgs(1 TO c * 2) AS STRING
            IrArgs(c) = cur$: c = c + 1: cur$ = ""
        ELSE
            IF LEN(cur$) THEN cur$ = cur$ + sp + e$ ELSE cur$ = e$
        END IF
    NEXT
    IrArgs(c) = cur$
    IrSplitArgs& = c
END FUNCTION

'follows ".field.field" (elements i..n of a$) from base place p$ of UDT u
FUNCTION IrUdtPlace$ (p$, u0 AS LONG, a$, i AS LONG, n AS LONG, typ AS LONG)
    DIM u AS LONG, e AS LONG, o AS LONG, nm$, base$, boff AS LONG, st$, ft AS LONG, sx$
    u = u0
    IF LEFT$(p$, 1) = "V" THEN
        base$ = IrAddr$(p$): boff = 0
    ELSE
        base$ = IrPart$(p$, 2): boff = VAL(IrPart$(p$, 3))
    END IF
    typ = u + ISUDT
    st$ = "udt:" + IrUdt$(u)
    DO WHILE i <= n
        IF getelement$(a$, i) <> "." THEN EXIT DO
        nm$ = UCASE$(getelement$(a$, i + 1))
        sx$ = removesymbol$(nm$): IF Error_Happened THEN Error_Happened = 0
        ft = 0
        nm$ = UdtPadded$(nm$)
        e = udtxnext(u): o = 0
        DO WHILE e
            IF udtebytealign(e) THEN
                IF o MOD 8 THEN o = o + (8 - (o MOD 8))
            END IF
            IF udtename(e) = nm$ THEN EXIT DO
            o = o + udtesize(e)
            e = udtenext(e)
        LOOP
        IF e = 0 THEN IrNotSup "UDT element " + RTRIM$(nm$): EXIT DO
        boff = boff + o \ 8
        ft = udtetype(e)
        IF ft AND ISUDT THEN
            u = ft AND 511: typ = u + ISUDT: st$ = "udt:" + IrUdt$(u)
        ELSEIF (ft AND ISSTRING) <> 0 AND (ft AND ISFIXEDLENGTH) <> 0 THEN
            typ = STRINGTYPE + ISFIXEDLENGTH: st$ = "fstr:" + str2$(udtetypesize(e))
        ELSE
            typ = ft: st$ = IrTy$(ft)
        END IF
        i = i + 2
    LOOP
    IrUdtPlace$ = "P" + CHR$(2) + base$ + CHR$(2) + str2$(boff) + CHR$(2) + st$
END FUNCTION

'CASE value y$ (of IrT) for a selector of type st$: two floats are compared in the
'smaller of their types, as a comparison in an expression is (IrEval$). A SINGLE selector
'never equalled CASE 0.1, whose literal is a DOUBLE.
FUNCTION IrCaseValue$ (y$, st$)
    IrCaseValue$ = y$
    IF IrIsFloat(st$) = 0 OR IrIsFloat(IrT) = 0 THEN EXIT FUNCTION
    IF st$ = "f32" AND IrT <> "f32" THEN IrCaseValue$ = IrCvt$(y$, IrT, "f32"): IrT = "f32"
    IF st$ = "f64" AND IrT = "f80" THEN IrCaseValue$ = IrCvt$(y$, IrT, "f64"): IrT = "f64"
END FUNCTION

FUNCTION IrIndex$ (e$)
    DIM r$, t AS LONG
    r$ = IrEval$(e$, t)
    IF IrIsFloat(IrT) THEN r$ = IrCvt$(r$, IrT, "i64"): IrT = "i64"
    IrIndex$ = r$
END FUNCTION

'element of array idn with raw index elements idx$
FUNCTION IrElemPlace$ (idn AS LONG, idx$, typ AS LONG)
    DIM c AS LONG, k AS LONG, regs$, nm$, d$, at AS LONG, later AS LONG
    DIM sv(1 TO 64) AS STRING
    'the element an assignment stores to (IrAssign): its address is taken after the right
    'side; the indexes (and the elements they read) are evaluated here as before
    later = IrAaddrLater: IrAaddrLater = 0
    nm$ = IrVar$(idn)
    c = IrSplitArgs(idx$)
    FOR k = 1 TO c: sv(k) = IrArgs(k): NEXT
    FOR k = 1 TO c
        regs$ = regs$ + " " + IrIndex$(sv(k))
    NEXT
    d$ = IrReg$
    IF later THEN IrAaddrHeld = "aaddr " + d$ + " " + nm$ + regs$ ELSE IrE "aaddr " + d$ + " " + nm$ + regs$
    at = ids(idn).arraytype
    typ = at
    IrElemPlace$ = "P" + CHR$(2) + d$ + CHR$(2) + "0" + CHR$(2) + IrSTy$(at, ids(idn).tsize)
END FUNCTION

'lvalue at elements i.. of a$; advances i. Returns "" (IrQuiet) or fails if not a variable.
FUNCTION IrPlaceAt$ (a$, i AS LONG, n AS LONG, typ AS LONG)
    DIM l$, l2$, nextl$, dtyp$, try AS LONG, try_method AS LONG, v AS LONG, j AS LONG, p$, idn AS LONG
    l2$ = getelement$(a$, i)
    IF i < n THEN nextl$ = getelement$(a$, i + 1) ELSE nextl$ = ""
    FOR try_method = 1 TO 4
        l$ = l2$
        IF try_method = 2 OR try_method = 4 THEN
            dtyp$ = removesymbol(l$): IF Error_Happened THEN dtyp$ = "": Error_Happened = 0
            IF LEN(dtyp$) = 0 THEN
                IF isoperator(l$) = 0 AND isvalidvariable(l$) THEN
                    IF LEFT$(l$, 1) = "_" THEN v = 27 ELSE v = ASC(UCASE$(l$)) - 64
                    l$ = l$ + defineextaz(v)
                END IF
            ELSE
                l$ = l2$
            END IF
        END IF
        try = findid(l$)
        IF Error_Happened THEN Error_Happened = 0: try = 0
        DO WHILE try
            IF (subfuncn = id.insubfuncn AND try_method <= 2) OR try_method >= 3 THEN
                IF (nextl$ = "(" AND id.arraytype <> 0) OR (nextl$ <> "(" AND id.t <> 0 AND id.subfunc = 0) THEN
                    IrPlaceAt$ = IrPlaceOf$(a$, i, n, typ, currentid): EXIT FUNCTION
                END IF
            END IF
            IF try = 2 THEN findanotherid = 1: try = findid(l$) ELSE try = 0
            IF Error_Happened THEN Error_Happened = 0: try = 0
        LOOP
    NEXT
    IF IrQuiet = 0 THEN IrNotSup "not a variable: " + l2$
    IrPlaceAt$ = ""
END FUNCTION

'lvalue at elements i.. of a$ once its name is found: id is variable idn, an array
'followed by "(" or a plain variable; advances i
FUNCTION IrPlaceOf$ (a$, i AS LONG, n AS LONG, typ AS LONG, idn AS LONG)
    DIM p$, j AS LONG, nextl$
    IF i < n THEN nextl$ = getelement$(a$, i + 1)
    IF nextl$ = "(" AND id.arraytype <> 0 THEN
        j = IrMatch(a$, i + 1, n)
        IF j = i + 2 THEN 'a() : whole array
            i = j + 1: typ = id.arraytype
            IrPlaceOf$ = "A" + CHR$(2) + IrVar$(idn): EXIT FUNCTION
        END IF
        p$ = IrElemPlace$(idn, getelements$(a$, i + 2, j - 1), typ)
        i = j + 1
        IF typ AND ISUDT THEN p$ = IrUdtPlace$(p$, typ AND 511, a$, i, n, typ)
        IrPlaceOf$ = p$: EXIT FUNCTION
    END IF
    p$ = "V" + CHR$(2) + IrVar$(idn) + CHR$(2) + IrSTy$(id.t, id.tsize)
    i = i + 1
    IF id.t AND ISUDT THEN
        p$ = IrUdtPlace$(p$, id.t AND 511, a$, i, n, typ)
    ELSE
        typ = id.t
    END IF
    IrPlaceOf$ = p$
END FUNCTION

'lvalue of a whole fixed expression (assignment target, BYREF argument, INPUT/READ target)
FUNCTION IrPlace$ (a$, typ AS LONG)
    DIM i AS LONG, n AS LONG, p$, saveid AS idstruct, savecur AS LONG
    saveid = id: savecur = currentid
    n = numelements(a$): i = 1
    p$ = IrPlaceAt$(a$, i, n, typ)
    IF i <= n THEN
        IF IrQuiet = 0 AND LEN(p$) THEN IrNotSup "unexpected element after variable"
        p$ = ""
    END IF
    id = saveid: currentid = savecur
    IrPlace$ = p$
END FUNCTION

'================================================================ expressions

'string literal element (\ooo octal escapes) -> bytes
FUNCTION IrStrLit$ (l$)
    DIM x AS LONG, s$, r$, i AS LONG, c$
    x = _INSTRREV(l$, CHR$(34))
    s$ = MID$(l$, 2, x - 2)
    i = 1
    DO WHILE i <= LEN(s$)
        c$ = MID$(s$, i, 1)
        IF c$ = "\" THEN
            IF MID$(s$, i + 1, 1) = "\" THEN
                r$ = r$ + "\": i = i + 2
            ELSE
                r$ = r$ + CHR$((ASC(s$, i + 1) - 48) * 64 + (ASC(s$, i + 2) - 48) * 8 + (ASC(s$, i + 3) - 48)): i = i + 4
            END IF
        ELSE
            r$ = r$ + c$: i = i + 1
        END IF
    LOOP
    IrStrLit$ = r$
END FUNCTION

FUNCTION IrNumLit$ (l$, typ AS LONG)
    DIM num$, x AS LONG, f AS LONG, sym$, t$, v AS DOUBLE
    num$ = l$
    x = INSTR(num$, "E")
    IF x THEN
        f = 1: typ = SINGLETYPE - ISPOINTER
    ELSE
        x = INSTR(num$, "D")
        IF x THEN
            f = 2: typ = DOUBLETYPE - ISPOINTER
        ELSE
            x = INSTR(num$, "F")
            IF x THEN f = 3: typ = FLOATTYPE - ISPOINTER
        END IF
    END IF
    IF f THEN
        MID$(num$, x, 1) = "E"
        IF f = 3 THEN t$ = "f80" ELSE t$ = "f64"
        IrT = t$
        IrNumLit$ = IrConst$(t$, num$)
        EXIT FUNCTION
    END IF
    'a whole number past the largest 64-bit integer is a floating-point value (as a
    '64-bit constant the runner rejected the program)
    sym$ = num$
    DO WHILE LEN(sym$) > 1 AND LEFT$(sym$, 1) = "0": sym$ = MID$(sym$, 2): LOOP
    x = 1
    DO WHILE x <= LEN(sym$)
        IF MID$(sym$, x, 1) < "0" OR MID$(sym$, x, 1) > "9" THEN EXIT DO
        x = x + 1
    LOOP
    IF x > 20 AND INSTR(sym$, ".") = 0 THEN
        IF x > 21 OR LEFT$(sym$, 20) > "18446744073709551615" THEN
            typ = FLOATTYPE - ISPOINTER
            IrT = "f80"
            IrNumLit$ = IrConst$("f80", LEFT$(sym$, x - 1))
            EXIT FUNCTION
        END IF
    END IF
    sym$ = removesymbol$(num$)
    typ = typname2typ(sym$)
    IF typ AND ISPOINTER THEN typ = typ - ISPOINTER
    IF (typ AND 511) > 32 THEN
        IF typ AND ISUNSIGNED THEN t$ = "u64" ELSE t$ = "i64"
    ELSE
        v = VAL(num$)
        IF v >= -2147483648# AND v <= 2147483647# THEN t$ = "i32" ELSE t$ = "i64"
    END IF
    IrT = t$
    IrNumLit$ = IrConst$(t$, num$)
END FUNCTION

FUNCTION IrOperand$ (a$, i AS LONG, n AS LONG, typ AS LONG)
    DIM l$, c AS LONG, r$, p$, nextl$, l2$, dtyp$, try AS LONG, try_method AS LONG, v AS LONG, j AS LONG, idn AS LONG
    l$ = getelement$(a$, i)
    c = ASC(l$)
    IF c = 34 THEN
        i = i + 1: typ = ISSTRING: IrT = "str"
        IrOperand$ = IrConstStr$(IrStrLit$(l$)): EXIT FUNCTION
    END IF
    IF c = 45 OR (c >= 48 AND c <= 57) THEN
        i = i + 1
        IrOperand$ = IrNumLit$(l$, typ): EXIT FUNCTION
    END IF
    'function?
    l2$ = l$
    IF i < n THEN nextl$ = getelement$(a$, i + 1) ELSE nextl$ = ""
    FOR try_method = 1 TO 4
        l$ = l2$
        IF try_method = 2 OR try_method = 4 THEN
            dtyp$ = removesymbol(l$): IF Error_Happened THEN dtyp$ = "": Error_Happened = 0
            IF LEN(dtyp$) = 0 THEN
                IF isoperator(l$) = 0 AND isvalidvariable(l$) THEN
                    IF LEFT$(l$, 1) = "_" THEN v = 27 ELSE v = ASC(UCASE$(l$)) - 64
                    l$ = l$ + defineextaz(v)
                END IF
            ELSE
                l$ = l2$
            END IF
        END IF
        try = findid(l$)
        IF Error_Happened THEN Error_Happened = 0: try = 0
        DO WHILE try
            IF (subfuncn = id.insubfuncn AND try_method <= 2) OR try_method >= 3 THEN
                IF (nextl$ = "(" AND id.arraytype <> 0) OR (nextl$ <> "(" AND id.t <> 0 AND id.subfunc = 0) THEN
                    p$ = IrPlaceOf$(a$, i, n, typ, currentid) 'the name is found: no second lookup
                    IF LEN(p$) = 0 THEN IrT = "i32": IrOperand$ = IrI32$(0): EXIT FUNCTION
                    IF LEFT$(p$, 1) = "A" THEN IrNotSup "array used as a value": IrT = "i32": IrOperand$ = IrI32$(0): EXIT FUNCTION
                    r$ = IrLoad$(p$)
                    IF typ AND ISFIXEDLENGTH THEN typ = ISSTRING
                    IrOperand$ = r$: EXIT FUNCTION
                END IF
            END IF
            IF id.subfunc = 1 THEN
                idn = currentid
                IF nextl$ = "(" THEN
                    j = IrMatch(a$, i + 1, n)
                    r$ = IrCallFunc$(idn, getelements$(a$, i + 2, j - 1), typ)
                    i = j + 1
                ELSE
                    r$ = IrCallFunc$(idn, "", typ)
                    i = i + 1
                END IF
                IrOperand$ = r$: EXIT FUNCTION
            END IF
            IF try = 2 THEN findanotherid = 1: try = findid(l$) ELSE try = 0
            IF Error_Happened THEN Error_Happened = 0: try = 0
        LOOP
    NEXT
    IrNotSup "unknown name in expression: " + l2$
    i = i + 1: IrT = "i32": typ = LONGTYPE - ISPOINTER
    IrOperand$ = IrI32$(0)
END FUNCTION

'applies a numeric binary operator to (a$,ta$) and (b$,tb$)
FUNCTION IrArith$ (op$, a$, ta$, b$, tb$)
    DIM ct$, x$, y$, d$
    ct$ = IrCommon$(ta$, tb$)
    x$ = IrCvt$(a$, ta$, ct$): y$ = IrCvt$(b$, tb$, ct$)
    IF op$ = "div" AND IrIsInt(ct$) THEN op$ = "idiv"
    d$ = IrReg$
    IrE op$ + "." + ct$ + " " + d$ + " " + x$ + " " + y$
    IrT = ct$
    IrArith$ = d$
END FUNCTION

FUNCTION IrCmp$ (op$, a$, ta$, b$, tb$)
    DIM ct$, x$, y$, d$
    IF ta$ = "str" THEN
        ct$ = "str": x$ = a$: y$ = b$
    ELSE
        ct$ = IrCommon$(ta$, tb$)
        x$ = IrCvt$(a$, ta$, ct$): y$ = IrCvt$(b$, tb$, ct$)
    END IF
    d$ = IrReg$
    IrE op$ + "." + ct$ + " " + d$ + " " + x$ + " " + y$
    IrT = "i32"
    IrCmp$ = d$
END FUNCTION

FUNCTION IrEval$ (a2$, typ AS LONG)
    DIM n AS LONG, i AS LONG, j AS LONG, nb AS LONG, l$, t AS LONG, r$
    'A block takes at least one element; the fixed 200 stopped long
    'expressions (about 100 terms) with an internal subscript error
    n = numelements(a2$) + 1
    DIM blk(1 TO n) AS STRING, bty(1 TO n) AS LONG, bq(1 TO n) AS STRING, bop(1 TO n) AS INTEGER
    DIM o$, u AS LONG, info$, lhs AS LONG, rhs AS LONG, result AS LONG, isop AS LONG
    DIM oldtyp AS LONG, newtyp AS LONG, lr$, lq$, rr$, rq$, b AS LONG, b2 AS LONG, b3 AS LONG, s1 AS LONG, s2 AS LONG
    DIM saveid AS idstruct, savecur AS LONG, unary AS LONG, d$, op$
    saveid = id: savecur = currentid
    IF IrExtShortCircuit%(a2$, typ, r$) THEN IrEval$ = r$: EXIT FUNCTION '_ANDALSO/_ORELSE (ir_ext.bas)
    n = numelements(a2$)
    i = 1: nb = 0
    DO WHILE i <= n
        l$ = getelement$(a2$, i)
        nb = nb + 1
        IF l$ = "(" OR l$ = "{" THEN
            j = IrMatch(a2$, i, n)
            blk(nb) = IrEval$(getelements$(a2$, i + 1, j - 1), t)
            bty(nb) = t: bq(nb) = IrT: bop(nb) = 0
            i = j + 1
        ELSEIF isoperator(l$) THEN
            blk(nb) = l$: bop(nb) = 1: i = i + 1
        ELSE
            blk(nb) = IrOperand$(a2$, i, n, t)
            bty(nb) = t: bq(nb) = IrT: bop(nb) = 0
        END IF
    LOOP
    IF nb = 0 THEN IrNotSup "empty expression": IrT = "i32": typ = LONGTYPE - ISPOINTER: IrEval$ = IrI32$(0): EXIT FUNCTION

    typ = bty(1): IF bop(1) THEN typ = bty(2)
    i = 1
    DO WHILE i <= nb
        IF bop(i) THEN
            o$ = blk(i)
            isop = isoperator(o$)
            u = operatorusage(o$, typ, info$, lhs, rhs, result)
            unary = (u = 5)
            newtyp = bty(i + 1): rr$ = blk(i + 1): rq$ = bq(i + 1)
            IF unary THEN
                oldtyp = newtyp: lr$ = "": lq$ = ""
            ELSE
                oldtyp = typ: lr$ = blk(i - 1): lq$ = bq(i - 1)
            END IF
            'offset protection (same rules as evaluate$)
            offmode = 0: offcvi = 0
            IF (oldtyp AND ISOFFSET) <> 0 OR (newtyp AND ISOFFSET) <> 0 THEN
                offmode = 2
                IF newtyp AND ISOFFSET THEN
                    IF (newtyp AND ISUNSIGNED) = 0 THEN offmode = 1
                END IF
                IF oldtyp AND ISOFFSET THEN
                    IF (oldtyp AND ISUNSIGNED) = 0 THEN offmode = 1
                END IF
                IF o$ = "*" OR o$ = "/" OR o$ = "^" THEN
                    IF o$ = "*" OR o$ = "^" THEN
                        IF (newtyp AND ISFLOAT) <> 0 OR (oldtyp AND ISFLOAT) <> 0 THEN
                            offcvi = 1
                            IF (oldtyp AND ISFLOAT) = 0 THEN lhs = 2
                            IF (newtyp AND ISFLOAT) = 0 THEN rhs = 2
                        END IF
                    END IF
                    IF o$ = "/" OR o$ = "^" THEN
                        offcvi = 1
                        IF (oldtyp AND ISFLOAT) = 0 THEN lhs = 2
                        IF (newtyp AND ISFLOAT) = 0 THEN rhs = 2
                    END IF
                ELSE
                    IF lhs AND 2 THEN lhs = 1
                    IF rhs AND 2 THEN rhs = 1
                END IF
                IF result = 2 THEN result = 1
            END IF
            'STEP 1: conversions demanded by the operator
            IF unary = 0 AND (oldtyp AND ISSTRING) = 0 THEN
                IF oldtyp AND ISFLOAT THEN
                    IF (lhs AND 2) = 0 THEN lr$ = IrCvt$(lr$, lq$, "i64"): lq$ = "i64": oldtyp = 64&
                ELSE
                    IF (lhs AND 1) = 0 THEN lr$ = IrCvt$(lr$, lq$, "f80"): lq$ = "f80": oldtyp = 256& + ISFLOAT
                END IF
            END IF
            IF (newtyp AND ISSTRING) = 0 THEN
                IF newtyp AND ISFLOAT THEN
                    IF (rhs AND 2) = 0 THEN rr$ = IrCvt$(rr$, rq$, "i64"): rq$ = "i64": newtyp = 64&
                ELSE
                    IF (rhs AND 1) = 0 THEN rr$ = IrCvt$(rr$, rq$, "f80"): rq$ = "f80": newtyp = 256& + ISFLOAT
                END IF
            END IF
            IF unary THEN oldtyp = newtyp
            IF isop = 7 AND unary = 0 THEN
                IF (oldtyp AND ISFLOAT) <> 0 AND (newtyp AND ISFLOAT) <> 0 THEN
                    s1 = oldtyp AND 511: s2 = newtyp AND 511
                    IF s2 < s1 THEN s1 = s2
                    IF s1 = 32 THEN
                        lr$ = IrCvt$(lr$, lq$, "f32"): lq$ = "f32": oldtyp = 32& + ISFLOAT
                        rr$ = IrCvt$(rr$, rq$, "f32"): rq$ = "f32": newtyp = 32& + ISFLOAT
                    END IF
                    IF s1 = 64 THEN
                        lr$ = IrCvt$(lr$, lq$, "f64"): lq$ = "f64": oldtyp = 64& + ISFLOAT
                        rr$ = IrCvt$(rr$, rq$, "f64"): rq$ = "f64": newtyp = 64& + ISFLOAT
                    END IF
                END IF
            END IF
            'STEP 2: markup of the QB type (same rules as evaluate$)
            typ = newtyp
            IF (oldtyp AND ISSTRING) = 0 AND (newtyp AND ISSTRING) = 0 THEN
                IF (oldtyp AND ISFLOAT) <> 0 OR (newtyp AND ISFLOAT) <> 0 THEN
                    b = 0: IF (oldtyp AND ISFLOAT) THEN b = oldtyp AND 511
                    IF (newtyp AND ISFLOAT) THEN
                        b2 = newtyp AND 511: IF b2 > b THEN b = b2
                    END IF
                    typ = ISFLOAT + b
                ELSE
                    b = oldtyp AND 511: b2 = newtyp AND 511: IF b2 > b THEN b = b2
                    typ = 64&
                    IF b = 64 THEN
                        IF (oldtyp AND ISUNSIGNED) <> 0 AND (newtyp AND ISUNSIGNED) <> 0 THEN typ = 64& + ISUNSIGNED
                    END IF
                END IF
            END IF
            IF result = 1 THEN
                IF (typ AND ISFLOAT) <> 0 OR (typ AND ISSTRING) <> 0 THEN typ = 64
            END IF
            IF result = 2 THEN
                IF (typ AND ISFLOAT) = 0 THEN typ = ISFLOAT + 256
            END IF
            IF result = 4 THEN typ = ISSTRING
            IF result = 8 THEN typ = 32
            IF offmode THEN
                IF result <> 8 THEN
                    typ = OFFSETTYPE - ISPOINTER: IF offmode = 2 THEN typ = typ + ISUNSIGNED
                END IF
            END IF
            IF u = 2 AND info$ = "pow2" THEN
                b = oldtyp AND 511
                IF (oldtyp AND ISFLOAT) = 0 THEN
                    IF b > 16 THEN b = 64
                    IF b > 32 THEN b = 256
                    IF b <= 16 THEN b = 32
                END IF
                b2 = newtyp AND 511
                IF newtyp AND ISFLOAT THEN
                    IF b2 > b THEN b = b2
                ELSE
                    b3 = 32
                    IF b2 > 16 THEN b3 = 64
                    IF b2 > 32 THEN b3 = 256
                    IF b3 > b THEN b = b3
                END IF
                typ = ISFLOAT + b
            END IF
            'STEP 3: apply
            d$ = ""
            SELECT CASE u
                CASE 5
                    IF info$ = "-" THEN
                        d$ = IrReg$: q$ = IrPromote$(rq$)
                        rr$ = IrCvt$(rr$, rq$, q$)
                        IrE "neg." + q$ + " " + d$ + " " + rr$: IrT = q$
                    ELSE
                        d$ = IrReg$: q$ = IrPromote$(rq$)
                        rr$ = IrCvt$(rr$, rq$, q$)
                        IrE "not." + q$ + " " + d$ + " " + rr$: IrT = q$
                    END IF
                CASE 1
                    SELECT CASE info$
                        CASE "+": op$ = "add"
                        CASE "-": op$ = "sub"
                        CASE "*": op$ = "mul"
                        CASE "/ ": op$ = "div"
                        CASE "%": op$ = "mod"
                        CASE "^": op$ = "xor"
                        CASE "|": op$ = "or"
                        CASE "&": op$ = "and"
                        CASE ELSE: IrNotSup "operator " + info$: op$ = "add"
                    END SELECT
                    d$ = IrArith$(op$, lr$, lq$, rr$, rq$)
                CASE 2
                    SELECT CASE info$
                        CASE "pow2"
                            lr$ = IrCvt$(lr$, lq$, "f80"): rr$ = IrCvt$(rr$, rq$, "f80")
                            d$ = IrReg$: IrE "pow.f80 " + d$ + " " + lr$ + " " + rr$: IrT = "f80"
                        CASE "qbs_add"
                            d$ = IrReg$: IrE "concat " + d$ + " " + lr$ + " " + rr$: IrT = "str"
                        CASE "qbs_equal": d$ = IrCmp$("eq", lr$, "str", rr$, "str")
                        CASE "qbs_notequal": d$ = IrCmp$("ne", lr$, "str", rr$, "str")
                        CASE "qbs_greaterthan": d$ = IrCmp$("gt", lr$, "str", rr$, "str")
                        CASE "qbs_lessthan": d$ = IrCmp$("lt", lr$, "str", rr$, "str")
                        CASE "qbs_greaterorequal": d$ = IrCmp$("ge", lr$, "str", rr$, "str")
                        CASE "qbs_lessorequal": d$ = IrCmp$("le", lr$, "str", rr$, "str")
                    END SELECT
                CASE 3
                    SELECT CASE info$
                        CASE "==": op$ = "eq"
                        CASE "!=": op$ = "ne"
                        CASE "<": op$ = "lt"
                        CASE ">": op$ = "gt"
                        CASE "<=": op$ = "le"
                        CASE ">=": op$ = "ge"
                    END SELECT
                    d$ = IrCmp$(op$, lr$, lq$, rr$, rq$)
                CASE 4
                    q$ = IrPromote$(lq$)
                    lr$ = IrCvt$(lr$, lq$, q$)
                    d$ = IrReg$: IrE "not." + q$ + " " + d$ + " " + lr$
                    IF info$ = "|" THEN op$ = "or" ELSE op$ = "xor"
                    d$ = IrArith$(op$, d$, q$, rr$, rq$)
            END SELECT
            IF d$ = "" THEN IrNotSup "operator " + o$: d$ = IrI32$(0): IrT = "i32"
            IF offcvi THEN d$ = IrCvt$(d$, IrT, "i64"): IrT = "i64"
            blk(i + 1) = d$: bq(i + 1) = IrT: bty(i + 1) = typ: bop(i + 1) = 0
            i = i + 2
        ELSE
            i = i + 1
        END IF
    LOOP
    IrT = bq(nb)
    IF nb = 1 THEN typ = bty(1)
    IrEval$ = blk(nb)
    id = saveid: currentid = savecur
END FUNCTION

'value of a$ converted to QB type targettyp the way evaluatetotyp$ does
FUNCTION IrEvalTo$ (a$, targettyp AS LONG)
    DIM r$, t AS LONG, tt$
    r$ = IrEval$(a$, t)
    tt$ = IrTy$(targettyp)
    IF targettyp AND ISSTRING THEN tt$ = "str"
    IF (t AND ISSTRING) <> 0 AND tt$ <> "str" THEN IrNotSup "string used as a number"
    IF (t AND ISSTRING) = 0 AND tt$ = "str" THEN IrNotSup "number used as a string"
    r$ = IrCvt$(r$, IrT, tt$)
    IrT = tt$
    IrEvalTo$ = r$
END FUNCTION

'condition (IF/WHILE/...): integer register
FUNCTION IrCond$ (a$)
    DIM r$, t AS LONG, z$, d$
    r$ = IrEval$(a$, t)
    IF IrIsFloat(IrT) THEN
        z$ = IrConst$(IrT, "0")
        d$ = IrReg$: IrE "ne." + IrT + " " + d$ + " " + r$ + " " + z$
        r$ = d$: IrT = "i32"
    END IF
    IrCond$ = r$
END FUNCTION

'================================================================ calls

'passes one argument to parameter type pt (BYREF: address of a variable of the
'same type, otherwise of a temporary holding the converted value)
FUNCTION IrByRefArg$ (e$, pt AS LONG, ptsize AS LONG)
    DIM p$, t AS LONG, st$, tmp$, r$
    IrQuiet = -1
    p$ = IrPlace$(e$, t)
    IrQuiet = 0
    IF pt AND ISARRAY THEN
        IF LEFT$(p$, 1) = "A" THEN IrByRefArg$ = IrAddr$(p$): EXIT FUNCTION
        IrNotSup "expected array argument": IrByRefArg$ = IrConst$("ptr", "0"): EXIT FUNCTION
    END IF
    st$ = IrSTy$(pt, ptsize)
    IF LEN(p$) THEN
        IF LEFT$(p$, 1) <> "A" AND IrPlaceSTy$(p$) = st$ THEN IrByRefArg$ = IrAddr$(p$): EXIT FUNCTION
    END IF
    IF LEFT$(st$, 4) = "udt:" THEN IrNotSup "UDT argument type mismatch"
    r$ = IrEvalTo$(e$, pt)
    'a value passed to a _BIT parameter holds what its bits can
    IF pt AND ISOFFSETINBITS THEN r$ = IrBitWrap$(r$, pt)
    tmp$ = IrTemp$(st$)
    p$ = "V" + CHR$(2) + tmp$ + CHR$(2) + st$
    IrStore p$, r$
    IrByRefArg$ = IrAddr$(p$)
END FUNCTION

'user SUB/FUNCTION call; args$ raw elements joined with CHR$(0) per argument
'DECLARE LIBRARY function/SUB: a QIR call of the symbol name plus "meta extfn name lib ret args"
'(BYREF and _OFFSET arguments are addresses, strings pass their characters); lib$ is "-" for DECLARE LIBRARY,
'"opengl" for the _gl* table of SUB _GL (opengl_methods.bas: internal ccall ids; pointer args/results are i64)
FUNCTION IrExtCall$ (idn AS LONG, nargs AS LONG, lib$)
    DIM k AS LONG, pt AS LONG, ps AS LONG, regs$, d$, nm$, tys$, x$, rt$, ty$
    DIM sv(1 TO 100) AS STRING
    FOR k = 1 TO nargs: sv(k) = IrArgs(k): NEXT
    nm$ = LTRIM$(RTRIM$(removecast$(RTRIM$(ids(idn).callname))))
    FOR k = 1 TO ids(idn).args
        pt = CVL(MID$(ids(idn).arg, k * 4 - 3, 4))
        ps = CVL(MID$(ids(idn).argsize, k * 4 - 3, 4))
        IF k > nargs THEN IrNotSup "missing argument": EXIT FUNCTION
        IF pt AND ISSTRING THEN
            x$ = IrArgAs$(sv(k), "str"): ty$ = "str"
        ELSEIF pt AND ISPOINTER THEN
            x$ = IrByRefArg$(sv(k), pt, ps): ty$ = "ptr"
        ELSE
            ty$ = IrTy$(pt): x$ = IrArgAs$(sv(k), ty$)
        END IF
        regs$ = regs$ + " " + x$: tys$ = tys$ + " " + ty$
    NEXT
    'a variadic function (declared with a last ...): the values after the named arguments
    'with the C default promotions (narrow integers become LONG, SINGLE becomes DOUBLE)
    DIM va AS LONG
    va = INSTR(IrVarArgs, CHR$(1) + nm$ + CHR$(1))
    IF nargs > ids(idn).args AND va = 0 THEN IrNotSup "too many arguments": EXIT FUNCTION
    FOR k = ids(idn).args + 1 TO nargs
        x$ = IrEval$(sv(k), pt)
        ty$ = IrT
        SELECT CASE ty$
            CASE "i8", "u8", "i16", "u16": x$ = IrCvt$(x$, ty$, "i32"): ty$ = "i32"
            CASE "f32": x$ = IrCvt$(x$, ty$, "f64"): ty$ = "f64"
        END SELECT
        regs$ = regs$ + " " + x$
    NEXT
    IF va THEN tys$ = tys$ + " ..."
    IF ids(idn).subfunc = 1 THEN
        k = ids(idn).ret: IF k AND ISPOINTER THEN k = k - ISPOINTER
        IF k AND ISSTRING THEN rt$ = "str" ELSE rt$ = IrTy$(k)
    ELSE
        rt$ = "void"
    END IF
    'DECLARE LIBRARY: the library symbol and library of the DECLARE (recorded at declibjmp1 in qbnex.bas)
    DIM xlib$, p AS LONG, q AS LONG
    xlib$ = lib$
    IF xlib$ = "-" THEN
        p = INSTR(IrLibOf, CHR$(1) + nm$ + CHR$(2))
        IF p THEN
            p = p + LEN(nm$) + 2: q = INSTR(p, IrLibOf, CHR$(2))
            IF q > p THEN nm$ = MID$(IrLibOf, p, q - p)
            p = q + 1: q = INSTR(p, IrLibOf, CHR$(1))
            IF q > p THEN xlib$ = IrHex$(MID$(IrLibOf, p, q - p))
        END IF
    END IF
    IF INSTR(IrExtMeta, "meta extfn " + nm$ + " ") = 0 THEN IrExtMeta = IrExtMeta + "meta extfn " + nm$ + " " + xlib$ + " " + rt$ + tys$ + CHR$(10)
    IF rt$ = "void" THEN
        IrE "call " + nm$ + regs$
    ELSE
        d$ = IrReg$
        IrE "call " + d$ + " " + nm$ + regs$
        IrT = rt$
        IrExtCall$ = d$
    END IF
END FUNCTION

'_OFFSET(e$) where e$ names a SUB/FUNCTION of the program (not a variable, not the
'result variable of the FUNCTION being compiled): its QIR name, else ""; IrProcAddrBad: it
'has a parameter C code cannot pass
FUNCTION IrProcAddrName$ (e$)
    DIM saveid AS idstruct, savecur AS LONG, try AS LONG, nm$, found$, k AS LONG
    IrProcAddrBad = 0
    IF numelements(e$) <> 1 THEN EXIT FUNCTION
    IF ASC(e$) = 34 THEN EXIT FUNCTION
    saveid = id: savecur = currentid
    try = findid(e$)
    DO WHILE try
        IF id.subfunc = 0 THEN found$ = "": EXIT DO 'a variable of that name comes first
        IF id.ccall = 0 AND id.internal_subfunc = 0 THEN
            nm$ = LTRIM$(RTRIM$(removecast$(RTRIM$(id.callname))))
            IF LEFT$(nm$, 5) = "FUNC_" OR LEFT$(nm$, 4) = "SUB_" THEN
                IF nm$ <> LTRIM$(RTRIM$(removecast$(subfunc))) THEN
                    found$ = nm$
                    'C code passes numbers and pointers only: no array, TYPE or STRING * n parameter
                    FOR k = 1 TO id.args
                        IF CVL(MID$(id.arg, k * 4 - 3, 4)) AND (ISARRAY OR ISUDT OR ISFIXEDLENGTH) THEN IrProcAddrBad = -1
                    NEXT
                END IF
            END IF
        END IF
        IF try = 2 THEN findanotherid = 1: try = findid(e$) ELSE try = 0
    LOOP
    IF Error_Happened THEN Error_Happened = 0: Error_Message = "": found$ = ""
    id = saveid: currentid = savecur
    IrProcAddrName$ = found$
END FUNCTION

'DECLARE DYNAMIC LIBRARY "path/name[:version]", and DECLARE LIBRARY with no static
'library or header: is there a shared library the runner can open? Windows probes the
'files qb-ffi's loader tries, in its order (crates/engine/ffi/src/loader.rs,
'candidates_for): a written path first (and that path under System32), then the bare
'name in the program's folder, System32, the Windows folder and each absolute PATH
'folder, never the current directory. API set names (api-ms-*, ext-ms-*) have no file;
'the loader's own search resolves them, so they are accepted. Linux and macOS leave the
'search to the loader at run time (ld.so finds libraries outside /usr/lib, such as the
'multiarch folders, and macOS system libraries are only in the dyld cache), so they
'always accept and a missing library is error 453 at the first call.
FUNCTION IrSharedLibFound% (libpath$, x$, libver$)
    DIM root$, sys$, pd$, pathv$, d$, b$, p AS LONG, q AS LONG
    IF os$ <> "WIN" THEN IrSharedLibFound% = -1: EXIT FUNCTION
    IF LCASE$(LEFT$(x$, 7)) = "api-ms-" OR LCASE$(LEFT$(x$, 7)) = "ext-ms-" THEN IrSharedLibFound% = -1: EXIT FUNCTION
    root$ = ENVIRON$("SYSTEMROOT"): IF root$ = "" THEN root$ = "C:\Windows"
    IF RIGHT$(root$, 1) = "\" OR RIGHT$(root$, 1) = "/" THEN root$ = LEFT$(root$, LEN(root$) - 1)
    sys$ = root$ + "\System32\"
    IF LEN(libpath$) THEN
        IF _FILEEXISTS(libpath$ + x$ + ".dll") OR _FILEEXISTS(sys$ + libpath$ + x$ + ".dll") THEN IrSharedLibFound% = -1: EXIT FUNCTION
    END IF
    'a package's library: copied next to the program when it is built
    IF IrPackageLibFound%(x$) THEN IrSharedLibFound% = -1: EXIT FUNCTION
    pd$ = IrProgramDir$
    IF LEN(pd$) THEN
        IF _FILEEXISTS(pd$ + x$ + ".dll") THEN IrSharedLibFound% = -1: EXIT FUNCTION
    END IF
    IF _FILEEXISTS(sys$ + x$ + ".dll") OR _FILEEXISTS(root$ + "\" + x$ + ".dll") THEN IrSharedLibFound% = -1: EXIT FUNCTION
    pathv$ = ENVIRON$("PATH") + ";"
    p = 1
    DO
        q = INSTR(p, pathv$, ";")
        IF q = 0 THEN EXIT DO
        d$ = LTRIM$(RTRIM$(MID$(pathv$, p, q - p)))
        p = q + 1
        IF LEFT$(d$, 1) = CHR$(34) THEN d$ = MID$(d$, 2)
        IF RIGHT$(d$, 1) = CHR$(34) THEN d$ = LEFT$(d$, LEN(d$) - 1)
        'only folders that do not depend on the current directory, as the loader does
        b$ = LEFT$(d$, 1)
        IF (MID$(d$, 2, 1) = ":" AND (MID$(d$, 3, 1) = "\" OR MID$(d$, 3, 1) = "/") AND UCASE$(b$) >= "A" AND UCASE$(b$) <= "Z") OR b$ = "\" OR b$ = "/" THEN
            DO WHILE RIGHT$(d$, 1) = "\" OR RIGHT$(d$, 1) = "/"
                d$ = LEFT$(d$, LEN(d$) - 1)
            LOOP
            IF _FILEEXISTS(d$ + "\" + x$ + ".dll") THEN IrSharedLibFound% = -1: EXIT FUNCTION
        END IF
    LOOP
END FUNCTION

'Does a package the program imports carry the library x$ (x.dll, libx.so, libx.dylib)?
'IrCopyPackageLibs puts it next to the program, where the runner looks first.
FUNCTION IrPackageLibFound% (x$)
    DIM used$, p AS LONG, e AS LONG, pv$, dir$, idx$, l$, q AS LONG, f AS LONG, b$, k AS LONG
    IF LEN(stdlibPackagesUsed$) < 2 THEN EXIT FUNCTION
    used$ = MID$(stdlibPackagesUsed$, 2)
    p = 1
    DO WHILE p <= LEN(used$)
        e = INSTR(p, used$, "@")
        IF e = 0 THEN EXIT DO
        pv$ = MID$(used$, p, e - p)
        p = e + 1
        dir$ = StdLib_PackageDir$(StdLib_IndexField$(pv$, 1), StdLib_IndexField$(pv$, 2))
        idx$ = StdLib_ReadLines$(dir$ + "index.txt")
        q = 1
        DO WHILE q <= LEN(idx$)
            f = INSTR(q, idx$, CHR$(10))
            l$ = MID$(idx$, q, f - q)
            q = f + 1
            IF StdLib_IndexField$(l$, 1) <> "lib" THEN _CONTINUE
            b$ = LCASE$(StdLib_IndexField$(l$, 2))
            k = _INSTRREV(b$, "/")
            IF k THEN b$ = MID$(b$, k + 1)
            IF b$ = LCASE$(x$) + ".dll" OR b$ = "lib" + LCASE$(x$) + ".so" OR b$ = "lib" + LCASE$(x$) + ".dylib" THEN IrPackageLibFound% = -1: EXIT FUNCTION
        LOOP
    LOOP
END FUNCTION
'Is there a library (or a header) named x$ in folder$, which ends in a separator? The
'names DECLARE [DYNAMIC] LIBRARY looks for: x.dll, libx.so[.ver], libx[.ver].dylib, the
'static ones and the headers, or x$ itself when it names the file.
FUNCTION LibraryFilesInFolder% (folder$, x$, libver$)
    DIM b$, l$
    b$ = folder$ + x$
    l$ = folder$ + "lib" + x$
    IF _FILEEXISTS(b$ + ".dll") OR _FILEEXISTS(l$ + ".so") OR _FILEEXISTS(l$ + ".dylib") OR _FILEEXISTS(b$) THEN LibraryFilesInFolder% = -1: EXIT FUNCTION
    IF _FILEEXISTS(b$ + ".lib") OR _FILEEXISTS(b$ + ".a") OR _FILEEXISTS(b$ + ".o") OR _FILEEXISTS(l$ + ".a") OR _FILEEXISTS(l$ + ".o") THEN LibraryFilesInFolder% = -1: EXIT FUNCTION
    IF _FILEEXISTS(b$ + ".h") OR _FILEEXISTS(b$ + ".hpp") THEN LibraryFilesInFolder% = -1: EXIT FUNCTION
    IF LEN(libver$) THEN
        IF _FILEEXISTS(l$ + ".so." + libver$) OR _FILEEXISTS(l$ + "." + libver$ + ".dylib") THEN LibraryFilesInFolder% = -1
    END IF
END FUNCTION

'The folder a library written with a folder was looked for in: next to the source file for
'a relative one that is not there either, else the folder as written ("" for a bare name).
FUNCTION LibraryFolderShown$ (libpath$, searched$)
    IF LEN(searched$) THEN LibraryFolderShown$ = searched$ ELSE LibraryFolderShown$ = libpath$
END FUNCTION

'"name" not found, and where it was looked for (IrSharedLibFound%'s folders on Windows):
'a library written with a folder in that folder (folder$, next to the source file for a
'relative one), a bare name in the program's folder and the system's folders.
FUNCTION LibraryNotFoundText$ (written$, folder$, x$)
    DIM r$, pd$
    r$ = CHR$(34) + written$ + CHR$(34) + " not found: there is no " + x$ + ".dll in "
    IF LEN(folder$) THEN
        r$ = r$ + folder$
    ELSE
        pd$ = IrProgramDir$
        IF LEN(pd$) THEN r$ = r$ + pd$ + ", "
        r$ = r$ + "System32, the Windows folder or a folder on the PATH"
    END IF
    LibraryNotFoundText$ = r$
END FUNCTION

'The folder the program is written to, which the runner searches first for a library
'named without a path: the folder of -o (relative to the folder the compiler was started
'from), else the source folder. IrFinish picks the output path by the same rules.
FUNCTION IrProgramDir$
    DIM o$
    o$ = outputfile_cmd$
    IF o$ <> "" THEN
        IF IsAbsolutePath%(o$) = 0 THEN o$ = JoinPath$(_STARTDIR$, o$)
        IrProgramDir$ = getfilepath$(o$)
        EXIT FUNCTION
    END IF
    IrProgramDir$ = path.exe$
END FUNCTION

FUNCTION IrUserCall$ (idn AS LONG, nargs AS LONG)
    DIM k AS LONG, pt AS LONG, ps AS LONG, regs$, d$, nm$, rt$
    DIM sv(1 TO 100) AS STRING
    FOR k = 1 TO nargs: sv(k) = IrArgs(k): NEXT
    nm$ = LTRIM$(RTRIM$(removecast$(RTRIM$(ids(idn).callname))))
    IF nm$ = "getpid" THEN
        'DECLARE LIBRARY ... FUNCTION getpid& (the compiler's temp folder lock): the process id
        IrUserCall$ = IrRt$("getpid", "", "i32"): EXIT FUNCTION
    END IF
    IF ids(idn).ccall THEN IrUserCall$ = IrExtCall$(idn, nargs, "-"): EXIT FUNCTION
    FOR k = 1 TO ids(idn).args
        pt = CVL(MID$(ids(idn).arg, k * 4 - 3, 4))
        ps = CVL(MID$(ids(idn).argsize, k * 4 - 3, 4))
        IF k > nargs THEN IrNotSup "missing argument": EXIT FOR
        regs$ = regs$ + " " + IrByRefArg$(sv(k), pt, ps)
    NEXT
    IF ids(idn).subfunc = 1 THEN
        rt$ = IrTy$(ids(idn).ret)
        d$ = IrReg$
        IrE "call " + d$ + " " + nm$ + regs$
        IrT = rt$
    ELSE
        IrE "call " + nm$ + regs$
    END IF
    IrUserCall$ = d$
END FUNCTION

'one numeric/string argument converted to QIR type t$
FUNCTION IrArgAs$ (e$, t$)
    DIM r$, ty AS LONG
    r$ = IrEval$(e$, ty)
    IF t$ = "str" OR IrT = "str" THEN
        IF t$ <> IrT THEN IrNotSup "argument type mismatch"
        IrArgAs$ = r$: EXIT FUNCTION
    END IF
    IrArgAs$ = IrCvt$(r$, IrT, t$)
    IrT = t$
END FUNCTION


'nm$ names an array visible here (no code emitted; IrT kept)
FUNCTION IrIsArrayName% (nm$)
    DIM x$, t AS LONG, keep$
    keep$ = IrT
    IrQuiet = -1: x$ = IrPlace$(nm$ + sp + "(" + sp + ")", t): IrQuiet = 0
    IrT = keep$
    IrIsArrayName% = (LEFT$(x$, 1) = "A")
END FUNCTION
'the fixed expression e$ is a variable or an array element (evaluate gives it ISREFERENCE)
FUNCTION IrIsVarRef% (e$)
    DIM n AS LONG, c AS LONG, i AS LONG, b AS LONG, nm$
    n = numelements(e$)
    nm$ = getelement$(e$, 1)
    c = ASC(nm$)
    IF NOT ((c >= 65 AND c <= 90) OR (c >= 97 AND c <= 122) OR c = 95) THEN EXIT FUNCTION
    IF n = 1 THEN IrIsVarRef% = -1: EXIT FUNCTION
    IF getelement$(e$, 2) <> "(" OR getelement$(e$, n) <> ")" THEN EXIT FUNCTION
    FOR i = 2 TO n - 1
        IF getelement$(e$, i) = "(" THEN b = b + 1
        IF getelement$(e$, i) = ")" THEN b = b - 1
        IF b = 0 THEN EXIT FUNCTION
    NEXT
    'name(...) : an array, not a function call
    IrIsVarRef% = IrIsArrayName%(nm$)
END FUNCTION
'nm$(x): x as a 32-bit value when -2^31 <= x < 0, else as i64
FUNCTION IrRadix32$ (nm$, x$)
    DIM tmp$, l$, c$, r$, d$, y$
    l$ = "~H" + str2$(IrNew)
    tmp$ = IrTemp$("str")
    r$ = IrRt$(nm$, " " + x$, "str"): IrE "store.str " + tmp$ + " " + r$
    c$ = IrReg$: IrE "lt.i64 " + c$ + " " + x$ + " " + IrConst$("i64", "0")
    IrE "jz " + c$ + " " + l$ + ".E"
    c$ = IrReg$: IrE "lt.i64 " + c$ + " " + x$ + " " + IrConst$("i64", "-2147483648")
    IrE "jnz " + c$ + " " + l$ + ".E"
    y$ = IrCvt$(x$, "i64", "u32"): y$ = IrCvt$(y$, "u32", "i64")
    r$ = IrRt$(nm$, " " + y$, "str"): IrE "store.str " + tmp$ + " " + r$
    IrE "label " + l$ + ".E"
    d$ = IrReg$: IrE "load.str " + d$ + " " + tmp$
    IrT = "str"
    IrRadix32$ = d$
END FUNCTION

'HEX$(x) with neg_size 0: negative values take 4, 8 or 16 digits, -1 gives ""
FUNCTION IrHex64$ (x$)
    DIM tmp$, l$, c$, r$, d$, y$
    l$ = "~H" + str2$(IrNew)
    tmp$ = IrTemp$("str")
    r$ = IrRt$("HEX$", " " + x$, "str"): IrE "store.str " + tmp$ + " " + r$
    c$ = IrReg$: IrE "lt.i64 " + c$ + " " + x$ + " " + IrConst$("i64", "0")
    IrE "jz " + c$ + " " + l$ + ".E"
    c$ = IrReg$: IrE "lt.i64 " + c$ + " " + x$ + " " + IrConst$("i64", "-1")
    IrE "jnz " + c$ + " " + l$ + ".A"
    IrE "store.str " + tmp$ + " " + IrConstStr$("")
    IrE "jmp " + l$ + ".E"
    IrE "label " + l$ + ".A"
    c$ = IrReg$: IrE "lt.i64 " + c$ + " " + x$ + " " + IrConst$("i64", "-32768")
    IrE "jnz " + c$ + " " + l$ + ".B"
    y$ = IrCvt$(x$, "i64", "u16"): y$ = IrCvt$(y$, "u16", "i64")
    r$ = IrRt$("HEX$", " " + y$, "str"): IrE "store.str " + tmp$ + " " + r$
    IrE "jmp " + l$ + ".E"
    IrE "label " + l$ + ".B"
    c$ = IrReg$: IrE "lt.i64 " + c$ + " " + x$ + " " + IrConst$("i64", "-2147483648")
    IrE "jnz " + c$ + " " + l$ + ".E"
    y$ = IrCvt$(x$, "i64", "u32"): y$ = IrCvt$(y$, "u32", "i64")
    r$ = IrRt$("HEX$", " " + y$, "str"): IrE "store.str " + tmp$ + " " + r$
    IrE "label " + l$ + ".E"
    d$ = IrReg$: IrE "load.str " + d$ + " " + tmp$
    IrT = "str"
    IrHex64$ = d$
END FUNCTION

' callnames lowered generically (registry argument types; VM: crates/engine/exec/src/v1/display.rs)
FUNCTION IrGenOK% (cn$)
    DIM l$
    l$ = "|"
    l$ = l$ + "qbg_screen|sub_pset|sub_preset|sub_line|sub_circle|sub_paint|"
    l$ = l$ + "qbg_palette|qbg_sub_color|qbg_sub_view|qbg_sub_view_print|qbg_sub_window|func_pmap|"
    l$ = l$ + "func_point|sub_pcopy|sub_draw|sub_cls|qbg_sub_locate|func_screen|"
    l$ = l$ + "sub__dest|sub__source|func__dest|func__source|func__display|func__console|"
    l$ = l$ + "func__newimage|sub__freeimage|func__copyimage|sub__display|sub__autodisplay|func__autodisplay|"
    l$ = l$ + "func__width|func__height|func__pixelsize|func__rgb|func__rgba|func__red|"
    l$ = l$ + "func__green|func__blue|func__alpha|func__rgb32|func__rgba32|func__red32|"
    l$ = l$ + "func__green32|func__blue32|func__alpha32|func__palettecolor|sub__palettecolor|sub_graphics_get|"
    l$ = l$ + "sub_graphics_put|qbsub_width|sub__font|func__font|func__fontwidth|func__fontheight|"
    l$ = l$ + "sub__limit|sub__delay|sub__title|sub__blend|sub__dontblend|sub__glrender|sub__displayorder|"
    l$ = l$ + "sub__setalpha|sub__clearcolor|func__clearcolor|sub__putimage|sub__maptriangle|func__errormessage|"
    l$ = l$ + "func__loadfont|sub__freefont|func__printwidth|func__loadimage|"
    l$ = l$ + "func__freetimer|sub_timer|sub_key|sub__echo|func_lpos|sub__printimage|"
    l$ = l$ + "acos|asin|ceil|sinh|cosh|tanh|func_deg2rad|func_deg2grad|"
    l$ = l$ + "func_rad2deg|func_rad2grad|func_grad2deg|func_grad2rad|func_arcsec|func_arccsc|func_arccot|func_sech|"
    l$ = l$ + "func_csch|func_coth|func_sec|func_csc|func_cot|atan2|hypot|func_pi|"
    l$ = l$ + "func__shl|func__shr|func__setbit|func__resetbit|func__togglebit|func__readbit|func__str_compare|func__str_nc_compare|"
    l$ = l$ + "func__loadmodel|func__meshcube|func__meshplane|sub__meshbegin|sub__meshvertex|sub__meshtriangle|func__meshend|"
    l$ = l$ + "sub__meshcolor|sub__meshtexture|sub__freemesh|sub__draw3d|sub__camera|sub__cameraortho|sub__camerarange|"
    l$ = l$ + "sub__ambient|func__light|sub__lighton|sub__freelight|sub__clear3d|func__gpu3d|sub__depthbuffer|"
    l$ = l$ + "func__shader|func__shadererror|sub__shaderparam|sub__meshshader|sub__freeshader|"
    l$ = l$ + "|"
    l$ = l$ + "func__title|func__keyhit|func__keydown|func__mouseinput|func__mousebutton|func__mousex|func__mousey|func__mousewheel|"
    l$ = l$ + "sub_out|func_inp|sub_wait|func_stick|sub_bload|sub_bsave|"
    l$ = l$ + "sub_strig|func_strig|sub__mousehide|sub__mouseshow|sub_files|"
    l$ = l$ + "asinh|acosh|atanh|func__environcount|func__dir|func__exit|"
    l$ = l$ + "func__blend|func__defaultcolor|func__backgroundcolor|func__printmode|sub__printmode|sub__copypalette|"
    l$ = l$ + "sub__blink|func__blink|sub__controlchr|func__controlchr|sub__stderr|"
    l$ = l$ + "func__clipboard|sub__clipboard|func__clipboardimage|sub__clipboardimage|"
    l$ = l$ + "func_screenwidth|func_screenheight|func__screenx|func__screeny|sub__screenmove|func_windowexists|"
    l$ = l$ + "sub_screenicon|func_screenicon|sub__screenhide|sub__screenshow|func__screenhide|"
    l$ = l$ + "sub__fullscreen|func__fullscreen|func__fullscreensmooth|func__scaledwidth|func__scaledheight|sub__consoletitle|"
    l$ = l$ + "func__capslock|func__numlock|func__scrolllock|sub__capslock|sub__numlock|sub__scrolllock|sub__keyclear|"
    l$ = l$ + "sub__resize|func__resize|func__resizewidth|func__resizeheight|func__hasfocus|func__handle|"
    l$ = l$ + "sub__filedrop|func__filedrop|sub__finishdrop|func__totaldroppedfiles|func__droppedfile|sub__fps|sub__icon|"
    l$ = l$ + "sub__console|sub__allowfullscreen|sub__printstring|sub__mousemove|func__mousemovementx|func__mousemovementy|"
    l$ = l$ + "func__mousepipeopen|sub__mouseinputpipe|sub__mousepipeclose|func__devices|func__device|func__deviceinput|"
    l$ = l$ + "func__button|func__buttonchange|func__axis|func__wheel|func__lastbutton|func__lastaxis|func__lastwheel|"
    l$ = l$ + "sub__mapunicode|func__mapunicode|sub__screenclick|sub__screenprint|func__screenimage|sub_lock|sub_unlock|"
    l$ = l$ + "func__cinp|func__getconsoleinput|sub__console_cursor|sub__consolefont|sub_shell2|sub_shell3|"
    l$ = l$ + "func_fre|func_setmem|func_fileattr|func_ioctl|sub_ioctl|sub_tron|sub_troff|func_pen|sub_pen|sub_com|sub_uevent|"
    IrGenOK% = INSTR(l$, "|" + cn$ + "|") > 0
END FUNCTION

'generic call of registry builtin idn with fixed arguments IrArgs() ("" = omitted)
FUNCTION IrGeneric$ (idn AS LONG, nargs AS LONG, passed AS LONG, isfunc AS LONG)
    DIM cn$, k AS LONG, t AS LONG, r$, x$, p$, nm$, sf$, req AS LONG, j AS LONG, ps AS LONG, d$, t2 AS LONG, q$
    DIM sv(1 TO 32) AS STRING
    FOR k = 1 TO nargs: sv(k) = IrArgs(k): NEXT
    cn$ = RTRIM$(ids(idn).callname)
    sf$ = RTRIM$(ids(idn).specialformat)
    FOR k = 1 TO ids(idn).args
        t = CVL(MID$(ids(idn).arg, k * 4 - 3, 4))
        IF k <= nargs THEN x$ = sv(k) ELSE x$ = ""
        IF t = -3 THEN
            IF x$ = "" THEN IrNotSup cn$ + " without an array": EXIT FUNCTION
            nm$ = getelement$(x$, 1)
            IF getelement$(x$, 2) = "(" AND getelement$(x$, 3) <> ")" THEN
                IrQuiet = -1: p$ = IrPlace$(x$, t2): IrQuiet = 0
            ELSE
                p$ = ""
            END IF
            IrQuiet = -1: q$ = IrPlace$(nm$ + sp + "(" + sp + ")", t2): IrQuiet = 0
            IF LEFT$(q$, 1) <> "A" THEN IrNotSup cn$ + " array argument": EXIT FUNCTION
            d$ = IrAddr$(q$)
            IF LEN(p$) THEN
                r$ = r$ + " " + IrAddr$(p$)
            ELSE
                x$ = IrReg$: IrE "rt " + x$ + " _ARRADDR " + d$: r$ = r$ + " " + x$
            END IF
            r$ = r$ + " " + d$
        ELSEIF t < 0 THEN
            IrNotSup cn$ + " argument kind" + STR$(t): EXIT FUNCTION
        ELSE
            IF t AND ISPOINTER THEN t = t - ISPOINTER
            IF cn$ = "sub_paint" AND k = 3 AND LEN(x$) > 0 THEN
                'PAINT fill: colour, or a tile string (the runtime's sub_paint.s form)
                p$ = IrEval$(x$, t2)
                IF IrT = "str" THEN cn$ = "sub_paint.s": r$ = r$ + " " + p$ ELSE r$ = r$ + " " + IrCvt$(p$, IrT, "u32")
            ELSEIF t AND ISSTRING THEN
                IF LEN(x$) THEN r$ = r$ + " " + IrArgAs$(x$, "str") ELSE r$ = r$ + " " + IrConstStr$("")
            ELSE
                IF LEN(x$) THEN r$ = r$ + " " + IrArgAs$(x$, IrTy$(t)) ELSE r$ = r$ + " " + IrConst$(IrTy$(t), "0")
            END IF
        END IF
    NEXT
    IF LEN(sf$) THEN
        IF isfunc THEN
            'optional arguments are the ones after the '?' marks outside brackets
            req = 0: ps = 0
            FOR j = 1 TO LEN(sf$)
                IF MID$(sf$, j, 1) = "[" THEN EXIT FOR
                IF MID$(sf$, j, 1) = "?" THEN req = req + 1
            NEXT
            FOR k = req + 1 TO nargs
                IF LEN(sv(k)) THEN ps = ps OR (2 ^ (k - req - 1))
            NEXT
            passed = ps
        END IF
        r$ = r$ + " " + IrI32$(passed)
    END IF
    IF cn$ = "func__rgb32" THEN r$ = r$ + " " + IrI32$(nargs) 'the runtime tells the forms apart by argument count
    IF isfunc THEN
        d$ = IrReg$
        IrE "rt " + d$ + " " + cn$ + r$
        t = ids(idn).ret: IF t AND ISPOINTER THEN t = t - ISPOINTER
        IrT = IrTy$(t)
        IrGeneric$ = d$
    ELSE
        IrE "rt " + cn$ + r$
    END IF
END FUNCTION

' " %a %b ..." for raw (fixed) arguments IrArgs() converted to the comma-separated QIR types;
' missing arguments are zero. withpassed: append the flags of the optional arguments given.
FUNCTION IrArgList$ (types$, nargs AS LONG, passed AS LONG, withpassed AS LONG)
    DIM r$, t$, k AS LONG, rest$, p AS LONG
    DIM sv(1 TO 32) AS STRING
    FOR k = 1 TO nargs: sv(k) = IrArgs(k): NEXT
    rest$ = types$ + ","
    k = 0
    DO WHILE LEN(rest$)
        p = INSTR(rest$, ","): t$ = LEFT$(rest$, p - 1): rest$ = MID$(rest$, p + 1)
        k = k + 1
        IF k <= nargs AND LEN(sv(k)) > 0 THEN
            r$ = r$ + " " + IrArgAs$(sv(k), t$)
        ELSEIF t$ = "str" THEN
            r$ = r$ + " " + IrConstStr$("")
        ELSE
            r$ = r$ + " " + IrConst$(t$, "0")
        END IF
    LOOP
    IF withpassed THEN r$ = r$ + " " + IrI32$(passed)
    IrArgList$ = r$
END FUNCTION

FUNCTION IrRt$ (nm$, args$, rt$)
    DIM d$
    IF LEN(rt$) THEN d$ = IrReg$: IrE "rt " + d$ + " " + nm$ + args$: IrT = rt$ ELSE IrE "rt " + nm$ + args$
    IrRt$ = d$
END FUNCTION

'suffix for overloaded numeric builtins chosen by QB type
FUNCTION IrNumSfx$ (t AS LONG)
    IF t AND ISFLOAT THEN
        IF (t AND 511) = 32 THEN IrNumSfx$ = "f32" ELSE IF (t AND 511) = 64 THEN IrNumSfx$ = "f64" ELSE IrNumSfx$ = "f80"
    ELSE
        IF (t AND 511) = 64 AND (t AND ISUNSIGNED) <> 0 THEN IrNumSfx$ = "u64" ELSE IrNumSfx$ = "i64"
    END IF
END FUNCTION

FUNCTION IrCallFunc$ (idn AS LONG, a$, typ AS LONG)
    DIM nargs AS LONG, nm$, r$, t AS LONG, s$, k AS LONG, x$, y$, z$, sx$
    DIM sv(1 TO 100) AS STRING
    nargs = IrSplitArgs(a$)
    FOR k = 1 TO nargs: sv(k) = IrArgs(k): NEXT
    typ = ids(idn).ret
    IF typ AND ISPOINTER THEN typ = typ - ISPOINTER
    IF ids(idn).internal_subfunc = 0 THEN
        FOR k = 1 TO nargs: IrArgs(k) = sv(k): NEXT
        IrCallFunc$ = IrUserCall$(idn, nargs)
        EXIT FUNCTION
    END IF
    IF ids(idn).ccall THEN 'internal ccall = an OpenGL _gl* FUNCTION (opengl_methods.bas)
        FOR k = 1 TO nargs: IrArgs(k) = sv(k): NEXT
        IrCallFunc$ = IrExtCall$(idn, nargs, "opengl")
        EXIT FUNCTION
    END IF
    nm$ = UCASE$(RTRIM$(ids(idn).n)) + RTRIM$(ids(idn).musthave)
    IF IrExtFunc%(nm$, sv(), nargs, typ, r$) THEN GOTO irfdone '_IIF/_TOSTR$ (ir_ext.bas)
    SELECT CASE nm$
        CASE "LEN"
            IrQuiet = -1: x$ = IrPlace$(sv(1), t): IrQuiet = 0
            IF LEN(x$) THEN
                IF (t AND ISSTRING) = 0 THEN
                    IrCallFunc$ = IrI32$(IrSize&(IrPlaceSTy$(x$))): IrT = "i32": EXIT FUNCTION
                END IF
            END IF
            r$ = IrRt$("LEN", " " + IrArgAs$(sv(1), "str"), "i32")
        CASE "LEFT$", "RIGHT$"
            x$ = IrArgAs$(sv(1), "str"): y$ = IrArgAs$(sv(2), "i32")
            r$ = IrRt$(nm$, " " + x$ + " " + y$, "str")
        CASE "MID$"
            x$ = IrArgAs$(sv(1), "str"): y$ = IrArgAs$(sv(2), "i32")
            IF nargs >= 3 THEN
                IF LEN(sv(3)) THEN z$ = IrArgAs$(sv(3), "i32"): r$ = IrRt$("MID$.n", " " + x$ + " " + y$ + " " + z$, "str"): GOTO irfdone
            END IF
            r$ = IrRt$("MID$", " " + x$ + " " + y$, "str")
        CASE "CHR$", "SPACE$"
            r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "i32"), "str")
        CASE "ASC"
            x$ = IrArgAs$(sv(1), "str")
            IF nargs >= 2 THEN
                y$ = IrArgAs$(sv(2), "i32"): r$ = IrRt$("ASC.n", " " + x$ + " " + y$, "i32")
            ELSE
                r$ = IrRt$("ASC", " " + x$, "i32")
            END IF
        CASE "STR$"
            x$ = IrEval$(sv(1), t)
            sx$ = IrNumSfx$(t)
            x$ = IrCvt$(x$, IrT, sx$)
            r$ = IrRt$("STR$." + sx$, " " + x$, "str")
        CASE "VAL"
            'VAL returns _FLOAT (f80) whatever the registry's type says
            r$ = IrRt$("VAL.f80", " " + IrArgAs$(sv(1), "str"), "f80")
        CASE "INSTR", "_INSTRREV"
            IF nargs = 3 THEN
                x$ = IrArgAs$(sv(1), "i32"): y$ = IrArgAs$(sv(2), "str"): z$ = IrArgAs$(sv(3), "str")
                r$ = IrRt$(nm$ + ".n", " " + x$ + " " + y$ + " " + z$, "i32")
            ELSE
                x$ = IrArgAs$(sv(1), "str"): y$ = IrArgAs$(sv(2), "str")
                r$ = IrRt$(nm$, " " + x$ + " " + y$, "i32")
            END IF
        CASE "UCASE$", "LCASE$", "LTRIM$", "RTRIM$", "_TRIM$"
            r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "str"), "str")
        CASE "STRING$"
            x$ = IrArgAs$(sv(1), "i32")
            y$ = IrEval$(sv(2), t)
            IF IrT = "str" THEN
                r$ = IrRt$("STRING$.s", " " + x$ + " " + y$, "str")
            ELSE
                y$ = IrCvt$(y$, IrT, "i32")
                r$ = IrRt$("STRING$", " " + x$ + " " + y$, "str")
            END IF
        CASE "VARPTR$"
            'type code as semantics.bas (func_varptr_helper); the value is snapshotted in DBLOCK
            IrQuiet = -1: y$ = IrPlace$(sv(1), t): IrQuiet = 0
            IF LEN(y$) THEN
                IF IrPlaceSTy$(y$) = "str" THEN
                    'a STRING variable: type 3 and its descriptor (DRAW/PLAY "X")
                    r$ = IrRt$("VARPTR$.s", " " + IrAddr$(y$), "str")
                    GOTO irfdone
                END IF
            END IF
            x$ = IrEval$(sv(1), t)
            sx$ = IrT
            IF sx$ = "str" THEN
                'a string expression (or a fixed-length STRING): its value goes into a
                'temporary STRING, whose descriptor is used, as QBasic does
                z$ = IrTemp$("str")
                IrE "store.str " + z$ + " " + x$
                r$ = IrRt$("VARPTR$.s", " " + IrAddr$("V" + CHR$(2) + z$ + CHR$(2) + "str"), "str")
                GOTO irfdone
            END IF
            k = 0
            IF t AND ISUNSIGNED THEN k = k + 128
            IF t AND ISOFFSETINBITS THEN
                k = k + 64 + (t AND 63)
            ELSEIF t AND ISFLOAT THEN
                IF (t AND 511) = 32 THEN k = k + 4
                IF (t AND 511) = 64 THEN k = k + 8
                IF (t AND 511) = 256 THEN k = k + 6
            ELSE
                IF (t AND 511) = 8 THEN k = k + 1
                IF (t AND 511) = 16 THEN k = k + 2
                IF (t AND 511) = 32 THEN k = k + 20
                IF (t AND 511) = 64 THEN k = k + 5
            END IF
            r$ = IrRt$("VARPTR$", " " + IrI32$(k) + " " + IrCvt$(x$, sx$, "f64"), "str")
        CASE "HEX$", "OCT$", "_BIN$"
            x$ = IrEval$(sv(1), t)
            sx$ = IrT
            IF LEFT$(sx$, 1) = "f" THEN
                'func_*_float: rounded; negative values in LONG range use 32-bit digits
                x$ = IrCvt$(x$, IrT, "i64"): IrT = "i64"
                IF nm$ = "_BIN$" THEN nm$ = "BIN$"
                r$ = IrRadix32$(nm$, x$): GOTO irfdone
            END IF
            IF nm$ = "HEX$" AND (t AND ISOFFSETINBITS) = 0 AND (t AND 511) = 64 AND (t AND ISUNSIGNED) = 0 THEN
                'a 64-bit HEX$ argument that is not a variable gets neg_size 0 (as semantics.bas decides)
                IF IrIsVarRef%(sv(1)) = 0 THEN r$ = IrHex64$(IrCvt$(x$, IrT, "i64")): GOTO irfdone
            END IF
            IF (t AND 511) <= 8 AND (t AND ISFLOAT) = 0 AND nm$ = "HEX$" AND (t AND ISOFFSETINBITS) = 0 THEN
                x$ = IrCvt$(x$, IrT, "u8"): IrT = "u8"
            ELSEIF (t AND 511) <= 16 AND (t AND ISFLOAT) = 0 THEN
                x$ = IrCvt$(x$, IrT, "u16"): IrT = "u16"
            ELSEIF (t AND 511) <= 32 AND (t AND ISFLOAT) = 0 THEN
                x$ = IrCvt$(x$, IrT, "u32"): IrT = "u32"
            END IF
            x$ = IrCvt$(x$, IrT, "i64")
            IF nm$ = "_BIN$" THEN nm$ = "BIN$"
            r$ = IrRt$(nm$, " " + x$, "str")
        CASE "ABS"
            x$ = IrEval$(sv(1), t)
            IF IrIsFloat(IrT) THEN
                r$ = IrRt$("ABS." + IrT, " " + x$, IrT)
            ELSEIF IrT = "u64" THEN
                'an _UNSIGNED _INTEGER64 is its own absolute value (as a signed number
                'a value from 2^63 was negative)
                r$ = x$
            ELSE
                sx$ = IrT: x$ = IrCvt$(x$, IrT, "i64")
                r$ = IrRt$("ABS.i64", " " + x$, "i64")
                r$ = IrCvt$(r$, "i64", sx$): IrT = sx$
            END IF
            typ = t
        CASE "SGN"
            x$ = IrEval$(sv(1), t)
            IF IrIsFloat(IrT) THEN
                IF IrT = "f80" THEN sx$ = "f80" ELSE sx$ = "f64"
                x$ = IrCvt$(x$, IrT, sx$)
                r$ = IrRt$("SGN." + sx$, " " + x$, "i32")
            ELSEIF IrT = "u64" THEN
                'never negative: 0, or 1 for any other value
                r$ = IrReg$: IrE "ne.u64 " + r$ + " " + x$ + " " + IrConst$("u64", "0")
                x$ = IrReg$: IrE "neg.i32 " + x$ + " " + r$: r$ = x$: IrT = "i32"
            ELSE
                x$ = IrCvt$(x$, IrT, "i64")
                r$ = IrRt$("SGN.i64", " " + x$, "i32")
            END IF
        CASE "INT", "FIX"
            x$ = IrEval$(sv(1), t)
            IF IrIsFloat(IrT) THEN
                r$ = IrRt$(nm$ + "." + IrT, " " + x$, IrT)
            ELSE
                r$ = x$
            END IF
            typ = t
        CASE "SQR", "SIN", "COS", "TAN", "ATN", "LOG", "EXP"
            x$ = IrEval$(sv(1), t)
            IF nm$ = "EXP" AND (t AND ISFLOAT) <> 0 AND (t AND 511) = 256 THEN
                'func_exp_float: a _FLOAT keeps its 80 bits (expl), not a DOUBLE's exp
                x$ = IrCvt$(x$, IrT, "f80")
                r$ = IrRt$("EXP.f80", " " + x$, "f80"): IrT = "f80": typ = t
                GOTO irfdone
            END IF
            x$ = IrCvt$(x$, IrT, "f64")
            sx$ = nm$
            IF nm$ = "EXP" AND (t AND ISOFFSETINBITS) = 0 THEN
                'func_exp_single (overflow above 88.03) for SINGLE and <= 16-bit integer arguments
                IF (t AND ISFLOAT) <> 0 AND (t AND 511) = 32 THEN sx$ = "EXP.s"
                IF (t AND ISFLOAT) = 0 AND (t AND 511) <= 16 THEN sx$ = "EXP.s"
            END IF
            r$ = IrRt$(sx$, " " + x$, "f64")
            'QB-like result type: single for <= INTEGER/SINGLE arguments
            IF t AND ISFLOAT THEN
                IF (t AND 511) = 32 THEN r$ = IrCvt$(r$, "f64", "f32"): IrT = "f32"
                IF (t AND 511) = 256 THEN r$ = IrCvt$(r$, "f64", "f80"): IrT = "f80"
                typ = t
            ELSE
                IF (t AND 511) <= 16 THEN
                    r$ = IrCvt$(r$, "f64", "f32"): IrT = "f32": typ = SINGLETYPE - ISPOINTER
                ELSE
                    typ = DOUBLETYPE - ISPOINTER
                END IF
            END IF
        CASE "CINT", "CLNG", "CSNG", "CDBL", "_ROUND"
            'register type = the runtime function's return type (the registry's typ is not always it)
            SELECT CASE nm$
                CASE "CINT": sx$ = "i16"
                CASE "CLNG": sx$ = "i32"
                CASE "CSNG": sx$ = "f32"
                CASE "CDBL": sx$ = "f64"
                CASE ELSE: sx$ = "i64"
            END SELECT
            x$ = IrEval$(sv(1), t)
            r$ = IrCvt$(x$, IrT, sx$): IrT = sx$
        CASE "RND"
            IF nargs >= 1 THEN
                IF LEN(sv(1)) THEN r$ = IrRt$("RND.n", " " + IrArgAs$(sv(1), "f64"), "f32"): GOTO irfdone
            END IF
            r$ = IrRt$("RND", "", "f32")
        CASE "TIMER"
            IF nargs >= 1 THEN
                IF LEN(sv(1)) THEN r$ = IrRt$("TIMER.n", " " + IrArgAs$(sv(1), "f64"), "f64") ELSE r$ = IrRt$("TIMER", "", "f64")
            ELSE
                r$ = IrRt$("TIMER", "", "f64")
            END IF
        CASE "ERR", "ERL", "_ERRORLINE", "FREEFILE", "POS", "CSRLIN"
            IF nm$ = "POS" THEN
                IF nargs >= 1 THEN x$ = IrArgAs$(sv(1), "i32")
            END IF
            r$ = IrRt$(nm$, "", "i32")
        CASE "INKEY$", "COMMAND$", "DATE$", "TIME$"
            IF nm$ = "COMMAND$" AND nargs >= 1 THEN
                IF LEN(sv(1)) THEN r$ = IrRt$("COMMAND$.n", " " + IrArgAs$(sv(1), "i32"), "str"): GOTO irfdone
            END IF
            r$ = IrRt$(nm$, "", "str")
        CASE "ENVIRON$"
            x$ = IrEval$(sv(1), t)
            IF IrT = "str" THEN r$ = IrRt$("ENVIRON$", " " + x$, "str") ELSE r$ = IrRt$("ENVIRON$.n", " " + IrCvt$(x$, IrT, "i32"), "str")
        CASE "EOF"
            r$ = IrRt$("EOF", " " + IrArgAs$(sv(1), "i32"), "i32")
        CASE "LOF", "LOC", "SEEK"
            r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "i32"), "i64")
        CASE "INPUT$"
            x$ = IrArgAs$(sv(1), "i32")
            IF nargs >= 2 THEN
                IF getelement$(sv(2), 1) = "#" THEN sv(2) = getelements$(sv(2), 2, numelements(sv(2)))
                y$ = IrArgAs$(sv(2), "i32")
            ELSE
                y$ = IrI32$(0)
            END IF
            r$ = IrRt$("INPUT$", " " + x$ + " " + y$, "str")
        CASE "_FILEEXISTS", "_DIREXISTS"
            r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "str"), "i32")
        CASE "MKI$": r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "i16"), "str")
        CASE "MKL$": r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "i32"), "str")
        CASE "MKS$", "MKSMBF$": r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "f32"), "str")
        CASE "MKD$", "MKDMBF$": r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "f64"), "str")
        CASE "CVI": r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "str"), "i16")
        CASE "CVL": r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "str"), "i32")
        CASE "CVS", "CVSMBF": r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "str"), "f32")
        CASE "CVD", "CVDMBF": r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "str"), "f64")
        CASE "SHELL", "_SHELLHIDE"
            r$ = IrRt$("SHELL", " " + IrArgAs$(sv(1), "str"), "i32")
        CASE "FRE"
            'FRE(n) or FRE(text$): the string form asks for the string space, as FRE(0) does
            x$ = IrEval$(sv(1), t)
            IF IrT = "str" THEN x$ = IrI32$(0) ELSE x$ = IrCvt$(x$, IrT, "i32")
            r$ = IrRt$("func_fre", " " + x$, "i32")
        CASE "_STRCMP", "_STRICMP"
            x$ = IrArgAs$(sv(1), "str"): y$ = IrArgAs$(sv(2), "str")
            r$ = IrRt$(nm$, " " + x$ + " " + y$, "i32")
        CASE "_DEFLATE$"
            r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "str"), "str")
        CASE "_INFLATE$"
            x$ = IrArgAs$(sv(1), "str")
            IF nargs >= 2 THEN
                IF LEN(sv(2)) THEN r$ = IrRt$("_INFLATE$.n", " " + x$ + " " + IrArgAs$(sv(2), "i64"), "str"): GOTO irfdone
            END IF
            r$ = IrRt$("_INFLATE$", " " + x$, "str")
        CASE "_OPENHOST", "_OPENCLIENT"
            r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "str"), "i32")
        CASE "_OPENCONNECTION", "_CONNECTED"
            r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "i32"), "i32")
        CASE "_CONNECTIONADDRESS$", "_CONNECTIONADDRESS"
            r$ = IrRt$("_CONNECTIONADDRESS$", " " + IrArgAs$(sv(1), "i32"), "str")
        CASE "_SNDOPEN"
            x$ = IrArgAs$(sv(1), "str")
            IF nargs >= 2 THEN y$ = IrArgAs$(sv(2), "str"): z$ = IrI32$(1) ELSE y$ = IrConstStr$(""): z$ = IrI32$(0)
            r$ = IrRt$("_SNDOPEN", " " + x$ + " " + y$ + " " + z$, "i32")
            IF IrTy$(typ) <> "i32" THEN r$ = IrCvt$(r$, "i32", IrTy$(typ)): IrT = IrTy$(typ)
        CASE "_SNDCOPY", "_SNDPLAYING", "_SNDPAUSED"
            r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "i32"), "i32")
            IF IrTy$(typ) <> "i32" THEN r$ = IrCvt$(r$, "i32", IrTy$(typ)): IrT = IrTy$(typ)
        CASE "_SNDLEN", "_SNDGETPOS"
            r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "i32"), "f64")
        CASE "_SNDOPENRAW", "_SNDRATE"
            r$ = IrRt$(nm$, "", "i32")
            IF IrTy$(typ) <> "i32" THEN r$ = IrCvt$(r$, "i32", IrTy$(typ)): IrT = IrTy$(typ)
        CASE "_SNDRAWLEN"
            IF nargs >= 1 THEN
                IF LEN(sv(1)) THEN r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "i32") + " " + IrI32$(1), "f64"): GOTO irfdone
            END IF
            r$ = IrRt$(nm$, " " + IrI32$(0) + " " + IrI32$(0), "f64")
        CASE "PLAY"
            r$ = IrRt$("PLAY.f", " " + IrI32$(0), "i32")
        CASE "VARPTR", "SADD"
            IrQuiet = -1: x$ = IrPlace$(sv(1), t): IrQuiet = 0
            IF x$ = "" THEN IrNotSup nm$ + " argument": r$ = IrI32$(0): IrT = "i32": GOTO irfdone
            IF IrPlaceSTy$(x$) <> "str" AND nm$ = "VARPTR" AND LEFT$(x$, 1) <> "A" THEN
                'the bytes are mirrored in DBLOCK (an array from this element on, see rt/dosx.rs)
                y$ = IrConst$("ptr", "0")
                IF getelement$(sv(1), 2) = "(" THEN
                    IrQuiet = -1: z$ = IrPlace$(getelement$(sv(1), 1) + sp + "(" + sp + ")", t): IrQuiet = 0
                    IF LEFT$(z$, 1) = "A" THEN y$ = IrAddr$(z$)
                END IF
                r$ = IrRt$("VARPTR.n", " " + IrAddr$(x$) + " " + y$ + " " + IrI32$(IrSize&(IrPlaceSTy$(x$))), "i32")
                GOTO irfdone
            END IF
            IF IrPlaceSTy$(x$) <> "str" THEN IrNotSup nm$ + " of a non-STRING variable": r$ = IrI32$(0): IrT = "i32": GOTO irfdone
            IF nm$ = "VARPTR" THEN y$ = "VARPTR.s" ELSE y$ = "SADD"
            r$ = IrRt$(y$, " " + IrAddr$(x$), "i32")
        CASE "VARSEG"
            r$ = IrRt$("VARSEG", "", "i32")
        CASE "PEEK"
            r$ = IrRt$("PEEK", " " + IrArgAs$(sv(1), "i32"), "i32")
        CASE "_CWD$", "_STARTDIR$", "_OS$"
            r$ = IrRt$(nm$, "", "str")
        CASE "_ROUND"
            'qbr of the value as an _INTEGER64
            x$ = IrEval$(sv(1), t)
            r$ = IrCvt$(x$, IrT, "i64"): IrT = "i64"
        CASE "_OFFSET"
            '_OFFSET(name) of a SUB/FUNCTION: a C function pointer that runs it (callback)
            z$ = IrProcAddrName$(sv(1))
            IF LEN(z$) THEN
                r$ = IrReg$: IrE "fnaddr " + r$ + " " + z$: IrT = "u64"
                GOTO irfdone
            END IF
            IrQuiet = -1: x$ = IrPlace$(sv(1), t): IrQuiet = 0
            IF x$ = "" THEN IrNotSup "_OFFSET argument": r$ = IrConst$("u64", "0"): IrT = "u64": GOTO irfdone
            y$ = IrAddr$(x$)
            IF LEFT$(x$, 1) = "A" THEN
                '_OFFSET(a()): the first element (the descriptor reference becomes its data address)
                z$ = IrReg$: IrE "rt " + z$ + " _ARRADDR " + y$
                r$ = IrRt$("_OFFSET.p", " " + z$, "u64")
            ELSEIF IrPlaceSTy$(x$) = "str" THEN
                r$ = IrRt$("_OFFSET.s", " " + y$, "u64")
            ELSE
                r$ = IrRt$("_OFFSET.p", " " + y$, "u64")
            END IF
        CASE "_INCLERRORLINE"
            'line and file come from the "incline" marker of the statement that failed
            r$ = IrRt$(nm$, "", "i32")
        CASE "_INCLERRORFILE$"
            r$ = IrRt$(nm$, "", "str")
        CASE "_COMMANDCOUNT"
            r$ = IrRt$(nm$, "", "i32")
        CASE "_MK$", "_CV"
            t = typname2typ(UCASE$(sv(1)))
            IF t AND ISPOINTER THEN t = t - ISPOINTER
            sx$ = IrTy$(t)
            SELECT CASE sx$
                CASE "i16": z$ = "I"
                CASE "i32": z$ = "L"
                CASE "f32": z$ = "S"
                CASE "f64": z$ = "D"
                CASE "i64": z$ = "i64"
                CASE "i8", "u8", "u16", "u32", "u64", "f80": z$ = "." + sx$
                CASE ELSE: z$ = ""
            END SELECT
            IF z$ = "" THEN IrNotSup nm$ + " of " + sv(1): r$ = IrI32$(0): IrT = "i32": GOTO irfdone
            IF nm$ = "_MK$" THEN
                x$ = IrArgAs$(sv(2), sx$)
                IF z$ = "i64" THEN
                    r$ = IrRt$("_MK$.i64", " " + x$, "str")
                ELSEIF LEFT$(z$, 1) = "." THEN
                    r$ = IrRt$("_MK$" + z$, " " + x$, "str")
                ELSE
                    r$ = IrRt$("MK" + z$ + "$", " " + x$, "str")
                END IF
            ELSE
                x$ = IrArgAs$(sv(2), "str")
                IF z$ = "i64" THEN
                    r$ = IrRt$("_CV.i64", " " + x$, "i64")
                ELSEIF LEFT$(z$, 1) = "." THEN
                    r$ = IrRt$("_CV" + z$, " " + x$, sx$)
                ELSE
                    r$ = IrRt$("CV" + z$, " " + x$, sx$)
                END IF
                typ = t
            END IF
        CASE "_MEMEXISTS", "_MEMGET"
            FOR k = 1 TO nargs: IrArgs(k) = sv(k): NEXT
            r$ = IrMemFunc$(nm$, nargs, typ)
        CASE "LBOUND", "UBOUND"
            IrQuiet = -1: x$ = IrPlace$(sv(1) + sp + "(" + sp + ")", t): IrQuiet = 0
            IF LEFT$(x$, 1) <> "A" THEN IrNotSup nm$ + " argument": r$ = IrI32$(0): IrT = "i32": GOTO irfdone
            IF nargs >= 2 THEN y$ = IrArgAs$(sv(2), "i32") ELSE y$ = IrI32$(1)
            r$ = IrReg$
            IrE LCASE$(nm$) + " " + r$ + " " + IrPart$(x$, 2) + " " + y$
            IrT = "i32"
        CASE ELSE
            IF IrGenOK%(RTRIM$(ids(idn).callname)) THEN
                FOR k = 1 TO nargs: IrArgs(k) = sv(k): NEXT
                r$ = IrGeneric$(idn, nargs, 0, -1)
            ELSE
                IrNotSup "function " + nm$
                r$ = IrI32$(0): IrT = "i32"
            END IF
    END SELECT
    irfdone:
    IF IrT <> IrTy$(typ) AND (typ AND ISSTRING) = 0 THEN
        IF IrT = "str" THEN
            IrNotSup "type of " + nm$
        ELSEIF IrIsFloat(IrT) = 0 OR IrIsFloat(IrTy$(typ)) = 0 OR nm$ = "ABS" OR nm$ = "INT" OR nm$ = "FIX" THEN
            'keep the machine type of the value
        END IF
    END IF
    IrCallFunc$ = r$
END FUNCTION

'================================================================ statements

'assignment: lhs$ fixed target, rhs$ raw expression
'what fixoperationorder$ depends on that an expression can change: the names declared
'so far (an undeclared variable is declared while setrefer evaluates the right side)
FUNCTION IrSymState$
    IrSymState$ = MKL$(idn) + MKL$(HashListNext) + MKL$(subfuncn) + MKL$(constlast) + MKL$(lasttype) + MKL$(linenumber)
END FUNCTION

SUB IrAssign (lhs$, rhs$)
    DIM p$, t AS LONG, r$, e$, st$, t2 AS LONG, q$, held$
    'a(i) = f(): the address of a(i) is taken after f has run. Taken before, it pointed
    'into the old bytes of the array when f changed its size (REDIM), and the value
    'was stored there.
    IrAaddrHeld = "": IrAaddrLater = -1
    p$ = IrPlace$(lhs$, t)
    IrAaddrLater = 0: held$ = IrAaddrHeld: IrAaddrHeld = ""
    IF p$ = "" THEN IrRhsState = "": EXIT SUB
    IF LEN(IrRhsState) <> 0 AND rhs$ = IrRhsSrc THEN
        IF IrRhsState = IrSymState$ THEN e$ = IrRhsFixed: tlayout$ = IrRhsLayout
    END IF
    IrRhsState = ""
    IF LEN(e$) = 0 THEN e$ = fixoperationorder$(rhs$)
    st$ = IrPlaceSTy$(p$)
    IF LEFT$(st$, 4) = "udt:" THEN
        IF LEN(held$) THEN IrE held$
        IF IrMemAssign%(IrAddr$(p$), e$) THEN EXIT SUB
        q$ = IrPlace$(e$, t2)
        IF q$ = "" THEN EXIT SUB
        IF IrUdtHasStr%(st$) THEN
            IrCopyUdt IrAddr$(p$), IrAddr$(q$), st$, 0
        ELSE
            IrE "copy " + IrAddr$(p$) + " " + IrAddr$(q$) + " " + str2$(IrSize&(st$))
        END IF
        EXIT SUB
    END IF
    IF LEFT$(st$, 5) = "fstr:" THEN t = ISSTRING
    r$ = IrEvalTo$(e$, t)
    IF t AND ISOFFSETINBITS THEN r$ = IrBitWrap$(r$, t)
    IF LEN(held$) THEN IrE held$
    IrStore p$, r$
END SUB

'paths a$ and b$ name the same file (a relative one is relative to the folder the
'compiler was started from). File names ignore case on Windows and on macOS (APFS and
'HFS+ are case-insensitive by default), so -o PROG.BAS is prog.bas there.
FUNCTION IrSamePath% (a$, b$)
    DIM x$, y$
    x$ = IrFullPath$(a$): y$ = IrFullPath$(b$)
    IF os$ = "WIN" OR MacOSX THEN x$ = UCASE$(x$): y$ = UCASE$(y$)
    IrSamePath% = (LEN(x$) <> 0 AND x$ = y$)
END FUNCTION

FUNCTION IrFullPath$ (p$)
    DIM x$, d$, f$, i AS LONG, here$
    x$ = p$
    IF x$ = "" THEN EXIT FUNCTION
    IF LEFT$(x$, 1) <> "/" AND LEFT$(x$, 1) <> "\" AND MID$(x$, 2, 1) <> ":" THEN x$ = _STARTDIR$ + pathsep$ + x$
    'the folder as the system names it (.., links, other separators); the name as given
    FOR i = LEN(x$) TO 1 STEP -1
        IF MID$(x$, i, 1) = "/" OR MID$(x$, i, 1) = "\" THEN EXIT FOR
    NEXT
    d$ = LEFT$(x$, i): f$ = MID$(x$, i + 1)
    IF LEN(d$) <> 0 AND _DIREXISTS(d$) <> 0 THEN
        here$ = _CWD$
        CHDIR d$: d$ = _CWD$: CHDIR here$
        IF RIGHT$(d$, 1) <> pathsep$ THEN d$ = d$ + pathsep$
    END IF
    IrFullPath$ = d$ + f$
END FUNCTION

'value r$ (of IrTy$(t)) wrapped to the n bits of a _BIT * n type: masked, sign-extended if signed
FUNCTION IrBitWrap$ (r$, t AS LONG)
    DIM n AS LONG, ty$, m$, x$, s$, y$, k AS LONG, h AS _INTEGER64
    n = t AND 511
    ty$ = IrTy$(t)
    IF n >= 64 THEN IrBitWrap$ = r$: EXIT FUNCTION
    h = 1
    FOR k = 2 TO n: h = h * 2: NEXT 'h = 2^(n-1)
    m$ = IrConst$(ty$, _TRIM$(STR$(h * 2 - 1)))
    x$ = IrReg$: IrE "and." + ty$ + " " + x$ + " " + r$ + " " + m$
    IF (t AND ISUNSIGNED) = 0 THEN
        s$ = IrConst$(ty$, _TRIM$(STR$(h)))
        y$ = IrReg$: IrE "xor." + ty$ + " " + y$ + " " + x$ + " " + s$
        x$ = IrReg$: IrE "sub." + ty$ + " " + x$ + " " + y$ + " " + s$
    END IF
    IrBitWrap$ = x$
END FUNCTION

'PRINT item: a fixed string expression
SUB IrPrintStr (ch$, e$)
    DIM r$, u$, t AS LONG
    u$ = UCASE$(getelement$(e$, 1))
    IF (u$ = "TAB" OR u$ = "SPC") AND getelement$(e$, 2) = "(" AND getelement$(e$, numelements(e$)) = ")" THEN
        'TAB(n) / SPC(n): position-dependent, not a string value
        r$ = IrEval$(getelements$(e$, 3, numelements(e$) - 1), t)
        r$ = IrCvt$(r$, IrT, "i64")
        IrE "rt PRINT" + u$ + " " + IrI32$(VAL(ch$)) + " " + r$
        EXIT SUB
    END IF
    r$ = IrEvalTo$(e$, ISSTRING)
    IrE "rt PRINTS " + IrI32$(VAL(ch$)) + " " + r$
END SUB

SUB IrRtCh (nm$, ch$)
    IrE "rt " + nm$ + " " + IrI32$(VAL(ch$))
END SUB

'PRINT USING item (fixed expression)
SUB IrUsingItem (e$)
    DIM r$, t AS LONG, sx$
    r$ = IrEval$(e$, t)
    IF t AND ISSTRING THEN
        IrE "rt USINGS " + r$
    ELSE
        sx$ = IrNumSfx$(t)
        r$ = IrCvt$(r$, IrT, sx$)
        IrE "rt USINGN." + sx$ + " " + r$
    END IF
END SUB

'ON expr GOTO/GOSUB
SUB IrOnStart (e$)
    DIM r$
    r$ = IrEvalTo$(e$, LONGTYPE - ISPOINTER)
    IrFix3 = IrTemp$("i32")
    IrE "store.i32 " + IrFix3 + " " + r$
END SUB

SUB IrOnItem (g AS LONG, ln AS LONG, l$, u$)
    DIM x$, c$
    x$ = IrReg$: IrE "load.i32 " + x$ + " " + IrFix3
    c$ = IrCmp$("eq", x$, "i32", IrI32$(ln), "i32")
    IF g THEN
        IrE "jz " + c$ + " ~O" + u$ + "." + str2$(ln)
        IrE "gosub " + IrLbl$(l$)
        IrE "jmp ~O" + u$ + ".S"
        IrE "label ~O" + u$ + "." + str2$(ln)
    ELSE
        IrE "jnz " + c$ + " " + IrLbl$(l$)
    END IF
END SUB

SUB IrOnEnd (g AS LONG, u$)
    DIM x$, c$
    x$ = IrReg$: IrE "load.i32 " + x$ + " " + IrFix3
    c$ = IrCmp$("lt", x$, "i32", IrI32$(0), "i32")
    IrE "jz " + c$ + " ~O" + u$ + ".S"
    IrE "error " + IrI32$(5)
    IrE "label ~O" + u$ + ".S"
END SUB

'READ target (fixed)
SUB IrRead (e$)
    DIM p$, t AS LONG, rt$, d$
    p$ = IrPlace$(e$, t)
    IF p$ = "" THEN EXIT SUB
    rt$ = IrRegOf$(IrPlaceSTy$(p$))
    d$ = IrReg$
    IrE "read." + rt$ + " " + d$
    IF t AND ISOFFSETINBITS THEN d$ = IrBitWrap$(d$, t)
    IrStore p$, d$
    IF rt$ <> "str" THEN IrE "rt READCHK"
END SUB

'DIM/REDIM statement for id idn; elements$ raw bounds ("" = not an array)
SUB IrDimStmt (idn0 AS LONG, elements$, redimopt AS LONG, vn$, sy0$)
    DIM nm$, k$, aid AS LONG, p$, t AS LONG, saveid AS idstruct, savecur AS LONG, vs$
    aid = idn0
    IF aid >= 1 AND aid <= idn THEN
        IF ids(aid).arraytype = 0 AND LEN(elements$) THEN aid = 0
    ELSE
        aid = 0
    END IF
    'bounds that name another array (REDIM _PRESERVE a(UBOUND(b))) leave currentid on that
    'array once dim2 has evaluated them: only trust currentid when its name is this statement's
    IF aid THEN
        IF UCASE$(RTRIM$(ids(aid).n)) <> UCASE$(vn$) THEN aid = 0
    END IF
    'DIM [SHARED] name() (elements "?") leaves currentid elsewhere: find the array by name
    IF aid = 0 AND LEN(elements$) > 0 THEN aid = IrFindArrId&(vn$)
    IF LEN(elements$) = 0 OR LEFT$(elements$, 1) = "?" THEN
        IF aid THEN nm$ = IrVar$(aid)
        EXIT SUB
    END IF
    'c%() and c!() share the name c: the statement's type symbol picks the array (currentid
    'can be the other one when REDIM c%() follows DIM c%(), c!())
    vs$ = UCASE$(vn$)
    IF LEN(sy0$) THEN
        IF INSTR("$%&!#~`", LEFT$(sy0$, 1)) THEN vs$ = vs$ + sy0$
    END IF
    IF aid <> 0 AND vs$ <> UCASE$(vn$) THEN
        saveid = id: savecur = currentid
        IrQuiet = -1: p$ = IrPlace$(vs$ + sp + "(" + sp + ")", t): IrQuiet = 0
        id = saveid: currentid = savecur
        IF LEFT$(p$, 1) = "A" THEN
            IF IrPart$(p$, 2) <> IrVar$(aid) THEN aid = 0
        END IF
    END IF
    IF aid = 0 THEN
        saveid = id: savecur = currentid
        IrQuiet = -1: p$ = IrPlace$(vs$ + sp + "(" + sp + ")", t): IrQuiet = 0
        IF LEFT$(p$, 1) <> "A" THEN
            'the name came without its type symbol (REDIM of a SHARED array inside a SUB)
            DIM sy$, si AS LONG
            sy$ = "$|%|&|!|#|##|&&|%%|~%|~&|~&&|~%%|%&|~%&|"
            si = 1
            DO WHILE si < LEN(sy$) AND LEFT$(p$, 1) <> "A"
                IrQuiet = -1: p$ = IrPlace$(UCASE$(vn$) + MID$(sy$, si, INSTR(si, sy$, "|") - si) + sp + "(" + sp + ")", t): IrQuiet = 0
                si = INSTR(si, sy$, "|") + 1
            LOOP
        END IF
        id = saveid: currentid = savecur
        IF LEFT$(p$, 1) <> "A" THEN IrNotSup "REDIM of an unknown array": EXIT SUB
        nm$ = IrPart$(p$, 2)
    ELSE
        nm$ = IrVar$(aid)
    END IF
    IF redimopt = 0 AND aid <> 0 THEN
        IF ids(aid).staticarray THEN
            'static array (constant bounds): QBasic allocates it up front, so
            'it exists even where its DIM statement never runs. "dims" in the procedure's
            'prologue dimensions it once; ERASE then only clears it (qb-exec)
            DIM saved$
            IrFlush
            saved$ = IrFnBody(IrFnCur): IrFnBody(IrFnCur) = ""
            IrDimArray nm$, elements$, "dims"
            IrFlush
            IrFnPro(IrFnCur) = IrFnPro(IrFnCur) + IrFnBody(IrFnCur)
            IrFnBody(IrFnCur) = saved$
            EXIT SUB
        END IF
    END IF
    k$ = "dim"
    IF redimopt = 1 THEN k$ = "redim"
    IF redimopt = 2 THEN k$ = "redimp"
    IF (dimstatic = 1 OR dimstatic = 2) AND redimopt = 0 THEN
        'STATIC arr(...) inside a SUB/FUNCTION, and DIM inside a SUB ... STATIC (dimstatic 2:
        'its arrays keep their values between calls), is dimensioned by the first call only
        DIM g$, gl$, gx$
        g$ = "$~SD" + str2$(IrNew): gl$ = "~SD" + str2$(IrNew)
        IrHead "static " + g$ + " i32"
        gx$ = IrReg$: IrE "load.i32 " + gx$ + " " + g$
        IrE "jnz " + gx$ + " " + gl$
        IrDimArray nm$, elements$, k$
        IrE "store.i32 " + g$ + " " + IrI32$(1)
        IrE "label " + gl$
        EXIT SUB
    END IF
    IrDimArray nm$, elements$, k$
END SUB

'id of the array named vn$ (no type symbol) visible here: this SUB's own first, then the
'module's (DIM SHARED); 0 = none
FUNCTION IrFindArrId& (vn$)
    DIM i AS LONG, sc$, u$, glob AS LONG
    u$ = UCASE$(vn$)
    FOR i = idn TO 1 STEP -1
        IF ids(i).arraytype THEN
            IF UCASE$(RTRIM$(ids(i).n)) = u$ THEN
                sc$ = RTRIM$(ids(i).insubfunc)
                IF sc$ = RTRIM$(subfunc) THEN IrFindArrId& = i: EXIT FUNCTION
                IF sc$ = "" AND glob = 0 THEN glob = i
            END IF
        END IF
    NEXT
    IrFindArrId& = glob
END FUNCTION

'statement call of a SUB (user or builtin); raw arguments in IrArgs()
SUB IrSubCall (idn AS LONG, nargs AS LONG, passed AS LONG)
    DIM k AS LONG, nm$, x$, y$
    DIM sv(1 TO 100) AS STRING
    FOR k = 1 TO nargs
        IF LEN(IrArgs(k)) AND IrArgs(k) <> "N-LL" THEN sv(k) = fixoperationorder$(IrArgs(k)) ELSE sv(k) = ""
    NEXT
    IF ids(idn).internal_subfunc = 0 THEN
        FOR k = 1 TO nargs: IrArgs(k) = sv(k): NEXT
        x$ = IrUserCall$(idn, nargs)
        EXIT SUB
    END IF
    nm$ = UCASE$(RTRIM$(ids(idn).n)) + RTRIM$(ids(idn).musthave)
    FOR k = 1 TO nargs: IrArgs(k) = sv(k): NEXT
    IF ids(idn).ccall THEN x$ = IrExtCall$(idn, nargs, "opengl"): EXIT SUB 'internal ccall = an OpenGL _gl* SUB / _gluPerspective
    IF IrExtSub%(nm$, sv(), nargs) THEN EXIT SUB '_ASSERT (ir_ext.bas)
    SELECT CASE nm$
        CASE "BEEP": IrE "rt BEEP"
        CASE "SOUND": IrE "rt SOUND" + IrArgList$("f64,f64", nargs, -1, 0)
        CASE "PLAY": IrE "rt PLAY" + IrArgList$("str", nargs, -1, 0)
        CASE "_VOICE", "_SNDCLOSE", "_SNDPLAY", "_SNDPAUSE", "_SNDLOOP", "_SNDSTOP": IrE "rt " + nm$ + IrArgList$("i32", nargs, -1, 0)
        CASE "_ADSR": IrE "rt _ADSR" + IrArgList$("f64,f64,f64,f64,i32", nargs, passed, 1)
        CASE "_WAVE": IrE "rt _WAVE" + IrArgList$("str,i32", nargs, passed, 1)
        CASE "_SNDPLAYCOPY": IrE "rt _SNDPLAYCOPY" + IrArgList$("i32,f64", nargs, passed, 1)
        CASE "_SNDPLAYFILE": IrE "rt _SNDPLAYFILE" + IrArgList$("str,i32,f64", nargs, passed, 1)
        CASE "_SNDVOL": IrE "rt _SNDVOL" + IrArgList$("i32,f32", nargs, -1, 0)
        CASE "_SNDBAL": IrE "rt _SNDBAL" + IrArgList$("i32,f64,f64,f64,i32", nargs, passed, 1)
        CASE "_SNDSETPOS", "_SNDLIMIT": IrE "rt " + nm$ + IrArgList$("i32,f64", nargs, -1, 0)
        CASE "_SNDRAW": IrE "rt _SNDRAW" + IrArgList$("f32,f32,i32", nargs, passed, 1)
        CASE "_SNDRAWDONE": IrE "rt _SNDRAWDONE" + IrArgList$("i32", nargs, passed, 1)
        CASE "_DELAY"
            'wait in steps with a back edge, so ON TIMER handlers run during the delay
            x$ = IrReg$: IrE "rt " + x$ + " DELAYBEGIN " + IrArgAs$(sv(1), "f64")
            y$ = "~Y" + str2$(IrNew)
            IrE "label " + y$
            z$ = IrReg$: IrE "rt " + z$ + " DELAYSTEP " + x$
            IrE "jz " + z$ + " " + y$ + ".E"
            IrE "jmp " + y$
            IrE "label " + y$ + ".E"
        CASE "SLEEP"
            'SLEEP seconds (0 or none: until a key is pressed)
            IF passed AND 1 THEN
                IrE "rt SLEEP " + IrArgAs$(sv(1), "i32")
            ELSE
                IrE "rt SLEEP " + IrI32$(0)
            END IF
        CASE "POKE"
            x$ = IrArgAs$(sv(1), "i32"): y$ = IrArgAs$(sv(2), "i32")
            IrE "rt POKE " + x$ + " " + y$
        CASE "OPEN", "CLOSE", "RESET", "NAME", "SEEK", "GET", "PUT", "LINE", "INPUT", "WRITE", "PRINT", "_MEMCOPY", "_MEMFREE", "_MEMFILL", "_MEMPUT", "_MEMGET", "DEF", "FIELD"
            'lowered by IrStmtEnd (graphics LINE/GET/PUT: generic call)
            IF IrGenOK%(RTRIM$(ids(idn).callname)) THEN x$ = IrGeneric$(idn, nargs, passed, 0)
        CASE "ERROR"
            IrE "error " + IrArgAs$(sv(1), "i32")
        CASE "RANDOMIZE"
            IF passed = 3 THEN
                IrE "rt RANDOMIZEUSING " + IrArgAs$(sv(1), "f64")
            ELSEIF passed = 1 THEN
                IrE "rt RANDOMIZE " + IrArgAs$(sv(1), "f64")
            ELSE
                'QBasic asks for the seed
                IrE "rt INPUTPROMPT " + IrConstStr$("Random-number seed (-32768 to 32767)? ") + " " + IrI32$(0)
                x$ = IrRt$("INPUTITEM.n", " " + IrI32$(0), "f64")
                IrE "rt RANDOMIZE " + x$
            END IF
        CASE "KILL", "MKDIR", "RMDIR", "CHDIR", "ENVIRON"
            IrE "rt " + nm$ + " " + IrArgAs$(sv(1), "str")
        CASE "SHELL"
            y$ = RTRIM$(ids(idn).callname)
            IF y$ = "sub_shell2" OR y$ = "sub_shell3" THEN
                'SHELL _HIDE / SHELL _DONTWAIT
                x$ = IrGeneric$(idn, nargs, passed, 0)
            ELSEIF nargs = 0 THEN
                IrE "rt SHELLI"
            ELSEIF sv(1) = "" THEN
                IrE "rt SHELLI"
            ELSE
                x$ = IrReg$: IrE "rt " + x$ + " SHELL " + IrArgAs$(sv(1), "str")
            END IF
        CASE "CLEAR"
            'main only (checked by the compiler): restart with fresh variables, continue after it
            k = IrRunTarget&("~CLR" + str2$(IrRunN + 1))
            IrE "rt CLEAR " + IrI32$(k)
            IrE "label ~CLR" + str2$(k)
        CASE "CHAIN"
            x$ = IrArgAs$(sv(1), "str")
            IrChainPut
            IrE "rt CHAIN " + x$
        CASE "TIME$", "DATE$"
            'moves a program-local clock (TIME$, DATE$, TIMER); the OS clock is not set
            IrE "rt " + nm$ + ".set " + IrArgAs$(sv(1), "str")
        CASE ELSE
            IF IrGenOK%(RTRIM$(ids(idn).callname)) THEN
                x$ = IrGeneric$(idn, nargs, passed, 0)
            ELSE
                IrNotSup "statement " + nm$
            END IF
    END SELECT
END SUB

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

'--- FOR: var$ fixed variable, ctyp loop type (a type value), raw start/final/step
SUB IrFor (cid AS LONG, var$, ctyp AS LONG, st$, fi$, sp$)
    DIM p$, t AS LONG, ct$, vv$, ff$, ss$, r$, x$, z$, c$, n$
    p$ = IrPlace$(var$, t)
    IF p$ = "" THEN EXIT SUB
    ct$ = IrTy$(ctyp)
    n$ = str2$(cid)
    vv$ = IrTemp$(ct$): ff$ = IrTemp$(ct$): ss$ = IrTemp$(ct$)
    IrCtlVar(controllevel) = p$ + CHR$(3) + vv$ + CHR$(3) + ff$ + CHR$(3) + ss$ + CHR$(3) + ct$
    r$ = IrEvalTo$(fixoperationorder$(st$), ctyp): IrE "store." + ct$ + " " + vv$ + " " + r$
    r$ = IrEvalTo$(fixoperationorder$(fi$), ctyp): IrE "store." + ct$ + " " + ff$ + " " + r$
    r$ = IrEvalTo$(fixoperationorder$(sp$), ctyp): IrE "store." + ct$ + " " + ss$ + " " + r$
    IrE "jmp ~F" + n$ + ".E"
    IrE "label ~F" + n$ + ".T"
    x$ = IrLoad$(p$)
    x$ = IrCvt$(x$, IrT, ct$)
    r$ = IrReg$: IrE "load." + ct$ + " " + r$ + " " + ss$
    z$ = IrReg$: IrE "add." + ct$ + " " + z$ + " " + r$ + " " + x$
    IrE "store." + ct$ + " " + vv$ + " " + z$
    IrE "label ~F" + n$ + ".E"
    r$ = IrReg$: IrE "load." + ct$ + " " + r$ + " " + vv$
    IrStore p$, IrTrunc$(r$, ct$, IrRegOf$(IrPlaceSTy$(p$)))
    x$ = IrReg$: IrE "load." + ct$ + " " + x$ + " " + ss$
    z$ = IrConst$(ct$, "0")
    c$ = IrReg$: IrE "lt." + ct$ + " " + c$ + " " + x$ + " " + z$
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

'--- SELECT CASE
SUB IrSelect (e$, cid AS LONG)
    DIM r$, t AS LONG, nm$, bid AS LONG
    bid = cid
    IrCtlId(controllevel) = bid: IrCtlPart(controllevel) = 0
    r$ = IrEval$(e$, t)
    nm$ = IrTemp$(IrT)
    IrE "store." + IrT + " " + nm$ + " " + r$
    IrCtlVar(controllevel) = nm$ + CHR$(3) + IrT + CHR$(3) + str2$(t)
END SUB

'CASE: raw text after CASE (comma separated items)
SUB IrCase (raw$, everycase AS LONG, iselse AS LONG)
    DIM bid AS LONG, p AS LONG, nm$, st$, c AS LONG, k AS LONG, it$, acc$, one$, x$, y$, t AS LONG, op$, i AS LONG, n AS LONG, sty AS LONG
    REDIM sv(1 TO 100) AS STRING
    bid = IrCtlId(controllevel): p = IrCtlPart(controllevel)
    nm$ = IrPart$(IrCtlVar(controllevel) + CHR$(3), 1)
    nm$ = LEFT$(IrCtlVar(controllevel), INSTR(IrCtlVar(controllevel), CHR$(3)) - 1)
    st$ = MID$(IrCtlVar(controllevel), LEN(nm$) + 2)
    sty = VAL(MID$(st$, INSTR(st$, CHR$(3)) + 1))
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
        IF INSTR(IrFnDecls(IrFnCur), "|$~SM" + str2$(bid) + "|") = 0 THEN
            IrFnDecls(IrFnCur) = IrFnDecls(IrFnCur) + "|$~SM" + str2$(bid) + "|"
            IrHead "local $~SM" + str2$(bid) + " i32"
        END IF
        x$ = IrI32$(-1): IrE "store.i32 $~SM" + str2$(bid) + " " + x$
    END IF
END SUB

SUB IrEndSelect
    DIM bid AS LONG, p AS LONG
    bid = IrCtlId(controllevel): p = IrCtlPart(controllevel)
    IF p > 0 THEN IrE "label ~S" + str2$(bid) + "." + str2$(p)
    IrE "label ~S" + str2$(bid) + ".E"
END SUB

'--- DIM / REDIM of an array: idn, raw bounds "a TO b, c"
SUB IrDimArray (nm$, e$, kind$)
    DIM c AS LONG, k AS LONG, it$, n AS LONG, i AS LONG, lo$, hi$, regs$, k2 AS LONG
    DIM sv(1 TO 64) AS STRING
    c = IrSplitArgs(e$)
    FOR k = 1 TO c: sv(k) = IrArgs(k): NEXT
    FOR k = 1 TO c
        it$ = sv(k): n = numelements(it$): i = 0
        FOR k2 = 1 TO n
            IF UCASE$(getelement$(it$, k2)) = "TO" THEN i = k2: EXIT FOR
        NEXT
        IF i THEN
            lo$ = IrIndex$(fixoperationorder$(getelements$(it$, 1, i - 1)))
            hi$ = IrIndex$(fixoperationorder$(getelements$(it$, i + 1, n)))
        ELSE
            lo$ = IrConst$("i64", str2$(optionbase))
            hi$ = IrIndex$(fixoperationorder$(it$))
        END IF
        regs$ = regs$ + " " + lo$ + " " + hi$
    NEXT
    IrE kind$ + " " + nm$ + " " + str2$(c) + regs$
END SUB

'Marks the functions the program can reach (IrFnUsed): from main, SUB _GL and the code at
'the end, through every call and _OFFSET(name). The rest is left out of the program: a
'module brings all its procedures, and every one was parsed and compiled at each start.
SUB IrMarkUsed
    DIM size AS LONG, i AS LONG, k AS LONG, n AS LONG, p AS LONG, q AS LONG, part AS LONG, t$, nm$, b$
    REDIM IrFnUsed(1 TO IrFnN) AS LONG
    REDIM todo(1 TO IrFnN) AS LONG
    size = 64
    DO WHILE size < IrFnN * 2: size = size * 2: LOOP
    REDIM slots(0 TO size - 1) AS LONG
    FOR i = 1 TO IrFnN
        k = IrNameHash&(IrFnName(i), size)
        DO WHILE slots(k): k = (k + 1) MOD size: LOOP
        slots(k) = i
        IF i = 1 OR IrFnName(i) = "SUB__GL" OR IrFnName(i) = "SUB_QBNEX_TOPLEVEL_RUNTIME0" THEN
            n = n + 1: todo(n) = i: IrFnUsed(i) = -1
        END IF
    NEXT
    DO WHILE n > 0
        i = todo(n): n = n - 1
        FOR part = 1 TO 4
            'the lines "call [%reg] name ..." and "fnaddr %reg name"
            IF part AND 1 THEN b$ = CHR$(10) + IrFnPro(i) ELSE b$ = CHR$(10) + IrFnBody(i)
            IF part <= 2 THEN t$ = CHR$(10) + "call " ELSE t$ = CHR$(10) + "fnaddr "
            p = INSTR(b$, t$)
            DO WHILE p
                p = p + LEN(t$)
                IF ASC(b$, p) = 37 THEN p = INSTR(p, b$, " ") + 1
                q = p
                DO WHILE ASC(b$, q) > 32: q = q + 1: LOOP
                nm$ = MID$(b$, p, q - p)
                k = IrNameHash&(nm$, size)
                DO WHILE slots(k)
                    IF IrFnName(slots(k)) = nm$ THEN
                        IF IrFnUsed(slots(k)) = 0 THEN n = n + 1: todo(n) = slots(k): IrFnUsed(slots(k)) = -1
                        EXIT DO
                    END IF
                    k = (k + 1) MOD size
                LOOP
                p = INSTR(q, b$, t$)
            LOOP
        NEXT
    LOOP
END SUB

FUNCTION IrNameHash& (nm$, size AS LONG)
    DIM h AS LONG, i AS LONG
    FOR i = 1 TO LEN(nm$): h = (h * 31 + ASC(nm$, i)) AND &HFFFFFF: NEXT
    IrNameHash& = h MOD size
END FUNCTION

'================================================================ packaging

SUB IrFinish (src$, outExe$)
    DIM fh AS INTEGER, i AS LONG, runner$, runnerDir$, front$, outPath$, ir$, r$, q$, z$, l$, top AS LONG
    IrFlush
    IF IrFailMsg <> "" THEN
        PRINT "QIR: unsupported: " + IrFailMsg
        IF ENVIRON$("QBNEX_IR_DEBUG") = "1" THEN PRINT RIGHT$(IrFnBody(IrFnCur), 600)
        SYSTEM 1
    END IF
    ir$ = tmpdir$ + "program.qir"
    fh = FREEFILE
    OPEN ir$ FOR OUTPUT AS #fh
    PRINT #fh, "QIR 1"
    IF LCASE$(RIGHT$(outExe$, 4)) = ".qir" THEN IrEmitText = -1
    IF IrEmitText AND AutoConsoleOnlyActive THEN
        'QIR text is for qb-web: a page has no terminal, so a program that is console-only
        'only because it draws nothing (not $CONSOLE:ONLY) prints on the page's screen
    ELSEIF DEPENDENCY(DEPENDENCY_CONSOLE_ONLY) THEN
        PRINT #fh, "meta console only"
    ELSEIF Console THEN
        PRINT #fh, "meta console"
    END IF
    IF ScreenHide THEN PRINT #fh, "meta screenhide"
    IF JitOff THEN PRINT #fh, "meta jit off"
    'an array used without DIM is name(10): from 1 under OPTION BASE 1 (the run time made it 0 TO 10)
    IF optionbase = 1 THEN PRINT #fh, "meta optionbase 1"
    IF Resize THEN
        '$RESIZE: the user may resize the window; the screen keeps its size, is stretched or smoothed
        IF Resize_Scale = 1 THEN
            PRINT #fh, "meta resize stretch"
        ELSEIF Resize_Scale = 2 THEN
            PRINT #fh, "meta resize smooth"
        ELSE
            PRINT #fh, "meta resize on"
        END IF
    END IF
    PRINT #fh, IrExtMeta;
    IF UseGL THEN
        'SUB _GL: the runner calls this function every frame with a GL context current
        FOR i = 2 TO IrFnN
            IF IrFnName(i) = "SUB__GL" THEN PRINT #fh, "meta glsub SUB__GL"
        NEXT
    END IF
    PRINT #fh, IrMod;
    top = 0
    FOR i = 2 TO IrFnN
        IF IrFnName(i) = "SUB_QBNEX_TOPLEVEL_RUNTIME0" THEN top = i
    NEXT
    IrMarkUsed
    FOR i = 1 TO IrFnN
        IF IrFnUsed(i) = 0 THEN _CONTINUE
        IF IrFnRet(i) <> "" THEN PRINT #fh, "func " + IrFnName(i) + " -> " + IrFnRet(i) ELSE PRINT #fh, "func " + IrFnName(i)
        PRINT #fh, IrFnHead(i);
        PRINT #fh, IrFnPro(i);
        IF i = 1 AND IrRunN > 0 THEN PRINT #fh, IrRunDispatch$;
        PRINT #fh, IrFnBody(i);
        IF i = 1 THEN
            IF top THEN PRINT #fh, "call SUB_QBNEX_TOPLEVEL_RUNTIME0"
            PRINT #fh, "end"
        END IF
        PRINT #fh, "endfunc"
    NEXT
    CLOSE #fh

    IF os$ = "WIN" THEN
        runner$ = "crates\engine\exec\bin\windows\qb-exec.exe"
    ELSEIF MacOSX THEN
        runner$ = "crates/engine/exec/bin/macos/qb-exec"
    ELSE
        runner$ = "crates/engine/exec/bin/linux/qb-exec"
    END IF
    IF _FILEEXISTS(runner$) = 0 AND IrEmitText = 0 AND LCASE$(RIGHT$(outExe$, 4)) <> ".qir" THEN PRINT "QIR: runner not found: " + runner$: SYSTEM 1

    outPath$ = outExe$
    'a relative -o is relative to the folder the compiler was started from (the folder
    'check below looked in the compiler's own folder)
    IF outPath$ <> "" AND IsAbsolutePath%(outPath$) = 0 THEN outPath$ = JoinPath$(_STARTDIR$, outPath$)
    'macOS: -o name.app builds an app bundle, the executable in name.app/Contents/MacOS
    IF MacOSX AND IrEmitText = 0 THEN outPath$ = IrAppBundleExe$(outPath$)
    IF outPath$ <> "" THEN
        IF _DIREXISTS(outPath$) THEN
            PRINT
            PRINT "Can't create output executable - it is a folder: " + outPath$
            SYSTEM 1
        END IF
        r$ = getfilepath$(outPath$)
        IF LEN(r$) THEN
            IF _DIREXISTS(r$) = 0 THEN
                PRINT
                PRINT "Can't create output executable - path not found: " + r$
                SYSTEM 1
            END IF
        END IF
    END IF
    IF outPath$ = "" THEN
        'no -o: next to the source file, where a folder of that name (app/ next to app.bas
        'on Linux and macOS) cannot be replaced either
        outPath$ = path.exe$ + file$ + extension$
        IF _DIREXISTS(outPath$) THEN
            PRINT
            PRINT "Can't create output executable - it is a folder: " + outPath$
            PRINT "Choose another name for the executable with -o <name>"
            SYSTEM 1
        END IF
    END IF

    ' --emit-ir or -o <name>.qir: the QIR text itself (what qb-web runs), no executable
    IF LCASE$(RIGHT$(outPath$, 4)) = ".qir" THEN IrEmitText = -1
    IF IrEmitText THEN
        IF LCASE$(RIGHT$(outPath$, 4)) <> ".qir" THEN
            IF LEN(extension$) THEN
                IF LCASE$(RIGHT$(outPath$, LEN(extension$))) = LCASE$(extension$) THEN outPath$ = LEFT$(outPath$, LEN(outPath$) - LEN(extension$))
            END IF
            'x.exe becomes x.qir on every system
            IF LCASE$(RIGHT$(outPath$, 4)) = ".exe" THEN outPath$ = LEFT$(outPath$, LEN(outPath$) - 4)
            outPath$ = outPath$ + ".qir"
        END IF
        fh = FREEFILE: OPEN ir$ FOR BINARY AS #fh: q$ = SPACE$(LOF(fh)): GET #fh, , q$: CLOSE #fh
        IrPrepareOutput outPath$
        fh = FREEFILE
        OPEN outPath$ FOR BINARY AS #fh
        PUT #fh, , q$
        CLOSE #fh
        IF QuietMode = 0 THEN PRINT: PRINT "QIR written: " + outPath$
        ShowWarningSummary
        IF RunAfterBuild THEN PRINT "Not run: --run starts an executable, and QIR text was written"
        ExitCompilerProcess
    END IF

    'qb prog.bas -o prog.bas replaced the source with the executable; checked before .exe is
    'added too, or on Windows it wrote prog.bas.exe
    IF IrSamePath%(outPath$, sourcefile$) THEN
        PRINT
        PRINT "Can't create output executable - it is the source file: " + outPath$
        SYSTEM 1
    END IF
    'the name's own extension: a folder called app.exe.d does not make prog an .exe
    IF outPath$ <> "" AND UCASE$(RIGHT$(outPath$, 4)) <> ".EXE" AND os$ = "WIN" THEN outPath$ = outPath$ + ".exe"
    IF IrSamePath%(outPath$, sourcefile$) THEN
        PRINT
        PRINT "Can't create output executable - it is the source file: " + outPath$
        SYSTEM 1
    END IF

    ' With the native kit next to the runner, link a standard
    ' executable (rust-lld + qb-native); else the runner with the QIR appended.
    kit$ = LEFT$(runner$, LEN(runner$) - LEN("qb-exec" + extension$)) + "native" + pathsep$ + "kit.txt"
    IF _FILEEXISTS(kit$) THEN
        'the linker writes the file: it is removed after the check, so a failed link leaves none
        IrPrepareOutput outPath$
        KILL outPath$
        'ShellArg$: cmd /c would replace %NAME% in a path (QuotedFilename$ only adds quotes)
        c$ = ShellArg$(runner$) + " build " + ShellArg$(ir$) + " -o " + ShellArg$(outPath$) + " --native-link"
        'cmd /c takes away the first and the last quote of a line with several quoted
        'names: one more pair around the whole line is what it removes
        IF os$ = "WIN" THEN c$ = CHR$(34) + c$ + CHR$(34)
        rc = _SHELLHIDE(c$)
        IF rc = 0 AND _FILEEXISTS(outPath$) THEN
            IrExeResources runner$, outPath$
            IrCopyPackageLibs outPath$
            IF QuietMode = 0 THEN PRINT "QIR: linked " + outPath$: ShowRunHint outPath$
            ShowWarningSummary
            IrRunAfterBuild outPath$
            SYSTEM 0
        END IF
        IF QuietMode = 0 THEN PRINT "QIR: native link failed, writing the runner with the program"
    END IF

    fh = FREEFILE: OPEN ir$ FOR BINARY AS #fh: q$ = SPACE$(LOF(fh)): GET #fh, , q$: CLOSE #fh
    'The front of the executable: the launcher with the runner packed behind it (setup's
    'qb-pack; the launcher unpacks it into a cache folder once), else a copy of the runner.
    'A console-only program that does not use the 3D layer gets the runner built without
    'the GPU back end: it opens no window, so nothing would be drawn on the GPU.
    front$ = runner$
    runnerDir$ = LEFT$(runner$, LEN(runner$) - LEN("qb-exec" + extension$))
    IF _FILEEXISTS(runnerDir$ + "qb-exec.pack") THEN front$ = runnerDir$ + "qb-exec.pack"
    IF DEPENDENCY(DEPENDENCY_CONSOLE_ONLY) AND IrUsesGpu%(q$) = 0 AND _FILEEXISTS(runnerDir$ + "qb-exec-lite.pack") THEN front$ = runnerDir$ + "qb-exec-lite.pack"
    fh = FREEFILE: OPEN front$ FOR BINARY AS #fh: r$ = SPACE$(LOF(fh)): GET #fh, , r$: CLOSE #fh
    'a window program (no $CONSOLE) is a GUI program on Windows, as `qb-exec build` makes
    'it: a console program would open an empty console next to its window
    IF os$ = "WIN" AND DEPENDENCY(DEPENDENCY_CONSOLE_ONLY) = 0 AND Console = 0 THEN IrGuiSubsystem r$
    'the QIR text goes in as a zlib stream (a fifth of its size); the runner inflates it at
    'start-up: <zlib><u64 its length><u64 QIR length>QBNEXIZ0
    z$ = _DEFLATE$(q$)
    IrPrepareOutput outPath$
    fh = FREEFILE
    OPEN outPath$ FOR BINARY AS #fh
    PUT #fh, , r$
    PUT #fh, , z$
    l$ = MKL$(LEN(z$)) + MKL$(0) + MKL$(LEN(q$)) + MKL$(0) + "QBNEXIZ0"
    PUT #fh, , l$
    CLOSE #fh
    IrExeResources runner$, outPath$
    IrCopyPackageLibs outPath$
    IF os$ <> "WIN" THEN SHELL _HIDE "chmod +x " + QuotedFilename$(outPath$)
    IF QuietMode = 0 THEN ShowBuildComplete outPath$ ELSE ShowWarningSummary
    IF HasErrors% = 0 AND compfailed = 0 THEN IrRunAfterBuild outPath$
    ExitCompilerProcess
END SUB

'macOS: for an output path that ends in .app (with or without a slash), makes the bundle's
'folders and returns the path of its executable, name.app/Contents/MacOS/name; AppBundle$ is
'then the bundle. Any other path is returned as it is.
FUNCTION IrAppBundleExe$ (p$)
    DIM b$, nm$, d$
    IrAppBundleExe$ = p$
    b$ = p$
    IF RIGHT$(b$, 1) = "/" THEN b$ = LEFT$(b$, LEN(b$) - 1)
    IF LCASE$(RIGHT$(b$, 4)) <> ".app" OR LEN(b$) <= 4 THEN EXIT FUNCTION
    nm$ = MID$(b$, _INSTRREV(b$, "/") + 1)
    nm$ = LEFT$(nm$, LEN(nm$) - 4)
    IF LEN(nm$) = 0 THEN EXIT FUNCTION
    'the bundle goes into a folder that is there (the check of -o's folder says so otherwise)
    d$ = getfilepath$(b$)
    IF LEN(d$) THEN
        IF _DIREXISTS(d$) = 0 THEN EXIT FUNCTION
    END IF
    IF _FILEEXISTS(b$) THEN EXIT FUNCTION
    ON ERROR GOTO qberror_test
    E = 0
    IF _DIREXISTS(b$) = 0 THEN MKDIR b$
    IF E = 0 AND _DIREXISTS(b$ + "/Contents") = 0 THEN MKDIR b$ + "/Contents"
    IF E = 0 AND _DIREXISTS(b$ + "/Contents/MacOS") = 0 THEN MKDIR b$ + "/Contents/MacOS"
    ON ERROR GOTO qberror
    IF E THEN
        PRINT
        PRINT "Cannot make the app bundle " + b$ + ": its folder is read-only"
        SYSTEM 1
    END IF
    AppBundle$ = b$
    IrAppBundleExe$ = b$ + "/Contents/MacOS/" + nm$
END FUNCTION

'$EXEICON and $VERSIONINFO: the runner writes the icon and the version information into the
'Windows executable as its resource section; the packed runner and the program after it stay
'as they are. A Linux or macOS executable has no place for either: an app bundle and a
'.desktop file carry them instead (IrUnixResources).
SUB IrExeResources (runner$, exe$)
    DIM fh AS LONG, spec$, errf$, c$, rc AS LONG, m$
    IF os$ <> "WIN" THEN IrUnixResources exe$: EXIT SUB
    IF ExeIconSet = 0 AND VersionInfoSet = 0 THEN EXIT SUB
    spec$ = tmpdir$ + "resources.txt"
    errf$ = tmpdir$ + "resources.err"
    fh = FREEFILE
    OPEN spec$ FOR OUTPUT AS #fh
    IF ExeIconSet THEN PRINT #fh, "icon=" + ExeIconPath$
    IF LEN(viFileVersionNum$) THEN PRINT #fh, "FILEVERSION#=" + viFileVersionNum$
    IF LEN(viProductVersionNum$) THEN PRINT #fh, "PRODUCTVERSION#=" + viProductVersionNum$
    IF LEN(viCompanyName$) THEN PRINT #fh, "CompanyName=" + viCompanyName$
    IF LEN(viFileDescription$) THEN PRINT #fh, "FileDescription=" + viFileDescription$
    IF LEN(viFileVersion$) THEN PRINT #fh, "FileVersion=" + viFileVersion$
    IF LEN(viInternalName$) THEN PRINT #fh, "InternalName=" + viInternalName$
    IF LEN(viLegalCopyright$) THEN PRINT #fh, "LegalCopyright=" + viLegalCopyright$
    IF LEN(viLegalTrademarks$) THEN PRINT #fh, "LegalTrademarks=" + viLegalTrademarks$
    IF LEN(viOriginalFilename$) THEN PRINT #fh, "OriginalFilename=" + viOriginalFilename$
    IF LEN(viProductName$) THEN PRINT #fh, "ProductName=" + viProductName$
    IF LEN(viProductVersion$) THEN PRINT #fh, "ProductVersion=" + viProductVersion$
    IF LEN(viComments$) THEN PRINT #fh, "Comments=" + viComments$
    IF LEN(viWeb$) THEN PRINT #fh, "Web=" + viWeb$
    CLOSE #fh
    IF _FILEEXISTS(errf$) THEN KILL errf$
    c$ = ShellArg$(runner$) + " resources " + ShellArg$(exe$) + " " + ShellArg$(spec$) + " 2> " + ShellArg$(errf$)
    'cmd /c takes away the first and the last quote of a line with several quoted names
    rc = _SHELLHIDE(CHR$(34) + c$ + CHR$(34))
    IF rc = 0 THEN EXIT SUB
    m$ = ""
    IF _FILEEXISTS(errf$) THEN
        fh = FREEFILE
        OPEN errf$ FOR INPUT AS #fh
        IF EOF(fh) = 0 THEN LINE INPUT #fh, m$
        CLOSE #fh
    END IF
    IF LEFT$(m$, 9) = "qb-exec: " THEN m$ = MID$(m$, 10)
    IF m$ = "" THEN m$ = "the runner ended with code " + LTRIM$(STR$(rc))
    PRINT
    PRINT "Cannot give " + exe$ + " its icon and version information: " + m$
    IF _FILEEXISTS(exe$) THEN KILL exe$
    SYSTEM 1
END SUB

'$EXEICON and $VERSIONINFO on macOS and Linux. macOS, -o name.app: the bundle gets
'Contents/Info.plist (name, identifier, versions and copyright from $VERSIONINFO) and the
'icon as Contents/Resources/name.icns. Linux, --desktop-file: name.desktop next to the
'program (Name, Comment, Exec, Icon), with the icon as name.png. Otherwise nothing.
SUB IrUnixResources (exe$)
    DIM nm$, ico$, icon$, fh AS LONG, d$, lf$, ver$, short$, id$, title$
    lf$ = CHR$(10)
    nm$ = MID$(exe$, _INSTRREV(exe$, "/") + 1)
    IF ExeIconSet THEN
        fh = FREEFILE: OPEN ExeIconPath$ FOR BINARY AS #fh: ico$ = SPACE$(LOF(fh)): GET #fh, , ico$: CLOSE #fh
    END IF
    title$ = viProductName$
    IF LEN(title$) = 0 THEN title$ = viFileDescription$
    IF LEN(title$) = 0 THEN title$ = nm$
    IF LEN(AppBundle$) THEN
        IF LEN(ico$) THEN
            icon$ = IconIcns$(ico$)
            IF LEN(icon$) THEN
                IF _DIREXISTS(AppBundle$ + "/Contents/Resources") = 0 THEN MKDIR AppBundle$ + "/Contents/Resources"
                IrWriteFile AppBundle$ + "/Contents/Resources/" + nm$ + ".icns", icon$
            ELSEIF QuietMode = 0 THEN
                PRINT "Note: the $EXEICON file has no image of a size macOS uses (16, 32, 64, 128, 256, 512 or 1024 pixels); the app gets no icon"
            END IF
        END IF
        'version numbers: macOS wants up to three numbers (FILEVERSION# 2,3,0,0 is 2.3.0)
        short$ = IrVersionTriple$(viProductVersionNum$)
        IF LEN(short$) = 0 THEN short$ = IrVersionTriple$(viFileVersionNum$)
        IF LEN(short$) = 0 THEN short$ = "1.0"
        ver$ = IrVersionTriple$(viFileVersionNum$)
        IF LEN(ver$) = 0 THEN ver$ = short$
        id$ = IrBundleIdPart$(viCompanyName$)
        IF LEN(id$) = 0 THEN id$ = "org.qbnex.app" ELSE id$ = "com." + id$
        id$ = id$ + "." + IrBundleIdPart$(nm$)
        d$ = "<?xml version=" + CHR$(34) + "1.0" + CHR$(34) + " encoding=" + CHR$(34) + "UTF-8" + CHR$(34) + "?>" + lf$
        d$ = d$ + "<!DOCTYPE plist PUBLIC " + CHR$(34) + "-//Apple//DTD PLIST 1.0//EN" + CHR$(34) + " " + CHR$(34) + "http://www.apple.com/DTDs/PropertyList-1.0.dtd" + CHR$(34) + ">" + lf$
        d$ = d$ + "<plist version=" + CHR$(34) + "1.0" + CHR$(34) + ">" + lf$ + "<dict>" + lf$
        d$ = d$ + IrPlistKey$("CFBundleDevelopmentRegion", "en")
        d$ = d$ + IrPlistKey$("CFBundleExecutable", nm$)
        d$ = d$ + IrPlistKey$("CFBundleIdentifier", id$)
        d$ = d$ + IrPlistKey$("CFBundleInfoDictionaryVersion", "6.0")
        d$ = d$ + IrPlistKey$("CFBundleName", title$)
        d$ = d$ + IrPlistKey$("CFBundleDisplayName", title$)
        d$ = d$ + IrPlistKey$("CFBundlePackageType", "APPL")
        d$ = d$ + IrPlistKey$("CFBundleShortVersionString", short$)
        d$ = d$ + IrPlistKey$("CFBundleVersion", ver$)
        IF LEN(icon$) THEN d$ = d$ + IrPlistKey$("CFBundleIconFile", nm$ + ".icns")
        IF LEN(viLegalCopyright$) THEN d$ = d$ + IrPlistKey$("NSHumanReadableCopyright", viLegalCopyright$)
        IF LEN(viComments$) THEN d$ = d$ + IrPlistKey$("CFBundleGetInfoString", viComments$)
        d$ = d$ + "  <key>NSHighResolutionCapable</key>" + lf$ + "  <true/>" + lf$
        d$ = d$ + "</dict>" + lf$ + "</plist>" + lf$
        IrWriteFile AppBundle$ + "/Contents/Info.plist", d$
        EXIT SUB
    END IF
    IF DesktopFileWanted = 0 THEN EXIT SUB
    IF LEN(ico$) THEN
        icon$ = IconBestPng$(ico$)
        IF LEN(icon$) THEN IrWriteFile exe$ + ".png", icon$
    END IF
    d$ = "[Desktop Entry]" + lf$ + "Type=Application" + lf$
    d$ = d$ + "Name=" + IrDesktopValue$(title$) + lf$
    IF LEN(viFileDescription$) AND viFileDescription$ <> title$ THEN d$ = d$ + "Comment=" + IrDesktopValue$(viFileDescription$) + lf$
    IF LEN(viProductVersion$) THEN d$ = d$ + "X-Version=" + IrDesktopValue$(viProductVersion$) + lf$
    d$ = d$ + "Exec=" + IrDesktopExec$(exe$) + lf$
    IF LEN(icon$) THEN d$ = d$ + "Icon=" + IrDesktopValue$(exe$ + ".png") + lf$
    'a console program opens in a terminal
    IF DEPENDENCY(DEPENDENCY_CONSOLE_ONLY) OR Console THEN d$ = d$ + "Terminal=true" + lf$ ELSE d$ = d$ + "Terminal=false" + lf$
    IrWriteFile exe$ + ".desktop", d$
    SHELL _HIDE "chmod +x " + QuotedFilename$(exe$ + ".desktop")
    IF QuietMode = 0 THEN PRINT "Desktop file: " + exe$ + ".desktop"
END SUB

'writes the bytes d$ as file f$ (replacing it)
SUB IrWriteFile (f$, d$)
    DIM fh AS LONG
    IrPrepareOutput f$
    fh = FREEFILE
    OPEN f$ FOR BINARY AS #fh
    PUT #fh, , d$
    CLOSE #fh
END SUB

'"2,3,0,0" ($VERSIONINFO:FILEVERSION#) as "2.3.0"; "" when it has no number
FUNCTION IrVersionTriple$ (v$)
    DIM r$, p AS LONG, q AS LONG, n AS LONG, part$
    p = 1
    DO WHILE p <= LEN(v$) AND n < 3
        q = INSTR(p, v$, ","): IF q = 0 THEN q = LEN(v$) + 1
        part$ = LTRIM$(RTRIM$(MID$(v$, p, q - p)))
        IF LEN(part$) = 0 THEN EXIT DO
        IF n THEN r$ = r$ + "."
        r$ = r$ + LTRIM$(STR$(VAL(part$)))
        n = n + 1
        p = q + 1
    LOOP
    IrVersionTriple$ = r$
END FUNCTION

'a part of a bundle identifier: letters, digits and - only (other characters become -),
'in lower case
FUNCTION IrBundleIdPart$ (s$)
    DIM r$, i AS LONG, c$
    FOR i = 1 TO LEN(s$)
        c$ = LCASE$(MID$(s$, i, 1))
        IF (c$ >= "a" AND c$ <= "z") OR (c$ >= "0" AND c$ <= "9") THEN r$ = r$ + c$ ELSE r$ = r$ + "-"
    NEXT
    IrBundleIdPart$ = r$
END FUNCTION

'one <key>/<string> pair of Info.plist, the text with & < > escaped
FUNCTION IrPlistKey$ (k$, v$)
    DIM r$, i AS LONG, c$
    FOR i = 1 TO LEN(v$)
        c$ = MID$(v$, i, 1)
        SELECT CASE c$
            CASE "&": r$ = r$ + "&amp;"
            CASE "<": r$ = r$ + "&lt;"
            CASE ">": r$ = r$ + "&gt;"
            CASE ELSE: r$ = r$ + c$
        END SELECT
    NEXT
    IrPlistKey$ = "  <key>" + k$ + "</key>" + CHR$(10) + "  <string>" + r$ + "</string>" + CHR$(10)
END FUNCTION

'a .desktop value: one line, with \ written \\
FUNCTION IrDesktopValue$ (v$)
    DIM r$, i AS LONG, c$
    FOR i = 1 TO LEN(v$)
        c$ = MID$(v$, i, 1)
        IF c$ = "\" THEN
            r$ = r$ + "\\"
        ELSEIF c$ = CHR$(10) OR c$ = CHR$(13) THEN
            r$ = r$ + " "
        ELSE
            r$ = r$ + c$
        END IF
    NEXT
    IrDesktopValue$ = r$
END FUNCTION

'the Exec= value for program path p$: quoted, with " ` $ \ escaped and % doubled, as the
'Desktop Entry specification says
FUNCTION IrDesktopExec$ (p$)
    DIM r$, i AS LONG, c$
    FOR i = 1 TO LEN(p$)
        c$ = MID$(p$, i, 1)
        SELECT CASE c$
            CASE CHR$(34), "`", "$", "\": r$ = r$ + "\" + c$
            CASE "%": r$ = r$ + "%%"
            CASE ELSE: r$ = r$ + c$
        END SELECT
    NEXT
    'a backslash in a .desktop value is itself escaped once more
    IrDesktopExec$ = IrDesktopValue$(CHR$(34) + r$ + CHR$(34))
END FUNCTION

'The native libraries of the installed packages the program imports go next to exe$: a
'DECLARE DYNAMIC LIBRARY of a package module is looked for in the executable's folder first,
'so the program runs there and can be handed on as that folder. A library already there and
'the same is left alone; one in use (the program still running) stops the build.
SUB IrCopyPackageLibs (exe$)
    DIM used$, p AS LONG, e AS LONG, pv$, nm$, v$, dir$, idx$, l$, q AS LONG, f AS LONG
    DIM src$, dst$, out$, a$, b$, fh AS LONG, n AS LONG, libKey$, libNames$, same AS LONG, dup AS LONG
    IF LEN(stdlibPackagesUsed$) < 2 THEN EXIT SUB
    out$ = getfilepath$(exe$)
    used$ = MID$(stdlibPackagesUsed$, 2)
    p = 1
    DO WHILE p <= LEN(used$)
        e = INSTR(p, used$, "@")
        IF e = 0 THEN EXIT DO
        pv$ = MID$(used$, p, e - p)
        p = e + 1
        nm$ = StdLib_IndexField$(pv$, 1): v$ = StdLib_IndexField$(pv$, 2)
        dir$ = StdLib_PackageDir$(nm$, v$)
        idx$ = StdLib_ReadLines$(dir$ + "index.txt")
        q = 1
        DO WHILE q <= LEN(idx$)
            f = INSTR(q, idx$, CHR$(10))
            l$ = MID$(idx$, q, f - q)
            q = f + 1
            IF StdLib_IndexField$(l$, 1) <> "lib" THEN _CONTINUE
            'only a file inside the package folder is copied next to the program
            IF StdLib_PackagePathOk%(StdLib_IndexField$(l$, 2)) = 0 THEN
                PRINT
                PRINT "Package " + nm$ + " " + v$ + " has a damaged index.txt (library path " + StdLib_IndexField$(l$, 2) + "): run  qbit install " + nm$ + "  again"
                SYSTEM 1
            END IF
            src$ = StdLib_PackageFile$(dir$, StdLib_IndexField$(l$, 2))
            IF _FILEEXISTS(src$) = 0 THEN
                PRINT
                PRINT "Package " + nm$ + " " + v$ + " is missing " + src$ + ": run  qbit install " + nm$ + "  again"
                SYSTEM 1
            END IF
            dst$ = out$ + MID$(src$, _INSTRREV(src$, pathsep$) + 1)
            ON ERROR GOTO qberror_test
            E = 0
            fh = FREEFILE: OPEN src$ FOR BINARY AS #fh
            IF E = 0 THEN a$ = SPACE$(LOF(fh)): GET #fh, , a$: CLOSE #fh
            ON ERROR GOTO qberror
            IF E THEN
                PRINT
                PRINT "Cannot read " + src$ + " of package " + nm$ + " " + v$ + ": run  qbit install " + nm$ + "  again"
                SYSTEM 1
            END IF
            libKey$ = CHR$(0) + MID$(src$, _INSTRREV(src$, pathsep$) + 1) + CHR$(0)
            IF os$ = "WIN" THEN libKey$ = UCASE$(libKey$)
            dup = (INSTR(libNames$, libKey$) > 0)
            libNames$ = libNames$ + libKey$
            IF _FILEEXISTS(dst$) THEN
                'a file of another size differs: no need to read it
                same = 0
                fh = FREEFILE: OPEN dst$ FOR BINARY AS #fh
                IF LOF(fh) = LEN(a$) THEN b$ = SPACE$(LOF(fh)): GET #fh, , b$: same = (a$ = b$)
                CLOSE #fh
                b$ = ""
                IF same THEN _CONTINUE
            END IF
            'another package the program uses put a different library of this name there
            IF dup THEN
                PRINT
                PRINT "Two packages the program uses have different libraries named " + MID$(src$, _INSTRREV(src$, pathsep$) + 1) + " (the second is in " + nm$ + " " + v$ + "): only one can go next to the program"
                SYSTEM 1
            END IF
            'a different file of this name is replaced: say so, it may be one of the user's own
            IF _FILEEXISTS(dst$) AND QuietMode = 0 THEN PRINT "Replaced " + dst$ + " with the library of " + nm$ + " " + v$
            IrPrepareOutput dst$
            ON ERROR GOTO qberror_test
            E = 0
            fh = FREEFILE: OPEN dst$ FOR BINARY AS #fh
            IF E = 0 THEN PUT #fh, , a$: CLOSE #fh
            ON ERROR GOTO qberror
            IF E THEN
                PRINT
                PRINT "Cannot write " + dst$ + " (is the disk full?)"
                SYSTEM 1
            END IF
            n = n + 1
        LOOP
    LOOP
    IF n > 0 AND QuietMode = 0 THEN PRINT "Copied the libraries of the packages it uses next to it"
END SUB

'--run: start the executable just built, from the folder qb was started in, and leave with
'its exit code. The build files are closed first, so the build folder is free while it runs.
SUB IrRunAfterBuild (exe$)
    DIM c$, rc AS LONG, k AS LONG
    IF RunAfterBuild = 0 THEN EXIT SUB
    CleanupErrorHandler
    FOR k = 1 TO 255: CLOSE k: NEXT
    CHDIR _STARTDIR$
    c$ = ShellArg$(exe$) + RunArgs$
    IF os$ = "WIN" THEN c$ = CHR$(34) + c$ + CHR$(34)
    IF QuietMode = 0 THEN
        TuiColor 111: PRINT "Running " + exe$ + RunArgsShown$
        TuiDefault: PRINT
    END IF
    'the program writes to the real stdout; qb's own lines stay on stderr
    StdErrForMessages 0
    rc = SHELL(c$)
    StdErrForMessages -1
    IF QuietMode = 0 THEN
        PRINT
        TuiColor 248: PRINT "Program ended, exit code " + LTRIM$(STR$(rc))
        TuiDefault
    END IF
    SYSTEM rc
END SUB

'Removes the old output path$ and creates it empty, so a file that cannot be written (the
'old executable still running, a read-only file or folder) ends the build with a message
'that says so, not with an internal compiler error. A running executable cannot be deleted on
'Windows but can be renamed: it is moved to path$.old (removed by the next build once that
'copy has ended), so a program still open does not stop the build.
SUB IrPrepareOutput (path$)
    DIM fh AS LONG
    ON ERROR GOTO qberror_test
    E = 0
    IF _FILEEXISTS(path$ + ".old") THEN KILL path$ + ".old"
    E = 0
    IF _FILEEXISTS(path$) THEN KILL path$
    IF E <> 0 AND os$ = "WIN" THEN
        IF _FILEEXISTS(path$ + ".old") = 0 THEN E = 0: NAME path$ AS path$ + ".old"
    END IF
    IF E = 0 THEN
        fh = FREEFILE
        OPEN path$ FOR BINARY AS #fh
        IF E = 0 THEN CLOSE #fh
    END IF
    ON ERROR GOTO qberror
    IF E THEN
        PRINT
        PRINT "Cannot write " + path$ + ": the file is in use (is the program still running?), or it or its folder is read-only"
        SYSTEM 1
    END IF
END SUB

'True when the QIR text calls the 3D layer (the _MESH*, _DRAW3D, _CAMERA*, _LIGHT*, _SHADER*
'and _LOADMODEL keywords of crates/engine/exec/src/rt/scene3d.rs, _GPU3D, _DEPTHBUFFER and
'_MAPTRIANGLE): only the runner with the GPU back end draws it. A name is matched by its
'start, so a new keyword of the same family is found too.
FUNCTION IrUsesGpu% (q$)
    DIM l$, n$, p AS LONG, e AS LONG
    l$ = "mesh draw3d camera ambient light clear3d gpu3d shader loadmodel maptriangle depthbuffer freemesh freelight freeshader "
    p = 1
    DO
        e = INSTR(p, l$, " ")
        IF e = 0 THEN EXIT DO
        n$ = MID$(l$, p, e - p)
        'runtime names are func__<name> / sub__<name>; a program's own names are upper case
        IF INSTR(q$, "__" + n$) THEN IrUsesGpu% = -1: EXIT FUNCTION
        p = e + 1
    LOOP
END FUNCTION

'Marks the Windows executable exe$ as a GUI program: the PE subsystem field (3 console,
'2 GUI) is 4 + 20 + 68 bytes after the "PE"+0+0 signature, whose offset is at &H3C.
SUB IrGuiSubsystem (exe$)
    DIM pe AS LONG
    IF LEN(exe$) < &H40 THEN EXIT SUB
    IF LEFT$(exe$, 2) <> "MZ" THEN EXIT SUB
    pe = CVL(MID$(exe$, &H3D, 4))
    IF pe <= 0 OR pe + 94 > LEN(exe$) THEN EXIT SUB
    IF MID$(exe$, pe + 1, 4) <> "PE" + CHR$(0) + CHR$(0) THEN EXIT SUB
    IF CVI(MID$(exe$, pe + 93, 2)) = 3 THEN MID$(exe$, pe + 93, 2) = MKI$(2)
END SUB
