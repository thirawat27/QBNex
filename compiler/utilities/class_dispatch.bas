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
    DIM outputText AS STRING
    DIM codeText AS STRING
    DIM commentText AS STRING
    DIM currentChar AS STRING
    DIM i AS LONG
    DIM inString AS LONG
    DIM flushPos AS LONG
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

    flushPos = 1
    i = 1
    DO WHILE i <= LEN(codeText)
        currentChar = MID$(codeText, i, 1)
        after = 0
        IF currentChar = CHR$(34) THEN
            inString = NOT inString
        ELSEIF inString = 0 THEN
            IF hasData THEN after = ClassSyntax_SkipDataAt&(codeText, i)
            IF currentChar = "." THEN
                after = ClassSyntax_DispatchAt&(codeText, i, flushPos, outputText)
                IF after THEN flushPos = after
            END IF
        END IF
        IF after THEN i = after ELSE i = i + 1
    LOOP

    IF flushPos <= LEN(codeText) THEN outputText = outputText + MID$(codeText, flushPos)
    ClassSyntax_RewriteDispatch$ = outputText + commentText
END FUNCTION

FUNCTION ClassSyntax_SkipDataAt& (codeText AS STRING, i AS LONG)
    'the position after the DATA statement that starts at i, 0 when none does: the variable
    'data.x and the field x.data are not one
    IF ClassSyntax_MatchTokenAt%(codeText, i, "DATA") = 0 THEN EXIT FUNCTION
    IF SyntaxExt_WordEnd&(codeText, i) <> i + 4 OR RIGHT$(LEFT$(codeText, i - 1), 1) = "." THEN EXIT FUNCTION
    ClassSyntax_SkipDataAt& = SyntaxExt_SkipData&(codeText, i + 4)
END FUNCTION

FUNCTION ClassSyntax_DispatchAt& (codeText AS STRING, dot AS LONG, flushPos AS LONG, outputText AS STRING)
    'Adds the text from flushPos on to outputText with the method call around the "." at dot
    'rewritten, and gives the position after the call; 0 (and nothing added) when it is none.
    DIM methodStart AS LONG
    DIM afterName AS LONG
    DIM after AS LONG
    DIM closePos AS LONG
    DIM objectEnd AS LONG
    DIM objectStart AS LONG
    DIM hasParen AS LONG
    DIM atStart AS LONG
    DIM methodName AS STRING
    DIM className AS STRING
    DIM generatedName AS STRING
    DIM objectExpr AS STRING
    DIM textBefore AS STRING

    methodStart = ClassSyntax_SkipBlanks&(codeText, dot + 1)
    afterName = methodStart
    DO WHILE afterName <= LEN(codeText)
        IF ClassSyntax_IsIdentifierChar%(MID$(codeText, afterName, 1)) = 0 AND ClassSyntax_IsTypeSuffixChar%(MID$(codeText, afterName, 1)) = 0 THEN EXIT DO
        afterName = afterName + 1
    LOOP
    methodName = MID$(codeText, methodStart, afterName - methodStart)
    IF LEN(methodName) = 0 THEN EXIT FUNCTION
    after = ClassSyntax_SkipBlanks&(codeText, afterName)
    '"x.inner.Add" goes on with a name; the point of "x.Add .5" starts a number
    IF MID$(codeText, after, 1) = "." AND INSTR(DECIMAL_DIGITS, MID$(codeText + " ", after + 1, 1)) = 0 THEN EXIT FUNCTION

    objectEnd = ClassSyntax_SkipLeftSpaces&(codeText, dot - 1)
    objectStart = ClassSyntax_FindDispatchObjectStart&(codeText, objectEnd)
    IF objectStart <= 0 OR objectStart < flushPos THEN EXIT FUNCTION
    objectExpr = MID$(codeText, objectStart, objectEnd - objectStart + 1)
    className = ClassSyntax_ResolveDispatchType$(objectExpr)
    IF LEN(className) = 0 THEN EXIT FUNCTION
    objectExpr = StdLib_TrimBlank$(objectExpr)
    textBefore = outputText + MID$(codeText, flushPos, objectStart - flushPos)
    atStart = ClassSyntax_AtStatementStart%(textBefore)

    IF MID$(codeText, after, 1) = "(" THEN
        closePos = ClassSyntax_FindMatchingCloseParen&(codeText, after)
        hasParen = -1
        IF atStart THEN hasParen = ClassSyntax_ClosesArguments%(codeText, closePos)
    END IF

    generatedName = ClassSyntax_FindGeneratedMethod$(className, methodName)
    IF LEN(generatedName) = 0 THEN
        generatedName = ClassSyntax_TypeMethod$(className, methodName)
    ELSEIF hasParen = 0 THEN
        'without brackets only where the object has no field of that name
        IF ClassSyntax_HasField%(ClassSyntax_FindUDTIndex&(className), methodName) THEN EXIT FUNCTION
    END IF
    IF LEN(generatedName) = 0 THEN EXIT FUNCTION

    IF hasParen THEN
        IF closePos = 0 THEN EXIT FUNCTION
        outputText = textBefore + ClassSyntax_BracketCall$(generatedName, objectExpr, MID$(codeText, after + 1, closePos - after - 1), atStart)
        ClassSyntax_DispatchAt& = closePos + 1
    ELSE
        outputText = textBefore + ClassSyntax_PlainCall$(generatedName, objectExpr, MID$(codeText, after), atStart, after > afterName)
        ClassSyntax_DispatchAt& = after
    END IF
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
    callText = callText + generatedName + "(" + object
    IF LEN(StdLib_TrimBlank$(argsText)) THEN callText = callText + ", " + argsText
    ClassSyntax_BracketCall$ = callText + ")"
END FUNCTION

FUNCTION ClassSyntax_PlainCall$ (generatedName AS STRING, objectExpr AS STRING, rest AS STRING, atStart AS LONG, blankAfter AS LONG)
    'a method without brackets: "x.Clear" and "x.Add item$" as a statement (rest is what
    'follows), "x.Count" in an expression
    DIM callText AS STRING
    IF atStart THEN
        callText = generatedName + " " + objectExpr
        IF LEN(rest) = 0 OR LEFT$(rest, 1) = ":" OR UCASE$(LEFT$(rest, 5)) = "ELSE " OR UCASE$(rest) = "ELSE" THEN
            callText = callText + " "
        ELSE
            callText = callText + ", "
        END IF
    ELSE
        callText = generatedName + "(" + objectExpr + ")"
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
