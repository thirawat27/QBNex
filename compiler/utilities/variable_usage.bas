' The variables of the program and the warnings about them (part of qbnex.bas)

SUB manageVariableList (__name$, __cname$, localIndex AS LONG, action AS _BYTE)
    DIM findItem AS LONG, cname$, i AS LONG, j AS LONG, name$, temp$, vlHash AS LONG
    name$ = RTRIM$(__name$)
    cname$ = RTRIM$(__cname$)

    IF LEN(cname$) = 0 THEN EXIT SUB

    findItem = INSTR(cname$, "[")
    IF findItem THEN
        cname$ = LEFT$(cname$, findItem - 1)
    END IF

    'the list was emptied (totalVariablesCreated = 0): forget the chains
    IF totalVariablesCreated = 0 AND varListHeadCount <> 0 THEN
        FOR i = 0 TO 4095: varListHead(i) = 0: NEXT
        varListHeadCount = 0
    END IF
    vlHash = 0
    FOR i = 1 TO LEN(cname$)
        vlHash = (vlHash * 31 + ASC(cname$, i)) AND 1048575
    NEXT
    vlHash = vlHash AND 4095

    found = 0
    i = varListHead(vlHash)
    DO WHILE i
        IF usedVariableList(i).cname = cname$ THEN found = -1: EXIT DO
        i = varListNext(i)
    LOOP

    SELECT CASE action
    CASE 0 'add
        IF found = 0 THEN
            i = totalVariablesCreated + 1
            IF i > UBOUND(usedVariableList) THEN
                REDIM _PRESERVE usedVariableList(UBOUND(usedVariableList) + 999) AS usedVarList
            END IF
            IF i > UBOUND(varListNext) THEN REDIM _PRESERVE varListNext(i + 999) AS LONG
            varListNext(i) = varListHead(vlHash): varListHead(vlHash) = i: varListHeadCount = varListHeadCount + 1
            idMarkGen = idMarkGen + 1

            usedVariableList(i).id = currentid
            usedVariableList(i).used = 0
            usedVariableList(i).watch = 0
            usedVariableList(i).displayFormat = 0
            usedVariableList(i).storage = ""
            usedVariableList(i).linenumber = linenumber
            usedVariableList(i).includeLevel = inclevel
            IF inclevel > 0 THEN
                usedVariableList(i).includedLine = inclinenumber(inclevel)
                thisincname$ = getfilepath$(incname$(inclevel))
                thisincname$ = MID$(incname$(inclevel), LEN(thisincname$) + 1)
                usedVariableList(i).includedFile = thisincname$
            ELSE
                totalMainVariablesCreated = totalMainVariablesCreated + 1
                usedVariableList(i).includedLine = 0
                usedVariableList(i).includedFile = ""
            END IF
            usedVariableList(i).scope = subfuncn
            usedVariableList(i).subfunc = subfunc
            usedVariableList(i).varType = id2fulltypename$
            usedVariableList(i).cname = cname$
            usedVariableList(i).localIndex = localIndex

            'remove eventual instances of fix046$ in name$
            DO WHILE INSTR(name$, fix046$)
                x = INSTR(name$, fix046$): name$ = LEFT$(name$, x - 1) + "." + RIGHT$(name$, LEN(name$) - x + 1 - LEN(fix046$))
            LOOP

            IF LEN(RTRIM$(id.musthave)) > 0 THEN
                usedVariableList(i).NAME = name$ + RTRIM$(id.musthave)
            ELSEIF LEN(RTRIM$(id.mayhave)) > 0 THEN
                usedVariableList(i).NAME = name$ + RTRIM$(id.mayhave)
            ELSE
                usedVariableList(i).NAME = name$
            END IF

            IF (id.arrayelements > 0) THEN
                usedVariableList(i).isarray = -1
                usedVariableList(i).NAME = usedVariableList(i).NAME + "()"
            ELSE
                usedVariableList(i).isarray = 0
            END IF
            usedVariableList(i).watchRange = ""
            usedVariableList(i).arrayElementSize = 0
            usedVariableList(i).indexes = ""
            usedVariableList(i).elements = ""
            usedVariableList(i).elementTypes = ""
            usedVariableList(i).elementOffset = ""
            totalVariablesCreated = totalVariablesCreated + 1

            temp$ = MKL$(-1) + MKL$(LEN(cname$)) + cname$
            found = INSTR(backupVariableWatchList$, temp$)
            IF found THEN
                'this variable existed in a previous edit of this program
                'in this same session; let's preselect it.
                j = CVL(MID$(backupVariableWatchList$, found + LEN(temp$), 4))
            END IF
        END IF
    CASE ELSE 'find and mark as used
        IF found THEN
            usedVariableList(i).used = -1
        END IF
    END SELECT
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
        CASE "feature incompatible with $debug mode"
            warningCode = WARN_DEBUG_INCOMPATIBLE_FEATURE
        END SELECT
        IF warningCode = WARN_DEBUG_INCOMPATIBLE_FEATURE AND RTRIM$(warningSecondary) <> "" THEN
            warningMessage = warningMessage + ": " + RTRIM$(warningSecondary)
        END IF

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
    EXIT SUB
    increaseWarningCount:
    warningListItems = warningListItems + 1
    IF warningListItems > UBOUND(warning$) THEN
        REDIM _PRESERVE warning$(warningListItems + 999)
    END IF
    RETURN
END SUB

