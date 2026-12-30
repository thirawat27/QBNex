' QIR of the built-in functions (part of qbnex.bas)

'VARPTR$(e$): the type code and address of a variable, for DRAW and PLAY
FUNCTION IrVarptrText$ (e$)
    DIM x$, y$, z$, sx$, t AS LONG, k AS LONG, r$
    'type code as semantics.bas (func_varptr_helper); the value is snapshotted in DBLOCK
    y$ = IrTryPlace$(e$, t)
    IF LEN(y$) THEN
        IF IrPlaceSTy$(y$) = "str" THEN
            'a STRING variable: type 3 and its descriptor (DRAW/PLAY "X")
            r$ = IrRt$("VARPTR$.s", " " + IrAddr$(y$), "str")
            IrVarptrText$ = r$: EXIT FUNCTION
        END IF
        x$ = IrLoad$(y$)
    ELSE
        x$ = IrEval$(e$, t)
    END IF
    sx$ = IrT
    IF sx$ = "str" THEN
        'a string expression (or a fixed-length STRING): its value goes into a
        'temporary STRING, whose descriptor is used, as QBasic does
        z$ = IrTemp$("str")
        IrE "store.str " + z$ + " " + x$
        r$ = IrRt$("VARPTR$.s", " " + IrAddr$("V" + CHR$(2) + z$ + CHR$(2) + "str"), "str")
        IrVarptrText$ = r$: EXIT FUNCTION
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
    IrVarptrText$ = r$
END FUNCTION

'HEX$, OCT$ and _BIN$ (nm$) of the number e$
FUNCTION IrRadixText$ (nm$, e$)
    DIM x$, sx$, t AS LONG, r$
    x$ = IrEval$(e$, t)
    sx$ = IrT
    IF LEFT$(sx$, 1) = "f" THEN
        'func_*_float: rounded; negative values in LONG range use 32-bit digits
        IrCheckRange x$, "i64"
        x$ = IrCvt$(x$, IrT, "i64"): IrT = "i64"
        IF nm$ = "_BIN$" THEN nm$ = "BIN$"
        r$ = IrRadix32$(nm$, x$): IrRadixText$ = r$: EXIT FUNCTION
    END IF
    IF nm$ = "HEX$" AND (t AND ISOFFSETINBITS) = 0 AND (t AND 511) = 64 AND (t AND ISUNSIGNED) = 0 THEN
        'a 64-bit HEX$ argument that is not a variable gets neg_size 0 (as semantics.bas decides)
        IF IrIsVarRef%(e$) = 0 THEN r$ = IrHex64$(IrCvt$(x$, IrT, "i64")): IrRadixText$ = r$: EXIT FUNCTION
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
    IrRadixText$ = r$
END FUNCTION

'ABS(e$); typ: its QB type
FUNCTION IrAbs$ (e$, typ AS LONG)
    DIM x$, sx$, t AS LONG, r$
    x$ = IrEval$(e$, t)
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
    IrAbs$ = r$
END FUNCTION

'SGN(e$)
FUNCTION IrSgn$ (e$)
    DIM x$, sx$, t AS LONG, r$
    x$ = IrEval$(e$, t)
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
    IrSgn$ = r$
END FUNCTION

'the math function nm$ of e$; typ: its QB type
FUNCTION IrMath$ (nm$, e$, typ AS LONG)
    DIM x$, sx$, t AS LONG, r$
    x$ = IrEval$(e$, t)
    IF nm$ = "EXP" AND (t AND ISFLOAT) <> 0 AND (t AND 511) = 256 THEN
        'func_exp_float: a _FLOAT keeps its 80 bits (expl), not a DOUBLE's exp
        x$ = IrCvt$(x$, IrT, "f80")
        r$ = IrRt$("EXP.f80", " " + x$, "f80"): IrT = "f80": typ = t
        IrMath$ = r$: EXIT FUNCTION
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
    IrMath$ = r$
END FUNCTION

'the conversion function nm$ of e$; typ: its QB type
FUNCTION IrConvert$ (nm$, e$, typ AS LONG)
    DIM x$, sx$, t AS LONG, r$
    'register type = the runtime function's return type (the registry's typ is not always it)
    SELECT CASE nm$
        CASE "CINT": sx$ = "i16"
        CASE "CLNG": sx$ = "i32"
        CASE "CSNG": sx$ = "f32"
        CASE "CDBL": sx$ = "f64"
        CASE ELSE: sx$ = "i64"
    END SELECT
    x$ = IrEval$(e$, t)
    IF nm$ = "_ROUND" AND IrT = "u64" THEN r$ = x$: typ = UINTEGER64TYPE - ISPOINTER: IrConvert$ = r$: EXIT FUNCTION 'whole already
    IF nm$ <> "_ROUND" AND (t AND ISOFFSETINBITS) = 0 THEN IrCheckRange x$, sx$
    r$ = IrCvt$(x$, IrT, sx$): IrT = sx$
    IrConvert$ = r$
END FUNCTION

'VARPTR and SADD (nm$) of the variable e$
FUNCTION IrVarptr$ (nm$, e$)
    DIM x$, y$, z$, t AS LONG, r$
    x$ = IrTryPlace$(e$, t)
    IF x$ = "" THEN IrNotSup nm$ + " argument": r$ = IrI32$(0): IrT = "i32": IrVarptr$ = r$: EXIT FUNCTION
    IF IrPlaceSTy$(x$) <> "str" AND nm$ = "VARPTR" AND LEFT$(x$, 1) <> "A" THEN
        'the bytes are mirrored in DBLOCK (an array from this element on, see rt/dosx.rs)
        y$ = IrConst$("ptr", "0")
        IF getelement$(e$, 2) = "(" THEN
            z$ = IrTryPlace$(getelement$(e$, 1) + sp + "(" + sp + ")", t)
            IF LEFT$(z$, 1) = "A" THEN y$ = IrAddr$(z$)
        END IF
        r$ = IrRt$("VARPTR.n", " " + IrAddr$(x$) + " " + y$ + " " + IrI32$(IrSize&(IrPlaceSTy$(x$))), "i32")
        IrVarptr$ = r$: EXIT FUNCTION
    END IF
    IF IrPlaceSTy$(x$) <> "str" THEN IrNotSup nm$ + " of a non-STRING variable": r$ = IrI32$(0): IrT = "i32": IrVarptr$ = r$: EXIT FUNCTION
    IF nm$ = "VARPTR" THEN y$ = "VARPTR.s" ELSE y$ = "SADD"
    r$ = IrRt$(y$, " " + IrAddr$(x$), "i32")
    IrVarptr$ = r$
END FUNCTION

'_OFFSET(e$) of a variable or procedure
FUNCTION IrOffsetOf$ (e$)
    DIM x$, y$, z$, t AS LONG, r$
    '_OFFSET(name) of a SUB/FUNCTION: a C function pointer that runs it (callback)
    z$ = IrProcAddrName$(e$)
    IF LEN(z$) THEN
        r$ = IrReg$: IrE "fnaddr " + r$ + " " + z$: IrT = "u64"
        IrOffsetOf$ = r$: EXIT FUNCTION
    END IF
    x$ = IrTryPlace$(e$, t)
    IF x$ = "" THEN IrNotSup "_OFFSET argument": r$ = IrConst$("u64", "0"): IrT = "u64": IrOffsetOf$ = r$: EXIT FUNCTION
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
    IrOffsetOf$ = r$
END FUNCTION

'_CV(type$, e$) when cv is set, or else _MK$(type$, e$); typ: its QB type
FUNCTION IrMkCv$ (type$, e$, cv AS LONG, typ AS LONG)
    DIM t AS LONG, sx$, z$
    t = typname2typ(UCASE$(type$))
    IF t AND ISPOINTER THEN t = t - ISPOINTER
    sx$ = IrTy$(t)
    'QBasic's functions have a letter for the type (MKI$, CVI)
    SELECT CASE sx$
        CASE "i16": z$ = "I"
        CASE "i32": z$ = "L"
        CASE "f32": z$ = "S"
        CASE "f64": z$ = "D"
        CASE "i64", "i8", "u8", "u16", "u32", "u64", "f80"
        CASE ELSE
            IF cv THEN IrNotSup "_CV of " + type$ ELSE IrNotSup "_MK$ of " + type$
            IrMkCv$ = IrI32$(0): IrT = "i32": EXIT FUNCTION
    END SELECT
    IF cv THEN
        IF LEN(z$) THEN z$ = "CV" + z$ ELSE z$ = "_CV." + sx$
        IrMkCv$ = IrRt$(z$, " " + IrArgAs$(e$, "str"), sx$)
        typ = t
    ELSE
        IF LEN(z$) THEN z$ = "MK" + z$ + "$" ELSE z$ = "_MK$." + sx$
        IrMkCv$ = IrRt$(z$, " " + IrArgAs$(e$, sx$), "str")
    END IF
END FUNCTION

'the arguments of the call to come, from sv() (evaluating an argument uses IrArgs of its own)
SUB IrSetArgs (sv() AS STRING, nargs AS LONG)
    DIM k AS LONG
    FOR k = 1 TO nargs: IrArgs(k) = sv(k): NEXT
END SUB

'the value r$ of IrT i32 as a value of QB type typ
FUNCTION IrFromLong$ (r$, typ AS LONG)
    IrFromLong$ = r$
    IF IrTy$(typ) <> "i32" THEN IrFromLong$ = IrCvt$(r$, "i32", IrTy$(typ)): IrT = IrTy$(typ)
END FUNCTION

'the call of the function id idn with the arguments a$; typ: its QB type
FUNCTION IrCallFunc$ (idn AS LONG, a$, typ AS LONG)
    DIM nargs AS LONG, nm$, r$, t AS LONG, k AS LONG, x$, y$, z$, sx$
    DIM sv(1 TO 100) AS STRING
    nargs = IrSplitArgs(a$)
    FOR k = 1 TO nargs: sv(k) = IrArgs(k): NEXT
    typ = ids(idn).ret
    IF typ AND ISPOINTER THEN typ = typ - ISPOINTER
    IF ids(idn).internal_subfunc = 0 THEN
        IrSetArgs sv(), nargs
        IrCallFunc$ = IrUserCall$(idn, nargs)
        EXIT FUNCTION
    END IF
    IF ids(idn).ccall THEN 'internal ccall = an OpenGL _gl* FUNCTION (opengl_methods.bas)
        IrSetArgs sv(), nargs
        IrCallFunc$ = IrExtCall$(idn, nargs, "opengl")
        EXIT FUNCTION
    END IF
    nm$ = commandname$(ids(idn)) + RTRIM$(ids(idn).musthave)
    IF IrExtFunc%(nm$, sv(), nargs, typ, r$) THEN GOTO irfdone '_IIF/_TOSTR$ (ir_ext.bas)
    SELECT CASE nm$
        CASE "LEN"
            x$ = IrTryPlace$(sv(1), t)
            IF LEN(x$) THEN
                IF LEFT$(x$, 1) = "A" THEN 'a whole array: the bytes of all its elements
                    r$ = IrReg$: IrE "rt " + r$ + " _ARRBYTES " + IrAddr$(x$)
                    IrCallFunc$ = IrCvt$(r$, "i64", "i32"): IrT = "i32": EXIT FUNCTION
                END IF
                IF (t AND ISSTRING) = 0 THEN
                    IrCallFunc$ = IrI32$(IrSize&(IrPlaceSTy$(x$))): IrT = "i32": EXIT FUNCTION
                END IF
                x$ = IrLoad$(x$)
            ELSE
                x$ = IrArgAs$(sv(1), "str")
            END IF
            r$ = IrRt$("LEN", " " + x$, "i32")
        CASE "LEFT$", "RIGHT$"
            x$ = IrArgAs$(sv(1), "str"): y$ = IrArgAs$(sv(2), "i32")
            r$ = IrRt$(nm$, " " + x$ + " " + y$, "str")
        CASE "MID$"
            x$ = IrArgAs$(sv(1), "str"): y$ = IrArgAs$(sv(2), "i32")
            IF LEN(sv(3)) THEN r$ = IrRt$("MID$.n", " " + x$ + " " + y$ + " " + IrArgAs$(sv(3), "i32"), "str") ELSE r$ = IrRt$("MID$", " " + x$ + " " + y$, "str")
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
        CASE "UCASE$", "LCASE$", "LTRIM$", "RTRIM$", "_TRIM$", "_DEFLATE$"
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
        CASE "VARPTR$": r$ = IrVarptrText$(sv(1))
        CASE "HEX$", "OCT$", "_BIN$": r$ = IrRadixText$(nm$, sv(1))
        CASE "ABS": r$ = IrAbs$(sv(1), typ)
        CASE "SGN": r$ = IrSgn$(sv(1))
        CASE "INT", "FIX"
            x$ = IrEval$(sv(1), t)
            IF IrIsFloat(IrT) THEN
                r$ = IrRt$(nm$ + "." + IrT, " " + x$, IrT)
            ELSE
                r$ = x$
            END IF
            typ = t
        CASE "SQR", "SIN", "COS", "TAN", "ATN", "LOG", "EXP": r$ = IrMath$(nm$, sv(1), typ)
        CASE "CINT", "CLNG", "CSNG", "CDBL", "_ROUND": r$ = IrConvert$(nm$, sv(1), typ)
        CASE "RND"
            IF LEN(sv(1)) THEN r$ = IrRt$("RND.n", " " + IrArgAs$(sv(1), "f64"), "f32") ELSE r$ = IrRt$("RND", "", "f32")
        CASE "TIMER"
            IF LEN(sv(1)) THEN r$ = IrRt$("TIMER.n", " " + IrArgAs$(sv(1), "f64"), "f64") ELSE r$ = IrRt$("TIMER", "", "f64")
        CASE "ERR", "ERL", "_ERRORLINE", "_INCLERRORLINE", "FREEFILE", "POS", "CSRLIN", "_COMMANDCOUNT"
            IF nm$ = "POS" AND nargs >= 1 THEN x$ = IrArgAs$(sv(1), "i32")
            r$ = IrRt$(nm$, "", "i32")
        CASE "INKEY$", "COMMAND$", "DATE$", "TIME$"
            IF nm$ = "COMMAND$" AND LEN(sv(1)) > 0 THEN r$ = IrRt$("COMMAND$.n", " " + IrArgAs$(sv(1), "i32"), "str") ELSE r$ = IrRt$(nm$, "", "str")
        CASE "ENVIRON$"
            x$ = IrEval$(sv(1), t)
            IF IrT = "str" THEN r$ = IrRt$("ENVIRON$", " " + x$, "str") ELSE r$ = IrRt$("ENVIRON$.n", " " + IrCvt$(x$, IrT, "i32"), "str")
        CASE "EOF", "PEEK", "_OPENCONNECTION", "_CONNECTED"
            r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "i32"), "i32")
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
        CASE "_FILEEXISTS", "_DIREXISTS", "_OPENHOST", "_OPENCLIENT"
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
        CASE "_INFLATE$"
            x$ = IrArgAs$(sv(1), "str")
            IF LEN(sv(2)) THEN r$ = IrRt$("_INFLATE$.n", " " + x$ + " " + IrArgAs$(sv(2), "i64"), "str") ELSE r$ = IrRt$("_INFLATE$", " " + x$, "str")
        CASE "_CONNECTIONADDRESS$", "_CONNECTIONADDRESS"
            r$ = IrRt$("_CONNECTIONADDRESS$", " " + IrArgAs$(sv(1), "i32"), "str")
        CASE "_SNDOPEN"
            x$ = IrArgAs$(sv(1), "str")
            IF nargs >= 2 THEN y$ = IrArgAs$(sv(2), "str"): z$ = IrI32$(1) ELSE y$ = IrConstStr$(""): z$ = IrI32$(0)
            r$ = IrRt$("_SNDOPEN", " " + x$ + " " + y$ + " " + z$, "i32")
            r$ = IrFromLong$(r$, typ)
        CASE "_SNDCOPY", "_SNDPLAYING", "_SNDPAUSED"
            r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "i32"), "i32")
            r$ = IrFromLong$(r$, typ)
        CASE "_SNDLEN", "_SNDGETPOS"
            r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "i32"), "f64")
        CASE "_SNDOPENRAW", "_SNDRATE"
            r$ = IrRt$(nm$, "", "i32")
            r$ = IrFromLong$(r$, typ)
        CASE "_SNDRAWLEN"
            IF LEN(sv(1)) THEN r$ = IrRt$(nm$, " " + IrArgAs$(sv(1), "i32") + " " + IrI32$(1), "f64") ELSE r$ = IrRt$(nm$, " " + IrI32$(0) + " " + IrI32$(0), "f64")
        CASE "PLAY"
            r$ = IrRt$("PLAY.f", " " + IrI32$(0), "i32")
        CASE "VARPTR", "SADD": r$ = IrVarptr$(nm$, sv(1))
        CASE "VARSEG"
            r$ = IrRt$("VARSEG", "", "i32")
        CASE "_CWD$", "_STARTDIR$", "_OS$", "_INCLERRORFILE$"
            r$ = IrRt$(nm$, "", "str")
        CASE "_OFFSET": r$ = IrOffsetOf$(sv(1))
        CASE "_MK$": r$ = IrMkCv$(sv(1), sv(2), 0, typ)
        CASE "_CV": r$ = IrMkCv$(sv(1), sv(2), 1, typ)
        CASE "_MEMEXISTS", "_MEMGET"
            IrSetArgs sv(), nargs
            r$ = IrMemFunc$(nm$, nargs, typ)
        CASE "LBOUND", "UBOUND"
            x$ = IrTryPlace$(sv(1) + sp + "(" + sp + ")", t)
            IF LEFT$(x$, 1) <> "A" THEN IrNotSup nm$ + " argument": r$ = IrI32$(0): IrT = "i32": GOTO irfdone
            IF nargs >= 2 THEN y$ = IrArgAs$(sv(2), "i32") ELSE y$ = IrI32$(1)
            r$ = IrReg$
            IrE LCASE$(nm$) + " " + r$ + " " + IrPart$(x$, 2) + " " + y$
            IrT = "i32"
        CASE ELSE
            IF IrGenOK%(RTRIM$(ids(idn).callname)) THEN
                IrSetArgs sv(), nargs
                r$ = IrGeneric$(idn, nargs, 0, -1)
            ELSE
                IrNotSup "function " + nm$
                r$ = IrI32$(0): IrT = "i32"
            END IF
    END SELECT
irfdone:
    IF IrT = "str" AND (typ AND ISSTRING) = 0 THEN IrNotSup "type of " + nm$
    IrCallFunc$ = r$
END FUNCTION
