' Module code after the SUBs is moved in front of the first one (part of qbnex.bas)

FUNCTION TopLevelRuntime_ShouldCapture% (trimmedLine$, upperLine$)
    IF LEN(trimmedLine$) = 0 THEN EXIT FUNCTION
    IF LEFT$(trimmedLine$, 1) = "'" THEN EXIT FUNCTION
    IF LEFT$(trimmedLine$, 1) = "$" THEN EXIT FUNCTION
    IF TopLevelRuntime_IsKeyword%(upperLine$, "REM") THEN EXIT FUNCTION
    IF TopLevelRuntime_IsKeyword%(upperLine$, "DATA") THEN EXIT FUNCTION
    TopLevelRuntime_ShouldCapture = -1
END FUNCTION

FUNCTION TopLevelRuntime_DefStatements$ (lineText$, others AS LONG)
    'the DEFINT, _DEFINE... statements of a line, as a line; others: it has other code too
    REDIM stmts(1 TO 16) AS STRING, seps(1 TO 16) AS STRING
    DIM found AS STRING, word AS STRING, comment AS STRING
    DIM k AS LONG, n AS LONG

    others = -1
    IF INSTR(UCASE$(lineText$), "DEF") = 0 THEN EXIT FUNCTION
    n = SyntaxExt_SplitStatements&(SyntaxExt_CodePart$(lineText$, comment), stmts(), seps())
    others = LEN(StdLib_TrimBlank$(seps(1)))
    FOR k = 1 TO n
        word = UCASE$(StdLib_TrimBlank$(stmts(k)))
        SELECT CASE LEFT$(word, SyntaxExt_WordEnd&(word, 1) - 1)
            CASE "DEFINT", "DEFLNG", "DEFSNG", "DEFDBL", "DEFSTR", "_DEFINE", "DEFINE"
                IF LEN(found) THEN found = found + ": "
                found = found + StdLib_TrimBlank$(stmts(k))
            CASE ELSE
                IF LEN(word) THEN others = -1
        END SELECT
    NEXT
    TopLevelRuntime_DefStatements$ = found
END FUNCTION

SUB TopLevelRuntime_KeepDefs (putBack AS LONG)
    'the types of DEFINT, _DEFINE... at the first SUB: kept while the moved code, which has
    'its own, is compiled, and put back for the SUB
    DIM i AS LONG
    FOR i = 1 TO 27
        IF putBack THEN
            defineaz(i) = topLevelHoistDef(i): defineextaz(i) = topLevelHoistDefExt(i)
        ELSE
            topLevelHoistDef(i) = defineaz(i): topLevelHoistDefExt(i) = defineextaz(i)
        END IF
    NEXT
    topLevelHoistDefKept = (putBack = 0)
END SUB

FUNCTION TopLevelRuntime_IsKeyword% (upperLine$, keyword$)
    'keyword alone, or followed by a space or a comment
    IF LEFT$(upperLine$, LEN(keyword$)) <> keyword$ THEN EXIT FUNCTION
    IF LEN(upperLine$) = LEN(keyword$) THEN TopLevelRuntime_IsKeyword = -1: EXIT FUNCTION
    SELECT CASE MID$(upperLine$, LEN(keyword$) + 1, 1)
        CASE " ", "'", CHR$(9): TopLevelRuntime_IsKeyword = -1
    END SELECT
END FUNCTION

FUNCTION TopLevelRuntime_EndsProc% (upperLine$)
    'SUB a: PRINT "a": END SUB on one line
    TopLevelRuntime_EndsProc% = TopLevelRuntime_HasLater%(upperLine$, "END SUB") OR TopLevelRuntime_HasLater%(upperLine$, "END FUNCTION")
END FUNCTION

FUNCTION TopLevelRuntime_HasLater% (upperLine$, statement$)
    'True when a later statement of the line (after a ":" outside a string, before a
    'comment) is statement$
    DIM i AS LONG, c AS STRING, inQuote AS LONG, part AS STRING

    FOR i = 1 TO LEN(upperLine$)
        c = MID$(upperLine$, i, 1)
        IF c = CHR$(34) THEN
            inQuote = NOT inQuote
        ELSEIF inQuote = 0 THEN
            IF c = "'" THEN EXIT FUNCTION
            IF c = ":" THEN
                part = StdLib_LTrimBlank$(MID$(upperLine$, i + 1))
                IF TopLevelRuntime_IsKeyword%(part, "REM") THEN EXIT FUNCTION
                IF TopLevelRuntime_IsKeyword%(part, statement$) OR LEFT$(part, LEN(statement$) + 1) = statement$ + ":" THEN TopLevelRuntime_HasLater% = -1: EXIT FUNCTION
            END IF
        END IF
    NEXT
END FUNCTION

FUNCTION TopLevelRuntime_IsDeclareLibrary% (upperLine$)
    DIM rest AS STRING

    IF LEFT$(upperLine$, 8) <> "DECLARE " THEN EXIT FUNCTION
    rest = StdLib_LTrimBlank$(MID$(upperLine$, 9))
    IF LEFT$(rest, 8) = "DYNAMIC " THEN rest = StdLib_LTrimBlank$(MID$(rest, 9))
    IF LEFT$(rest, 11) = "CUSTOMTYPE " THEN rest = StdLib_LTrimBlank$(MID$(rest, 12))
    IF LEFT$(rest, 7) = "STATIC " THEN rest = StdLib_LTrimBlank$(MID$(rest, 8))
    IF rest = "LIBRARY" OR LEFT$(rest, 8) = "LIBRARY " OR LEFT$(rest, 8) = "LIBRARY'" THEN TopLevelRuntime_IsDeclareLibrary = -1
END FUNCTION

FUNCTION TopLevelRuntime_IsLabelLine% (trimmedLine$)
    'a line number, or "name:" at the start of the line
    DIM c AS LONG
    DIM i AS LONG
    DIM p AS LONG

    IF LEN(trimmedLine$) = 0 THEN EXIT FUNCTION
    c = ASC(trimmedLine$)
    IF c >= 48 AND c <= 57 THEN TopLevelRuntime_IsLabelLine = -1: EXIT FUNCTION
    p = INSTR(trimmedLine$, ":")
    IF p < 2 THEN EXIT FUNCTION
    FOR i = 1 TO p - 1
        c = ASC(MID$(trimmedLine$, i, 1))
        IF (c < 65 OR c > 90) AND (c < 97 OR c > 122) AND (c < 48 OR c > 57) AND c <> 95 AND c <> 46 THEN EXIT FUNCTION
    NEXT
    TopLevelRuntime_IsLabelLine = -1
END FUNCTION

FUNCTION TopLevelRuntime_Mark$
    'what TopLevelRuntime_MarkLine$ puts in front of a line
    IF inclevel = 0 THEN
        TopLevelRuntime_Mark$ = CHR$(1) + LTRIM$(STR$(SyntaxExt_SourceLine&)) + CHR$(2)
    ELSE
        TopLevelRuntime_Mark$ = CHR$(1) + LTRIM$(STR$(linenumber)) + CHR$(3) + LTRIM$(STR$(inclinenumber(inclevel))) + CHR$(3) + incname$(inclevel) + CHR$(2)
    END IF
END FUNCTION

FUNCTION TopLevelRuntime_MarkLine$ (lineText$)
    'A line fed at another place than its own (in front of the first SUB, a CLASS method after
    'the last line) carries where it came from:
    'CHR$(1) number CHR$(2) text, where number is the main-file line (for a line of an
    'included file: the line of the top-level $INCLUDE, like every included line). A line
    'of an included file also carries CHR$(3) line-in-file CHR$(3) file before CHR$(2), so
    'that an error in it still names the included file and its line.
    TopLevelRuntime_MarkLine$ = TopLevelRuntime_Mark$ + lineText$
END FUNCTION

SUB TopLevelRuntime_Reset
    'the state of TopLevelRuntime_ProcessLine$ at the start of a pass
    topLevelRuntimeProcDepth = 0
    topLevelRuntimeTypeDepth = 0
    topLevelRuntimeDeclareDepth = 0
    topLevelRuntimeSeenProc = 0
    topLevelHoistScan = "": topLevelHoistWanted = 0: topLevelHoistInjected = 0: topLevelHoistSubSeen = 0
    topLevelHoistSrcFile = "": topLevelHoistSrcLine = 0: topLevelHoistFromMain = 0
    topLevelHoistDefKept = 0: topLevelNameMissing = 0
    TopLevelRuntime_ResetDataLabels
END SUB

SUB TopLevelRuntime_RegisterShared
    'the SHARED variables of the moved code, for x.Method in the SUBs that were in front of it
    DIM rest AS STRING, text AS STRING, depth AS LONG

    IF INSTR(UCASE$(topLevelHoist), "SHARED") = 0 THEN EXIT SUB
    depth = classSyntaxScopeDepth 'the first SUB has begun its own
    classSyntaxScopeDepth = 0
    rest = topLevelHoist
    DO WHILE LEN(rest)
        text = ClassSyntax_TakeLine$(rest)
        text = MID$(text, INSTR(text, CHR$(2)) + 1)
        IF INSTR(UCASE$(text), "SHARED") THEN ClassSyntax_RegisterDeclarationLine text
    LOOP
    classSyntaxScopeDepth = depth
END SUB

SUB TopLevelRuntime_ResetDataLabels
    topLevelHoistLines = 0: topLevelHoistFed = 0: topLevelHoistIndex = 0
    topLevelHoistPassed = 0: topLevelDataLabels = ""
END SUB

FUNCTION TopLevelRuntime_CountLines& (text$)
    DIM n AS LONG, p AS LONG
    IF LEN(text$) = 0 THEN EXIT FUNCTION
    DO
        n = n + 1
        p = INSTR(p + 1, text$, CHR$(10))
    LOOP WHILE p
    TopLevelRuntime_CountLines& = n
END FUNCTION

SUB TopLevelRuntime_PlaceDataLabels
    'the place of the next moved line: its labels are the DATA labels here
    DIM entry AS STRING
    topLevelHoistPassed = topLevelHoistPassed + 1
    DO WHILE LEN(topLevelDataLabels)
        IF VAL(topLevelDataLabels) > topLevelHoistPassed THEN EXIT DO
        entry = ClassSyntax_TakeLine$(topLevelDataLabels)
        IrDataLabel MID$(entry, INSTR(entry, ":") + 1)
    LOOP
END SUB

FUNCTION TopLevelRuntime_TakeData$ (lineText$)
    'takes the DATA statements out of a line of module code and returns them as a line
    DIM code AS STRING, comment AS STRING, before AS STRING, taken AS STRING
    DIM i AS LONG, wordEnd AS LONG, dataEnd AS LONG, inString AS LONG

    IF INSTR(UCASE$(lineText$), "DATA") = 0 THEN EXIT FUNCTION
    code = SyntaxExt_CodePart$(lineText$, comment)
    i = 1
    DO WHILE i <= LEN(code)
        wordEnd = i
        IF MID$(code, i, 1) = CHR$(34) THEN
            inString = NOT inString
        ELSEIF inString = 0 THEN
            wordEnd = SyntaxExt_WordEnd&(code, i)
            IF UCASE$(MID$(code, i, wordEnd - i)) = "DATA" THEN
                'a statement: first in the line, after a ":" or after the line number
                before = StdLib_TrimBlank$(LEFT$(code, i - 1))
                IF LEN(before) = 0 OR RIGHT$(before, 1) = ":" OR SyntaxExt_IsLineNumber%(before) THEN
                    dataEnd = SyntaxExt_SkipData&(code, wordEnd)
                    IF LEN(taken) THEN taken = taken + ":"
                    taken = taken + MID$(code, i, dataEnd - i)
                    code = LEFT$(code, i - 1) + MID$(code, dataEnd)
                    wordEnd = i
                END IF
            END IF
        END IF
        IF wordEnd > i THEN i = wordEnd ELSE i = i + 1
    LOOP
    IF LEN(taken) = 0 THEN EXIT FUNCTION
    lineText$ = code + comment
    TopLevelRuntime_TakeData$ = taken
END FUNCTION

FUNCTION TopLevelRuntime_WithoutNumber$ (upperLine$)
    'the line without its line number: 100 END SUB
    DIM p AS LONG
    TopLevelRuntime_WithoutNumber$ = upperLine$
    IF INSTR(DECIMAL_DIGITS, LEFT$(upperLine$, 1)) = 0 THEN EXIT FUNCTION
    p = INSTR(upperLine$, " ")
    IF p > 0 THEN IF SyntaxExt_IsLineNumber%(LEFT$(upperLine$, p - 1)) THEN TopLevelRuntime_WithoutNumber$ = StdLib_LTrimBlank$(MID$(upperLine$, p + 1))
END FUNCTION

FUNCTION TopLevelRuntime_ProcessLine$ (rawLine$)
    'Follows which SUB, TYPE or DECLARE LIBRARY the source is in, and moves module code that
    'comes after a SUB in front of the first one
    DIM trimmedLine AS STRING
    DIM upperLine AS STRING
    DIM unnumbered AS STRING
    DIM lineText AS STRING
    DIM kept AS STRING
    DIM others AS LONG

    'only a moved line sets these (TopLevelRuntime_MarkLine$): its included file and line, or
    'that it comes from the main file
    topLevelHoistSrcFile = "": topLevelHoistSrcLine = 0: topLevelHoistFromMain = 0
    topLevelHoistIndex = 0

    lineText = rawLine$
    TopLevelRuntime_ReadMark lineText
    'what most lines are: the text as it is; the cases below change it
    TopLevelRuntime_ProcessLine$ = lineText
    IF lineText = CHR$(13) THEN EXIT FUNCTION

    'A line of a $IF branch that is not compiled declares no SUB and is not module code:
    'a SUB there made every later module line wait in front of a SUB line the
    'precompiler then skipped, and the lines were lost without a message.
    IF ExecLevel(ExecCounter) THEN EXIT FUNCTION

    trimmedLine = ClassSyntax_SingleSpaced$(lineText)
    upperLine = UCASE$(trimmedLine)
    unnumbered = TopLevelRuntime_WithoutNumber$(upperLine)
    IF TopLevelRuntime_IsKeyword%(unnumbered, "END SUB") OR TopLevelRuntime_IsKeyword%(unnumbered, "END FUNCTION") THEN
        IF topLevelRuntimeProcDepth > 0 THEN topLevelRuntimeProcDepth = topLevelRuntimeProcDepth - 1
        EXIT FUNCTION
    END IF
    IF TopLevelRuntime_IsKeyword%(upperLine, "END TYPE") THEN
        IF topLevelRuntimeTypeDepth > 0 THEN topLevelRuntimeTypeDepth = topLevelRuntimeTypeDepth - 1
        TopLevelRuntime_ProcessLine$ = TopLevelRuntime_MoveDeclaration$(lineText)
        EXIT FUNCTION
    END IF
    IF TopLevelRuntime_IsKeyword%(upperLine, "END DECLARE") THEN
        IF topLevelRuntimeDeclareDepth > 0 THEN topLevelRuntimeDeclareDepth = topLevelRuntimeDeclareDepth - 1
        EXIT FUNCTION
    END IF
    IF TopLevelRuntime_IsDeclareLibrary%(upperLine) THEN
        topLevelRuntimeDeclareDepth = topLevelRuntimeDeclareDepth + 1
        EXIT FUNCTION
    END IF
    'SUB/FUNCTION lines inside DECLARE LIBRARY are prototypes, not procedure bodies
    IF topLevelRuntimeDeclareDepth THEN EXIT FUNCTION
    IF LEFT$(upperLine, 5) = "TYPE " THEN
        IF TopLevelRuntime_HasLater%(upperLine, "END TYPE") = 0 THEN topLevelRuntimeTypeDepth = topLevelRuntimeTypeDepth + 1
        TopLevelRuntime_ProcessLine$ = TopLevelRuntime_MoveDeclaration$(lineText)
        EXIT FUNCTION
    END IF
    IF LEFT$(upperLine, 4) = "SUB " OR LEFT$(upperLine, 9) = "FUNCTION " THEN
        IF topLevelHoistDefKept THEN 'the moved code ends here
            TopLevelRuntime_KeepDefs 1
            TopLevelRuntime_RegisterShared
        END IF
        IF TopLevelRuntime_FeedHoisted%(lineText) THEN
            TopLevelRuntime_ProcessLine$ = TopLevelRuntime_ProcessLine$(ClassSyntax_DequeueLine$)
            EXIT FUNCTION
        END IF
        'SUB a: PRINT "a": END SUB on one line opens and closes the procedure
        IF TopLevelRuntime_EndsProc%(upperLine) = 0 THEN topLevelRuntimeProcDepth = topLevelRuntimeProcDepth + 1
        topLevelRuntimeSeenProc = -1
        EXIT FUNCTION
    END IF
    IF topLevelRuntimeTypeDepth THEN TopLevelRuntime_ProcessLine$ = TopLevelRuntime_MoveDeclaration$(lineText): EXIT FUNCTION
    IF topLevelRuntimeProcDepth THEN EXIT FUNCTION

    'Code before the first SUB/FUNCTION is ordinary main-module code and stays in place
    '(only code that follows a procedure is moved, in front of the first SUB)
    IF topLevelRuntimeSeenProc = 0 THEN EXIT FUNCTION
    IF TopLevelRuntime_ShouldCapture%(trimmedLine, upperLine) = 0 THEN EXIT FUNCTION

    'Module code after a SUB is always moved in front of the first SUB: it is module
    'code, with the module's variables and its real line numbers. (Without a label it
    'used to go into a SUB of its own, where x of the module was a new, empty x.)
    'Its DATA stays here, in the order of the program, and so does what its label means
    'to RESTORE. With topLevelHoistInjected the line was already fed there (lines of an
    'included file too: they are fed at the main level and keep their file and line for
    'error messages).
    '
    'DEFINT, _DEFINE... are for the moved code as well as for the SUBs after them, and they
    'alone move nothing. A CONST also stays while the code is not moved yet: the first round
    'may need its value (STRING * n in a TYPE).
    kept = TopLevelRuntime_DefStatements$(lineText, others)
    IF others = 0 THEN
        ClassSyntax_AppendLine topLevelHoistScan, TopLevelRuntime_MarkLine$(lineText)
        IF topLevelHoistInjected THEN TopLevelRuntime_PlaceDataLabels
        EXIT FUNCTION
    END IF
    IF topLevelHoistInjected = 0 THEN topLevelHoistWanted = -1
    IF topLevelHoistInjected = 0 AND TopLevelRuntime_IsKeyword%(upperLine, "CONST") <> 0 THEN
        ClassSyntax_AppendLine topLevelHoistScan, TopLevelRuntime_MarkLine$(lineText)
        EXIT FUNCTION
    END IF
    TopLevelRuntime_ProcessLine$ = kept
    kept = TopLevelRuntime_TakeData$(lineText)
    IF LEN(kept) THEN TopLevelRuntime_ProcessLine$ = kept
    ClassSyntax_AppendLine topLevelHoistScan, TopLevelRuntime_MarkLine$(lineText)
    IF topLevelHoistInjected THEN TopLevelRuntime_PlaceDataLabels
END FUNCTION

FUNCTION TopLevelRuntime_MoveDeclaration$ (lineText$)
    'a line of a TYPE: after a SUB it moves with the module code, so that the code and every
    'SUB know the type. A TYPE alone does not start the second round (TopLevelRuntime_NameLater%
    'does); until then it stays.
    TopLevelRuntime_MoveDeclaration$ = lineText$
    IF topLevelRuntimeSeenProc = 0 OR topLevelRuntimeProcDepth <> 0 THEN EXIT FUNCTION
    ClassSyntax_AppendLine topLevelHoistScan, TopLevelRuntime_MarkLine$(lineText$)
    IF topLevelHoistInjected = 0 THEN EXIT FUNCTION
    TopLevelRuntime_PlaceDataLabels
    TopLevelRuntime_MoveDeclaration$ = ""
END FUNCTION

FUNCTION TopLevelRuntime_NameLater%
    'True when a type or CONST that a SUB names may still be declared after it: the program is
    'read to its end, then again with those of the module in front of the SUBs
    IF topLevelHoistReady THEN EXIT FUNCTION
    topLevelNameMissing = -1
    TopLevelRuntime_NameLater% = -1
END FUNCTION

SUB TopLevelRuntime_ReadMark (lineText AS STRING)
    'A line moved in front of the first SUB (TopLevelRuntime_MarkLine$) loses its mark, which
    'gives its real place. Fed at the main level, the caller adds 1 to linenumber after this
    'call; fed inside an included file (the first SUB is there), the caller takes 1 away and
    'adds it back.
    DIM markEnd AS LONG
    DIM markHead AS STRING
    DIM fieldEnd AS LONG
    DIM fileStart AS LONG

    IF LEFT$(lineText, 1) <> CHR$(1) THEN EXIT SUB
    markEnd = INSTR(lineText, CHR$(2))
    IF markEnd <= 2 THEN EXIT SUB
    markHead = MID$(lineText, 2, markEnd - 2)
    lineText = MID$(lineText, markEnd + 1)
    fieldEnd = INSTR(markHead, CHR$(3))
    IF fieldEnd THEN
        fileStart = INSTR(fieldEnd + 1, markHead, CHR$(3))
        IF fileStart THEN
            topLevelHoistSrcLine = VAL(MID$(markHead, fieldEnd + 1, fileStart - fieldEnd - 1))
            topLevelHoistSrcFile = MID$(markHead, fileStart + 1)
        END IF
        markHead = LEFT$(markHead, fieldEnd - 1)
    ELSE
        topLevelHoistFromMain = -1
    END IF
    IF inclevel THEN linenumber = VAL(markHead) ELSE linenumber = VAL(markHead) - 1
    IF topLevelHoistLines THEN
        topLevelHoistLines = topLevelHoistLines - 1
        topLevelHoistFed = topLevelHoistFed + 1: topLevelHoistIndex = topLevelHoistFed
    END IF
    classSyntaxQueuedLine = 0 'the caller counts this line: it carries its own number
    classSyntaxSourceLine = ""
END SUB

FUNCTION TopLevelRuntime_FeedHoisted% (lineText AS STRING)
    'At the first SUB line of the program (lineText): -1 when the module code found after the
    'SUBs (marked lines) now waits in the queue, with this line after it. Inside an included
    'file it lands at that include level, after what the file declares before its first SUB
    '(DIM SHARED, TYPE...).
    IF topLevelRuntimeSeenProc <> 0 OR topLevelRuntimeProcDepth <> 0 THEN EXIT FUNCTION
    topLevelHoistSubSeen = -1
    IF topLevelHoistReady = 0 OR topLevelHoistInjected <> 0 OR LEN(topLevelHoist) = 0 THEN EXIT FUNCTION
    topLevelHoistInjected = -1
    topLevelHoistLines = TopLevelRuntime_CountLines&(topLevelHoist)
    TopLevelRuntime_KeepDefs 0
    ClassSyntax_PushFrontLine TopLevelRuntime_MarkLine$(lineText)
    classSyntaxQueue$ = topLevelHoist + CHR$(10) + classSyntaxQueue$
    TopLevelRuntime_FeedHoisted% = -1
END FUNCTION
