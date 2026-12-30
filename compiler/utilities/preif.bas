' The conditions of $IF (part of qbnex.bas)

FUNCTION PreIf_SkipsLine% (lineText$)
    'For what reads the source before the first pass does (DEF FN, $IMPORT, TRY): -1 when
    'there is nothing to find in lineText$, as $IF leaves it out or it is a $IF or $LET line
    'itself, which is noted. PreIf_ResetScan before and after.
    DIM t AS STRING

    IF INSTR(lineText$, "$") THEN
        t = UCASE$(Directive_Text$(lineText$))
        IF LEFT$(t, 1) = "$" THEN
            PreIf_SkipsLine% = -1
            'a mistake in the line is reported by the first pass
            IF HandleConditionalDirective%(t) THEN ModuleError$ = "": EXIT FUNCTION
            IF LEFT$(t, 5) = "$LET " AND ExecLevel(ExecCounter) = 0 THEN
                IF HandlePrepassMetaDirective%(t, "") THEN ModuleError$ = "": EXIT FUNCTION
            END IF
        END IF
    END IF
    PreIf_SkipsLine% = ExecLevel(ExecCounter)
END FUNCTION

SUB PreIf_ResetScan
    ExecCounter = 0
    UserDefineCount = 7
END SUB

FUNCTION PreIf_Compare% (a$, b$, asVersion AS LONG)
    '-1, 0 or 1 when a$ is less than, equal to or greater than b$: by value when both are
    'numbers, part by part when they are versions (2.10 is after 2.9), else as text
    DIM x AS STRING, y AS STRING, p AS LONG, q AS LONG, dx AS LONG, dy AS LONG

    x = LTRIM$(RTRIM$(a$)): y = LTRIM$(RTRIM$(b$))
    IF PreIf_IsNumber%(x, asVersion) = 0 OR PreIf_IsNumber%(y, asVersion) = 0 THEN
        IF x < y THEN PreIf_Compare% = -1
        IF x > y THEN PreIf_Compare% = 1
        EXIT FUNCTION
    END IF
    IF asVersion = 0 THEN PreIf_Compare% = SGN(VAL(x) - VAL(y)): EXIT FUNCTION
    DO WHILE LEN(x) > 0 OR LEN(y) > 0
        p = INSTR(x + ".", "."): q = INSTR(y + ".", ".")
        dx = VAL(LEFT$(x, p - 1)): dy = VAL(LEFT$(y, q - 1))
        IF dx <> dy THEN PreIf_Compare% = SGN(dx - dy): EXIT FUNCTION
        x = MID$(x, p + 1): y = MID$(y, q + 1)
    LOOP
END FUNCTION

FUNCTION PreIf_IsNumber% (text$, asVersion AS LONG)
    'digits with a sign and a point, or with any number of points in a version
    DIM i AS LONG, c AS STRING, points AS LONG, digits AS LONG

    FOR i = 1 TO LEN(text$)
        c = MID$(text$, i, 1)
        IF c = "." THEN
            points = points + 1
        ELSEIF c >= "0" AND c <= "9" THEN
            digits = digits + 1
        ELSEIF c <> "-" OR i > 1 OR asVersion <> 0 THEN
            EXIT FUNCTION
        END IF
    NEXT
    IF digits > 0 AND (points < 2 OR asVersion <> 0) THEN PreIf_IsNumber% = -1
END FUNCTION

FUNCTION EvalPreIF (text$, err$)
    'the value of the condition text$ of a $IF; err$ is the message when it is none
    temp$ = text$
    err$ = ""
    'an empty condition ($IF THEN) is a mistake, not a false condition
    IF LEN(_TRIM$(temp$)) = 0 THEN err$ = "Expected $IF condition THEN": EXIT FUNCTION
    PreIf_SolveComparisons temp$, err$
    IF LEN(err$) THEN EXIT FUNCTION
    PreIf_SolveLogic temp$
    IF VerifyNumber(temp$) THEN EvalPreIF = VAL(temp$): EXIT FUNCTION
    IF INSTR(temp$, " ") THEN err$ = "Invalid Resolution of $IF; check statements" 'more than one word is left
    EvalPreIF = PreIf_IsTrue%(temp$)
END FUNCTION

SUB PreIf_SolveComparisons (temp$, err$)
    'every "flag = value" (or < > <= >= <>) in temp$ becomes -1 or 0
    DIM first AS LONG, second AS LONG, i AS LONG, flag$, value$, symbol$, result$, before$, after$
    DO
        first = PreIf_NextOf&(temp$, "=|<|>|", symbol$)
        IF first = 0 THEN EXIT SUB
        second = PreIf_SecondSymbol&(temp$, first)
        IF second THEN
            IF MID$(temp$, second, 1) = symbol$ THEN err$ = "Duplicate operator (" + symbol$ + ")": EXIT SUB
            symbol$ = symbol$ + MID$(temp$, second, 1)
        ELSE
            second = first
        END IF

        'the words next to the symbol; what is around them are other AND/OR conditions
        before$ = RTRIM$(LEFT$(temp$, first - 1))
        i = _INSTRREV(before$, " ")
        flag$ = MID$(before$, i + 1)
        before$ = RTRIM$(LEFT$(before$, i))
        IF validname(flag$) = 0 THEN err$ = "Invalid flag name": EXIT SUB
        value$ = LTRIM$(MID$(temp$, second + 1))
        i = INSTR(value$ + " ", " ")
        after$ = LTRIM$(MID$(value$, i + 1))
        value$ = LEFT$(value$, i - 1)

        IF PreIf_Holds%(flag$, symbol$, value$) THEN result$ = " -1 " ELSE result$ = " 0 "
        temp$ = before$ + result$ + after$
    LOOP
END SUB

FUNCTION PreIf_SecondSymbol& (temp$, first AS LONG)
    'where the second half of <=, >= or <> stands after the symbol at first (blanks may part
    'them), 0 for none. Of three symbols the last counts; one written twice is given at once.
    DIM i AS LONG
    FOR i = first + 1 TO LEN(temp$)
        SELECT CASE MID$(temp$, i, 1)
            CASE " "
            CASE "=", "<", ">"
                PreIf_SecondSymbol& = i
                IF MID$(temp$, i, 1) = MID$(temp$, first, 1) THEN EXIT FUNCTION
            CASE ELSE
                EXIT FUNCTION
        END SELECT
    NEXT
END FUNCTION

FUNCTION PreIf_Holds% (flag$, symbol$, value$)
    'whether flag$ has a value for which the comparison is true
    DIM i AS LONG, order AS LONG, known AS LONG, relation$
    FOR i = 0 TO UserDefineCount
        IF UserDefineName$(i) = flag$ THEN
            known = -1
            order = PreIf_Compare%(UserDefineValue$(i), value$, i = 7)
            relation$ = MID$("<=>", order + 2, 1)
            IF INSTR(symbol$, relation$) THEN PreIf_Holds% = -1: EXIT FUNCTION
        END IF
    NEXT
    IF INSTR(symbol$, "=") THEN
        IF known THEN PreIf_Holds% = (value$ = "DEFINED") ELSE PreIf_Holds% = (value$ = "UNDEFINED")
    END IF
END FUNCTION

SUB PreIf_SolveLogic (temp$)
    'AND, OR and XOR of flags and numbers, from left to right
    DIM first AS LONG, t AS LONG, symbol$, rightWord$, after$, leftTrue AS LONG, rightTrue AS LONG, result AS LONG
    DO
        first = PreIf_NextOf&(temp$, " AND | OR | XOR |", symbol$)
        IF first = 0 THEN EXIT SUB
        rightWord$ = MID$(temp$, first + LEN(symbol$))
        after$ = ""
        t = INSTR(rightWord$, " ")
        IF t THEN after$ = LTRIM$(MID$(rightWord$, t)): rightWord$ = LEFT$(rightWord$, t - 1)
        leftTrue = PreIf_IsTrue%(RTRIM$(LEFT$(temp$, first - 1)))
        rightTrue = PreIf_IsTrue%(rightWord$)
        SELECT CASE symbol$
            CASE " AND ": result = leftTrue AND rightTrue
            CASE " OR ": result = leftTrue OR rightTrue
            CASE " XOR ": result = leftTrue XOR rightTrue
        END SELECT
        IF result THEN temp$ = " -1 " + after$ ELSE temp$ = " 0 " + after$
    LOOP
END SUB

FUNCTION PreIf_NextOf& (temp$, list$, found$)
    'where the first of the words of list$ (each with a | after it) stands in temp$; found$: which
    DIM p AS LONG, q AS LONG, at AS LONG, first AS LONG
    p = 1
    DO WHILE p < LEN(list$)
        q = INSTR(p, list$, "|")
        at = INSTR(temp$, MID$(list$, p, q - p))
        IF at <> 0 AND (first = 0 OR at < first) THEN first = at: found$ = MID$(list$, p, q - p)
        p = q + 1
    LOOP
    PreIf_NextOf& = first
END FUNCTION

FUNCTION PreIf_IsTrue% (word$)
    'a number other than 0, or a flag with a value other than 0 and nothing
    DIM i AS LONG, v$
    IF VerifyNumber(word$) THEN PreIf_IsTrue% = (VAL(word$) <> 0): EXIT FUNCTION
    FOR i = 0 TO UserDefineCount
        IF UserDefineName$(i) = word$ THEN
            v$ = LTRIM$(RTRIM$(UserDefineValue$(i)))
            IF v$ <> "0" AND v$ <> "" THEN PreIf_IsTrue% = -1: EXIT FUNCTION
        END IF
    NEXT
END FUNCTION

FUNCTION VerifyNumber (text$)
    t$ = LTRIM$(RTRIM$(text$))
    v = VAL(t$)
    t1$ = LTRIM$(STR$(v))
    IF t$ = t1$ THEN VerifyNumber = -1
END FUNCTION

