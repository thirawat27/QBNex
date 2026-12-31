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
    REDIM IrFnGui(1 TO 16) AS LONG
    REDIM IrCtlId(0 TO 1000) AS LONG, IrCtlPart(0 TO 1000) AS LONG, IrCtlVar(0 TO 1000) AS STRING
    IrFnN = 1: IrFnName(1) = "main": IrFnCur = 1
    IrMod = "": IrModDecls = "|": IrUdtDone = "|": IrFailMsg = ""
    IrExtMeta = "": IrLibSpec = "": IrLibOf = "": IrPendLL = 0
    IrPendCase$ = "": IrPendEvery = 0: IrPendElse = 0: IrPendCaseOn = 0: IrPendLevel = 0
    IrStmt = "": IrStmtN = 0: IrStmtFirst = "": IrFix = "": IrFix3 = ""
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
    DIM p$, t AS LONG
    p$ = IrPlace$(fixoperationorder$(e$), t)
    IF p$ = "" THEN EXIT SUB
    IF LEFT$(IrPlaceSTy$(p$), 4) = "obj:" THEN Give_Error "An object cannot be passed to another program with COMMON": EXIT SUB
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
    IF LEFT$(st$, 4) = "obj:" THEN Give_Error "An object cannot be passed to another program with COMMON": EXIT SUB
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
        REDIM _PRESERVE IrFnGui(1 TO i) AS LONG
    END IF
    IrFnName(IrFnN) = nm$
    IrFindFn& = IrFnN
END FUNCTION

'called at SUB/FUNCTION (after the return variable exists)
SUB IrBeginFn (nm$, ret$)
    IrFnCur = IrFindFn(nm$)
    IrFnRet(IrFnCur) = ret$
    IrSelfVar = "": IrSelfReg = "": IrObjHold = 0
END SUB

'END SUB / END FUNCTION
SUB IrEndFn
    DIM r$
    IF IrFnCur <= 1 THEN EXIT SUB
    IrE "label ~EXIT"
    IF LEN(IrFnRet(IrFnCur)) THEN
        r$ = IrReg$
        IF LEFT$(IrFnRetVar(IrFnCur), 1) = "&" THEN
            IrFnRetVar(IrFnCur) = MID$(IrFnRetVar(IrFnCur), 2)
            IrE "addr " + r$ + " " + IrFnRetVar(IrFnCur)
            r$ = IrRt$("OBJTAKE", " " + r$, "i64")
        ELSE
            IrE "load." + IrFnRet(IrFnCur) + " " + r$ + " " + IrFnRetVar(IrFnCur)
        END IF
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
    IrLineMark
    IF IrPendLL THEN IrE "rt LASTLINE " + IrI32$(IrPendLL): IrPendLL = 0
END SUB

'the line that the errors of the code after it are reported for
SUB IrLineMark
    IrE "line " + str2$(linenumber)
    'a statement of an $INCLUDE file also names its line there (runtime errors report it);
    'module code moved in front of the first SUB keeps the place it came from
    IF LEN(topLevelHoistSrcFile) THEN
        IrE "incline " + str2$(topLevelHoistSrcLine) + " " + str2$(IrSrcFileIndex&(topLevelHoistSrcFile))
    ELSEIF inclevel > 0 AND topLevelHoistFromMain = 0 THEN
        IF inclinenumber(inclevel) > 0 THEN IrE "incline " + str2$(inclinenumber(inclevel)) + " " + str2$(IrSrcFileIndex&(incname$(inclevel)))
    END IF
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
    IF topLevelHoistIndex THEN
        'the line was moved in front of the first SUB, the DATA after it was not
        ClassSyntax_AppendLine topLevelDataLabels, str2$(topLevelHoistIndex) + ":" + l$
    ELSE
        IrDataLabel l$
    END IF
END SUB

'RESTORE l$ reads the DATA that follows from here on
SUB IrDataLabel (l$)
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
    IF t AND ISUDT THEN
        IF udtxclass(t AND 511) THEN IrSTy$ = "obj:T_" + RTRIM$(udtxname(t AND 511)): EXIT FUNCTION
        IrSTy$ = "udt:" + IrUdt$(t AND 511): EXIT FUNCTION
    END IF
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
            fty$ = IrDecl$(IrSTy$(ft, 0))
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
            IF udtxclass(ft AND 511) THEN IrUdtHasStr% = -1: EXIT FUNCTION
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
        IF IrIsClass%(ft) THEN
            a$ = IrReg$: IrE "padd " + a$ + " " + d$ + " " + IrConst$("i64", str2$(fo))
            b$ = IrReg$: IrE "padd " + b$ + " " + s$ + " " + IrConst$("i64", str2$(fo))
            IrObjUse b$, ft AND 511
            IrE "rt OBJSET " + a$ + " " + b$
        ELSEIF (ft AND ISUDT) <> 0 AND IrUdtHasStr%("udt:T_" + RTRIM$(udtxname(ft AND 511))) THEN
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
        st$ = "array " + IrDecl$(IrSTy$(ids(idn).arraytype, ids(idn).tsize))
    ELSE
        st$ = IrDecl$(IrSTy$(ids(idn).t, ids(idn).tsize))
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
        st$ = "array " + IrDecl$(IrSTy$(ids(idn).arraytype, ids(idn).tsize)) + " byref"
    ELSEIF IrIsClass%(ids(idn).t) THEN
        IrFnDecls(IrFnCur) = IrFnDecls(IrFnCur) + "|" + nm$ + "|"
        IrObjParam idn, nm$
        EXIT SUB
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
    IrHead "local " + nm$ + " " + IrDecl$(st$)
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
    IF LEFT$(st$, 4) = "udt:" OR LEFT$(st$, 4) = "obj:" THEN IrRegOf$ = "": EXIT FUNCTION
    IrRegOf$ = st$
END FUNCTION

FUNCTION IrLoad$ (p$)
    DIM st$, d$
    IF LEFT$(p$, 1) = "A" THEN Give_Error "Expected an element of the array: an array is not a value": IrT = "i32": IrLoad$ = IrI32$(0): EXIT FUNCTION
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
    IF LEFT$(p$, 1) = "A" THEN Give_Error "Expected an element of the array: an array is not a value": EXIT SUB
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
    DIM u AS LONG, e AS LONG, o AS LONG, nm$, base$, boff AS LONG, st$, ft AS LONG, sx$, first AS LONG
    u = u0
    IF udtxclass(u) THEN
        'the object itself is a value: only its fields are looked up in it
        IF getelement$(a$, i) <> "." OR i > n THEN typ = u + ISUDT: IrUdtPlace$ = p$: EXIT FUNCTION
        base$ = IrObjPtr$(p$, u): boff = 0
        st$ = "obj:"
    ELSEIF LEFT$(p$, 1) = "V" THEN
        base$ = IrAddr$(p$): boff = 0
    ELSE
        base$ = IrPart$(p$, 2): boff = VAL(IrPart$(p$, 3))
    END IF
    typ = u + ISUDT
    IF LEN(st$) = 0 THEN st$ = "udt:" + IrUdt$(u)
    DO WHILE i <= n
        IF getelement$(a$, i) <> "." THEN EXIT DO
        IF first <> 0 AND LEFT$(st$, 4) = "obj:" THEN
            base$ = IrObjPtr$("P" + CHR$(2) + base$ + CHR$(2) + str2$(boff) + CHR$(2) + st$, u): boff = 0
        END IF
        first = -1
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
            u = ft AND 511: typ = u + ISUDT: st$ = IrSTy$(ft, 0)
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

'IrSplitArgs& of the bounds or indexes of an array, which are no more than IR_MAX_DIMS
FUNCTION IrDimCount& (a$)
    DIM c AS LONG
    c = IrSplitArgs(a$)
    IF c > IR_MAX_DIMS THEN Give_Error "An array has at most" + STR$(IR_MAX_DIMS) + " dimensions": c = IR_MAX_DIMS
    IrDimCount& = c
END FUNCTION

'element of array idn with raw index elements idx$
FUNCTION IrElemPlace$ (idn AS LONG, idx$, typ AS LONG)
    DIM c AS LONG, k AS LONG, regs$, nm$, d$, at AS LONG, later AS LONG, quiet AS LONG, hold AS LONG
    DIM sv(1 TO IR_MAX_DIMS) AS STRING
    IF LEFT$(ids(idn).n, 12) = "__QBNEX0_AT_" THEN
        'an object as one of another class (class_objects.bas)
        k = IrAaddrLater: IrAaddrLater = 0
        nm$ = IrObjPlace$(idx$)
        IrAaddrLater = k
        typ = ids(idn).arraytype
        IF LEN(nm$) THEN IrElemPlace$ = LEFT$(nm$, _INSTRREV(nm$, CHR$(2))) + IrSTy$(typ, 0)
        EXIT FUNCTION
    END IF
    'the element an assignment stores to (IrAssign): its address is taken after the right
    'side; the indexes (and the elements they read) are evaluated here as before
    later = IrAaddrLater: IrAaddrLater = 0
    nm$ = IrVar$(idn)
    c = IrDimCount&(idx$)
    FOR k = 1 TO c: sv(k) = IrArgs(k): NEXT
    quiet = IrQuiet: IrQuiet = 0 'the indexes are expressions of their own
    hold = IrObjHold: IrObjHold = 0
    FOR k = 1 TO c
        regs$ = regs$ + " " + IrIndex$(sv(k))
    NEXT
    IrQuiet = quiet: IrObjHold = hold
    d$ = IrReg$
    IF later THEN IrAaddrHeld = "aaddr " + d$ + " " + nm$ + regs$ ELSE IrE "aaddr " + d$ + " " + nm$ + regs$
    at = ids(idn).arraytype
    typ = at
    IrElemPlace$ = "P" + CHR$(2) + d$ + CHR$(2) + "0" + CHR$(2) + IrSTy$(at, ids(idn).tsize)
END FUNCTION

'finds the name l2$, which is followed by nextl$: 1 a variable, or an array before "(", 2 a
'function (only with funcs), 0 neither; id and currentid are the ones found
FUNCTION IrFindName% (l2$, nextl$, funcs AS LONG)
    DIM l$, try AS LONG, try_method AS LONG
    FOR try_method = 1 TO 4
        l$ = l2$
        IF try_method = 2 OR try_method = 4 THEN l$ = withdefaultsymbol$(l2$): Error_Happened = 0
        try = findid(l$)
        IF Error_Happened THEN Error_Happened = 0: try = 0
        DO WHILE try
            IF (subfuncn = id.insubfuncn AND try_method <= 2) OR try_method >= 3 THEN
                IF (nextl$ = "(" AND id.arraytype <> 0) OR (nextl$ <> "(" AND id.t <> 0 AND id.subfunc = 0) THEN
                    IrFindName% = 1: EXIT FUNCTION
                END IF
            END IF
            IF funcs <> 0 AND id.subfunc = 1 THEN IrFindName% = 2: EXIT FUNCTION
            try = findnextid&(try, l$)
            IF Error_Happened THEN Error_Happened = 0: try = 0
        LOOP
    NEXT
END FUNCTION

'lvalue at elements i.. of a$; advances i. Returns "" (IrQuiet) or fails if not a variable.
FUNCTION IrPlaceAt$ (a$, i AS LONG, n AS LONG, typ AS LONG)
    DIM l2$, nextl$
    l2$ = getelement$(a$, i)
    IF i < n THEN nextl$ = getelement$(a$, i + 1) ELSE nextl$ = ""
    IF IrFindName%(l2$, nextl$, 0) THEN IrPlaceAt$ = IrPlaceOf$(a$, i, n, typ, currentid): EXIT FUNCTION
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
        IF LEN(p$) = 0 THEN EXIT FUNCTION
        IF LEN(IrAaddrHeld) > 0 AND i <= n AND (typ AND ISUDT) <> 0 THEN
            'the way to the field goes through the object of the element
            IF udtxclass(typ AND 511) THEN IrE IrAaddrHeld: IrAaddrHeld = ""
        END IF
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

'the place the fixed expression e$ names, or "" when e$ is not a variable, an element, a
'field or a whole array. No code is emitted then: the caller evaluates e$ itself, and an
'index such as the f(1) of a(f(1)) + 1 must run once
FUNCTION IrTryPlace$ (e$, typ AS LONG)
    DIM n AS LONG, i AS LONG, quiet AS LONG
    n = numelements(e$): i = 2
    IF n > 1 THEN
        IF getelement$(e$, 2) = "(" THEN i = IrMatch(e$, 2, n) + 1
        DO WHILE i < n
            IF getelement$(e$, i) <> "." THEN EXIT DO
            i = i + 2
        LOOP
        IF i <= n THEN EXIT FUNCTION
    END IF
    quiet = IrQuiet: IrQuiet = -1
    IrTryPlace$ = IrPlace$(e$, typ)
    IrQuiet = quiet
END FUNCTION

'IrTryPlace$ for an argument that may be stored to after the call (IrWriteBack): held$ is
'the line that takes the address of an array element
FUNCTION IrArgPlace$ (e$, typ AS LONG, held$)
    IrAaddrHeld = "": IrAaddrLater = -1
    IrArgPlace$ = IrTryPlace$(e$, typ)
    IrAaddrLater = 0: held$ = IrAaddrHeld: IrAaddrHeld = ""
    IF LEN(held$) THEN IrE held$
END FUNCTION

'an entry of the list back$ of IrWriteBack: register r$, or the temporary tmp$ when it no
'longer holds r$, is stored to the place p$ (held$: see IrArgPlace$)
FUNCTION IrBackItem$ (tmp$, r$, held$, p$)
    IrBackItem$ = tmp$ + CHR$(5) + r$ + CHR$(5) + held$ + CHR$(5) + p$ + CHR$(5)
END FUNCTION

'after a call: the strings it changed go back to the variables they came from (IrT kept)
SUB IrWriteBack (back$)
    DIM i AS LONG, j AS LONG, k AS LONG, keep$, r$, p$, c$, l$, d$
    DIM f(1 TO 4) AS STRING
    keep$ = IrT: i = 1
    DO WHILE i < LEN(back$)
        FOR k = 1 TO 4
            j = INSTR(i, back$, CHR$(5)): f(k) = MID$(back$, i, j - i): i = j + 1
        NEXT
        r$ = f(2): p$ = f(4): l$ = ""
        IF LEN(f(1)) THEN
            l$ = "~W" + str2$(IrNew)
            r$ = IrReg$: IrE "load.str " + r$ + " " + f(1)
            c$ = IrReg$: IrE "ne.str " + c$ + " " + r$ + " " + f(2)
            IrE "jz " + c$ + " " + l$
        END IF
        IF LEN(f(3)) THEN
            'the call may have moved the array (REDIM): the address is taken again
            d$ = IrReg$
            IrE "aaddr " + d$ + MID$(f(3), 7 + LEN(IrPart$(p$, 2)))
            p$ = "P" + CHR$(2) + d$ + CHR$(2) + IrPart$(p$, 3) + CHR$(2) + IrPart$(p$, 4)
        END IF
        IrStore p$, r$
        IF LEN(l$) THEN IrE "label " + l$
    LOOP
    IrT = keep$
END SUB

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
    DIM num$, x AS LONG, f AS LONG, sym$, t$, v AS DOUBLE, u AS _UNSIGNED _INTEGER64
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
        'a number the type cannot hold is written as the bits it has in that type
        u = VAL(num$)
        IF t$ = "u64" THEN
            IF LEFT$(num$, 1) = "-" THEN num$ = LTRIM$(STR$(u))
        ELSEIF LEFT$(num$, 1) <> "-" AND u > 9223372036854775807~&& THEN
            num$ = "-" + LTRIM$(STR$(18446744073709551615~&& - u + 1))
        END IF
    ELSE
        v = VAL(num$)
        IF v >= -2147483648# AND v <= 2147483647# THEN t$ = "i32" ELSE t$ = "i64"
    END IF
    IrT = t$
    IrNumLit$ = IrConst$(t$, num$)
END FUNCTION

FUNCTION IrOperand$ (a$, i AS LONG, n AS LONG, typ AS LONG)
    DIM l$, c AS LONG, r$, p$, nextl$, j AS LONG, idn AS LONG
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
    IF i < n THEN nextl$ = getelement$(a$, i + 1) ELSE nextl$ = ""
    SELECT CASE IrFindName%(l$, nextl$, -1)
        CASE 1
            p$ = IrPlaceOf$(a$, i, n, typ, currentid)
            IF LEN(p$) = 0 THEN IrT = "i32": IrOperand$ = IrI32$(0): EXIT FUNCTION
            r$ = IrLoad$(p$)
            IF typ AND ISFIXEDLENGTH THEN typ = ISSTRING
            IrOperand$ = r$: EXIT FUNCTION
        CASE 2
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
    END SELECT
    IrNotSup "unknown name in expression: " + l$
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

'the value of the operator o$ (NOT or negation) for r$ (of IrT q0$, QB type t); typ: its QB type
FUNCTION IrUnary$ (o$, r$, q0$, t AS LONG, typ AS LONG)
    DIM ltyp AS LONG, rtyp AS LONG, a$, q$, qa$, d$
    ltyp = t: rtyp = t
    typ = operationtype&(o$, ltyp, rtyp)
    a$ = r$: qa$ = q0$
    IF (rtyp AND ISFLOAT) <> (t AND ISFLOAT) THEN a$ = IrCvt$(a$, qa$, IrTy$(rtyp)): qa$ = IrTy$(rtyp)
    d$ = IrReg$: q$ = IrPromote$(qa$)
    a$ = IrCvt$(a$, qa$, q$)
    IF o$ = "NOT" THEN IrE "not." + q$ + " " + d$ + " " + a$ ELSE IrE "neg." + q$ + " " + d$ + " " + a$
    IrT = q$
    IrUnary$ = d$
END FUNCTION

'the value of the operator o$ between l$ (of IrT ql0$ and the QB type typ, which becomes the one of the
'result) and r$ (of IrT qr0$, QB type t)
FUNCTION IrBinary$ (o$, l$, ql0$, r$, qr0$, t AS LONG, typ AS LONG)
    DIM ltyp AS LONG, rtyp AS LONG, a$, qa$, b$, qb$, q$, d$, compared AS LONG, before AS LONG
    ltyp = typ: rtyp = t: before = typ
    a$ = l$: qa$ = ql0$: b$ = r$: qb$ = qr0$
    typ = operationtype&(o$, ltyp, rtyp)
    'two floats are compared in the type both get; other values keep the type they have
    'unless a float becomes an integer or the other way round
    compared = isoperator(o$) = 7 AND (ltyp AND rtyp AND ISFLOAT) <> 0 AND (ltyp AND 511) < 256
    IF compared OR (ltyp AND ISFLOAT) <> (before AND ISFLOAT) THEN a$ = IrCvt$(a$, qa$, IrTy$(ltyp)): qa$ = IrTy$(ltyp)
    IF compared OR (rtyp AND ISFLOAT) <> (t AND ISFLOAT) THEN b$ = IrCvt$(b$, qb$, IrTy$(rtyp)): qb$ = IrTy$(rtyp)

    SELECT CASE o$
        CASE "^"
            a$ = IrCvt$(a$, qa$, "f80"): b$ = IrCvt$(b$, qb$, "f80")
            d$ = IrReg$: IrE "pow.f80 " + d$ + " " + a$ + " " + b$: IrT = "f80"
        CASE "=": d$ = IrCmp$("eq", a$, qa$, b$, qb$)
        CASE "<>": d$ = IrCmp$("ne", a$, qa$, b$, qb$)
        CASE "<": d$ = IrCmp$("lt", a$, qa$, b$, qb$)
        CASE ">": d$ = IrCmp$("gt", a$, qa$, b$, qb$)
        CASE "<=": d$ = IrCmp$("le", a$, qa$, b$, qb$)
        CASE ">=": d$ = IrCmp$("ge", a$, qa$, b$, qb$)
        CASE "+"
            IF typ AND ISSTRING THEN
                d$ = IrReg$: IrE "concat " + d$ + " " + a$ + " " + b$: IrT = "str"
            ELSE
                d$ = IrArith$("add", a$, qa$, b$, qb$)
            END IF
        CASE "-": d$ = IrArith$("sub", a$, qa$, b$, qb$)
        CASE "*": d$ = IrArith$("mul", a$, qa$, b$, qb$)
        CASE "/", "\": d$ = IrArith$("div", a$, qa$, b$, qb$)
        CASE "MOD": d$ = IrArith$("mod", a$, qa$, b$, qb$)
        CASE "AND": d$ = IrArith$("and", a$, qa$, b$, qb$)
        CASE "OR": d$ = IrArith$("or", a$, qa$, b$, qb$)
        CASE "XOR": d$ = IrArith$("xor", a$, qa$, b$, qb$)
        CASE "EQV", "IMP" 'with the bits of the left side reversed: XOR, OR
            q$ = IrPromote$(qa$)
            a$ = IrCvt$(a$, qa$, q$)
            d$ = IrReg$: IrE "not." + q$ + " " + d$ + " " + a$
            IF o$ = "IMP" THEN d$ = IrArith$("or", d$, q$, b$, qb$) ELSE d$ = IrArith$("xor", d$, q$, b$, qb$)
        CASE ELSE: IrNotSup "operator " + o$: d$ = IrI32$(0): IrT = "i32"
    END SELECT
    'an _OFFSET calculated with floats
    IF (typ AND ISOFFSET) <> 0 AND ((ltyp OR rtyp) AND ISFLOAT) <> 0 THEN d$ = IrCvt$(d$, IrT, "i64"): IrT = "i64"
    IrBinary$ = d$
END FUNCTION

FUNCTION IrEval$ (a2$, typ AS LONG)
    DIM n AS LONG, i AS LONG, j AS LONG, nb AS LONG, l$, t AS LONG, r$
    'A block takes at least one element; the fixed 200 stopped long
    'expressions (about 100 terms) with an internal subscript error
    n = numelements(a2$) + 1
    DIM blk(1 TO n) AS STRING, bty(1 TO n) AS LONG, bq(1 TO n) AS STRING, bop(1 TO n) AS INTEGER
    DIM o$, unary AS LONG, saveid AS idstruct, savecur AS LONG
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
            o$ = UCASE$(blk(i))
            unary = (o$ = "NOT" OR o$ = CHR$(241))
            IF unary THEN
                blk(i + 1) = IrUnary$(o$, blk(i + 1), bq(i + 1), bty(i + 1), typ)
            ELSE
                IF i = 1 THEN Give_Error "Expected variable/value before '" + o$ + "'": EXIT FUNCTION
                blk(i + 1) = IrBinary$(o$, blk(i - 1), bq(i - 1), blk(i + 1), bq(i + 1), bty(i + 1), typ)
            END IF
            bq(i + 1) = IrT: bty(i + 1) = typ: bop(i + 1) = 0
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
    DIM r$, t AS LONG, n AS LONG
    'VAL rounds once for a DOUBLE; by way of its _FLOAT value it was rounded twice
    IF IrTy$(targettyp) = "f64" AND UCASE$(LEFT$(a$, 5)) = "VAL" + sp + "(" THEN
        n = numelements(a$)
        IF IrMatch(a$, 2, n) = n THEN
            IrEvalTo$ = IrRt$("VAL", " " + IrArgAs$(getelements$(a$, 3, n - 1), "str"), "f64"): EXIT FUNCTION
        END IF
    END IF
    r$ = IrEval$(a$, t)
    IrEvalTo$ = IrValueTo$(r$, t, targettyp)
END FUNCTION

'the value r$ (of IrT, QB type t) converted to QB type targettyp
FUNCTION IrValueTo$ (r0$, t AS LONG, targettyp AS LONG)
    DIM r$, tt$
    tt$ = IrTy$(targettyp)
    IF targettyp AND ISSTRING THEN tt$ = "str"
    IF (t AND ISSTRING) <> 0 AND tt$ <> "str" THEN IrNotSup "string used as a number"
    IF (t AND ISSTRING) = 0 AND tt$ = "str" THEN IrNotSup "number used as a string"
    r$ = IrCvt$(r0$, IrT, tt$)
    IrT = tt$
    IrValueTo$ = r$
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
'same type, otherwise of a temporary holding the converted value). back$: see IrWriteBack
FUNCTION IrByRefArg$ (e$, pt AS LONG, ptsize AS LONG, back$)
    DIM p$, t AS LONG, st$, tmp$, r$, held$
    IF IrIsClass%(pt) THEN IrByRefArg$ = IrObjArg$(e$, 0, p$, pt AND 511): EXIT FUNCTION
    'the field of an object lives as long as the object: it is kept during the call
    IrObjHold = (classSyntaxRegistryCount > 0)
    p$ = IrArgPlace$(e$, t, held$)
    IrObjHold = 0
    IF pt AND ISARRAY THEN
        IF LEFT$(p$, 1) = "A" THEN IrByRefArg$ = IrAddr$(p$): EXIT FUNCTION
        IrNotSup "expected array argument": IrByRefArg$ = IrConst$("ptr", "0"): EXIT FUNCTION
    END IF
    st$ = IrSTy$(pt, ptsize)
    IF LEN(p$) THEN
        IF LEFT$(p$, 1) <> "A" AND IrPlaceSTy$(p$) = st$ THEN IrByRefArg$ = IrAddr$(p$): EXIT FUNCTION
    END IF
    IF LEFT$(st$, 4) = "udt:" THEN IrNotSup "UDT argument type mismatch"
    IF LEN(p$) THEN
        r$ = IrLoad$(p$)
        r$ = IrValueTo$(r$, t, pt)
    ELSE
        r$ = IrEvalTo$(e$, pt)
    END IF
    'a value passed to a _BIT parameter holds what its bits can
    IF pt AND ISOFFSETINBITS THEN r$ = IrBitWrap$(r$, pt)
    tmp$ = IrTemp$(st$)
    'a STRING * n passed to a STRING parameter gets what the procedure stores there
    IF st$ = "str" AND LEFT$(IrPlaceSTy$(p$), 5) = "fstr:" THEN back$ = back$ + IrBackItem$(tmp$, r$, held$, p$)
    p$ = "V" + CHR$(2) + tmp$ + CHR$(2) + st$
    IrStore p$, r$
    IrByRefArg$ = IrAddr$(p$)
END FUNCTION

'user SUB/FUNCTION call; args$ raw elements joined with CHR$(0) per argument
'DECLARE LIBRARY function/SUB: a QIR call of the symbol name plus "meta extfn name lib ret args"
'(BYREF and _OFFSET arguments are addresses, strings pass their characters); lib$ is "-" for DECLARE LIBRARY,
'"opengl" for the _gl* table of SUB _GL (opengl_methods.bas: internal ccall ids; pointer args/results are i64)
FUNCTION IrExtCall$ (idn AS LONG, nargs AS LONG, lib$)
    DIM k AS LONG, pt AS LONG, ps AS LONG, regs$, d$, nm$, tys$, x$, rt$, ty$, p$, t AS LONG, held$, back$
    DIM sv(1 TO 100) AS STRING
    FOR k = 1 TO nargs: sv(k) = IrArgs(k): NEXT
    nm$ = LTRIM$(RTRIM$(removecast$(RTRIM$(ids(idn).callname))))
    FOR k = 1 TO ids(idn).args
        pt = CVL(MID$(ids(idn).arg, k * 4 - 3, 4))
        ps = CVL(MID$(ids(idn).argsize, k * 4 - 3, 4))
        IF k > nargs THEN IrNotSup "missing argument": EXIT FUNCTION
        IF pt AND ISSTRING THEN
            'the function may write into the characters of a variable
            p$ = IrArgPlace$(sv(k), t, held$)
            IF LEN(p$) THEN
                x$ = IrLoad$(p$)
                IF IrT <> "str" THEN IrNotSup "argument type mismatch"
                back$ = back$ + IrBackItem$("", x$, held$, p$)
            ELSE
                x$ = IrArgAs$(sv(k), "str")
            END IF
            ty$ = "str"
        ELSEIF pt AND ISPOINTER THEN
            x$ = IrByRefArg$(sv(k), pt, ps, back$): ty$ = "ptr"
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
    DIM xlib$, i AS LONG, q AS LONG
    xlib$ = lib$
    IF xlib$ = "-" THEN
        i = INSTR(IrLibOf, CHR$(1) + nm$ + CHR$(2))
        IF i THEN
            i = i + LEN(nm$) + 2: q = INSTR(i, IrLibOf, CHR$(2))
            IF q > i THEN nm$ = MID$(IrLibOf, i, q - i)
            i = q + 1: q = INSTR(i, IrLibOf, CHR$(1))
            IF q > i THEN xlib$ = IrHex$(MID$(IrLibOf, i, q - i))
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
    IrWriteBack back$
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
        try = findnextid&(try, e$)
    LOOP
    IF Error_Happened THEN Error_Happened = 0: Error_Message = "": found$ = ""
    id = saveid: currentid = savecur
    IrProcAddrName$ = found$
END FUNCTION

FUNCTION IrUserCall$ (idn AS LONG, nargs AS LONG)
    DIM k AS LONG, pt AS LONG, ps AS LONG, regs$, d$, nm$, rt$, back$
    DIM j AS LONG, copied AS LONG, virtual$, c$, x$
    DIM sv(1 TO 100) AS STRING
    FOR k = 1 TO nargs: sv(k) = IrArgs(k): NEXT
    nm$ = LTRIM$(RTRIM$(removecast$(RTRIM$(ids(idn).callname))))
    IF nm$ = "getpid" THEN
        'DECLARE LIBRARY ... FUNCTION getpid& (the compiler's temp folder lock): the process id
        IrUserCall$ = IrRt$("getpid", "", "i32"): EXIT FUNCTION
    END IF
    IF ids(idn).ccall THEN IrUserCall$ = IrExtCall$(idn, nargs, "-"): EXIT FUNCTION
    IF LEFT$(nm$, 14) = "FUNC___QBNEX0_" THEN
        IF MID$(nm$, 15, 4) <> "NEW_" AND MID$(nm$, 15, 4) <> "CLS_" AND MID$(nm$, 15, 4) <> "LET_" THEN IrUserCall$ = IrObjectCall$(MID$(nm$, 15), sv()): EXIT FUNCTION
    END IF
    FOR k = 1 TO ids(idn).args
        pt = CVL(MID$(ids(idn).arg, k * 4 - 3, 4))
        ps = CVL(MID$(ids(idn).argsize, k * 4 - 3, 4))
        IF k > nargs THEN IrNotSup "missing argument": EXIT FOR
        IF IrIsClass%(pt) THEN
            copied = 0
            FOR j = k + 1 TO nargs
                IF copied = 0 THEN copied = IrCallsUser%(sv(j))
            NEXT
            IF k = 1 AND IrIsMethod%(nm$) <> 0 THEN
                regs$ = regs$ + " " + IrSelfArg$(nm$, sv(k), copied, virtual$, c$)
            ELSE
                regs$ = regs$ + " " + IrObjArg$(sv(k), copied, x$, pt AND 511)
            END IF
        ELSE
            regs$ = regs$ + " " + IrByRefArg$(sv(k), pt, ps, back$)
        END IF
    NEXT
    IF ids(idn).subfunc = 1 THEN
        rt$ = IrRetTy$(ids(idn).ret)
        d$ = IrReg$
        IF LEN(virtual$) THEN IrVirtualCall d$ + " ", nm$, regs$, virtual$, c$ ELSE IrE "call " + d$ + " " + nm$ + regs$
        IrT = rt$
    ELSEIF LEN(virtual$) THEN
        IrVirtualCall "", nm$, regs$, virtual$, c$
    ELSE
        IrE "call " + nm$ + regs$
    END IF
    IrWriteBack back$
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
    x$ = IrTryPlace$(nm$ + sp + "(" + sp + ")", t)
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

'HEX$(x) with neg_size 0: negative values take 4, 8 or 16 digits, -1 takes 16
FUNCTION IrHex64$ (x$)
    DIM tmp$, l$, c$, r$, d$, y$
    l$ = "~H" + str2$(IrNew)
    tmp$ = IrTemp$("str")
    r$ = IrRt$("HEX$", " " + x$, "str"): IrE "store.str " + tmp$ + " " + r$
    c$ = IrReg$: IrE "lt.i64 " + c$ + " " + x$ + " " + IrConst$("i64", "0")
    IrE "jz " + c$ + " " + l$ + ".E"
    c$ = IrReg$: IrE "lt.i64 " + c$ + " " + x$ + " " + IrConst$("i64", "-1")
    IrE "jz " + c$ + " " + l$ + ".E"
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

' callnames lowered generically (registry argument types; VM: crates/engine/exec/src/rt/display.rs)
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
                p$ = IrTryPlace$(x$, t2)
            ELSE
                p$ = ""
            END IF
            q$ = IrTryPlace$(nm$ + sp + "(" + sp + ")", t2)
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

'error 6 when the value x$ (of IrT) is outside the type to$ of CINT, CLNG, CSNG, CDBL and
'HEX$ of a float. No code for a type whose values all fit
SUB IrCheckRange (x$, to$)
    DIM ty$, v$, lo$, hi$, a$, b$, l$, oplo$, ophi$
    ty$ = IrT: v$ = x$: oplo$ = "ge.": ophi$ = "le."
    IF IrIsFloat(ty$) THEN
        'where a value starts to round out of the type: halfway past its largest and lowest
        'one. A half rounds to even: to the lowest integer, but past the largest one
        ophi$ = "lt."
        SELECT CASE to$
            CASE "i16": lo$ = "-32768.5": hi$ = "32767.5"
            CASE "i32": lo$ = "-2147483648.5": hi$ = "2147483647.5"
            CASE "i64": lo$ = "-9223372036854775808": hi$ = "9223372036854775807.5"
            CASE "f32": hi$ = "3.40282356779733661637539395E+38": IF ty$ = "f32" THEN EXIT SUB
            CASE "f64": hi$ = "1.79769313486231580793728971E+308": IF ty$ <> "f80" THEN EXIT SUB
        END SELECT
        IF lo$ = "" THEN lo$ = "-" + hi$: oplo$ = "gt."
        IF ty$ = "f32" THEN v$ = IrCvt$(v$, "f32", "f64"): ty$ = "f64"
    ELSE
        SELECT CASE to$
            CASE "i16": lo$ = "-32768": hi$ = "32767"
            CASE "i32": lo$ = "-2147483648": hi$ = "2147483647": IF ty$ = "i32" OR ty$ = "u16" THEN EXIT SUB
            CASE ELSE: EXIT SUB
        END SELECT
        IF ty$ = "i8" OR ty$ = "u8" OR ty$ = "i16" THEN EXIT SUB
        IF ty$ = "u64" THEN lo$ = "0" ELSE v$ = IrCvt$(v$, ty$, "i64"): ty$ = "i64"
    END IF
    l$ = "~R" + str2$(IrNew)
    a$ = IrReg$: IrE oplo$ + ty$ + " " + a$ + " " + v$ + " " + IrConst$(ty$, lo$)
    b$ = IrReg$: IrE ophi$ + ty$ + " " + b$ + " " + v$ + " " + IrConst$(ty$, hi$)
    v$ = IrReg$: IrE "and.i32 " + v$ + " " + a$ + " " + b$
    IrE "jnz " + v$ + " " + l$
    IrE "error " + IrI32$(6)
    IrE "label " + l$
END SUB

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
    IF classSyntaxRegistryCount THEN IrObjHold = IrCallsUser%(rhs$)
    p$ = IrPlace$(lhs$, t)
    IrObjHold = 0
    IrAaddrLater = 0: held$ = IrAaddrHeld: IrAaddrHeld = ""
    IF p$ = "" THEN IrRhsState = "": EXIT SUB
    IF LEN(IrRhsState) <> 0 AND rhs$ = IrRhsSrc THEN
        IF IrRhsState = IrSymState$ THEN e$ = IrRhsFixed
    END IF
    IrRhsState = ""
    IF LEN(e$) = 0 THEN e$ = fixoperationorder$(rhs$)
    st$ = IrPlaceSTy$(p$)
    IF LEFT$(st$, 4) = "obj:" THEN IrAssignObject p$, held$, e$: EXIT SUB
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

SUB IrOnEnd (u$)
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
    IF UCASE$(LEFT$(vn$, 12)) = "__QBNEX0_AT_" THEN EXIT SUB 'no variable (IrElemPlace$)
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
        p$ = IrTryPlace$(vs$ + sp + "(" + sp + ")", t)
        id = saveid: currentid = savecur
        IF LEFT$(p$, 1) = "A" THEN
            IF IrPart$(p$, 2) <> IrVar$(aid) THEN aid = 0
        END IF
    END IF
    IF aid = 0 THEN
        saveid = id: savecur = currentid
        p$ = IrTryPlace$(vs$ + sp + "(" + sp + ")", t)
        IF LEFT$(p$, 1) <> "A" THEN
            'the name came without its type symbol (REDIM of a SHARED array inside a SUB)
            DIM sy$, si AS LONG
            sy$ = "$|%|&|!|#|##|&&|%%|~%|~&|~&&|~%%|%&|~%&|"
            si = 1
            DO WHILE si < LEN(sy$) AND LEFT$(p$, 1) <> "A"
                p$ = IrTryPlace$(UCASE$(vn$) + MID$(sy$, si, INSTR(si, sy$, "|") - si) + sp + "(" + sp + ")", t)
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
        'an array of another procedure (DIM SHARED) exists already: "dim" gives error 10
        IF ids(aid).staticarray <> 0 AND ids(aid).insubfuncn = subfuncn THEN
            'static array (constant bounds): QBasic allocates it up front, so
            'it exists even where its DIM statement never runs. "dims" in the procedure's
            'prologue dimensions it once; ERASE then only clears it (qb-exec)
            DIM saved$
            IrFlush
            saved$ = IrFnBody(IrFnCur): IrFnBody(IrFnCur) = ""
            IrLineMark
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
        IrSetArgs sv(), nargs
        x$ = IrUserCall$(idn, nargs)
        EXIT SUB
    END IF
    nm$ = commandname$(ids(idn)) + RTRIM$(ids(idn).musthave)
    IrSetArgs sv(), nargs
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

'--- DIM / REDIM of an array: idn, raw bounds "a TO b, c"
SUB IrDimArray (nm$, e$, kind$)
    DIM c AS LONG, k AS LONG, it$, n AS LONG, i AS LONG, lo$, hi$, regs$, k2 AS LONG
    DIM sv(1 TO IR_MAX_DIMS) AS STRING
    c = IrDimCount&(e$)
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
