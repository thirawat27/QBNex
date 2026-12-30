' The variables of the program and the warnings about them (part of qbnex.bas)

FUNCTION FindVariable& (cname$, slot AS LONG)
    'the usedVariableList entry of an internal name (0 = none), and the chain it belongs to
    DIM i AS LONG

    slot = 0
    FOR i = 1 TO LEN(cname$)
        slot = (slot * 31 + ASC(cname$, i)) AND 1048575
    NEXT
    slot = slot AND UBOUND(varListHead)
    IF totalVariablesCreated = 0 THEN EXIT FUNCTION

    i = varListHead(slot)
    DO WHILE i
        IF usedVariableList(i).cname = cname$ THEN FindVariable& = i: EXIT FUNCTION
        i = varListNext(i)
    LOOP
END FUNCTION

FUNCTION VariableListName$ (n$)
    'an internal name without its "[...]" part
    DIM bracket AS LONG
    bracket = INSTR(n$, "[")
    IF bracket THEN VariableListName$ = LEFT$(n$, bracket - 1) ELSE VariableListName$ = RTRIM$(n$)
END FUNCTION

SUB MarkVariableUsed (n$)
    DIM i AS LONG, slot AS LONG
    i = FindVariable&(VariableListName$(n$), slot)
    IF i THEN usedVariableList(i).used = -1
END SUB

SUB AddVariable (shownName$, n$)
    'notes the variable of id, which has just been declared
    DIM cname$, i AS LONG, slot AS LONG, suffix$

    cname$ = VariableListName$(n$)
    IF LEN(cname$) = 0 THEN EXIT SUB

    'the list was emptied (totalVariablesCreated = 0): forget the chains
    IF totalVariablesCreated = 0 THEN
        FOR i = 0 TO UBOUND(varListHead): varListHead(i) = 0: NEXT
    END IF
    IF FindVariable&(cname$, slot) THEN EXIT SUB

    totalVariablesCreated = totalVariablesCreated + 1
    i = totalVariablesCreated
    IF i > UBOUND(usedVariableList) THEN REDIM _PRESERVE usedVariableList(i + 999) AS usedVarList
    IF i > UBOUND(varListNext) THEN REDIM _PRESERVE varListNext(i + 999) AS LONG
    varListNext(i) = varListHead(slot): varListHead(slot) = i
    idMarkGen = idMarkGen + 1

    usedVariableList(i).used = 0
    usedVariableList(i).linenumber = linenumber
    usedVariableList(i).includeLevel = inclevel
    IF inclevel > 0 THEN
        usedVariableList(i).includedLine = inclinenumber(inclevel)
        usedVariableList(i).includedFile = MID$(incname$(inclevel), LEN(getfilepath$(incname$(inclevel))) + 1)
    ELSE
        usedVariableList(i).includedLine = 0
        usedVariableList(i).includedFile = ""
    END IF
    usedVariableList(i).scope = subfuncn
    usedVariableList(i).varType = id2fulltypename$
    usedVariableList(i).cname = cname$

    suffix$ = RTRIM$(id.musthave)
    IF LEN(suffix$) = 0 THEN suffix$ = RTRIM$(id.mayhave)
    usedVariableList(i).isarray = (id.arrayelements > 0)
    IF usedVariableList(i).isarray THEN suffix$ = suffix$ + "()"
    usedVariableList(i).NAME = StrReplace$(RTRIM$(shownName$), fix046$, ".") + suffix$
END SUB

SUB addWarning (whichLineNumber AS LONG, includeLevel AS LONG, incLineNumber AS LONG, incFileName$, header$, text$)
    DIM warningContext AS STRING
    DIM warningSecondary AS STRING
    DIM warningFile AS STRING
    DIM warningLine AS LONG
    DIM warningLocation AS STRING
    DIM warningCode AS INTEGER
    DIM warningMessage AS STRING
    DIM activePhase AS STRING
    DIM flowText AS STRING
    DIM suggestionText AS STRING
    DIM causeText AS STRING
    DIM exampleText AS STRING
    DIM locationText AS STRING
    DIM lineStr AS STRING
    totalWarnings = totalWarnings + 1

    IF WarningsAsErrors THEN
        warningFile = sourcefile$
        warningLine = whichLineNumber
        IF includeLevel > 0 THEN
            IF RTRIM$(incFileName$) <> "" THEN warningFile = incFileName$
            IF incLineNumber > 0 THEN warningLine = incLineNumber
            warningLocation = "Triggered while compiling an included module."
        ELSE
            warningLocation = ""
        END IF

        'the line the warning is about, read from its file: a warning found at the end of
        'the compile (an unused variable) showed the last line compiled, not its own
        warningContext = ""
        IF warningLine > 0 AND _FILEEXISTS(warningFile) THEN
            warningText$ = StdLib_ReadText$(warningFile)
            warningPos& = 1
            FOR warningScan& = 2 TO warningLine
                warningPos& = INSTR(warningPos&, warningText$, CHR$(10)) + 1
                IF warningPos& = 1 THEN EXIT FOR
            NEXT
            IF warningPos& > 1 OR warningLine = 1 THEN
                warningEnd& = INSTR(warningPos&, warningText$, CHR$(10))
                IF warningEnd& = 0 THEN warningEnd& = LEN(warningText$) + 1
                warningContext = MID$(warningText$, warningPos&, warningEnd& - warningPos&)
                IF RIGHT$(warningContext, 1) = CHR$(13) THEN warningContext = LEFT$(warningContext, LEN(warningContext) - 1)
                warningContext = CleanDiagnosticContext$(warningContext)
            END IF
            warningText$ = ""
        END IF
        IF RTRIM$(warningContext) = "" THEN warningContext = CleanDiagnosticContext$(diagnosticSourceLine)
        IF RTRIM$(warningContext) = "" THEN warningContext = CleanDiagnosticContext$(wholeline$)
        IF RTRIM$(warningContext) = "" THEN warningContext = CleanDiagnosticContext$(linefragment)
        warningSecondary = CleanDiagnosticContext$(text$)

        warningCode = WARN_GENERIC
        warningMessage = RTRIM$(header$)
        SELECT CASE LCASE$(RTRIM$(header$))
            CASE "unused variable"
                warningCode = WARN_UNUSED_VARIABLE
            CASE "duplicate constant definition"
                warningCode = WARN_DUPLICATE_CONSTANT
            CASE "empty select case block"
                warningCode = WARN_EMPTY_SELECT_CASE
        END SELECT

        activePhase = GetErrorPhase$
        IF RTRIM$(activePhase) = "" THEN activePhase = "Warning Analysis"
        flowText = activePhase + " :: warning evaluation"
        IF RTRIM$(warningFile) <> "" THEN flowText = flowText + " :: file: " + RTRIM$(warningFile)

        suggestionText = GetDetailedSuggestion$(warningCode, warningMessage, warningContext)
        causeText = GetErrorCause$(warningCode, warningMessage, warningContext)
        exampleText = GetFixExample$(warningCode, warningMessage, warningContext)
        locationText = FormatDiagnosticLocation$(RTRIM$(warningFile), warningLine, FindErrorColumn%(warningCode, warningMessage, warningContext))
        lineStr = LTRIM$(STR$(warningLine))
        IF lineStr = "" THEN lineStr = "?"

        _DEST _CONSOLE
        HideCompilerProgress
        PRINT
        PRINT "[x] QBNex :: Error [" + GetDiagnosticCodeTag$(ERR_WARNING, warningCode) + "]  "; GetDiagnosticHeadline$(warningCode, warningMessage, warningContext)
        IF RTRIM$(locationText) <> "" THEN PRINT "  [@] " + RTRIM$(locationText)
        IF RTRIM$(warningContext) <> "" THEN
            PRINT "  [#] source"
            IF DiagnosticNeighborLines > 0 AND warningLine > 0 THEN
                warningNumWidth& = LEN(LTRIM$(STR$(warningLine + DiagnosticNeighborLines)))
                lineStr = SPACE$(warningNumWidth& - LEN(lineStr)) + lineStr
                PrintDiagnosticNeighborLines RTRIM$(warningFile), warningLine - DiagnosticNeighborLines, warningLine - 1, warningNumWidth&
            END IF
            PRINT "    " + lineStr + " | " + RTRIM$(warningContext)
            IF DiagnosticNeighborLines > 0 AND warningLine > 0 THEN
                PrintDiagnosticNeighborLines RTRIM$(warningFile), warningLine + 1, warningLine + DiagnosticNeighborLines, warningNumWidth&
            END IF
        END IF
        IF RTRIM$(suggestionText) <> "" THEN PRINT "  [>] next     " + RTRIM$(suggestionText)
        IF RTRIM$(flowText) <> "" THEN PRINT "  [::] flow    " + RTRIM$(flowText)
        PRINT "  [*] config   warning promoted to blocking diagnostic"
        '-k (compact diagnostics) leaves out the notes below, as it does for errors
        IF VerboseMode THEN
            IF RTRIM$(warningMessage) <> "" THEN PRINT "  [.] detail   " + RTRIM$(warningMessage)
            IF RTRIM$(warningLocation) <> "" THEN PRINT "  [^] where    " + RTRIM$(warningLocation)
            IF RTRIM$(warningSecondary) <> "" THEN PRINT "  [>>] while   " + RTRIM$(warningSecondary)
            IF RTRIM$(causeText) <> "" THEN PRINT "  [!] cause    " + RTRIM$(causeText)
            IF RTRIM$(exampleText) <> "" THEN PRINT "  [+] example  " + RTRIM$(exampleText)
        END IF
        'the build goes on, so every warning is shown; it halts after the last check
        '(HaltOnPromotedWarnings), before the program is written
        EXIT SUB
    END IF

    IF ShowWarnings AND NOT IgnoreWarnings THEN
        thissource$ = getfilepath$(CMDLineFile)
        thissource$ = MID$(CMDLineFile, LEN(thissource$) + 1)
        thisincname$ = getfilepath$(incFileName$)
        thisincname$ = MID$(incFileName$, LEN(thisincname$) + 1)

        'the warnings are listed in place of the progress bar
        HideCompilerProgress
        TuiColor 152
        IF includeLevel > 0 AND incLineNumber > 0 THEN
            PRINT thisincname$; ":";
            PRINT str2$(incLineNumber); ": ";
        ELSE
            PRINT thissource$; ":";
            PRINT str2$(whichLineNumber); ": ";
        END IF

        TuiColor 222
        PRINT "warning: ";
        TuiDefault
        PRINT header$
        TuiDefault

        IF LEN(text$) > 0 THEN
            TuiColor 248
            PRINT SPACE$(4); text$
            TuiDefault
        END IF
    END IF
END SUB

