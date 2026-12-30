FUNCTION UnusedVariableBaseKey$ (rawName$)
    DIM normalizedName AS STRING

    normalizedName = UCASE$(RTRIM$(rawName$))
    IF RIGHT$(normalizedName, 2) = "()" THEN normalizedName = LEFT$(normalizedName, LEN(normalizedName) - 2)

    UnusedVariableBaseKey$ = normalizedName
END FUNCTION

SUB ReconcileSharedIncludeUsageForWarnings
    DIM i AS LONG
    DIM j AS LONG
    DIM declKey AS STRING
    DIM useKey AS STRING
    DIM declType AS STRING
    DIM useType AS STRING
    DIM includeScoped AS _BYTE

    FOR i = 1 TO totalVariablesCreated
        IF usedVariableList(i).used = 0 THEN
            IF usedVariableList(i).scope = 0 THEN
                includeScoped = 0
                IF usedVariableList(i).includeLevel > 0 THEN includeScoped = -1
                IF LEN(RTRIM$(usedVariableList(i).includedFile)) > 0 THEN includeScoped = -1

                IF includeScoped THEN
                    declKey = UnusedVariableBaseKey$(usedVariableList(i).NAME)
                    IF LEN(declKey) > 0 THEN
                        FOR j = 1 TO totalVariablesCreated
                            IF i <> j THEN
                                IF usedVariableList(j).used <> 0 THEN
                                    IF usedVariableList(j).scope <> 0 THEN
                                        useKey = UnusedVariableBaseKey$(usedVariableList(j).NAME)
                                        IF useKey = declKey THEN
                                            IF usedVariableList(j).isarray = usedVariableList(i).isarray THEN
                                                declType = UCASE$(RTRIM$(usedVariableList(i).varType))
                                                useType = UCASE$(RTRIM$(usedVariableList(j).varType))
                                                IF declType = useType OR declType = "" OR useType = "" THEN
                                                    usedVariableList(i).used = -1
                                                    EXIT FOR
                                                END IF
                                            END IF
                                        END IF
                                    END IF
                                END IF
                            END IF
                        NEXT
                    END IF
                END IF
            END IF
        END IF
    NEXT
END SUB

SUB ReportUnusedVariableWarnings
    IF IgnoreWarnings THEN EXIT SUB

    ReconcileSharedIncludeUsageForWarnings

    totalUnusedVariables = 0
    FOR i = 1 TO totalVariablesCreated
        IF usedVariableList(i).used = 0 THEN
            totalUnusedVariables = totalUnusedVariables + 1
        END IF
    NEXT

    IF totalUnusedVariables = 0 THEN EXIT SUB

    maxVarNameLen = 0
    FOR i = 1 TO totalVariablesCreated
        IF usedVariableList(i).used = 0 THEN
            IF LEN(usedVariableList(i).NAME) > maxVarNameLen THEN maxVarNameLen = LEN(usedVariableList(i).NAME)
        END IF
    NEXT

    header$ = "unused variable"
    FOR i = 1 TO totalVariablesCreated
        IF usedVariableList(i).used = 0 THEN
            addWarning usedVariableList(i).linenumber, usedVariableList(i).includeLevel, usedVariableList(i).includedLine, usedVariableList(i).includedFile, header$, usedVariableList(i).NAME +SPACE$((maxVarNameLen + 1) - LEN(usedVariableList(i).NAME)) + "  " + usedVariableList(i).varType
        END IF
    NEXT
END SUB

SUB ControlBlock_Opened
    'notes where the block at controllevel begins
    controlref(controllevel) = linenumber
    IF topLevelHoistFromMain THEN controlinc(controllevel) = 0 ELSE controlinc(controllevel) = inclevel
END SUB

FUNCTION ControlBlock_OpenProc$
    'the message for a SUB or FUNCTION that is not ended, reported where it begins (noted at
    'level 0 of the open blocks)
    controllevel = 0
    ControlBlock_ReportAt
    IF LEFT$(subfunc, 4) = "SUB_" THEN ControlBlock_OpenProc$ = "SUB without END SUB" ELSE ControlBlock_OpenProc$ = "FUNCTION without END FUNCTION"
END FUNCTION

SUB ControlBlock_ReportAt
    'the error to come is about the open block at controllevel: it is reported where the block
    'begins. What ended it can be in a file included later (the generated one after the program).
    linenumber = controlref(controllevel)
    IF controlinc(controllevel) < inclevel THEN
        inclevel = controlinc(controllevel)
        topLevelHoistSrcFile$ = ""
    END IF
END SUB

SUB ControlBlock_Begin (blockType)
    'a FOR, DO, WHILE or IF block of this controltype() begins with the current statement
    IF SelectCaseCounter > 0 THEN
        'nothing stands between SELECT CASE and its first CASE
        IF SelectCaseHasCaseBlock(SelectCaseCounter) = 0 THEN Give_Error "Expected CASE expression": EXIT SUB
    END IF
    IF controllevel >= 1000 THEN Give_Error "Too many nested blocks (the limit is 1000)": EXIT SUB
    controllevel = controllevel + 1
    ControlBlock_Opened
    controltype(controllevel) = blockType
END SUB

SUB ControlBlock_CheckClosed
    'a procedure or the program ends here: the error of a block that is still open
    DIM text$
    IF controllevel = 0 THEN EXIT SUB
    text$ = "Unidentified open control block"
    SELECT CASE controltype(controllevel)
        CASE 1: text$ = "IF without END IF"
        CASE 2: text$ = "FOR without NEXT"
        CASE 3, 4: text$ = "DO without LOOP"
        CASE 5: text$ = "WHILE without WEND"
        CASE 10 TO 19: text$ = "SELECT CASE without END SELECT"
    END SELECT
    ControlBlock_ReportAt
    Give_Error text$
END SUB

SUB HandleFrontendErrorAndExit (errMessage$)
    DIM fullContext AS STRING
    DIM secondaryContext AS STRING
    DIM locationNote AS STRING
    DIM reportLineNumber AS LONG
    DIM reportFile AS STRING
    DIM fragmentContext AS STRING
    DIM processedContext AS STRING
    DIM frontendErrorKey AS STRING

    CancelCompilerProgress

    IF Error_Happened THEN
        errMessage$ = Error_Message
        Error_Happened = 0
    END IF
    'a name the program and the standard library both use says so (imports.bas)
    errMessage$ = StdLib_ExplainNameError$(errMessage$)


    IF forceIncludingFile = 0 OR inclevel = 0 THEN
        IF LEN(topLevelHoistSrcFile) THEN
            'module code of an included file, moved in front of the first SUB
            errMessage$ = errMessage$ + " in line " + str2(topLevelHoistSrcLine) + " of " + topLevelHoistSrcFile + " included"
        ELSEIF inclevel > 0 AND topLevelHoistFromMain = 0 THEN
            '(module code of the main file moved in front of a first SUB that is in an
            'included file keeps its main-file line)
            errMessage$ = errMessage$ + IncludePositionText$
        END IF
    END IF

    fullContext = RTRIM$(diagnosticSourceLine)
    'a line of the main file as it is written there: code made from it, or moved, may be compiled
    'long after it
    IF LEN(topLevelHoistSrcFile) = 0 AND (inclevel = 0 OR topLevelHoistFromMain <> 0) THEN
        fullContext = _TRIM$(Source_StatementAt$(linenumber))
        IF linenumber < 1 THEN wholeline$ = "": linefragment = ""
    END IF
    secondaryContext = ""
    locationNote = ""
    reportLineNumber = linenumber
    reportFile = sourcefile$
    fragmentContext = CleanDiagnosticContext$(linefragment)
    processedContext = CleanDiagnosticContext$(wholeline$)

    IF RTRIM$(fullContext) = "" THEN fullContext = processedContext
    IF RTRIM$(fullContext) = "" THEN fullContext = fragmentContext

    IF RTRIM$(processedContext) <> "" AND RTRIM$(processedContext) <> RTRIM$(fullContext) THEN secondaryContext = processedContext
    IF RTRIM$(fragmentContext) <> "" AND RTRIM$(fragmentContext) <> RTRIM$(fullContext) AND RTRIM$(fragmentContext) <> RTRIM$(secondaryContext) THEN
        IF RTRIM$(secondaryContext) = "" THEN secondaryContext = fragmentContext
    END IF

    IF LEN(topLevelHoistSrcFile) THEN
        reportFile = topLevelHoistSrcFile
        IF topLevelHoistSrcLine > 0 THEN reportLineNumber = topLevelHoistSrcLine
        locationNote = "Triggered while compiling module code of an included module (it follows a SUB/FUNCTION and was moved in front of the first SUB)."
    ELSEIF inclevel > 0 AND topLevelHoistFromMain = 0 THEN
        IF RTRIM$(incname$(inclevel)) <> "" THEN reportFile = incname$(inclevel)
        IF inclinenumber(inclevel) > 0 THEN reportLineNumber = inclinenumber(inclevel)
        locationNote = "Triggered while compiling an included module."
        'target\qb-temp\imports_head.bas or imports_body.bas: not a file of the program
        IF StdLib_IsGeneratedFile%(reportFile) THEN
            locationNote = DefFn_OriginOf$(reportFile, reportLineNumber)
            IF LEN(locationNote) THEN
                locationNote = "Triggered in the FUNCTION that QBNex made from " + locationNote + "."
            ELSE
                locationNote = "Triggered in QBNex's generated file for the program's $IMPORT, TRY and DEF FN lines."
            END IF
        END IF
    END IF

    frontendErrorKey = UCASE$(NormalizeDiagnosticMessage$(errMessage$)) + "|" + UCASE$(RTRIM$(reportFile)) + "|" + LTRIM$(STR$(reportLineNumber))
    IF FrontendErrorHandled THEN
        IF RTRIM$(LastFrontendErrorKey) = RTRIM$(frontendErrorKey) THEN
            WarnIfStaleOutputBinary
            CleanupErrorHandler
            SYSTEM 1
        END IF
    END IF
    FrontendErrorHandled = -1
    LastFrontendErrorKey = frontendErrorKey

    SetCurrentFile reportFile
    SetErrorPhase "Legacy Frontend"
    PushErrorContext "syntax validation"
    IF RTRIM$(reportFile) <> "" THEN PushErrorContext "file: " + RTRIM$(reportFile)
    ReportDetailedError ERR_INVALID_SYNTAX, errMessage$, reportLineNumber, fullContext, secondaryContext, locationNote
    IF RTRIM$(reportFile) <> "" THEN PopErrorContext
    PopErrorContext
    ClearErrorPhase
    PrintAllErrors
    WarnIfStaleOutputBinary
    CleanupErrorHandler
    SYSTEM 1
END SUB

'The error of an unknown OPTION: the ones that are not set yet
FUNCTION ExpectedOption$
    DIM e$
    e$ = "Expected OPTION BASE"
    IF optionexplicit = 0 THEN e$ = e$ + " or OPTION " + qbnexprefix$ + "EXPLICIT"
    IF optionexplicitarray = 0 THEN e$ = e$ + " or OPTION " + qbnexprefix$ + "EXPLICITARRAY"
    ExpectedOption$ = e$
END FUNCTION
