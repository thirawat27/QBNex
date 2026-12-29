'DEF FN, both QBasic forms:
'
'    DEF FnName[(parameters)] = expression
'
'    DEF FnName[(parameters)]
'        statements             (FnName = value, EXIT DEF, STATIC variables)
'    END DEF
'
'The main source is rewritten once, when it is loaded (lineinput3load): the DEF FN lines
'become spaces (so offsets and line numbers in diagnostics stay right) and an equivalent
'FUNCTION is appended after the program through imports_body.bas
'(StdLib_PrepareHoistedImports):
'
'    FUNCTION FnName (parameters)
'    SHARED QBNEX_DEFFN a, b, c()   <- module-level names the definition uses
'    statements / FnName = expression
'    END FUNCTION
'
'Like DEF FN, the function can be called anywhere in the module and sees the module's
'variables; variables declared STATIC in a multi-line definition stay local.

FUNCTION DefFn_IsIdStart% (c AS STRING)
    DIM a AS LONG
    a = ASC(UCASE$(c))
    DefFn_IsIdStart% = (a >= 65 AND a <= 90)
END FUNCTION

FUNCTION DefFn_IsIdChar% (c AS STRING)
    DIM a AS LONG
    a = ASC(UCASE$(c))
    DefFn_IsIdChar% = (a >= 65 AND a <= 90) OR (a >= 48 AND a <= 57) OR c = "_" OR c = "."
END FUNCTION

FUNCTION DefFn_IsSuffix% (c AS STRING)
    DefFn_IsSuffix% = INSTR("$%&!#~`", c) > 0
END FUNCTION

'n without its type suffix.
FUNCTION DefFn_BaseName$ (n AS STRING)
    DIM i AS LONG
    i = LEN(n)
    DO WHILE i > 1
        IF DefFn_IsSuffix%(MID$(n, i, 1)) = 0 THEN EXIT DO
        i = i - 1
    LOOP
    DefFn_BaseName$ = LEFT$(n, i)
END FUNCTION

'Removes a trailing ' comment that is outside string literals.
FUNCTION DefFn_StripComment$ (t AS STRING)
    DIM i AS LONG, inQuote AS INTEGER, c AS STRING
    FOR i = 1 TO LEN(t)
        c = MID$(t, i, 1)
        IF c = CHR$(34) THEN inQuote = NOT inQuote
        IF c = "'" AND inQuote = 0 THEN DefFn_StripComment$ = RTRIM$(LEFT$(t, i - 1)): EXIT FUNCTION
    NEXT
    DefFn_StripComment$ = RTRIM$(t)
END FUNCTION

'Leading spaces and tabs removed.
FUNCTION DefFn_Trim$ (t AS STRING)
    DIM s AS STRING
    s = LTRIM$(t)
    DO WHILE LEFT$(s, 1) = CHR$(9)
        s = LTRIM$(MID$(s, 2))
    LOOP
    DefFn_Trim$ = s
END FUNCTION

'Splits a DEF FN line. Returns 1 for the single-line form (expr set), 2 for the head of
'the multi-line form, 0 when lineText is not a DEF FN.
FUNCTION DefFn_Parse% (lineText AS STRING, fnName AS STRING, params AS STRING, expr AS STRING)
    DIM t AS STRING, i AS LONG, depth AS LONG, c AS STRING
    DefFn_Parse% = 0
    t = DefFn_Trim$(lineText)
    IF UCASE$(LEFT$(t, 3)) <> "DEF" THEN EXIT FUNCTION
    c = MID$(t, 4, 1)
    IF c <> " " AND c <> CHR$(9) THEN EXIT FUNCTION
    t = DefFn_Trim$(MID$(t, 4))
    IF UCASE$(LEFT$(t, 2)) <> "FN" THEN EXIT FUNCTION
    i = 3
    DO WHILE i <= LEN(t)
        IF DefFn_IsIdChar%(MID$(t, i, 1)) = 0 THEN EXIT DO
        i = i + 1
    LOOP
    DO WHILE i <= LEN(t)
        IF DefFn_IsSuffix%(MID$(t, i, 1)) = 0 THEN EXIT DO
        i = i + 1
    LOOP
    fnName = LEFT$(t, i - 1)
    t = LTRIM$(MID$(t, i))
    params = ""
    IF LEFT$(t, 1) = "(" THEN
        depth = 0
        FOR i = 1 TO LEN(t)
            c = MID$(t, i, 1)
            IF c = "(" THEN depth = depth + 1
            IF c = ")" THEN
                depth = depth - 1
                IF depth = 0 THEN EXIT FOR
            END IF
        NEXT
        IF depth <> 0 THEN EXIT FUNCTION
        params = MID$(t, 2, i - 2)
        t = LTRIM$(MID$(t, i + 1))
    END IF
    t = DefFn_StripComment$(t)
    IF LEN(t) = 0 THEN DefFn_Parse% = 2: EXIT FUNCTION
    IF LEFT$(t, 1) <> "=" THEN EXIT FUNCTION
    expr = LTRIM$(MID$(t, 2))
    IF LEN(expr) = 0 THEN EXIT FUNCTION
    DefFn_Parse% = 1
END FUNCTION

'"|NAME1|NAME2|" of a parameter list such as "x, y AS INTEGER, s$".
FUNCTION DefFn_ParamNames$ (params AS STRING)
    DIM r AS STRING, p AS STRING, i AS LONG, j AS LONG
    r = "|"
    p = params + ","
    DO WHILE LEN(p)
        i = INSTR(p, ",")
        j = INSTR(LTRIM$(LEFT$(p, i - 1)), " ")
        IF j THEN r = r + UCASE$(LEFT$(LTRIM$(LEFT$(p, i - 1)), j - 1)) + "|" ELSE r = r + UCASE$(LTRIM$(RTRIM$(LEFT$(p, i - 1)))) + "|"
        p = MID$(p, i + 1)
    LOOP
    DefFn_ParamNames$ = r
END FUNCTION

'Comma-separated names that code reads or writes, "name()" for one followed by a bracket: the
'module's variables, arrays, constants and procedures (SHARED sorts them out, see
'statements\shared.bas). Skipped: parameters, the names in notHere, keywords and built-in
'SUB/FUNCTIONs, labels (after GOTO/GOSUB/RESUME/RESTORE/RUN, or "name:" starting a line),
'DATA items and names starting with "_".
FUNCTION DefFn_SharedList$ (code AS STRING, fnName AS STRING, paramNames AS STRING, notHere AS STRING)
    DIM i AS LONG, j AS LONG, c AS STRING, nm AS STRING, u AS STRING, k AS LONG
    DIM seen AS STRING, r AS STRING, notShared AS STRING, prevWord AS STRING
    DIM lineStart AS LONG, isArray AS LONG, rf AS LONG, rr AS LONG, baseName AS STRING
    notShared = "|AND|OR|XOR|NOT|MOD|EQV|IMP|TIMER|RND|INKEY$|DATE$|TIME$|CSRLIN|FREEFILE|ERR|ERL|COMMAND$|"
    notShared = notShared + "IF|THEN|ELSE|ELSEIF|END|FOR|TO|STEP|NEXT|DO|LOOP|WHILE|WEND|UNTIL|GOTO|GOSUB|RETURN|"
    notShared = notShared + "EXIT|FUNCTION|DEF|SELECT|CASE|IS|LET|DIM|REDIM|AS|STATIC|SHARED|CONST|INTEGER|LONG|"
    notShared = notShared + "SINGLE|DOUBLE|STRING|PRINT|USING|INPUT|LINE|ON|ERROR|RESUME|CALL|STOP|SYSTEM|SWAP|"
    seen = "|"
    prevWord = ""
    lineStart = -1
    i = 1
    DO WHILE i <= LEN(code)
        c = MID$(code, i, 1)
        IF c = CHR$(10) THEN
            lineStart = -1: prevWord = "": i = i + 1
        ELSEIF c = CHR$(34) THEN
            j = INSTR(i + 1, code, CHR$(34))
            IF j = 0 THEN EXIT DO
            i = j + 1: lineStart = 0
        ELSEIF c = "&" THEN
            'a &H/&O/&B literal: skip its digits
            i = i + 2
            DO WHILE i <= LEN(code)
                IF DefFn_IsIdChar%(MID$(code, i, 1)) = 0 THEN EXIT DO
                i = i + 1
            LOOP
            lineStart = 0
        ELSEIF (ASC(c) >= 48 AND ASC(c) <= 57) OR c = "." THEN
            'a number (or a line number), with its exponent (1E-3, 2D+4) and type suffix
            DO WHILE i <= LEN(code)
                c = UCASE$(MID$(code, i, 1))
                IF (c = "E" OR c = "D") AND INSTR("+-", MID$(code, i + 1, 1)) > 0 THEN
                    i = i + 2
                ELSEIF DefFn_IsIdChar%(c) OR DefFn_IsSuffix%(c) THEN
                    i = i + 1
                ELSE
                    EXIT DO
                END IF
            LOOP
        ELSEIF DefFn_IsIdStart%(c) OR c = "_" THEN
            j = i
            DO WHILE j <= LEN(code)
                IF DefFn_IsIdChar%(MID$(code, j, 1)) = 0 THEN EXIT DO
                j = j + 1
            LOOP
            DO WHILE j <= LEN(code)
                IF DefFn_IsSuffix%(MID$(code, j, 1)) = 0 THEN EXIT DO
                j = j + 1
            LOOP
            nm = MID$(code, i, j - i)
            i = j
            k = i
            DO WHILE MID$(code, k, 1) = " "
                k = k + 1
            LOOP
            u = UCASE$(nm)
            isArray = (MID$(code, k, 1) = "(")
            IF u = "DATA" OR u = "REM" THEN
                'the rest of the line is not code
                DO WHILE i <= LEN(code)
                    IF MID$(code, i, 1) = CHR$(10) THEN EXIT DO
                    i = i + 1
                LOOP
            ELSEIF lineStart <> 0 AND MID$(code, k, 1) = ":" AND isArray = 0 THEN
                'a label definition
            ELSEIF INSTR("|GOTO|GOSUB|RESUME|RESTORE|RUN|", "|" + prevWord + "|") THEN
                'a label reference
            ELSEIF LEFT$(u, 1) <> "_" AND DefFn_BaseName$(u) <> UCASE$(DefFn_BaseName$(fnName)) AND INSTR(paramNames + notHere + notShared + seen, "|" + u + "|") = 0 THEN
                'built-in names are hashed without their type suffix (LEFT$ is "LEFT")
                IF isArray THEN baseName = DefFn_BaseName$(u) ELSE baseName = u
                IF HashFind(u, HASHFLAG_RESERVED + HASHFLAG_OPERATOR + HASHFLAG_TYPE + HASHFLAG_SUB + HASHFLAG_FUNCTION + HASHFLAG_CUSTOMSYNTAX, rf, rr) = 0 AND HashFind(baseName, HASHFLAG_RESERVED + HASHFLAG_SUB + HASHFLAG_FUNCTION, rf, rr) = 0 THEN
                    seen = seen + u + "|"
                    IF LEN(r) THEN r = r + ", "
                    IF isArray THEN r = r + nm + "()" ELSE r = r + nm
                END IF
            END IF
            prevWord = u
            lineStart = 0
        ELSE
            IF c = ":" THEN prevWord = ""
            IF c <> " " AND c <> CHR$(9) THEN lineStart = 0
            i = i + 1
        END IF
    LOOP
    DefFn_SharedList$ = r
END FUNCTION

'text with every "EXIT DEF" outside string literals replaced by "EXIT FUNCTION".
FUNCTION DefFn_ExitDef$ (text AS STRING)
    DIM t AS STRING, u AS STRING, i AS LONG, inQuote AS INTEGER, c AS STRING
    t = text
    i = 1
    DO WHILE i <= LEN(t)
        c = MID$(t, i, 1)
        IF c = CHR$(34) THEN inQuote = NOT inQuote
        IF inQuote = 0 AND UCASE$(c) = "E" THEN
            u = UCASE$(MID$(t, i, 8))
            IF u = "EXIT DEF" AND DefFn_IsIdChar%(MID$(t, i + 8, 1) + " ") = 0 THEN
                IF i = 1 OR DefFn_IsIdChar%(MID$(t, i - 1, 1) + " ") = 0 THEN
                    t = LEFT$(t, i - 1) + "EXIT FUNCTION" + MID$(t, i + 8)
                    i = i + 12
                END IF
            END IF
        END IF
        i = i + 1
    LOOP
    DefFn_ExitDef$ = t
END FUNCTION

'"|NAME|..." of the variables a STATIC statement in code declares.
FUNCTION DefFn_StaticNames$ (code AS STRING)
    DIM r AS STRING, p AS LONG, nl AS LONG, t AS STRING, part AS STRING, i AS LONG, j AS LONG
    r = "|"
    p = 1
    DO WHILE p <= LEN(code)
        nl = INSTR(p, code, CHR$(10))
        IF nl = 0 THEN nl = LEN(code) + 1
        t = UCASE$(DefFn_Trim$(MID$(code, p, nl - p)))
        p = nl + 1
        IF LEFT$(t, 7) = "STATIC " THEN
            t = MID$(t, 8) + ","
            DO WHILE LEN(t)
                i = INSTR(t, ",")
                part = DefFn_Trim$(LEFT$(t, i - 1))
                j = 1
                DO WHILE j <= LEN(part)
                    IF DefFn_IsIdChar%(MID$(part, j, 1)) = 0 AND DefFn_IsSuffix%(MID$(part, j, 1)) = 0 THEN EXIT DO
                    j = j + 1
                LOOP
                IF j > 1 THEN r = r + LEFT$(part, j - 1) + "|"
                t = MID$(t, i + 1)
            LOOP
        END IF
    LOOP
    DefFn_StaticNames$ = r
END FUNCTION

'Position of the ":" that ends the first statement of text (outside string literals and
'before a comment), 0 when there is none.
FUNCTION DefFn_StatementEnd& (text AS STRING)
    DIM i AS LONG, inQuote AS INTEGER, c AS STRING
    FOR i = 1 TO LEN(text)
        c = MID$(text, i, 1)
        IF c = CHR$(34) THEN inQuote = NOT inQuote
        IF inQuote = 0 THEN
            IF c = "'" THEN EXIT FUNCTION
            IF c = ":" THEN DefFn_StatementEnd& = i: EXIT FUNCTION
        END IF
    NEXT
END FUNCTION

'The DEF FN lines of buf (the text of file f$: the main source, or a file it includes)
'become blanks and their FUNCTIONs are added to defFnBodyText$. The files buf includes are
'read where they are included; lines that $IF leaves out are left alone.
SUB DefFn_RewriteText (buf AS STRING, f$, depth AS LONG, defState AS STRING, anyDefType AS LONG)
    DIM lineText AS STRING, t AS STRING, before AS STRING
    DIM incName AS STRING, incPath AS STRING, incText AS STRING, fromFolder AS LONG
    DIM p AS LONG, e AS LONG, n AS LONG, i AS LONG, c AS LONG, lineNo AS LONG, firstNo AS LONG
    DIM defLine AS LONG, defText AS STRING

    t = UCASE$(buf)
    IF INSTR(t, "DEF") = 0 AND INSTR(t, "$INCLUDE") = 0 AND INSTR(t, "$LET") = 0 THEN EXIT SUB
    n = LEN(buf)
    p = 1
    DO WHILE p <= n
        'one line, or several joined by "_" (which becomes a blank)
        lineText = ""
        e = p
        firstNo = lineNo + 1
        DO
            i = Source_LineEnd&(buf, e)
            lineText = lineText + MID$(buf, e, i - e)
            lineNo = lineNo + 1
            e = i
            IF e > n THEN EXIT DO
            IF Source_Continues%(lineText) = 0 THEN EXIT DO
            MID$(lineText, Source_TextEnd&(lineText), 1) = " "
            i = Source_NextLine&(buf, e)
            lineText = lineText + SPACE$(i - e)
            e = i
        LOOP WHILE e <= n

        IF PreIf_SkipsLine%(lineText) = 0 THEN
            before = lineText
            IF defFnIncInDef = 0 THEN defLine = firstNo: defText = lineText
            DefFn_TakeLine lineText, -1, defState, anyDefType
            IF lineText <> before THEN
                'only what was taken is overwritten: the line ends stay
                FOR i = 1 TO LEN(lineText)
                    c = ASC(lineText, i)
                    IF c <> ASC(before, i) THEN MID$(buf, p + i - 1, 1) = CHR$(c)
                NEXT
            END IF
            IF defFnIncInDef = 0 AND depth <= 20 THEN
                incName = StdLib_MetaArgFromLine$(lineText, "$INCLUDE")
                incPath = ""
                IF LEN(incName) THEN incPath = StdLib_FindInclude$(getfilepath$(f$), incName, fromFolder)
                IF LEN(incPath) THEN
                    incText = StdLib_ReadText$(incPath)
                    'a file with $INCLUDEONCE is compiled once, so its DEF FN make one FUNCTION each
                    IF INSTR(UCASE$(incText), "$INCLUDEONCE") THEN
                        IF INSTR(defFnOnceScanned$, IncludeOnce_Key$(incPath)) THEN incText = "" ELSE defFnOnceScanned$ = defFnOnceScanned$ + IncludeOnce_Key$(incPath)
                    END IF
                    DefFn_RewriteText incText, incPath, depth + 1, defState, anyDefType
                    IF compfailed THEN EXIT SUB
                END IF
            END IF
        END IF
        p = Source_NextLine&(buf, e)
    LOOP
    IF defFnIncInDef THEN
        defFnIncInDef = 0
        SetCurrentFile f$
        ReportDetailedErrorWithSeverity ERR_UNEXPECTED_TOKEN, ERR_FATAL, "DEF without END DEF", defLine, RTRIM$(defText), "", "End the definition with END DEF, or write DEF FNname(x) = expression."
        compfailed = 1
    END IF
END SUB

'Overwrites the DEF FN definitions in lineText (a line, or lines joined by "_") with blanks.
'record: their FUNCTIONs are added to defFnBodyText$.
'A line number, a label and other statements of the line stay. defFnIncInDef is set
'between DEF and END DEF.
SUB DefFn_TakeLine (lineText AS STRING, record AS LONG, defState AS STRING, anyDefType AS LONG)
    STATIC fnName AS STRING, params AS STRING, body AS STRING, code AS STRING
    DIM at AS LONG, cut AS LONG, following AS LONG, number AS LONG, kind AS LONG
    DIM stmt AS STRING, u AS STRING, expr AS STRING, part AS STRING, newName AS STRING, newParams AS STRING

    IF defFnIncInDef THEN
        IF LEFT$(LTRIM$(lineText), 1) = "$" THEN EXIT SUB 'a metacommand is not part of the definition
    ELSEIF INSTR(UCASE$(lineText), "DEF") = 0 THEN
        EXIT SUB
    END IF
    at = 1
    DO WHILE at <= LEN(lineText)
        stmt = MID$(lineText, at)
        following = LEN(lineText) + 1
        number = 0
        IF at = 1 THEN
            DO WHILE INSTR(" " + CHR$(9), MID$(stmt, number + 1, 1)) > 0 AND number < LEN(stmt): number = number + 1: LOOP
            DO WHILE INSTR("0123456789", MID$(stmt, number + 1, 1)) > 0 AND number < LEN(stmt): number = number + 1: LOOP
        END IF
        u = UCASE$(DefFn_Trim$(MID$(stmt, number + 1)))
        IF u <> "REM" AND LEFT$(u, 4) <> "REM " THEN
            cut = DefFn_StatementEnd&(stmt)
            IF cut THEN stmt = LEFT$(stmt, cut - 1): following = at + cut ELSE stmt = DefFn_StripComment$(stmt)
        END IF
        stmt = MID$(stmt, number + 1)
        u = UCASE$(ClassSyntax_SingleSpaced$(stmt))
        IF defFnIncInDef THEN
            IF u = "END DEF" THEN
                defFnIncInDef = 0
                IF record THEN
                    DefFn_AddBody part, body, code
                    DefFn_AddFunction fnName, params, body, code, defState, -1
                END IF
                part = ""
            ELSE
                part = part + MID$(lineText, at, following - at)
            END IF
            MID$(lineText, at, following - at) = SPACE$(following - at)
        ELSE
            'DEFINT A-Z and the like: a generated FUNCTION is compiled after the program, so
            'it gets the DEFtype lines that were in force where the DEF FN stands
            IF LEFT$(u, 7) = "DEFINT " OR LEFT$(u, 7) = "DEFLNG " OR LEFT$(u, 7) = "DEFSNG " OR LEFT$(u, 7) = "DEFDBL " OR LEFT$(u, 7) = "DEFSTR " OR LEFT$(u, 8) = "_DEFINE " THEN
                defState = defState + DefFn_Trim$(stmt) + CHR$(13) + CHR$(10)
                anyDefType = -1
            END IF
            kind = DefFn_Parse%(stmt, newName, newParams, expr)
            IF kind THEN
                IF record <> 0 AND kind = 1 THEN DefFn_AddFunction newName, newParams, newName + " = " + expr + CHR$(13) + CHR$(10), expr, defState, 0
                IF kind = 2 THEN fnName = newName: params = newParams: body = "": code = "": defFnIncInDef = -1
                MID$(lineText, at + number, following - at - number) = SPACE$(following - at - number)
            END IF
        END IF
        at = following
    LOOP
    IF record THEN DefFn_AddBody part, body, code
END SUB

'Adds a line of a DEF ... END DEF to the body of its FUNCTION, and to code without comments.
SUB DefFn_AddBody (lineText AS STRING, body AS STRING, code AS STRING)
    IF LEN(lineText) = 0 THEN EXIT SUB
    body = body + DefFn_ExitDef$(lineText) + CHR$(13) + CHR$(10)
    IF UCASE$(LEFT$(DefFn_Trim$(lineText), 4)) <> "REM " THEN code = code + DefFn_StripComment$(lineText) + CHR$(10)
END SUB

'The FUNCTION for one DEF FN, added to defFnBodyText$. code: what it reads and writes.
SUB DefFn_AddFunction (fnName AS STRING, params AS STRING, body AS STRING, code AS STRING, defState AS STRING, multiLine AS LONG)
    DIM sharedVars AS STRING, crlf AS STRING, byValue AS STRING, list AS STRING, notHere AS STRING

    crlf = CHR$(13) + CHR$(10)
    IF multiLine THEN notHere = DefFn_StaticNames$(code)
    sharedVars = DefFn_SharedList$(code, fnName, DefFn_ParamNames$(params), notHere)
    list = params
    'the arguments are passed by value: nothing but a function it calls can change a
    'parameter in the single-line form
    IF multiLine <> 0 OR INSTR(sharedVars, "()") > 0 THEN byValue = DefFn_ByValue$(list)
    defFnBodyText$ = defFnBodyText$ + "DEFSNG A-Z" + crlf + defState + "FUNCTION " + fnName
    IF LEN(list) THEN defFnBodyText$ = defFnBodyText$ + " (" + list + ")"
    defFnBodyText$ = defFnBodyText$ + crlf
    IF LEN(sharedVars) THEN defFnBodyText$ = defFnBodyText$ + "SHARED QBNEX_DEFFN " + sharedVars + crlf
    'CHR$(2): replaced at the end by the DEFtype lines of the whole file
    defFnBodyText$ = defFnBodyText$ + byValue + body + "END FUNCTION" + crlf + CHR$(2)
END SUB

'Renames the parameters in params (x$ to x_QBNEXV$) and returns the lines that give the body
'its own copies of them under their names.
FUNCTION DefFn_ByValue$ (params AS STRING)
    DIM r AS STRING, item AS STRING, renamed AS STRING, crlf AS STRING
    DIM n AS LONG, k AS LONG, i AS LONG, j AS LONG
    REDIM items(1 TO 16) AS STRING

    crlf = CHR$(13) + CHR$(10)
    n = SyntaxExt_SplitTop&(params, ",", items())
    params = ""
    FOR k = 1 TO n
        item = DefFn_Trim$(RTRIM$(items(k)))
        i = 1
        DO WHILE i <= LEN(item)
            IF DefFn_IsIdChar%(MID$(item, i, 1)) = 0 THEN EXIT DO
            i = i + 1
        LOOP
        j = i
        DO WHILE j <= LEN(item)
            IF DefFn_IsSuffix%(MID$(item, j, 1)) = 0 THEN EXIT DO
            j = j + 1
        LOOP
        IF i > 1 AND LEFT$(LTRIM$(MID$(item, j)), 1) <> "(" THEN
            renamed = LEFT$(item, i - 1) + "_QBNEXV" + MID$(item, i, j - i)
            r = r + "DIM " + item + crlf + LEFT$(item, j - 1) + " = " + renamed + crlf
            item = renamed + MID$(item, j)
        END IF
        IF k > 1 THEN params = params + ", "
        params = params + item
    NEXT
    DefFn_ByValue$ = r
END FUNCTION

'A line read from an $INCLUDE file without its DEF FN (DefFn_RewriteText made the FUNCTION).
FUNCTION DefFn_IncludeLine$ (lineText AS STRING)
    DIM t AS STRING, none AS STRING, ignored AS LONG

    t = lineText
    IF ExecLevel(ExecCounter) = 0 THEN DefFn_TakeLine t, 0, none, ignored
    DefFn_IncludeLine$ = t
END FUNCTION

'Rewrites lineinput3buffer$ in place and fills defFnBodyText$ (see the top of this file).
'A converted line is overwritten with spaces, so offsets and line numbers stay.
SUB DefFn_RewriteBuffer
    DIM defState AS STRING, anyDefType AS LONG, mark AS STRING, crlf AS STRING, p AS LONG

    defFnBodyText$ = ""
    defFnIncInDef = 0
    defFnOnceScanned$ = ""
    mark = CHR$(2)
    crlf = CHR$(13) + CHR$(10)
    PreIf_ResetScan
    DefFn_RewriteText lineinput3buffer$, sourcefile$, 0, defState, anyDefType
    PreIf_ResetScan
    'What is compiled after a generated FUNCTION gets the DEFtype lines of the whole file
    'again; a file without any needs neither these nor the ones in front of the FUNCTIONs.
    IF anyDefType THEN defState = "DEFSNG A-Z" + crlf + defState ELSE defState = ""
    p = INSTR(defFnBodyText$, mark)
    DO WHILE p
        defFnBodyText$ = LEFT$(defFnBodyText$, p - 1) + defState + MID$(defFnBodyText$, p + 1)
        p = INSTR(p + LEN(defState), defFnBodyText$, mark)
    LOOP
    IF anyDefType = 0 THEN
        p = INSTR(defFnBodyText$, "DEFSNG A-Z" + crlf + "FUNCTION ")
        DO WHILE p
            defFnBodyText$ = LEFT$(defFnBodyText$, p - 1) + MID$(defFnBodyText$, p + LEN("DEFSNG A-Z" + crlf))
            p = INSTR(p + 1, defFnBodyText$, "DEFSNG A-Z" + crlf + "FUNCTION ")
        LOOP
    END IF
END SUB

'The DEF FN that line lineNo of the generated imports_body.bas was made from, as "DEF FNa in
'line 2 of D:\x\main.bas"; "" when it is not in the main source file.
FUNCTION DefFn_OriginOf$ (bodyFile$, lineNo AS LONG)
    DIM text AS STRING, lineText AS STRING, t AS STRING, fnName AS STRING, c AS STRING
    DIM p AS LONG, nl AS LONG, n AS LONG, k AS LONG

    IF _FILEEXISTS(bodyFile$) = 0 OR _FILEEXISTS(sourcefile$) = 0 THEN EXIT FUNCTION
    'the FUNCTION the line is in
    text = StdLib_ReadText$(bodyFile$)
    p = 1
    DO WHILE p <= LEN(text) AND n < lineNo
        nl = INSTR(p, text, CHR$(10))
        IF nl = 0 THEN nl = LEN(text) + 1
        t = UCASE$(DefFn_Trim$(MID$(text, p, nl - p)))
        p = nl + 1
        n = n + 1
        IF LEFT$(t, 9) = "FUNCTION " THEN
            t = LTRIM$(MID$(t, 10))
            k = INSTR(t, " ")
            IF k THEN fnName = LEFT$(t, k - 1) ELSE fnName = t
        END IF
    LOOP
    IF LEFT$(fnName, 2) <> "FN" THEN EXIT FUNCTION
    'its DEF line in the main source
    text = StdLib_ReadText$(sourcefile$)
    p = 1
    n = 0
    DO WHILE p <= LEN(text)
        nl = INSTR(p, text, CHR$(10))
        IF nl = 0 THEN nl = LEN(text) + 1
        lineText = MID$(text, p, nl - p)
        p = nl + 1
        n = n + 1
        t = UCASE$(lineText)
        k = INSTR(t, "DEF " + fnName)
        IF k THEN
            c = MID$(t, k + 4 + LEN(fnName), 1)
            IF c = "" OR INSTR("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789._", c) = 0 THEN
                DefFn_OriginOf$ = "DEF " + MID$(lineText, k + 4, LEN(fnName)) + " in line " + LTRIM$(STR$(n)) + " of " + sourcefile$
                EXIT FUNCTION
            END IF
        END IF
    LOOP
END FUNCTION