' Objects of a CLASS in QIR (part of qbnex.bas). A variable, element or field of a class is a
' slot of 8 bytes with a reference (docs/dev/qir.md): the storage type "obj:T_CLASS" here,
' the TYPE ~OBJ in the module.

'the storage type st$ as a declaration in the module has it
FUNCTION IrDecl$ (st$)
    IrDecl$ = st$
    IF LEFT$(st$, 4) <> "obj:" THEN EXIT FUNCTION
    IrDecl$ = "udt:~OBJ"
    IF INSTR(IrUdtDone, "|~OBJ|") THEN EXIT FUNCTION
    IrUdtDone = IrUdtDone + "~OBJ|"
    IrMod = IrMod + "type ~OBJ 8" + CHR$(10) + "field REF str 0" + CHR$(10) + "endtype" + CHR$(10)
END FUNCTION

'the register type of the result of a FUNCTION: an object is its reference
FUNCTION IrRetTy$ (t AS LONG)
    IF (t AND ISUDT) <> 0 AND (t AND ISSTRING) = 0 THEN IrRetTy$ = "i64" ELSE IrRetTy$ = IrTy$(t)
END FUNCTION

FUNCTION IrIsClass% (t AS LONG)
    'the QB type t is an object of a class (not an array of them)
    IF (t AND ISUDT) <> 0 AND (t AND ISARRAY) = 0 THEN IrIsClass% = udtxclass(t AND 511)
END FUNCTION

FUNCTION IrIsSelf% (p$)
    'the place p$ is the object of the method being compiled
    IF LEN(IrSelfVar) > 0 AND LEFT$(p$, 1) = "V" THEN IrIsSelf% = (IrPart$(p$, 2) = IrSelfVar)
END FUNCTION

FUNCTION IrIsOwnObject%
    'id is the FUNCTION being compiled and gives an object: without brackets its name is the
    'variable of the result
    IF IrIsClass%(id.ret) THEN IrIsOwnObject% = (RTRIM$(id.callname) = subfunc)
END FUNCTION

FUNCTION IrNil$
    IrNil$ = IrConst$("i64", "-9223372036854775808")
END FUNCTION

'the offsets of the strings and objects of TYPE u as OBJUSE takes them
FUNCTION IrObjSlots$ (u AS LONG, off0 AS LONG)
    DIM e AS LONG, o AS LONG, r$, ft AS LONG
    e = udtxnext(u)
    DO WHILE e
        IF udtebytealign(e) THEN
            IF o MOD 8 THEN o = o + (8 - (o MOD 8))
        END IF
        ft = udtetype(e)
        IF IrIsClass%(ft) THEN
            r$ = r$ + MKL$(off0 + o \ 8)
        ELSEIF ft AND ISUDT THEN
            r$ = r$ + IrObjSlots$(ft AND 511, off0 + o \ 8)
        ELSEIF (ft AND ISSTRING) <> 0 AND (ft AND ISFIXEDLENGTH) = 0 THEN
            r$ = r$ + MKL$(off0 + o \ 8)
        END IF
        o = o + udtesize(e)
        e = udtenext(e)
    LOOP
    IrObjSlots$ = r$
END FUNCTION

'the slot at the address a$ gets a new object of class u
SUB IrObjMake (a$, u AS LONG)
    IrE "call SUB___QBNEX0_INIT_" + RTRIM$(udtxname(u)) + " " + a$
END SUB

'the slot at the address a$ gets a new object of class u when it was not used yet
SUB IrObjUse (a$, u AS LONG)
    DIM h$, l$
    IF udtxclass(u) = 2 THEN EXIT SUB 'NOTHING
    l$ = "~U" + str2$(IrNew)
    h$ = IrReg$: IrE "ld.i64 " + h$ + " " + a$ + " 0"
    IrE "jnz " + h$ + " " + l$
    IrObjMake a$, u
    IrE "label " + l$
END SUB

'the address of the object that the place p$ of class u refers to: a new one when the variable
'was not used yet, error 91 for NOTHING
FUNCTION IrObjPtr$ (p$, u AS LONG)
    DIM b$, o$, h$, d$, l$
    IF IrIsSelf%(p$) THEN IrObjPtr$ = IrSelfReg: EXIT FUNCTION
    'the element whose address was left for later holds the object
    IF LEN(IrAaddrHeld) THEN IrE IrAaddrHeld: IrAaddrHeld = ""
    IF LEFT$(p$, 1) = "V" THEN b$ = IrAddr$(p$): o$ = "0" ELSE b$ = IrPart$(p$, 2): o$ = IrPart$(p$, 3)
    l$ = "~U" + str2$(IrNew)
    h$ = IrReg$: IrE "ld.i64 " + h$ + " " + b$ + " " + o$
    'twice the reference is 0 for an unused slot and for NOTHING, whose only bit is the highest
    d$ = IrReg$: IrE "add.i64 " + d$ + " " + h$ + " " + h$
    IrE "jnz " + d$ + " " + l$
    IrE "jz " + h$ + " " + l$ + ".N"
    IrE "error " + IrI32$(91)
    IrE "label " + l$ + ".N"
    IrObjMake IrAddr$(p$), u
    IrE "label " + l$
    IF IrObjHold THEN
        d$ = "V" + CHR$(2) + IrTemp$("obj:") + CHR$(2) + "obj:"
        IrE "rt OBJSET " + IrAddr$(d$) + " " + IrAddr$(p$)
    END IF
    d$ = IrReg$: IrE "ld.ptr " + d$ + " " + b$ + " " + o$
    h$ = IrReg$: IrE "padd " + h$ + " " + d$ + " " + IrNil$
    IrObjPtr$ = h$
END FUNCTION

'the place of the object that the fixed expression e$ gives: a variable, or a temporary for
'the result of a FUNCTION
FUNCTION IrObjPlace$ (e$)
    DIM p$, t AS LONG, r$, x$, n AS LONG, hold AS LONG
    x$ = e$
    n = numelements(x$)
    DO WHILE getelement$(x$, 1) = "("
        IF IrMatch(x$, 1, n) <> n THEN EXIT DO
        x$ = getelements$(x$, 2, n - 1): n = n - 2
    LOOP
    p$ = IrTryPlace$(x$, t)
    IF LEN(p$) THEN
        IF LEFT$(p$, 1) <> "A" THEN IF LEFT$(IrPlaceSTy$(p$), 4) = "obj:" THEN IrObjPlace$ = p$: EXIT FUNCTION
        IrNotSup "expected an object": EXIT FUNCTION
    END IF
    hold = IrObjHold: IrObjHold = 0
    r$ = IrEval$(x$, t)
    IrObjHold = hold
    IF IrIsClass%(t) = 0 THEN IrNotSup "expected an object": EXIT FUNCTION
    p$ = IrSTy$(t, 0)
    p$ = "V" + CHR$(2) + IrTemp$(p$) + CHR$(2) + p$
    IrE "rt OBJGIVE " + IrAddr$(p$) + " " + r$
    IrObjPlace$ = p$
END FUNCTION

'the register r$ becomes 1 when the object in the slot at the address a$ is one of class u or
'of a class that extends it; it stays as it is for NOTHING. The slot must be in use
SUB IrObjIsA (r$, a$, u AS LONG)
    DIM h$, d$, c$, l$, i AS LONG
    l$ = "~U" + str2$(IrNew)
    h$ = IrReg$: IrE "ld.i64 " + h$ + " " + a$ + " 0"
    d$ = IrReg$: IrE "add.i64 " + d$ + " " + h$ + " " + h$
    IrE "jz " + d$ + " " + l$
    h$ = IrReg$: IrE "ld.ptr " + h$ + " " + a$ + " 0"
    d$ = IrReg$: IrE "padd " + d$ + " " + h$ + " " + IrNil$
    c$ = IrClassNumber$(d$)
    IrE "const.i32 " + r$ + " 0"
    FOR i = 1 TO lasttype
        IF UdtExtends%(i, u) THEN
            d$ = IrReg$: IrE "eq.i32 " + d$ + " " + c$ + " " + IrI32$(i)
            IrE "or.i32 " + r$ + " " + r$ + " " + d$
        END IF
    NEXT
    IrE "label " + l$
END SUB

'the number of the class of the object at the address o$: it stands 24 bytes before it
FUNCTION IrClassNumber$ (o$)
    DIM a$, c$
    a$ = IrReg$: IrE "padd " + a$ + " " + o$ + " " + IrConst$("i64", "-24")
    c$ = IrReg$: IrE "ld.i32 " + c$ + " " + a$ + " 0"
    IrClassNumber$ = c$
END FUNCTION

'an object declared as one of class u goes where one of class target is wanted: error 13 when
'it is none, unless target is u or a class that u extends
SUB IrObjCheck (a$, target AS LONG, u AS LONG)
    DIM r$, l$
    IF target = 0 OR udtxclass(target) = 2 OR udtxclass(u) = 2 THEN EXIT SUB
    IF UdtExtends%(u, target) THEN EXIT SUB
    r$ = IrReg$: IrE "const.i32 " + r$ + " 1"
    IrObjIsA r$, a$, target
    l$ = "~U" + str2$(IrNew)
    IrE "jnz " + r$ + " " + l$
    IrE "error " + IrI32$(13)
    IrE "label " + l$
END SUB

'the class of the object at the place p$
FUNCTION IrPlaceClass& (p$)
    IrPlaceClass& = IrUdtIdx&("udt:" + MID$(IrPlaceSTy$(p$), 5))
END FUNCTION

'the address of the object argument e$. copied: other arguments call a FUNCTION, which could
'change the variable or free the object that holds it. target: the class of the parameter
FUNCTION IrObjArg$ (e$, copied AS LONG, p$, target AS LONG)
    DIM a$, q$
    p$ = IrObjPlace$(e$)
    IF p$ = "" THEN IrObjArg$ = IrConst$("ptr", "0"): EXIT FUNCTION
    a$ = IrAddr$(p$)
    IF IrIsSelf%(p$) = 0 THEN IrObjUse a$, IrPlaceClass&(p$)
    IrObjCheck a$, target, IrPlaceClass&(p$)
    IF copied THEN
        q$ = IrPlaceSTy$(p$)
        q$ = "V" + CHR$(2) + IrTemp$(q$) + CHR$(2) + q$
        IrE "rt OBJSET " + IrAddr$(q$) + " " + a$
        a$ = IrAddr$(q$)
    END IF
    IrObjArg$ = a$
END FUNCTION

'the expression e$ calls a SUB or FUNCTION of the program
FUNCTION IrCallsUser% (e$)
    DIM n AS LONG, i AS LONG, c AS LONG, w$
    n = numelements(e$)
    FOR i = 1 TO n
        w$ = getelement$(e$, i)
        IF LEN(w$) THEN c = ASC(w$) ELSE c = 0
        IF (c >= 65 AND c <= 90) OR (c >= 97 AND c <= 122) OR c = 95 THEN
            ignore$ = removesymbol$(w$)
            hashres = HashFind(w$, HASHFLAG_FUNCTION, hashresflags, hashresref)
            DO WHILE hashres
                IF ids(hashresref).internal_subfunc = 0 THEN IrCallsUser% = -1: EXIT FUNCTION
                IF hashres <> 1 THEN hashres = HashFindCont(hashresflags, hashresref) ELSE hashres = 0
            LOOP
        END IF
    NEXT
END FUNCTION

'variable = object: p$ is the place on the left (held$: see IrAssign), e$ the fixed right side
SUB IrAssignObject (p$, held$, e$)
    DIM q$, r$, t AS LONG
    IF IrIsSelf%(p$) THEN Give_Error "ME is the object of the method: it cannot be given a value": EXIT SUB
    q$ = IrTryPlace$(e$, t)
    IF LEN(q$) THEN
        IF LEFT$(IrPlaceSTy$(q$), 4) <> "obj:" THEN IrNotSup "expected an object": EXIT SUB
        r$ = IrAddr$(q$)
        IF IrIsSelf%(q$) = 0 THEN IrObjUse r$, IrPlaceClass&(q$)
        IrObjCheck r$, IrPlaceClass&(p$), IrPlaceClass&(q$)
        IF LEN(held$) THEN IrE held$
        IrE "rt OBJSET " + IrAddr$(p$) + " " + r$
        EXIT SUB
    END IF
    q$ = IrObjPlace$(e$)
    IF q$ = "" THEN EXIT SUB
    IrObjUse IrAddr$(q$), IrPlaceClass&(q$)
    IrObjCheck IrAddr$(q$), IrPlaceClass&(p$), IrPlaceClass&(q$)
    IF LEN(held$) THEN IrE held$
    IrE "rt OBJSET " + IrAddr$(p$) + " " + IrAddr$(q$)
END SUB

'a parameter of a class: the procedure has a reference of its own, so it can give the
'parameter another object, and the object lives as long as the procedure runs
SUB IrObjParam (idn AS LONG, nm$)
    DIM a$, b$, p$, u AS LONG, fn$, e AS LONG, o AS LONG, x$
    p$ = "$~P" + str2$(IrNew)
    IrHead "param " + p$ + " " + IrDecl$("obj:") + " byref"
    u = ids(idn).t AND 511
    fn$ = IrFnName(IrFnCur)
    IF LEFT$(fn$, 18) = "SUB___QBNEX0_INIT_" THEN
        a$ = IrReg$: IrE "addr " + a$ + " " + p$
        a$ = a$ + " " + IrI32$(u) + " " + IrI32$((udtxsize(u) + 7) \ 8) + " " + IrConstStr$(IrObjSlots$(u, 0))
        IrSelfVar = nm$
        IrSelfReg = IrReg$: IrE "rt " + IrSelfReg + " OBJUSE " + a$
        'the objects in its fields
        e = udtxnext(u)
        DO WHILE e
            IF udtebytealign(e) THEN
                IF o MOD 8 THEN o = o + (8 - (o MOD 8))
            END IF
            IF IrIsClass%(udtetype(e)) THEN
                IF udtenull(e) THEN
                    IrE "st.i64 " + IrSelfReg + " " + str2$(o \ 8) + " " + IrNil$
                ELSE
                    x$ = "P" + CHR$(2) + IrSelfReg + CHR$(2) + str2$(o \ 8) + CHR$(2) + "obj:"
                    IrObjMake IrAddr$(x$), udtetype(e) AND 511
                END IF
            END IF
            o = o + udtesize(e)
            e = udtenext(e)
        LOOP
        EXIT SUB
    END IF
    IrHead "local " + nm$ + " " + IrDecl$("obj:")
    a$ = IrReg$: IrE "addr " + a$ + " " + nm$
    b$ = IrReg$: IrE "addr " + b$ + " " + p$
    IrE "rt OBJSET " + a$ + " " + b$
    IF IrIsMethod%(fn$) AND RTRIM$(ids(idn).n) = "SELF" THEN
        IrSelfVar = nm$
        b$ = IrReg$: IrE "ld.ptr " + b$ + " " + a$ + " 0"
        IrSelfReg = IrReg$: IrE "padd " + IrSelfReg + " " + b$ + " " + IrNil$
    END IF
END SUB

FUNCTION IrIsMethod% (fn$)
    'the procedure fn$ was made from a method: its first parameter is the object
    DIM w$
    IF LEFT$(fn$, 4) = "SUB_" THEN w$ = MID$(fn$, 5) ELSE w$ = MID$(fn$, 6)
    IrIsMethod% = (LEFT$(w$, 8) = "__QBNEX_" OR LEFT$(w$, 13) = "__QBNEX0_LET_")
END FUNCTION

'the first argument e$ of a method: its address. c$: the register with the class of the
'object when virtual$ names other procedures for some classes (classSyntaxVirtual)
FUNCTION IrSelfArg$ (nm$, e$, copied AS LONG, virtual$, c$)
    DIM p$, o$, a$, i AS LONG, w$
    i = INSTR(classSyntaxVirtual, CHR$(10) + nm$ + "=")
    IF i THEN
        i = i + LEN(nm$) + 2
        virtual$ = MID$(classSyntaxVirtual, i, INSTR(i, classSyntaxVirtual, CHR$(10)) - i)
        'SUPER.Method: the method of the base class, whatever the object is
        w$ = UCASE$(e$)
        IF LEFT$(w$, 12) = "__QBNEX0_AT_" AND RIGHT$(w$, 9) = sp + "(" + sp + "SELF" + sp + ")" THEN virtual$ = ""
    END IF
    a$ = IrObjArg$(e$, copied, p$, 0)
    IF p$ = "" THEN EXIT FUNCTION
    IF copied THEN p$ = "P" + CHR$(2) + a$ + CHR$(2) + "0" + CHR$(2) + IrPlaceSTy$(p$)
    IF IrIsSelf%(p$) = 0 OR LEN(virtual$) > 0 THEN o$ = IrObjPtr$(p$, IrPlaceClass&(p$))
    IF LEN(virtual$) THEN
        c$ = IrClassNumber$(o$)
    END IF
    IrSelfArg$ = a$
END FUNCTION

'the call call$ (register, procedure nm$ and arguments), of the procedure that virtual$ has
'for the class in register c$
SUB IrVirtualCall (d$, nm$, regs$, virtual$, c$)
    DIM l$, i AS LONG, j AS LONG, k AS LONG, x$, n AS LONG
    l$ = "~V" + str2$(IrNew)
    i = 1
    DO WHILE i < LEN(virtual$)
        j = INSTR(i, virtual$, ":"): k = INSTR(j, virtual$, ",")
        n = n + 1
        x$ = IrReg$: IrE "eq.i32 " + x$ + " " + c$ + " " + IrConst$("i32", MID$(virtual$, i, j - i))
        IrE "jz " + x$ + " " + l$ + "." + str2$(n)
        IrE "call " + d$ + MID$(virtual$, j + 1, k - j - 1) + regs$
        IrE "jmp " + l$
        IrE "label " + l$ + "." + str2$(n)
        i = k + 1
    LOOP
    IrE "call " + d$ + nm$ + regs$
    IrE "label " + l$
END SUB

'the functions of ClassSyntax_QueueFunction: nm$ without "FUNC___QBNEX0_"
FUNCTION IrObjectCall$ (nm$, sv() AS STRING)
    DIM a$, b$, c$, p$, r$, u AS LONG, w$
    IF nm$ = "NOTHING" THEN
        IrObjectCall$ = IrNil$: IrT = "i64": EXIT FUNCTION
    ELSEIF nm$ = "ISNULL" THEN
        p$ = IrObjPlace$(sv(1)): IF p$ = "" THEN EXIT FUNCTION
        a$ = IrReg$: IrE "ld.i64 " + a$ + " " + IrAddr$(p$) + " 0"
        r$ = IrReg$: IrE "eq.i64 " + r$ + " " + a$ + " " + IrNil$
    ELSEIF nm$ = "SAME" THEN
        a$ = IrObjArg$(sv(1), IrCallsUser%(sv(2)), p$, 0)
        b$ = IrObjArg$(sv(2), 0, p$, 0)
        c$ = IrReg$: IrE "ld.i64 " + c$ + " " + a$ + " 0"
        w$ = IrReg$: IrE "ld.i64 " + w$ + " " + b$ + " 0"
        r$ = IrReg$: IrE "eq.i64 " + r$ + " " + c$ + " " + w$
    ELSEIF LEFT$(nm$, 6) = "CLONE_" THEN
        a$ = IrObjArg$(sv(1), 0, p$, 0): IF p$ = "" THEN EXIT FUNCTION
        c$ = IrObjPtr$(p$, IrPlaceClass&(p$)) 'error 91 for NOTHING
        w$ = "V" + CHR$(2) + IrTemp$("obj:") + CHR$(2) + "obj:"
        w$ = IrAddr$(w$)
        IrE "rt OBJCLONE " + w$ + " " + a$
        IrObjectCall$ = IrRt$("OBJTAKE", " " + w$, "i64"): EXIT FUNCTION
    ELSEIF LEFT$(nm$, 4) = "ISA_" THEN
        u = UdtByName&(MID$(nm$, 5))
        a$ = IrObjArg$(sv(1), 0, p$, 0): IF p$ = "" THEN EXIT FUNCTION
        r$ = IrReg$: IrE "const.i32 " + r$ + " 0"
        IrObjIsA r$, a$, u 'NOTHING is no object of any class
    ELSE
        IrNotSup "unknown object function " + nm$
    END IF
    IrT = "i32"
    IrObjectCall$ = r$
END FUNCTION
