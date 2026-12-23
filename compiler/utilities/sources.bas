FUNCTION UTF8ByteAt% (text AS STRING, bytePos AS LONG)
    IF bytePos < 1 OR bytePos > LEN(text) THEN
        UTF8ByteAt% = -1
    ELSE
        UTF8ByteAt% = ASC(text, bytePos)
    END IF
END FUNCTION

FUNCTION IsUTF8ContinuationByte% (value AS INTEGER)
    IF value >= 128 AND value <= 191 THEN
        IsUTF8ContinuationByte% = -1
    ELSE
        IsUTF8ContinuationByte% = 0
    END IF
END FUNCTION

FUNCTION UTF8SequenceLength% (text AS STRING, bytePos AS LONG)
    'length of the well-formed UTF-8 sequence that starts at bytePos, 0 if the byte does not start one
    DIM b1 AS INTEGER
    DIM b2 AS INTEGER
    DIM lo AS INTEGER
    DIM hi AS INTEGER
    DIM n AS INTEGER
    DIM k AS INTEGER

    UTF8SequenceLength% = 0
    b1 = UTF8ByteAt%(text, bytePos)
    IF b1 < 0 THEN EXIT FUNCTION
    IF b1 < 128 THEN UTF8SequenceLength% = 1: EXIT FUNCTION
    lo = 128: hi = 191
    SELECT CASE b1
        CASE 194 TO 223: n = 2
        CASE 224: n = 3: lo = 160
        CASE 225 TO 236, 238, 239: n = 3
        CASE 237: n = 3: hi = 159
        CASE 240: n = 4: lo = 144
        CASE 241 TO 243: n = 4
        CASE 244: n = 4: hi = 143
        CASE ELSE: EXIT FUNCTION
    END SELECT
    b2 = UTF8ByteAt%(text, bytePos + 1)
    IF b2 < lo OR b2 > hi THEN EXIT FUNCTION
    FOR k = 2 TO n - 1
        IF IsUTF8ContinuationByte%(UTF8ByteAt%(text, bytePos + k)) = 0 THEN EXIT FUNCTION
    NEXT
    UTF8SequenceLength% = n
END FUNCTION

FUNCTION ValidateUTF8Buffer% (text AS STRING, invalidPos AS LONG, invalidLine AS LONG, invalidContext AS STRING, declaredUTF8 AS INTEGER)
    'Classifies the source bytes. Every result keeps the bytes exactly as they are (QBasic/QB64 strings are bytes).
    ' -1 = ASCII or well-formed UTF-8
    '  1 = 8-bit code page text (CP437, as QBasic and QB64 read it): bytes that are not UTF-8 and no sign of UTF-8
    '  0 = broken: NUL bytes (UTF-16 without BOM), or invalid bytes in a file that is otherwise UTF-8
    '      (UTF-8 BOM, or several multi-byte UTF-8 sequences that CP437 text would not contain)
    DIM bytePos AS LONG
    DIM i AS LONG
    DIM lineStart AS LONG
    DIM lineEnd AS LONG
    DIM n AS INTEGER
    DIM nulCount AS LONG
    DIM longSeqCount AS LONG
    DIM badCount AS LONG
    DIM c AS LONG
    DIM textLen AS LONG, noNul AS LONG

    invalidPos = 0
    invalidLine = 1
    invalidContext = ""

    bytePos = 1
    textLen = LEN(text)
    'without a NUL byte anywhere (nearly every source), a run of ASCII is passed four
    'bytes at a time: none of the four has its top bit set
    noNul = INSTR(text, CHR$(0)) = 0
    DO WHILE bytePos <= textLen
        IF noNul THEN
            DO WHILE bytePos + 3 <= textLen
                IF CVL(MID$(text, bytePos, 4)) AND &H80808080& THEN EXIT DO
                bytePos = bytePos + 4
            LOOP
            IF bytePos > textLen THEN EXIT DO
        END IF
        'ASCII bytes (nearly all of a source) without the two calls per byte
        c = ASC(text, bytePos)
        IF c > 0 AND c < 128 THEN bytePos = bytePos + 1: GOTO utf8nextbyte
        n = UTF8SequenceLength%(text, bytePos)
        IF n = 0 THEN
            badCount = badCount + 1
            IF invalidPos = 0 THEN invalidPos = bytePos
            bytePos = bytePos + 1
        ELSE
            IF n = 1 THEN
                IF ASC(text, bytePos) = 0 THEN
                    nulCount = nulCount + 1
                    IF invalidPos = 0 THEN invalidPos = bytePos
                END IF
            ELSEIF n >= 3 THEN
                longSeqCount = longSeqCount + 1
            END IF
            bytePos = bytePos + n
        END IF
        utf8nextbyte:
    LOOP

    IF nulCount = 0 AND badCount = 0 THEN ValidateUTF8Buffer% = -1: EXIT FUNCTION
    'CP437 box/graphics characters form a valid 3-byte UTF-8 sequence now and then (E2 95 90 =
    '"Γò É" is also U+2550), so only call it UTF-8 when such sequences outnumber the bad bytes
    IF nulCount = 0 AND declaredUTF8 = 0 AND (longSeqCount < 2 OR longSeqCount <= badCount) THEN ValidateUTF8Buffer% = 1: EXIT FUNCTION

    invalidLine = 1
    FOR i = 1 TO invalidPos - 1
        IF MID$(text, i, 1) = CHR$(10) THEN invalidLine = invalidLine + 1
    NEXT

    lineStart = invalidPos
    DO WHILE lineStart > 1
        IF MID$(text, lineStart - 1, 1) = CHR$(10) OR MID$(text, lineStart - 1, 1) = CHR$(13) THEN EXIT DO
        lineStart = lineStart - 1
    LOOP

    lineEnd = invalidPos
    DO WHILE lineEnd <= LEN(text)
        IF MID$(text, lineEnd, 1) = CHR$(10) OR MID$(text, lineEnd, 1) = CHR$(13) THEN EXIT DO
        lineEnd = lineEnd + 1
    LOOP

    invalidContext = MID$(text, lineStart, lineEnd - lineStart)
    ValidateUTF8Buffer% = 0
END FUNCTION

FUNCTION SourceLooksBinary% (text AS STRING)
    'NUL bytes, but far fewer than UTF-16 text has (one per character): binary data
    DIM p AS LONG, nuls AS LONG
    p = INSTR(text, CHR$(0))
    DO WHILE p > 0
        nuls = nuls + 1
        p = INSTR(p + 1, text, CHR$(0))
    LOOP
    IF nuls > 0 AND nuls * 4 < LEN(text) THEN SourceLooksBinary% = -1
END FUNCTION

FUNCTION Source_NeedsCleaning% (text AS STRING)
    'text is not plain lines: a byte order mark, a Ctrl-Z at the end, NUL bytes, or lines
    'ended by CR alone
    DIM p AS LONG

    IF LEN(text) = 0 THEN EXIT FUNCTION
    Source_NeedsCleaning% = -1
    IF RIGHT$(text, 1) = CHR$(26) OR INSTR(text, CHR$(0)) > 0 THEN EXIT FUNCTION
    IF LEFT$(text, 3) = CHR$(239) + CHR$(187) + CHR$(191) OR LEFT$(text, 2) = CHR$(255) + CHR$(254) OR LEFT$(text, 2) = CHR$(254) + CHR$(255) THEN EXIT FUNCTION
    p = INSTR(text, CHR$(13))
    IF p > 0 AND MID$(text, p + 1, 1) <> CHR$(10) THEN EXIT FUNCTION
    Source_NeedsCleaning% = 0
END FUNCTION

FUNCTION Source_Cleaned$ (text AS STRING)
    'text without the UTF-8 byte order mark and the Ctrl-Z that DOS editors put at the end; CR
    'alone becomes CR LF
    DIM t AS STRING, r AS STRING, p AS LONG, e AS LONG, n AS LONG

    t = text
    n = LEN(t)
    DO WHILE n > 0
        IF ASC(t, n) <> 26 THEN EXIT DO
        n = n - 1
    LOOP
    t = LEFT$(t, n)
    IF LEFT$(t, 3) = CHR$(239) + CHR$(187) + CHR$(191) THEN t = MID$(t, 4)
    p = 1
    e = INSTR(t, CHR$(13))
    DO WHILE e
        IF MID$(t, e + 1, 1) <> CHR$(10) THEN r = r + MID$(t, p, e - p + 1) + CHR$(10): p = e + 1
        e = INSTR(e + 1, t, CHR$(13))
    LOOP
    Source_Cleaned$ = r + MID$(t, p)
END FUNCTION

FUNCTION Source_IncludeToOpen$ (f$)
    'the file to read for the $INCLUDE file f$: f$ itself, or a copy that is plain lines. Text
    'that cannot be compiled ends the compiler, as in the main file.
    DIM text AS STRING, copyName AS STRING, fh AS LONG

    Source_IncludeToOpen$ = f$
    fh = FREEFILE
    OPEN f$ FOR BINARY AS #fh
    text = SPACE$(LOF(fh))
    GET #fh, , text
    CLOSE #fh
    IF Source_NeedsCleaning%(text) = 0 THEN EXIT FUNCTION
    Source_Check text, f$
    IF compfailed THEN
        CancelCompilerProgress
        PrintAllErrors
        WarnIfStaleOutputBinary
        CleanupErrorHandler
        SYSTEM 1
    END IF
    'one for each level: the files that include it are open
    copyName = QBNexRoot$ + MID$(tmpdir$, 3) + "include" + LTRIM$(STR$(inclevel + 1)) + ".bas"
    fh = FREEFILE
    OPEN copyName FOR OUTPUT AS #fh
    PRINT #fh, Source_Cleaned$(text);
    CLOSE #fh
    Source_IncludeToOpen$ = copyName
END FUNCTION

SUB lineinput3load (f$)
    OPEN f$ FOR BINARY AS #1
    l = LOF(1)
    lineinput3buffer$ = SPACE$(l)
    GET #1, , lineinput3buffer$
    CLOSE #1
    Source_Check lineinput3buffer$, f$
    IF Source_NeedsCleaning%(lineinput3buffer$) THEN lineinput3buffer$ = Source_Cleaned$(lineinput3buffer$)

    DefFn_RewriteBuffer 'single-line DEF FN -> FUNCTION (deffn.bas)
    lineinput3index = 1
END SUB

SUB Source_Check (text AS STRING, f$)
    'text (of the file f$) in a format or encoding that is not source text: the error is
    'reported and text becomes empty
    DIM invalidPos AS LONG
    DIM invalidLine AS LONG
    DIM invalidContext AS STRING
    DIM hadBOM AS INTEGER

    ' UTF-8 BOM (EF BB BF = 239 187 191)
    IF LEN(text) >= 3 THEN
        IF ASC(text, 1) = 239 AND ASC(text, 2) = 187 AND ASC(text, 3) = 191 THEN
            hadBOM = -1
        END IF
    END IF

    ' QuickBASIC 4.x "fast load" binary format (tokenized, starts FC 00): not source text
    IF LEN(text) >= 2 THEN
        IF ASC(text, 1) = 252 AND ASC(text, 2) = 0 THEN
            SetCurrentFile f$
            ReportDetailedErrorWithSeverity ERR_ENCODING_ISSUE, ERR_FATAL, "File is in QuickBASIC binary (fast load) format, not text", 1, "", "", "Open it in QuickBASIC and save it as Text (File > Save As > Text - Readable by Other Programs)."
            compfailed = 1
            text = ""
        END IF
    END IF

    ' Check for UTF-16 BOM (not supported - warn user)
    IF LEN(text) >= 2 THEN
        IF ASC(text, 1) = 255 AND ASC(text, 2) = 254 THEN
            ' UTF-16 LE - reject early so we do not compile an empty/stale program
            SetCurrentFile f$
            ReportDetailedErrorWithSeverity ERR_ENCODING_ISSUE, ERR_FATAL, "UTF-16 LE encoding detected. Please convert file to UTF-8", 1, "", "", "Re-save this file as UTF-8 before compiling."
            compfailed = 1
            text = ""
        ELSEIF ASC(text, 1) = 254 AND ASC(text, 2) = 255 THEN
            ' UTF-16 BE - reject early so we do not compile an empty/stale program
            SetCurrentFile f$
            ReportDetailedErrorWithSeverity ERR_ENCODING_ISSUE, ERR_FATAL, "UTF-16 BE encoding detected. Please convert file to UTF-8", 1, "", "", "Re-save this file as UTF-8 before compiling."
            compfailed = 1
            text = ""
        END IF
    END IF

    IF LEN(text) THEN
        IF ValidateUTF8Buffer%(text, invalidPos, invalidLine, invalidContext, hadBOM) = 0 THEN
            SetCurrentFile f$
            IF SourceLooksBinary%(text) THEN
                ReportDetailedErrorWithSeverity ERR_INVALID_UTF8, ERR_FATAL, "File contains binary data, not BASIC source text", invalidLine, "", "", "Check that this is the program's .BAS text file (not a compressed, tokenized or data file)."
            ELSE
                ReportDetailedErrorWithSeverity ERR_INVALID_UTF8, ERR_FATAL, "Invalid UTF-8 byte sequence detected in source file (or UTF-16 without BOM)", invalidLine, invalidContext, "", "Re-save this file as UTF-8 without mixing ANSI/UTF-16 bytes."
            END IF
            compfailed = 1
            text = ""
        END IF
    END IF
END SUB

FUNCTION Source_LineEnd& (text AS STRING, from AS LONG)
    'position of the CR or LF that ends the line at from, LEN(text) + 1 when it is the last one
    DIM c10 AS LONG, c13 AS LONG

    c10 = INSTR(from, text, CHR$(10))
    IF c10 = 0 THEN c10 = LEN(text) + 1
    'only in this line: a file without any CR is not searched to its end for each line
    c13 = INSTR(MID$(text, from, c10 - from), CHR$(13))
    IF c13 THEN Source_LineEnd& = from + c13 - 1 ELSE Source_LineEnd& = c10
END FUNCTION

FUNCTION Source_NextLine& (text AS STRING, lineEnd AS LONG)
    'where the line after the CR, LF or pair of them at lineEnd begins
    DIM pair AS STRING

    pair = MID$(text, lineEnd, 2)
    IF pair = CHR$(13) + CHR$(10) OR pair = CHR$(10) + CHR$(13) THEN Source_NextLine& = lineEnd + 2 ELSE Source_NextLine& = lineEnd + 1
END FUNCTION

FUNCTION lineinput3$
    'returns CHR$(13) if no more lines are available
    DIM e AS LONG

    IF lineinput3index > LEN(lineinput3buffer$) THEN lineinput3$ = CHR$(13): EXIT FUNCTION
    e = Source_LineEnd&(lineinput3buffer$, lineinput3index)
    lineinput3$ = MID$(lineinput3buffer$, lineinput3index, e - lineinput3index)
    lineinput3index = Source_NextLine&(lineinput3buffer$, e)
END FUNCTION
