' Objects of a CLASS are references (part of qbnex.bas). Lowered here: NEW, NOTHING, IS,
' SUPER, PROPERTY and STATIC members, and the procedures that the program does not write
' itself. Their names start with __QBNEX0_, which no name made from a class does.
'
' A variable of a class holds a reference (crates/engine/exec/src/objects.rs). One that was
' not used yet gets a new object at its first use, so DIM d AS Dog is ready as a TYPE is.

FUNCTION UdtExtends% (u AS LONG, baseClass AS LONG)
    'the class u is the class baseClass or extends it
    DIM k AS LONG
    k = u
    DO WHILE k
        IF k = baseClass THEN UdtExtends% = -1: EXIT FUNCTION
        k = udtxbase(k)
    LOOP
END FUNCTION

FUNCTION UdtFits% (target AS LONG, u AS LONG)
    'a value of the TYPE or class u can be stored where target is declared: the same one, or
    'an object of a class that extends it. Every object fits __QBNEX0_ROOT, NOTHING fits all.
    'The other way round (an Animal that may be a Dog) the running program checks the object
    '(IrObjCheck).
    IF u = target THEN UdtFits% = -1: EXIT FUNCTION
    IF udtxclass(u) = 0 OR udtxclass(target) = 0 THEN EXIT FUNCTION
    IF udtxclass(u) = 2 OR udtxclass(target) = 2 THEN UdtFits% = -1: EXIT FUNCTION
    UdtFits% = UdtExtends%(u, target) OR UdtExtends%(target, u)
END FUNCTION

FUNCTION UdtForward& (t$)
    'the number of the class t$, which a field of the class being read names before it is
    'declared
    IF validname(t$) = 0 OR lasttype >= 511 THEN EXIT FUNCTION
    'not declared: '$IMPORT:'oop.class' is missing (StdLib_ExplainNameError$)
    IF UCASE$(RTRIM$(t$)) = "QBNEX_OBJECTHEADER" THEN EXIT FUNCTION
    lasttype = lasttype + 1
    DO WHILE lasttype > UBOUND(udtenext): increaseUDTArrays: LOOP
    udtxname(lasttype) = t$
    udtxcname(lasttype) = t$
    udtxnext(lasttype) = 0
    udtxsize(lasttype) = 0
    udtxclass(lasttype) = 1
    udtxbase(lasttype) = 0
    udtxvariable(lasttype) = -1
    udtxforward(lasttype) = -1
    UdtForward& = lasttype
END FUNCTION

SUB UdtClassBegin (i AS LONG)
    'TYPE number i begins: is it one made from a CLASS?
    DIM p AS LONG, keyText AS STRING, types AS STRING
    udtxclass(i) = 0
    udtxbase(i) = 0
    udtxforward(i) = 0
    IF RTRIM$(udtxname(i)) = "__QBNEX0_ROOT" THEN
        udtxclass(i) = 2
    ELSE
        keyText = "|" + RTRIM$(udtxname(i)) + ":"
        types = classSyntaxTypes
        IF INSTR(types, keyText) = 0 THEN types = classSyntaxTypesKnown
        p = INSTR(types, keyText)
        IF p THEN
            p = p + LEN(keyText)
            udtxclass(i) = 1
            udtxbase(i) = UdtByName&(MID$(types, p, INSTR(p, types, "|") - p))
        END IF
    END IF
    IF udtxclass(i) THEN udtxvariable(i) = -1
END SUB

FUNCTION UdtStartsNothing% (i AS LONG, u AS LONG, fieldName$)
    'the field fieldName$ of the TYPE i, of the class u, starts as NOTHING: a class that is
    'not complete here, or one that i extends (the next node of a list would otherwise be
    'made when it is looked at). Fields of the base class start as they do there.
    DIM e AS LONG
    IF udtxbase(i) THEN
        e = udtxnext(udtxbase(i))
        DO WHILE e
            IF udtename(e) = fieldName$ THEN UdtStartsNothing% = udtenull(e): EXIT FUNCTION
            e = udtenext(e)
        LOOP
    END IF
    IF udtxforward(u) <> 0 OR UdtExtends%(i, u) <> 0 THEN UdtStartsNothing% = -1
END FUNCTION

'the type of the declared result of the FUNCTION name$ ("" when its header has no AS)
FUNCTION FunctionType$ (name$)
    DIM keyText AS STRING, p AS LONG
    keyText = CHR$(10) + UCASE$(name$) + "="
    p = INSTR(classSyntaxFuncTypes, keyText)
    IF p THEN
        p = p + LEN(keyText)
        FunctionType$ = MID$(classSyntaxFuncTypes, p, INSTR(p, classSyntaxFuncTypes, CHR$(10)) - p)
    END IF
END FUNCTION

FUNCTION ClassSyntax_FunctionHeader$ (rawLine$)
    'FUNCTION name (...) AS type: the type is noted (FunctionType$) and taken off the line
    DIM codeText AS STRING, commentText AS STRING, header AS STRING, nameText AS STRING
    DIM p AS LONG, closePos AS LONG, typeText AS STRING, keyText AS STRING, isStatic AS STRING

    ClassSyntax_FunctionHeader$ = rawLine$
    codeText = SyntaxExt_CodePart$(rawLine$, commentText)
    header = ClassSyntax_SingleSpaced$(codeText)
    IF UCASE$(LEFT$(header, 9)) <> "FUNCTION " THEN EXIT FUNCTION
    p = INSTR(header, "(")
    IF p THEN
        closePos = ClassSyntax_FindMatchingCloseParen&(header, p)
        IF closePos = 0 THEN EXIT FUNCTION
        nameText = MID$(header, 10, p - 10)
    ELSE
        closePos = INSTR(UCASE$(header), " AS ") - 1
        IF closePos < 1 THEN EXIT FUNCTION
        nameText = MID$(header, 10, closePos - 9)
    END IF
    typeText = StdLib_TrimBlank$(MID$(header, closePos + 1))
    IF UCASE$(LEFT$(typeText, 3)) <> "AS " THEN EXIT FUNCTION
    typeText = UCASE$(StdLib_TrimBlank$(MID$(typeText, 4)))
    IF RIGHT$(typeText, 7) = " STATIC" THEN typeText = RTRIM$(LEFT$(typeText, LEN(typeText) - 7)): isStatic = " STATIC"
    nameText = StdLib_TrimBlank$(nameText)
    keyText = CHR$(10) + UCASE$(nameText) + "="
    IF INSTR(classSyntaxFuncTypes, keyText) = 0 THEN
        IF LEN(classSyntaxFuncTypes) = 0 THEN classSyntaxFuncTypes = CHR$(10)
        classSyntaxFuncTypes = classSyntaxFuncTypes + MID$(keyText, 2) + typeText + CHR$(10)
    END IF
    'in its own body the name is the variable of the result
    ClassSyntax_RegisterScopeVar nameText, typeText
    ClassSyntax_FunctionHeader$ = LEFT$(header, closePos) + isStatic + commentText
END FUNCTION

FUNCTION ClassSyntax_CallType$ (exprText$)
    'the class of the object that exprText$, a call of a FUNCTION, gives; "" for anything else
    DIM text AS STRING, nameText AS STRING, p AS LONG, t AS STRING
    text = exprText$
    DO WHILE ClassSyntax_IsWrappedExpression%(text)
        text = StdLib_TrimBlank$(MID$(text, 2, LEN(text) - 2))
    LOOP
    p = SyntaxExt_WordEnd&(text, 1)
    IF p < 2 THEN EXIT FUNCTION
    nameText = LEFT$(text, p - 1)
    IF UCASE$(LEFT$(nameText, 12)) = "__QBNEX0_NEW" THEN t = UCASE$(MID$(nameText, 14))
    IF UCASE$(LEFT$(nameText, 14)) = "__QBNEX0_CLONE" THEN t = UCASE$(MID$(nameText, 16))
    IF LEN(t) = 0 THEN t = FunctionType$(nameText)
    IF LEN(t) = 0 THEN EXIT FUNCTION
    IF ClassSyntax_FindRegistryClass&(t) = 0 THEN EXIT FUNCTION
    p = ClassSyntax_SkipBlanks&(text, p)
    IF p > LEN(text) THEN
        IF LEN(ClassSyntax_LookupVarType$(nameText)) = 0 THEN ClassSyntax_CallType$ = t
    ELSEIF MID$(text, p, 1) = "(" THEN
        IF ClassSyntax_FindMatchingCloseParen&(text, p) = LEN(text) THEN ClassSyntax_CallType$ = t
    END IF
END FUNCTION

SUB ClassSyntax_Use (procName$)
    'the program needs the procedure __QBNEX0_procName$: written after its last line
    IF INSTR(classSyntaxUsed, "|" + UCASE$(procName$) + "|") THEN EXIT SUB
    IF LEN(classSyntaxUsed) = 0 THEN classSyntaxUsed = "|"
    classSyntaxUsed = classSyntaxUsed + UCASE$(procName$) + "|"
END SUB

FUNCTION ClassSyntax_IsClassName% (name$)
    'a class, and no variable of that name hides it
    IF ClassSyntax_FindRegistryClass&(name$) = 0 THEN EXIT FUNCTION
    ClassSyntax_IsClassName% = (LEN(ClassSyntax_LookupVarType$(name$)) = 0)
END FUNCTION

FUNCTION ClassSyntax_NextWord& (codeText AS STRING, first AS LONG, word$)
    'where the word word$ is in codeText from first on: not in a string literal, in DATA or
    'behind a "."; 0 when it is not there
    DIM i AS LONG, c AS LONG, upper AS STRING
    upper = UCASE$(codeText)
    IF INSTR(first, upper, word$) = 0 THEN EXIT FUNCTION
    i = first
    DO WHILE i <= LEN(codeText)
        c = ASC(codeText, i)
        IF c = 34 THEN
            i = INSTR(i + 1, codeText, CHR$(34))
            IF i = 0 THEN EXIT FUNCTION
            i = i + 1
        ELSEIF ClassSyntax_IsIdentifierChar%(CHR$(c)) THEN
            IF ClassSyntax_SkipDataAt&(codeText, i) THEN
                i = ClassSyntax_SkipDataAt&(codeText, i)
            ELSE
                IF ClassSyntax_MatchTokenAt%(codeText, i, word$) THEN
                    IF RIGHT$(RTRIM$(LEFT$(codeText, i - 1)), 1) <> "." THEN ClassSyntax_NextWord& = i: EXIT FUNCTION
                END IF
                i = SyntaxExt_WordEnd&(codeText, i)
            END IF
        ELSE
            i = i + 1
        END IF
    LOOP
END FUNCTION

FUNCTION ClassSyntax_LowerNew$ (codeText AS STRING)
    'NEW Dog(...) calls __QBNEX0_NEW_Dog
    DIM text AS STRING, i AS LONG, j AS LONG, k AS LONG, nameText AS STRING, word AS STRING
    text = codeText
    i = 1
    DO
        i = ClassSyntax_NextWord&(text, i, "NEW")
        IF i = 0 THEN EXIT DO
        j = ClassSyntax_SkipBlanks&(text, i + 3)
        k = SyntaxExt_WordEnd&(text, j)
        nameText = MID$(text, j, k - j)
        IF j > i + 3 AND ClassSyntax_FindRegistryClass&(nameText) <> 0 THEN
            ClassSyntax_Use "NEW_" + nameText
            text = LEFT$(text, i - 1) + "__QBNEX0_NEW_" + nameText + MID$(text, k)
            j = i + 13 + LEN(nameText)
            k = ClassSyntax_SkipBlanks&(text, j)
            IF ClassSyntax_ConstructorTakes%(nameText) THEN
                'the brackets take the defaults of OPTIONAL parameters (syntax_ext.bas)
                IF MID$(text, k, 1) <> "(" THEN text = LEFT$(text, j - 1) + "()" + MID$(text, j)
            ELSEIF MID$(text, k, 1) = "(" THEN
                'no brackets around nothing: f() is no call in BASIC
                k = ClassSyntax_SkipBlanks&(text, k + 1)
                IF MID$(text, k, 1) = ")" THEN text = LEFT$(text, j - 1) + MID$(text, k + 1)
            END IF
            i = j
        ELSE
            word = MID$(text, ClassSyntax_SkipLeftSpaces&(text, i - 1) + 0, 1)
            IF j > i + 3 AND LEN(nameText) > 0 AND syntaxExtMainPass <> 0 AND INSTR("=(,", word) > 0 THEN
                IF INSTR(" THEN ELSE GOTO GOSUB TO STEP AND OR XOR EQV IMP MOD IS AS FOR _ANDALSO _ORELSE ", " " + UCASE$(nameText) + " ") = 0 THEN Give_Error "NEW needs the name of a class: " + nameText + " is none": EXIT FUNCTION
            END IF
            i = i + 3
        END IF
    LOOP
    ClassSyntax_LowerNew$ = text
END FUNCTION

FUNCTION ClassSyntax_ObjectEnd& (text AS STRING, first AS LONG)
    'the position after the object that starts at first: a name with brackets and ".field"s
    DIM i AS LONG, j AS LONG
    i = first
    DO
        i = SyntaxExt_WordEnd&(text, i)
        j = ClassSyntax_SkipBlanks&(text, i)
        IF MID$(text, j, 1) = "(" THEN
            j = ClassSyntax_FindMatchingCloseParen&(text, j)
            IF j = 0 THEN EXIT DO
            i = j + 1
            j = ClassSyntax_SkipBlanks&(text, i)
        END IF
        IF MID$(text, j, 1) <> "." THEN EXIT DO
        i = ClassSyntax_SkipBlanks&(text, j + 1)
    LOOP
    ClassSyntax_ObjectEnd& = i
END FUNCTION

FUNCTION ClassSyntax_LowerIs$ (codeText AS STRING)
    'x IS NOTHING, x IS y (the same object) and x IS Dog (its class or one that it extends),
    'with NOT behind IS too
    DIM text AS STRING, i AS LONG, j AS LONG, k AS LONG, first AS LONG, last AS LONG
    DIM object AS STRING, word AS STRING, call1 AS STRING, negated AS LONG
    text = codeText
    i = 1
    DO
        i = ClassSyntax_NextWord&(text, i, "IS")
        IF i = 0 THEN EXIT DO
        last = ClassSyntax_SkipLeftSpaces&(text, i - 1)
        first = 0
        IF last > 0 THEN first = ClassSyntax_FindDispatchObjectStart&(text, last)
        object = ""
        IF first > 0 THEN object = MID$(text, first, last - first + 1)
        j = ClassSyntax_SkipBlanks&(text, i + 2)
        IF LEN(object) THEN
            word = UCASE$(StdLib_TrimBlank$(object))
            IF word <> "NOTHING" THEN IF LEN(ClassSyntax_ResolveDispatchType$((object))) = 0 THEN object = ""
        END IF
        IF LEN(object) THEN
            negated = ClassSyntax_MatchTokenAt%(text, j, "NOT")
            IF negated THEN j = ClassSyntax_SkipBlanks&(text, j + 3)
            k = SyntaxExt_WordEnd&(text, j)
            word = MID$(text, j, k - j)
            IF UCASE$(word) = "NOTHING" THEN
                call1 = "__QBNEX0_ISNULL(" + object + ")"
            ELSEIF ClassSyntax_IsClassName%(word) THEN
                call1 = "__QBNEX0_ISA_" + word + "(" + object + ")"
            ELSE
                k = ClassSyntax_ObjectEnd&(text, j)
                call1 = "__QBNEX0_SAME(" + object + ", " + MID$(text, j, k - j) + ")"
            END IF
            IF negated THEN call1 = "(" + call1 + " = 0)"
            text = LEFT$(text, first - 1) + call1 + MID$(text, k)
            i = first + LEN(call1)
        ELSE
            i = i + 2
        END IF
    LOOP
    ClassSyntax_LowerIs$ = text
END FUNCTION

FUNCTION ClassSyntax_LowerCompare$ (codeText AS STRING)
    'x = y and x <> y with an object on the left compare as IS does; an assignment stays
    DIM text AS STRING, c AS STRING, before AS STRING, i AS LONG, first AS LONG, last AS LONG, n AS LONG
    text = codeText
    i = 1
    DO WHILE i <= LEN(text)
        c = MID$(text, i, 1)
        n = 0
        IF c = CHR$(34) THEN
            i = INSTR(i + 1, text, c)
            IF i = 0 THEN EXIT DO
        ELSEIF c = "=" THEN
            n = 1
        ELSEIF c = "<" THEN
            IF MID$(text, i + 1, 1) = ">" THEN n = 2
        END IF
        IF n THEN
            last = ClassSyntax_SkipLeftSpaces&(text, i - 1)
            first = 0
            IF last > 0 THEN first = ClassSyntax_FindDispatchObjectStart&(text, last)
            IF first > 0 THEN
                before = LEFT$(text, first - 1)
                IF n = 1 THEN
                    IF ClassSyntax_AtStatementStart%(before) OR UCASE$(StdLib_TrimBlank$(before)) = "LET" OR UCASE$(RIGHT$(RTRIM$(before), 4)) = " LET" THEN first = 0
                END IF
            END IF
            IF first > 0 THEN
                IF LEN(ClassSyntax_ResolveDispatchType$(MID$(text, first, last - first + 1))) THEN
                    c = MID$(" IS NOT ", 1, 4 * n)
                    text = LEFT$(text, last) + c + MID$(text, i + n)
                    i = last + LEN(c)
                END IF
            END IF
        END IF
        i = i + 1
    LOOP
    ClassSyntax_LowerCompare$ = text
END FUNCTION

FUNCTION ClassSyntax_LowerNothing$ (codeText AS STRING)
    DIM text AS STRING, i AS LONG
    text = codeText
    i = 1
    DO
        i = ClassSyntax_NextWord&(text, i, "NOTHING")
        IF i = 0 THEN EXIT DO
        text = LEFT$(text, i - 1) + "__QBNEX0_NOTHING" + MID$(text, i + 7)
        i = i + 16
    LOOP
    ClassSyntax_LowerNothing$ = text
END FUNCTION

FUNCTION ClassSyntax_LowerDim$ (rawLine$)
    'DIM d AS NEW Dog(...) and DIM d AS Dog = value: the declaration, then the assignment
    DIM codeText AS STRING, commentText AS STRING, upper AS STRING, result AS STRING, text AS STRING
    DIM n AS LONG, k AS LONG, changed AS LONG
    REDIM stmts(1 TO 16) AS STRING

    ClassSyntax_LowerDim$ = rawLine$
    upper = UCASE$(rawLine$)
    IF INSTR(upper, "DIM") = 0 OR INSTR(upper, "AS") = 0 THEN EXIT FUNCTION
    IF INSTR(upper, "NEW") = 0 AND INSTR(upper, "=") = 0 THEN EXIT FUNCTION
    codeText = SyntaxExt_CodePart$(rawLine$, commentText)
    n = SyntaxExt_SplitTop&(codeText, ":", stmts())
    FOR k = 1 TO n
        text = ClassSyntax_LowerDimStatement$(stmts(k))
        IF text <> stmts(k) THEN changed = -1
        IF k > 1 THEN result = result + ":"
        result = result + text
    NEXT
    IF changed THEN ClassSyntax_LowerDim$ = result + commentText
END FUNCTION

FUNCTION ClassSyntax_LowerDimStatement$ (statement$)
    DIM text AS STRING, item AS STRING, className AS STRING, value AS STRING, varName AS STRING
    DIM declared AS STRING, assigned AS STRING, n AS LONG, k AS LONG, i AS LONG, j AS LONG
    REDIM items(1 TO 16) AS STRING

    ClassSyntax_LowerDimStatement$ = statement$
    text = ClassSyntax_SingleSpaced$(statement$)
    IF UCASE$(LEFT$(text, 4)) <> "DIM " THEN EXIT FUNCTION
    n = SyntaxExt_SplitTop&(text, ",", items())
    FOR k = 1 TO n
        item = StdLib_TrimBlank$(items(k))
        value = ""
        i = ClassSyntax_NextWord&(item, 1, "AS")
        IF i THEN
            j = ClassSyntax_SkipBlanks&(item, i + 2)
            IF ClassSyntax_MatchTokenAt%(item, j, "NEW") THEN
                value = MID$(item, j)
                j = ClassSyntax_SkipBlanks&(item, j + 3)
            END IF
            className = MID$(item, j, SyntaxExt_WordEnd&(item, j) - j)
            IF ClassSyntax_FindRegistryClass&(className) THEN
                j = ClassSyntax_SkipBlanks&(item, j + LEN(className))
                IF LEN(value) = 0 AND MID$(item, j, 1) = "=" THEN value = StdLib_TrimBlank$(MID$(item, j + 1))
                IF LEN(value) THEN
                    varName = SyntaxExt_LastWord$(LEFT$(item, i - 1))
                    IF INSTR(varName, "(") THEN Give_Error "An array has no value of its own: NEW is for each element": EXIT FUNCTION
                    item = LEFT$(item, i - 1) + "AS " + className
                    assigned = assigned + ": " + varName + " = " + value
                END IF
            ELSE
                value = ""
            END IF
        END IF
        IF k > 1 THEN declared = declared + ", "
        declared = declared + item
    NEXT
    IF LEN(assigned) THEN ClassSyntax_LowerDimStatement$ = declared + assigned
END FUNCTION

FUNCTION ClassSyntax_RewriteObjects$ (sourceLine$)
    'a line of the program with everything that has to do with objects lowered
    DIM codeText AS STRING, commentText AS STRING, upper AS STRING
    IF classSyntaxRegistryCount = 0 THEN ClassSyntax_RewriteObjects$ = ClassSyntax_RewriteDispatch$(sourceLine$): EXIT FUNCTION
    codeText = SyntaxExt_CodePart$(sourceLine$, commentText)
    upper = UCASE$(codeText)
    IF INSTR(upper, "NEW") THEN codeText = ClassSyntax_LowerNew$(codeText)
    codeText = ClassSyntax_RewriteDispatch$(codeText)
    IF INSTR(upper, "=") > 0 OR INSTR(upper, "<>") > 0 THEN codeText = ClassSyntax_LowerCompare$(codeText)
    IF INSTR(UCASE$(codeText), "IS") THEN codeText = ClassSyntax_LowerIs$(codeText)
    IF INSTR(upper, "NOTHING") THEN codeText = ClassSyntax_LowerNothing$(codeText)
    ClassSyntax_RewriteObjects$ = codeText + commentText
END FUNCTION

FUNCTION ClassSyntax_FindStatic$ (className$, memberName$)
    'the variable or FUNCTION/SUB of a STATIC member of the class or of one it extends:
    '"V" or "P" and its name
    DIM k AS LONG, lines1 AS STRING, keyText AS STRING, p AS LONG, eqPos AS LONG, lineEnd AS LONG, nameText AS STRING
    k = ClassSyntax_FindRegistryClass&(className$)
    keyText = UCASE$(RTRIM$(memberName$))
    DO WHILE k
        lines1 = CHR$(10) + classSyntaxRegistryStatics(k) + CHR$(10)
        p = 1
        DO WHILE p < LEN(lines1)
            eqPos = INSTR(p, lines1, "=")
            IF eqPos = 0 THEN EXIT DO
            lineEnd = INSTR(eqPos, lines1, CHR$(10))
            nameText = MID$(lines1, p + 1, eqPos - p - 1)
            IF nameText = keyText OR ClassSyntax_RemoveTypeSuffix$((nameText)) = keyText THEN
                ClassSyntax_FindStatic$ = MID$(lines1, eqPos + 1, lineEnd - eqPos - 1)
                EXIT FUNCTION
            END IF
            p = lineEnd
        LOOP
        IF LEN(classSyntaxRegistryBase(k)) THEN k = ClassSyntax_FindRegistryClass&(classSyntaxRegistryBase(k)) ELSE k = 0
    LOOP
END FUNCTION

SUB ClassSyntax_StaticField (rawLine$)
    'STATIC name AS type [= value] in a class: one variable for all its objects
    DIM text AS STRING, commentText AS STRING, nameText AS STRING, full AS STRING, p AS LONG
    DIM value AS STRING
    text = ClassSyntax_SingleSpaced$(SyntaxExt_CodePart$(rawLine$, commentText))
    text = StdLib_LTrimBlank$(MID$(text, 7))
    p = SyntaxExt_WordEnd&(text, 1)
    IF p < 2 THEN Give_Error "Expected STATIC name AS type": EXIT SUB
    nameText = LEFT$(text, p - 1)
    full = "__QBNEX0_STATIC_" + ClassSyntax_SafeIdentifier$(classSyntaxClassName$) + "_" + nameText
    text = full + MID$(text, p)
    p = INSTR(text, "=")
    IF p THEN
        value = StdLib_TrimBlank$(MID$(text, p + 1))
        text = RTRIM$(LEFT$(text, p - 1))
    END IF
    ClassSyntax_AppendLine classSyntaxStaticLines, "DIM SHARED " + text
    IF LEN(value) THEN ClassSyntax_AppendLine classSyntaxStaticLines, full + " = " + value
    ClassSyntax_AppendLine classSyntaxOwnStatics, UCASE$(nameText) + "=V" + full
END SUB

FUNCTION ClassSyntax_FindHeader$ (className$, methodKey$)
    'the header of the procedure of a method, in the class or in one it extends
    DIM k AS LONG, p AS LONG, text AS STRING
    k = ClassSyntax_FindRegistryClass&(className$)
    DO WHILE k
        text = CHR$(10) + classSyntaxRegistryHeaders(k) + CHR$(10)
        p = INSTR(text, CHR$(10) + methodKey$ + "=")
        IF p THEN
            p = p + LEN(methodKey$) + 2
            ClassSyntax_FindHeader$ = MID$(text, p, INSTR(p, text, CHR$(10)) - p)
            EXIT FUNCTION
        END IF
        IF LEN(classSyntaxRegistryBase(k)) THEN k = ClassSyntax_FindRegistryClass&(classSyntaxRegistryBase(k)) ELSE k = 0
    LOOP
END FUNCTION

FUNCTION ClassSyntax_ArgList$ (params$)
    'the parameters params$ as the arguments that pass them on: ", a, b()"
    DIM n AS LONG, i AS LONG, text AS STRING, nameText AS STRING, list AS STRING
    REDIM parts(1 TO 16) AS STRING
    IF LEN(StdLib_TrimBlank$(params$)) = 0 THEN EXIT FUNCTION
    n = SyntaxExt_SplitTop&(params$, ",", parts())
    FOR i = 1 TO n
        text = StdLib_TrimBlank$(parts(i))
        IF UCASE$(LEFT$(text, 9)) = "OPTIONAL " THEN text = StdLib_LTrimBlank$(MID$(text, 10))
        nameText = ClassSyntax_FirstIdentifier$(text)
        IF INSTR(LEFT$(text, INSTR(text + "=", "=")), "(") THEN nameText = nameText + "()"
        list = list + ", " + nameText
    NEXT
    ClassSyntax_ArgList$ = list
END FUNCTION

FUNCTION ClassSyntax_Signature$ (headerLine$)
    'what a method and the one it replaces must have in common: SUB or FUNCTION, the types of
    'the parameters and of the result
    DIM kindText AS STRING, generatedName AS STRING, params AS STRING, returnClause AS STRING
    DIM n AS LONG, i AS LONG, p AS LONG, text AS STRING, r AS STRING, t AS STRING
    REDIM parts(1 TO 16) AS STRING
    ClassSyntax_SplitHeader headerLine$, kindText, generatedName, params, returnClause
    r = UCASE$(kindText)
    IF r = "FUNCTION" THEN
        t = UCASE$(StdLib_TrimBlank$(MID$(returnClause, 4)))
        IF LEN(t) THEN IF ClassSyntax_FindRegistryClass&(t) THEN t = "OBJECT"
        IF LEN(t) = 0 THEN t = ClassSyntax_TypeSuffix$(generatedName)
        r = r + ClassSyntax_TypeKey$(t)
    END IF
    IF LEN(StdLib_TrimBlank$(params)) THEN n = SyntaxExt_SplitTop&(params, ",", parts())
    FOR i = 1 TO n
        text = StdLib_TrimBlank$(parts(i))
        IF UCASE$(LEFT$(text, 9)) = "OPTIONAL " THEN text = StdLib_LTrimBlank$(MID$(text, 10))
        p = INSTR(text, "=")
        IF p THEN text = RTRIM$(LEFT$(text, p - 1))
        r = r + ","
        p = INSTR(UCASE$(text), " AS ")
        IF p THEN t = UCASE$(StdLib_TrimBlank$(MID$(text, p + 4))): text = LEFT$(text, p - 1) ELSE t = ""
        IF INSTR(text, "(") THEN r = r + "()": text = RTRIM$(LEFT$(text, INSTR(text, "(") - 1))
        IF LEN(t) = 0 THEN t = ClassSyntax_TypeSuffix$(text)
        r = r + ClassSyntax_TypeKey$(t)
    NEXT
    ClassSyntax_Signature$ = r
END FUNCTION

FUNCTION ClassSyntax_TypeKey$ (typeText$)
    'one spelling for a type and its symbol
    DIM t AS STRING
    t = typeText$
    IF LEFT$(t, 1) = "_" THEN t = MID$(t, 2)
    SELECT CASE t
        CASE "INTEGER": t = "%"
        CASE "LONG": t = "&"
        CASE "SINGLE", "": t = "!"
        CASE "DOUBLE": t = "#"
        CASE "STRING": t = "$"
        CASE "INTEGER64": t = "&&"
        CASE "FLOAT": t = "##"
        CASE "BYTE": t = "%%"
    END SELECT
    ClassSyntax_TypeKey$ = ":" + t
END FUNCTION

FUNCTION ClassSyntax_ProcName$ (headerLine$)
    'the name in QIR of the procedure with this header
    DIM kindText AS STRING, generatedName AS STRING, params AS STRING, returnClause AS STRING
    ClassSyntax_SplitHeader headerLine$, kindText, generatedName, params, returnClause
    IF UCASE$(kindText) = "FUNCTION" THEN kindText = "FUNC_" ELSE kindText = "SUB_"
    ClassSyntax_ProcName$ = kindText + UCASE$(ClassSyntax_RemoveTypeSuffix$(generatedName))
END FUNCTION

SUB ClassSyntax_FindOverrides
    'classSyntaxVirtual: for every method that a class further down replaces, the line
    '"procedure=class:procedure,..." with the classes whose objects run another one
    DIM b AS LONG, k AS LONG, c AS LONG, p AS LONG, eqPos AS LONG
    DIM lines1 AS STRING, text AS STRING, keyText AS STRING, own AS STRING, sig AS STRING, best AS STRING
    DIM found AS STRING, list AS STRING, u AS LONG, baseUdt AS LONG

    classSyntaxVirtual = CHR$(10)
    FOR b = 1 TO classSyntaxRegistryCount
        baseUdt = UdtByName&(UCASE$(classSyntaxRegistryName(b)))
        lines1 = classSyntaxRegistryHeaders(b)
        DO WHILE LEN(lines1)
            text = ClassSyntax_TakeLine$(lines1)
            eqPos = INSTR(text, "=")
            keyText = LEFT$(text, eqPos - 1)
            IF keyText <> "CONSTRUCTOR" THEN
                own = MID$(text, eqPos + 1)
                sig = ClassSyntax_Signature$(own)
                list = ""
                FOR k = b + 1 TO classSyntaxRegistryCount
                    u = UdtByName&(UCASE$(classSyntaxRegistryName(k)))
                    IF UdtExtends%(u, baseUdt) THEN
                        'the nearest class above u with a method that takes the place of this one
                        c = k: best = ""
                        DO WHILE c <> b AND c <> 0 AND LEN(best) = 0
                            found = CHR$(10) + classSyntaxRegistryHeaders(c) + CHR$(10)
                            p = INSTR(found, CHR$(10) + keyText + "=")
                            IF p THEN
                                p = p + LEN(keyText) + 2
                                best = MID$(found, p, INSTR(p, found, CHR$(10)) - p)
                                IF ClassSyntax_Signature$(best) <> sig THEN best = ""
                            END IF
                            c = ClassSyntax_FindRegistryClass&(classSyntaxRegistryBase(c))
                        LOOP
                        IF LEN(best) THEN list = list + str2$(u) + ":" + ClassSyntax_ProcName$(best) + ","
                    END IF
                NEXT
                IF LEN(list) THEN classSyntaxVirtual = classSyntaxVirtual + ClassSyntax_ProcName$(own) + "=" + list + CHR$(10)
            END IF
        LOOP
    NEXT
END SUB

SUB ClassSyntax_QueueGenerated
    'after the last line of the program: the procedures its objects need (ClassSyntax_Use)
    DIM p AS LONG, q AS LONG, nameText AS STRING, className AS STRING, header AS STRING
    DIM kindText AS STRING, generatedName AS STRING, params AS STRING, returnClause AS STRING, u AS LONG

    IF classSyntaxGenerated <> 0 OR classSyntaxRegistryCount = 0 THEN EXIT SUB
    classSyntaxGenerated = -1
    FOR u = 1 TO lasttype
        IF udtxforward(u) THEN Give_Error "The class " + RTRIM$(udtxcname(u)) + ", which a field names, is not declared": EXIT SUB
    NEXT
    IF syntaxExtMainPass = 0 THEN ClassSyntax_FindOverrides
    'their parameters have names no program has: a SUB T would clash with a "t" here
    ClassSyntax_QueueFunction "NOTHING", "", "__QBNEX0_ROOT"
    ClassSyntax_QueueFunction "ISNULL", "(__QBNEX0_O AS __QBNEX0_ROOT)", "LONG"
    ClassSyntax_QueueFunction "SAME", "(__QBNEX0_O AS __QBNEX0_ROOT, __QBNEX0_P AS __QBNEX0_ROOT)", "LONG"
    ClassSyntax_QueueDeferredLine "SUB __QBNEX0_DROP___QBNEX0_NOTHING: END SUB"
    ClassSyntax_QueueDeferredLine "SUB __QBNEX0_DROPTEXT (__QBNEX0_T AS STRING): END SUB"
    ClassSyntax_QueueDeferredLine "SUB __QBNEX0_DROPNUMBER (__QBNEX0_N AS _FLOAT): END SUB"
    FOR u = 1 TO classSyntaxRegistryCount
        className = classSyntaxRegistryName(u)
        ClassSyntax_QueueDeferredLine "SUB __QBNEX0_DROP_" + className + " (__QBNEX0_O AS " + className + "): END SUB"
        ClassSyntax_QueueFunction "ISA_" + className, "(__QBNEX0_O AS __QBNEX0_ROOT)", "LONG"
        ClassSyntax_QueueFunction "CLONE_" + className, "(__QBNEX0_O AS " + className + ")", className
        'the emitter makes the object, this fills in what it starts with
        ClassSyntax_QueueDeferredLine "SUB __QBNEX0_INIT_" + className + " (__QBNEX0_O AS " + className + ")"
        ClassSyntax_QueueDeferredLine "    __QBNEX0_O.Header.ClassID = __QBNEX_CLASSID_" + className + "&"
        ClassSyntax_QueueDeferredLine "END SUB"
    NEXT
    p = 2
    DO WHILE p <= LEN(classSyntaxUsed)
        q = INSTR(p, classSyntaxUsed, "|")
        nameText = MID$(classSyntaxUsed, p, q - p)
        p = q + 1
        className = MID$(nameText, 5) 'of NEW_
        header = ClassSyntax_FindHeader$(className, "CONSTRUCTOR")
        params = "": generatedName = ""
        IF LEN(header) THEN ClassSyntax_SplitHeader header, kindText, generatedName, params, returnClause
        IF LEN(params) THEN header = "(" + params + ")" ELSE header = ""
        ClassSyntax_QueueDeferredLine "FUNCTION __QBNEX0_" + nameText + " " + header + " AS " + className
        ClassSyntax_QueueDeferredLine "    DIM __QBNEX0_OBJECT AS " + className
        IF LEN(generatedName) THEN ClassSyntax_QueueDeferredLine "    " + generatedName + " __QBNEX0_OBJECT" + ClassSyntax_ArgList$(params)
        ClassSyntax_QueueDeferredLine "    __QBNEX0_" + nameText + " = __QBNEX0_OBJECT"
        ClassSyntax_QueueDeferredLine "END FUNCTION"
    LOOP
END SUB

SUB ClassSyntax_QueueFunction (name$, params$, typeText$)
    'a FUNCTION whose calls the emitter replaces (IrObjectCall$): only its declaration matters
    ClassSyntax_QueueDeferredLine "FUNCTION __QBNEX0_" + name$ + " " + params$ + " AS " + typeText$
    ClassSyntax_QueueDeferredLine "END FUNCTION"
END SUB

FUNCTION ClassSyntax_ConstructorTakes% (className$)
    'the constructor of the class has parameters
    DIM kindText AS STRING, generatedName AS STRING, params AS STRING, returnClause AS STRING, header AS STRING
    header = ClassSyntax_FindHeader$(className$, "CONSTRUCTOR")
    IF LEN(header) = 0 THEN EXIT FUNCTION
    ClassSyntax_SplitHeader header, kindText, generatedName, params, returnClause
    ClassSyntax_ConstructorTakes% = (LEN(params) > 0)
END FUNCTION

FUNCTION ClassSyntax_Super$ (rest$, atStart AS LONG)
    'SUPER in a method, with what follows it: the object as one of the base class. SUPER(...)
    'at the start of a statement is its constructor; any other SUPER is a name of the program
    DIM first AS STRING
    ClassSyntax_Super$ = "SUPER"
    first = LEFT$(StdLib_LTrimBlank$(rest$), 1)
    IF LEN(classSyntaxBaseName$) = 0 THEN
        IF first = "." OR (first = "(" AND atStart <> 0) THEN Give_Error "SUPER needs a class that EXTENDS another"
        EXIT FUNCTION
    END IF
    IF first <> "." AND (atStart = 0 OR first = "=") THEN EXIT FUNCTION
    IF classSyntaxMethodStatic THEN Give_Error "A STATIC method has no object: SUPER cannot be used": EXIT FUNCTION
    IF first = "." THEN
        ClassSyntax_Super$ = "__QBNEX0_AT_" + ClassSyntax_SafeIdentifier$(classSyntaxBaseName$) + "(self)"
    ELSEIF LEN(ClassSyntax_FindHeader$(classSyntaxBaseName$, "CONSTRUCTOR")) = 0 THEN
        ClassSyntax_Super$ = "__QBNEX0_DROP___QBNEX0_NOTHING" 'no constructor: nothing to do
    ELSE
        ClassSyntax_Super$ = "__QBNEX0_AT_" + ClassSyntax_SafeIdentifier$(classSyntaxBaseName$) + "(self).CONSTRUCTOR"
    END IF
END FUNCTION

FUNCTION ClassSyntax_ExitKind$ (codeText$)
    'EXIT METHOD, EXIT PROPERTY and EXIT CONSTRUCTOR leave the procedure made from it
    DIM text AS STRING, i AS LONG, j AS LONG, k AS LONG, word AS STRING
    text = codeText$
    ClassSyntax_ExitKind$ = text
    IF INSTR(UCASE$(text), "EXIT") = 0 THEN EXIT FUNCTION
    i = 1
    DO
        i = ClassSyntax_NextWord&(text, i, "EXIT")
        IF i = 0 THEN EXIT DO
        j = ClassSyntax_SkipBlanks&(text, i + 4)
        k = SyntaxExt_WordEnd&(text, j)
        word = UCASE$(MID$(text, j, k - j))
        IF word = "METHOD" OR word = "PROPERTY" OR word = "CONSTRUCTOR" THEN text = LEFT$(text, j - 1) + classSyntaxMethodKind$ + MID$(text, k)
        i = j
    LOOP
    ClassSyntax_ExitKind$ = text
END FUNCTION
