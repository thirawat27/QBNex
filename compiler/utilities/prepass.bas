SUB EnsureInvalidLineCapacity (targetLineNumber AS LONG)
    DIM newSize AS LONG

    IF targetLineNumber < UBOUND(InValidLine) THEN EXIT SUB

    newSize = UBOUND(InValidLine) * 2
    IF newSize < targetLineNumber + 1000 THEN newSize = targetLineNumber + 1000
    REDIM _PRESERVE InValidLine(0 TO newSize) AS _BYTE 'keeps DIM's lower bound: 0 is a line number too
END SUB

FUNCTION ResolveColorSupportInclude$ (colorDepth AS LONG)
    DIM colorFileName AS STRING

    IF colorDepth = 0 THEN
        colorFileName$ = "color0"
    ELSE
        colorFileName$ = "color32"
    END IF

    IF qbnexprefix_set THEN colorFileName$ = colorFileName$ + "_noprefix"

    ResolveColorSupportInclude$ = QBNexRoot$ + "compiler" + pathsep$ + "support" + pathsep$ + "color" + pathsep$ + colorFileName$ + ".bi"
END FUNCTION

SUB ResetPrepassManagers
    addmetainclude$ = ""
    importedModules$ = "@"
    includeOnceFiles$ = "" 'files with $INCLUDEONCE are read again in each pass
    ClassSyntax_Reset
    classSyntaxDeferredQueue$ = ""
    TopLevelRuntime_Reset
    ClassSyntax_ClearRegistry
    classSyntaxTypes = "" 'the main pass makes the same lines (module_code.bas counts them)
    ClassSyntax_ClearScopes
    classSyntaxGenerated = 0
    SyntaxExt_Reset
    syntaxExtMainPass = -1
    defFnIncInDef = 0
END SUB

SUB ResetPostPrepassState
    inclevel = 0
    includeOnceFiles$ = ""
    subfuncn = 0
    UserDefineCount = 7
    ExecCounter = 0 'an open $IF is reported by the main pass

    FOR i = 0 TO constlast
        constdefined(i) = 0
    NEXT

    FOR i = 1 TO 27
        defineaz(i) = "SINGLE"
        defineextaz(i) = "!"
    NEXT
END SUB

SUB StartMainPassSession

    linenumber = 0
    reallinenumber = 0

    IF UseGL THEN 'SUB _GL declared: register _gl* SUB/FUNCTIONs and _GL_* constants
        qbnexprefix$ = "_"
        gl_include_content
        IF qbnexprefix_set THEN qbnexprefix$ = "": gl_include_content 'and the names without the _
    END IF
END SUB

FUNCTION Source_Continues% (text$, scanFrom AS LONG, lineStart AS LONG)
    'the line ends with "_" and the next one goes on with its statement. A "$" line is left to
    'lineformat$. The caller puts the next line in place of the "_" and what follows it, and
    'asks again. scanFrom and lineStart are 0 for the first line and belong to this function:
    'where the last line joined and the one before it start, so that a statement on many lines
    'is not read from its beginning for each. (The one before it is read again, as the "_" at
    'its end is gone, which can make a REM of a REM_.)
    DIM n AS LONG
    DIM inText AS LONG

    IF INSTR(text$, "_") = 0 THEN EXIT FUNCTION
    n = Source_TextEnd&(text$)
    IF n = 0 THEN EXIT FUNCTION
    IF ASC(text$, n) <> 95 OR LEFT$(StdLib_LTrimBlank$(text$), 1) = "$" THEN EXIT FUNCTION
    IF SyntaxExt_ScanCode&(MID$(text$, scanFrom + 1), inText) < LEN(text$) - scanFrom OR inText <> 0 THEN EXIT FUNCTION
    scanFrom = lineStart
    lineStart = n
    Source_Continues% = -1
END FUNCTION

FUNCTION Source_TextEnd& (text$)
    'position of the last character that is not a space or tab
    DIM n AS LONG

    FOR n = LEN(text$) TO 1 STEP -1
        IF ASC(text$, n) <> 32 AND ASC(text$, n) <> 9 THEN EXIT FOR
    NEXT
    Source_TextEnd& = n
END FUNCTION

FUNCTION NextSourceLine$
    'The next line of the main file, CHR$(13) after the last one. Lines joined by "_" are
    'one: CLASS methods, module code after a SUB and calls with OPTIONAL parameters are
    'rewritten before lineformat$ sees them. sourceJoinedLines: how many were added.
    DIM text AS STRING
    DIM following AS STRING
    DIM scanFrom AS LONG, lineStart AS LONG

    sourceJoinedLines = 0
    text = lineinput3$
    IF text = CHR$(13) THEN NextSourceLine$ = text: EXIT FUNCTION
    DO WHILE Source_Continues%(text, scanFrom, lineStart)
        following = lineinput3$
        IF following = CHR$(13) THEN EXIT DO
        text = LEFT$(text, Source_TextEnd&(text) - 1) + " " + following
        sourceJoinedLines = sourceJoinedLines + 1
    LOOP
    NextSourceLine$ = text
END FUNCTION

FUNCTION Source_StatementAt$ (lineNo AS LONG)
    'the statement of the main file that ends at line lineNo or holds it, for error messages
    DIM text AS STRING
    DIM n AS LONG
    DIM savedIndex AS LONG
    DIM savedJoined AS LONG

    IF lineNo < 1 THEN EXIT FUNCTION
    savedIndex = lineinput3index
    savedJoined = sourceJoinedLines
    lineinput3index = 1
    DO
        text = NextSourceLine$
        IF text = CHR$(13) THEN text = "": EXIT DO
        n = n + 1 + sourceJoinedLines
    LOOP UNTIL n >= lineNo
    lineinput3index = savedIndex
    sourceJoinedLines = savedJoined
    Source_StatementAt$ = text
END FUNCTION

FUNCTION IncludeHasLine%
    'the file being included has a line left (in the range asked for)
    IF LOF(99 + inclevel) = 0 THEN EXIT FUNCTION 'EOF is not set for an empty file
    IF EOF(99 + inclevel) THEN EXIT FUNCTION
    IF incRangeEnd(inclevel) = 0 OR inclinenumber(inclevel) < incRangeEnd(inclevel) THEN IncludeHasLine% = -1
END FUNCTION

FUNCTION NextIncludeLine$
    'the next line of the file being included, counted in inclinenumber; lines joined by "_"
    'are one
    DIM text AS STRING
    DIM x AS STRING
    DIM fh AS LONG
    DIM scanFrom AS LONG, lineStart AS LONG

    fh = 99 + inclevel
    DO
        LINE INPUT #fh, x
        x = StdLib_HideLocals$(incname(inclevel), inclinenumber(inclevel) + 1, x) 'a library module's own variables (imports.bas)
        inclinenumber(inclevel) = inclinenumber(inclevel) + 1
        IF LEN(text) THEN text = LEFT$(text, Source_TextEnd&(text) - 1) + " " + x ELSE text = x
        IF Source_Continues%(text, scanFrom, lineStart) = 0 THEN EXIT DO
    LOOP WHILE IncludeHasLine%
    IF LEN(defFnBodyText$) THEN text = DefFn_IncludeLine$(text) 'its DEF FN became a FUNCTION (deffn.bas)
    NextIncludeLine$ = text
END FUNCTION

FUNCTION NextDeferredLine$
    'The next line fed after the last one of the main file or of an included file: the
    'procedures made from CLASS. A line of a method goes through the same lowering as other
    'code, and what is queued for it keeps its place in the source.
    DIM lineText AS STRING
    DIM mark AS STRING
    DIM rest AS STRING
    DIM p AS LONG

    stdlibMethodLine = -1
    IF classSyntaxActive THEN Give_Error "CLASS without END CLASS": EXIT FUNCTION
    lineText = ClassSyntax_DequeueDeferredLine$
    IF LEFT$(lineText, 1) = CHR$(1) THEN
        p = INSTR(lineText, CHR$(2))
        mark = LEFT$(lineText, p)
        lineText = MID$(lineText, p + 1)
    END IF
    lineText = ClassSyntax_ProcessLine$(lineText)
    classSyntaxSourceLine = ""
    IF LEN(mark) > 0 AND LEN(classSyntaxQueue$) > 0 THEN
        rest = classSyntaxQueue$
        classSyntaxQueue$ = ""
        DO
            p = INSTR(rest, CHR$(10))
            IF p = 0 THEN ClassSyntax_QueueLine mark + rest: EXIT DO
            ClassSyntax_QueueLine mark + LEFT$(rest, p - 1)
            rest = MID$(rest, p + 1)
        LOOP
    END IF
    NextDeferredLine$ = TopLevelRuntime_ProcessLine$(mark + lineText)
END FUNCTION

FUNCTION NextMainFileLine$
    'the next line of the program at the main level: one made by lowering, one of the main
    'file, or one fed after its end; CHR$(13) when there are no more
    DIM text AS STRING

    classSyntaxQueuedLine = 0
    sourceJoinedLines = 0
    IF LEN(classSyntaxQueue$) THEN
        classSyntaxQueuedLine = -1
        NextMainFileLine$ = TopLevelRuntime_ProcessLine$(ClassSyntax_DequeueLine$)
        EXIT FUNCTION
    END IF

    text = NextSourceLine$
    stdlibMethodLine = 0
    IF text <> CHR$(13) THEN
        NextMainFileLine$ = TopLevelRuntime_ProcessLine$(ClassSyntax_ProcessLine$(text))
        EXIT FUNCTION
    END IF
    'behind the procedures of the imported modules too, which use NEW and declare classes
    IF LEN(classSyntaxDeferredQueue$) = 0 AND stdlibBodyDue = 0 THEN ClassSyntax_QueueGenerated: IF Error_Happened THEN EXIT FUNCTION
    IF LEN(classSyntaxDeferredQueue$) THEN
        text = NextDeferredLine$
    ELSE
        SyntaxExt_CheckClosed
        IF Error_Happened THEN EXIT FUNCTION
    END IF
    NextMainFileLine$ = text
END FUNCTION

FUNCTION NextMainPassLine$ (currentLine$)
    'currentLine$ is the line in the main pass while a file is included
    IF inclevel THEN
        classSyntaxQueuedLine = 0
        sourceJoinedLines = 0
        NextMainPassLine$ = currentLine$
    ELSE
        NextMainPassLine$ = NextMainFileLine$
    END IF
END FUNCTION
