' object.method(...) becomes a call of the procedure of the method (part of qbnex.bas)

FUNCTION ClassSyntax_AtStatementStart% (textBefore$)
    'nothing but a statement boundary precedes: start of the line (or a line number), ":",
    'THEN or ELSE
    DIM t AS STRING

    t = UCASE$(StdLib_TrimBlank$(textBefore$))
    IF t >= "0" AND t < ":" THEN t = MID$(t, SyntaxExt_WordEnd&(t, 1))
    IF LEN(t) = 0 OR RIGHT$(t, 1) = ":" THEN ClassSyntax_AtStatementStart% = -1: EXIT FUNCTION
    IF LEN(t) < 4 THEN EXIT FUNCTION
    IF ClassSyntax_MatchTokenAt%(t, LEN(t) - 3, "THEN") OR ClassSyntax_MatchTokenAt%(t, LEN(t) - 3, "ELSE") THEN ClassSyntax_AtStatementStart% = -1
END FUNCTION

FUNCTION ClassSyntax_RewriteDispatch$ (sourceLine$)
    'object.method(...) becomes a call of the procedure made from the method
    DIM codeText AS STRING
    DIM commentText AS STRING
    DIM currentChar AS STRING
    DIM i AS LONG
    DIM inString AS LONG
    DIM hasData AS LONG
    DIM after AS LONG

    'a dispatch needs "object.method(" with a registered class: skip the character scan
    'of every source line when there is no class or no "."
    IF (classSyntaxRegistryCount = 0 AND classSyntaxTypedVars = 0) OR INSTR(sourceLine$, ".") = 0 THEN
        ClassSyntax_RewriteDispatch$ = sourceLine$
        EXIT FUNCTION
    END IF

    'the text of DATA, and a comment, stay as they are
    codeText = SyntaxExt_CodePart$(sourceLine$, commentText)
    hasData = INSTR(UCASE$(codeText), "DATA")

    i = 1
    DO WHILE i <= LEN(codeText)
        currentChar = MID$(codeText, i, 1)
        after = 0
        IF currentChar = CHR$(34) THEN
            inString = NOT inString
        ELSEIF inString = 0 THEN
            IF hasData THEN after = ClassSyntax_SkipDataAt&(codeText, i)
            IF currentChar = "." THEN after = ClassSyntax_DispatchAt&(codeText, i)
            IF Error_Happened THEN EXIT FUNCTION
        END IF
        IF after THEN i = after ELSE i = i + 1
    LOOP

    ClassSyntax_RewriteDispatch$ = codeText + commentText
END FUNCTION

FUNCTION ClassSyntax_SkipDataAt& (codeText AS STRING, i AS LONG)
    'the position after the DATA statement that starts at i, 0 when none does: the variable
    'data.x and the field x.data are not one
    IF ClassSyntax_MatchTokenAt%(codeText, i, "DATA") = 0 THEN EXIT FUNCTION
    IF SyntaxExt_WordEnd&(codeText, i) <> i + 4 OR RIGHT$(LEFT$(codeText, i - 1), 1) = "." THEN EXIT FUNCTION
    ClassSyntax_SkipDataAt& = SyntaxExt_SkipData&(codeText, i + 4)
END FUNCTION

FUNCTION ClassSyntax_DispatchAt& (codeText AS STRING, dot AS LONG)
    'Rewrites the method call around the "." at dot in codeText, and gives the position to
    'go on from: what the call has in its brackets is looked at next. 0 when it is none.
    DIM methodStart AS LONG
    DIM afterName AS LONG
    DIM after AS LONG
    DIM closePos AS LONG
    DIM objectEnd AS LONG
    DIM objectStart AS LONG
    DIM hasParen AS LONG
    DIM atStart AS LONG
    DIM isField AS LONG
    DIM isCall AS LONG
    DIM follows AS STRING
    DIM methodName AS STRING
    DIM className AS STRING
    DIM generatedName AS STRING
    DIM objectExpr AS STRING
    DIM textBefore AS STRING
    DIM callText AS STRING
    DIM member AS STRING
    DIM unused AS STRING

    methodStart = ClassSyntax_SkipBlanks&(codeText, dot + 1)
    afterName = methodStart
    DO WHILE afterName <= LEN(codeText)
        IF ClassSyntax_IsIdentifierChar%(MID$(codeText, afterName, 1)) = 0 AND ClassSyntax_IsTypeSuffixChar%(MID$(codeText, afterName, 1)) = 0 THEN EXIT DO
        afterName = afterName + 1
    LOOP
    methodName = MID$(codeText, methodStart, afterName - methodStart)
    IF LEN(methodName) = 0 THEN EXIT FUNCTION
    after = ClassSyntax_SkipBlanks&(codeText, afterName)
    follows = MID$(codeText, after, 1)
    'the point of "x.Add .5" starts a number
    IF follows = "." AND after > afterName AND INSTR(DECIMAL_DIGITS, MID$(codeText + " ", after + 1, 1)) > 0 THEN follows = ""

    objectEnd = ClassSyntax_SkipLeftSpaces&(codeText, dot - 1)
    objectStart = ClassSyntax_FindDispatchObjectStart&(codeText, objectEnd)
    IF objectStart <= 0 THEN EXIT FUNCTION
    objectExpr = StdLib_TrimBlank$(MID$(codeText, objectStart, objectEnd - objectStart + 1))
    className = ClassSyntax_ResolveDispatchType$((objectExpr))
    textBefore = LEFT$(codeText, objectStart - 1)
    atStart = ClassSyntax_AtStatementStart%((textBefore))

    IF LEN(className) = 0 THEN
        'Dog.count and Dog.Create(...): the class itself
        IF ClassSyntax_IsClassName%((objectExpr)) = 0 THEN EXIT FUNCTION
        member = ClassSyntax_FindStatic$(objectExpr, methodName)
        IF LEN(member) = 0 THEN Give_Error "The class " + objectExpr + " has no STATIC member " + methodName: EXIT FUNCTION
    ELSE
        isCall = LEN(ClassSyntax_CallType$((objectExpr)))
        isField = ClassSyntax_HasField%(ClassSyntax_FindUDTIndex&(className), methodName)
        generatedName = ClassSyntax_FindGeneratedMethod$(className, methodName)
        IF isField = 0 AND LEN(generatedName) = 0 THEN member = ClassSyntax_FindStatic$(className, methodName)
    END IF
    IF LEFT$(member, 1) = "V" THEN
        codeText = textBefore + MID$(member, 2) + MID$(codeText, afterName)
        ClassSyntax_DispatchAt& = LEN(textBefore) + LEN(member)
        EXIT FUNCTION
    ELSEIF LEN(member) THEN
        generatedName = MID$(member, 2)
        objectExpr = ""
    END IF

    IF atStart <> 0 AND follows = "=" AND isField = 0 AND LEN(className) > 0 THEN
        'x.Name = value with a PROPERTY SET of that name
        callText = ClassSyntax_FindGeneratedMethod$(className, "LET:" + methodName)
        IF LEN(callText) THEN
            closePos = ClassSyntax_StatementEnd&(codeText, after + 1)
            ClassSyntax_DispatchAt& = LEN(textBefore) + 6 + LEN(callText)
            codeText = textBefore + "CALL " + callText + "(" + objectExpr + ", " + StdLib_TrimBlank$(MID$(codeText, after + 1, closePos - after - 1)) + ")" + MID$(codeText, closePos)
            EXIT FUNCTION
        END IF
        IF LEN(generatedName) > 0 AND ClassSyntax_FindRegistryClass&(className) > 0 THEN Give_Error methodName + " cannot be given a value: it is no field, and " + className + " has no PROPERTY SET of that name": EXIT FUNCTION
    END IF

    IF follows = "." THEN atStart = 0 'x.Owner.Name = ...: the call gives an object
    IF follows = "(" THEN
        closePos = ClassSyntax_FindMatchingCloseParen&(codeText, after)
        hasParen = -1
        IF atStart THEN hasParen = ClassSyntax_ClosesArguments%(codeText, closePos)
        IF closePos THEN IF MID$(codeText, ClassSyntax_SkipBlanks&(codeText, closePos + 1), 1) = "." THEN atStart = 0
    END IF

    'without brackets only where the object has no field of that name
    IF isField <> 0 AND hasParen = 0 THEN generatedName = ""
    IF LEN(generatedName) = 0 THEN
        IF isField = 0 THEN
            IF UCASE$(methodName) = "CLONE" AND ClassSyntax_FindRegistryClass&(className) > 0 THEN
                generatedName = "__QBNEX0_CLONE_" + ClassSyntax_SafeIdentifier$(className)
                atStart = 0
            ELSE
                IF follows <> "." THEN generatedName = ClassSyntax_TypeMethod$(className, methodName)
                IF syntaxExtMainPass <> 0 AND ClassSyntax_FindRegistryClass&(className) > 0 AND ClassSyntax_IsProcedure%(generatedName) = 0 THEN Give_Error "The class " + className + " has no member " + methodName: EXIT FUNCTION
            END IF
        ELSEIF isCall THEN
            'a field of the object that a FUNCTION gives
            callText = "__QBNEX0_AT_" + ClassSyntax_SafeIdentifier$(className) + "("
            codeText = textBefore + callText + objectExpr + ")" + MID$(codeText, dot)
            ClassSyntax_DispatchAt& = LEN(textBefore) + LEN(callText) + LEN(objectExpr) + 3
            EXIT FUNCTION
        END IF
    END IF
    IF LEN(generatedName) = 0 THEN EXIT FUNCTION

    IF atStart THEN unused = ClassSyntax_UnusedResult$(className, generatedName, LEFT$(member, 1) = "F")
    IF LEN(unused) THEN
        IF hasParen = 0 THEN
            closePos = ClassSyntax_StatementEnd&(codeText, after)
            callText = StdLib_TrimBlank$(MID$(codeText, after, closePos - after))
        ELSE
            callText = MID$(codeText, after + 1, closePos - after - 1)
            closePos = closePos + 1
        END IF
        callText = unused + " " + ClassSyntax_BracketCall$(generatedName, objectExpr, callText, 0)
        after = closePos
    ELSEIF hasParen THEN
        IF closePos = 0 THEN EXIT FUNCTION
        callText = ClassSyntax_BracketCall$(generatedName, objectExpr, MID$(codeText, after + 1, closePos - after - 1), atStart)
        after = closePos + 1
    ELSE
        callText = ClassSyntax_PlainCall$(generatedName, objectExpr, MID$(codeText, after), atStart, after > afterName)
    END IF
    codeText = textBefore + callText + MID$(codeText, after)
    ClassSyntax_DispatchAt& = LEN(textBefore) + INSTR(callText, generatedName) + LEN(generatedName)
END FUNCTION

FUNCTION ClassSyntax_IsProcedure% (generatedName AS STRING)
    'the program has a SUB or FUNCTION of that name
    DIM nameText AS STRING
    IF LEN(generatedName) = 0 THEN EXIT FUNCTION
    nameText = ClassSyntax_RemoveTypeSuffix$(generatedName)
    ClassSyntax_IsProcedure% = (HashFind(nameText, HASHFLAG_SUB + HASHFLAG_FUNCTION, hashresflags, hashresref) <> 0)
END FUNCTION

FUNCTION ClassSyntax_UnusedResult$ (className AS STRING, generatedName AS STRING, isFunction AS LONG)
    'a method that is a FUNCTION, called as a statement: the SUB that takes the result nobody
    'wants (ClassSyntax_QueueGenerated); "" for a SUB
    DIM k AS LONG, found AS LONG, t AS STRING
    found = isFunction
    k = ClassSyntax_FindRegistryClass&(className)
    DO WHILE k <> 0 AND found = 0
        found = INSTR(classSyntaxRegistryHeaders(k), "=FUNCTION " + generatedName + "(")
        IF LEN(classSyntaxRegistryBase(k)) THEN k = ClassSyntax_FindRegistryClass&(classSyntaxRegistryBase(k)) ELSE k = 0
    LOOP
    IF found = 0 THEN EXIT FUNCTION
    t = FunctionType$(generatedName)
    IF RIGHT$(generatedName, 1) = "$" OR LEFT$(t, 6) = "STRING" THEN
        ClassSyntax_UnusedResult$ = "__QBNEX0_DROPTEXT"
    ELSEIF ClassSyntax_FindRegistryClass&(t) THEN
        ClassSyntax_UnusedResult$ = "__QBNEX0_DROP_" + ClassSyntax_SafeIdentifier$(t)
    ELSE
        ClassSyntax_UnusedResult$ = "__QBNEX0_DROPNUMBER"
    END IF
END FUNCTION

FUNCTION ClassSyntax_StatementEnd& (codeText AS STRING, first AS LONG)
    'the position of the ":" or ELSE that ends the statement with the code from first on
    DIM i AS LONG
    DIM depth AS LONG
    DIM c AS STRING
    i = first
    DO WHILE i <= LEN(codeText)
        c = MID$(codeText, i, 1)
        IF c = CHR$(34) THEN
            i = INSTR(i + 1, codeText, c)
            IF i = 0 THEN i = LEN(codeText) + 1: EXIT DO
        ELSEIF c = "(" THEN
            depth = depth + 1
        ELSEIF c = ")" THEN
            depth = depth - 1
        ELSEIF depth = 0 THEN
            IF c = ":" THEN EXIT DO
            IF ClassSyntax_MatchTokenAt%(codeText, i, "ELSE") THEN
                IF MID$(codeText, i - 1, 1) <> "." THEN EXIT DO
            END IF
        END IF
        i = i + 1
    LOOP
    ClassSyntax_StatementEnd& = i
END FUNCTION

FUNCTION ClassSyntax_ClosesArguments% (codeText AS STRING, closePos AS LONG)
    'whether the bracket at closePos ends the arguments of a method called as a statement:
    'in x.Add (1 + 2) * 3 the brackets are only the start of the first argument
    DIM rest AS STRING
    ClassSyntax_ClosesArguments% = -1
    IF closePos = 0 THEN EXIT FUNCTION
    rest = StdLib_LTrimBlank$(MID$(codeText, closePos + 1))
    IF LEN(rest) = 0 THEN EXIT FUNCTION
    IF INSTR(":=.", LEFT$(rest, 1)) = 0 AND ClassSyntax_MatchTokenAt%(rest, 1, "ELSE") = 0 THEN ClassSyntax_ClosesArguments% = 0
END FUNCTION

FUNCTION ClassSyntax_BracketCall$ (generatedName AS STRING, objectExpr AS STRING, argsText AS STRING, atStart AS LONG)
    'object.method(arguments). As a statement with CALL, or the object in brackets would be
    'an expression (a TYPE cannot be one)
    DIM object AS STRING, callText AS STRING
    object = objectExpr
    DO WHILE ClassSyntax_IsWrappedExpression%(object)
        object = StdLib_TrimBlank$(MID$(object, 2, LEN(object) - 2))
    LOOP
    IF atStart THEN callText = "CALL "
    callText = callText + generatedName
    IF LEN(object) > 0 AND LEN(StdLib_TrimBlank$(argsText)) > 0 THEN object = object + ", "
    object = object + argsText
    'a STATIC method without arguments has no brackets
    IF LEN(StdLib_TrimBlank$(object)) THEN callText = callText + "(" + object + ")"
    ClassSyntax_BracketCall$ = callText
END FUNCTION

FUNCTION ClassSyntax_PlainCall$ (generatedName AS STRING, objectExpr AS STRING, rest AS STRING, atStart AS LONG, blankAfter AS LONG)
    'a method without brackets: "x.Clear" and "x.Add item$" as a statement (rest is what
    'follows), "x.Count" in an expression
    DIM callText AS STRING
    IF atStart THEN
        callText = generatedName + " " + objectExpr
        IF LEN(rest) = 0 OR LEFT$(rest, 1) = ":" OR UCASE$(LEFT$(rest, 5)) = "ELSE " OR UCASE$(rest) = "ELSE" THEN
            callText = callText + " "
        ELSEIF LEN(objectExpr) THEN
            callText = callText + ", "
        END IF
    ELSE
        callText = generatedName
        IF LEN(objectExpr) THEN callText = callText + "(" + objectExpr + ")"
        IF blankAfter THEN callText = callText + " "
    END IF
    ClassSyntax_PlainCall$ = callText
END FUNCTION

FUNCTION ClassSyntax_SkipBlanks& (t AS STRING, first AS LONG)
    'the first position from first on that is no space or tab
    DIM p AS LONG
    p = first
    DO WHILE p <= LEN(t)
        IF ASC(t, p) <> 32 AND ASC(t, p) <> 9 THEN EXIT DO
        p = p + 1
    LOOP
    ClassSyntax_SkipBlanks& = p
END FUNCTION
