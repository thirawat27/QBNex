'Steve Subs/Functins for _MATH support with CONST
FUNCTION Evaluate_Expression$ (e$)
    t$ = e$ 'So we preserve our original data, we parse a temp copy of it
    PreParse t$


    IF LEFT$(t$, 5) = "ERROR" THEN Evaluate_Expression$ = t$: EXIT FUNCTION

    'Deal with brackets first
    exp$ = "(" + t$ + ")" 'Starting and finishing brackets for our parse routine.

    DO
        Eval_E = INSTR(exp$, ")")
        IF Eval_E > 0 THEN
            c = 0
            DO UNTIL Eval_E - c <= 0
                c = c + 1
                IF Eval_E THEN
                    IF MID$(exp$, Eval_E - c, 1) = "(" THEN EXIT DO
                END IF
            LOOP
            s = Eval_E - c + 1
            IF s < 1 THEN Evaluate_Expression$ = "ERROR -- BAD () Count": EXIT FUNCTION
            eval$ = " " + MID$(exp$, s, Eval_E - s) + " " 'pad with a space before and after so the parser can pick up the values properly.

            ParseExpression eval$
            eval$ = LTRIM$(RTRIM$(eval$))
            IF LEFT$(eval$, 5) = "ERROR" THEN Evaluate_Expression$ = eval$: EXIT FUNCTION
            exp$ = DWD(LEFT$(exp$, s - 2) + eval$ + MID$(exp$, Eval_E + 1))
            IF MID$(exp$, 1, 1) = "N" THEN MID$(exp$, 1) = "-"
        END IF
    LOOP UNTIL Eval_E = 0
    c = 0
    DO
        c = c + 1
        SELECT CASE MID$(exp$, c, 1)
        CASE "0" TO "9", ".", "-" 'At this point, we should only have number values left.
        CASE ELSE: Evaluate_Expression$ = "ERROR - Unknown Diagnosis: (" + exp$ + ") ": EXIT FUNCTION
        END SELECT
    LOOP UNTIL c >= LEN(exp$)

    Evaluate_Expression$ = exp$
END FUNCTION


SUB ParseExpression (exp$)
    DIM num(10) AS STRING
    'PRINT exp$
    exp$ = DWD(exp$)
    'We should now have an expression with no () to deal with

    FOR J = 1 TO 250
        lowest = 0
        IF PLFirst(J) = 0 THEN _CONTINUE 'no operator has this priority level
        DO UNTIL lowest = LEN(exp$)
            lowest = LEN(exp$): OpOn = 0
            P = PLFirst(J) 'the operators of this priority level, in the order of OName
            DO WHILE P
                'Look for first valid operator
                IF LEFT$(exp$, 1) = "-" THEN startAt = 2 ELSE startAt = 1
                op = Eval_FindOp&(startAt, exp$, OName$(P))
                IF op = 0 AND LEFT$(OName$(P), 1) = "_" AND qbnexprefix_set = 1 THEN
                    'try again without prefix
                    op = INSTR(startAt, exp$, MID$(OName$(P), 2))
                    IF op > 0 THEN
                        exp$ = LEFT$(exp$, op - 1) + "_" + MID$(exp$, op)
                        lowest = lowest + 1
                    END IF
                END IF
                IF op > 0 AND op < lowest THEN lowest = op: OpOn = P
                P = PLNext(P)
        LOOP
        IF OpOn = 0 THEN EXIT DO 'We haven't gotten to the proper PL for this OP to be processed yet.
        IF LEFT$(exp$, 1) = "-" THEN startAt = 2 ELSE startAt = 1
        op = Eval_FindOp&(startAt, exp$, OName$(OpOn))

        numset = 0

        '*** SPECIAL OPERATION RULESETS
        IF OName$(OpOn) = "-" THEN 'check for BOOLEAN operators before the -
        SELECT CASE MID$(exp$, op - 3, 3)
        CASE "NOT", "XOR", "AND", "EQV", "IMP"
            EXIT DO 'Not an operator, it's a negative
        END SELECT
        IF MID$(exp$, op - 3, 2) = "OR" THEN EXIT DO 'Not an operator, it's a negative
    END IF

    IF op THEN
        c = LEN(OName$(OpOn)) - 1
        DO
            SELECT CASE MID$(exp$, op + c + 1, 1)
            CASE "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", ".", "N": numset = -1 'Valid digit
            CASE "-" 'We need to check if it's a minus or a negative
                IF OName$(OpOn) = "_PI" OR numset THEN EXIT DO
            CASE ",": numset = 0
            CASE ELSE 'Not a valid digit, we found our separator
                EXIT DO
            END SELECT
            c = c + 1
        LOOP UNTIL op + c >= LEN(exp$)
        E = op + c

        c = 0
        DO
            c = c + 1
            SELECT CASE MID$(exp$, op - c, 1)
            CASE "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", ".", "N" 'Valid digit
            CASE "-" 'We need to check if it's a minus or a negative
                c1 = c
                bad = 0
                DO
                    c1 = c1 + 1
                    SELECT CASE MID$(exp$, op - c1, 1)
                    CASE "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "."
                        bad = -1
                        EXIT DO 'It's a minus sign
                    CASE ELSE
                        'It's a negative sign and needs to count as part of our numbers
                    END SELECT
                LOOP UNTIL op - c1 <= 0
                IF bad THEN EXIT DO 'We found our seperator
            CASE ELSE 'Not a valid digit, we found our separator
                EXIT DO
            END SELECT
        LOOP UNTIL op - c <= 0
        s = op - c
        num(1) = MID$(exp$, s + 1, op - s - 1) 'Get our first number
        num(2) = MID$(exp$, op + LEN(OName$(OpOn)), E - op - LEN(OName$(OpOn)) + 1) 'Get our second number
        IF MID$(num(1), 1, 1) = "N" THEN MID$(num(1), 1) = "-"
        IF MID$(num(2), 1, 1) = "N" THEN MID$(num(2), 1) = "-"
        IF num(1) = "-" THEN
            num(3) = "N" + EvaluateNumbers(OpOn, num())
        ELSE
            num(3) = EvaluateNumbers(OpOn, num())
        END IF
        IF MID$(num(3), 1, 1) = "-" THEN MID$(num(3), 1) = "N"
        IF LEFT$(num(3), 5) = "ERROR" THEN exp$ = num(3): EXIT SUB
        'Only the result is taken out of scientific notation: N2S on the whole expression
        'kept what follows "E+" as the exponent and dropped the rest of the expression
        num(3) = N2S(RTRIM$(LTRIM$(num(3))))
        IF MID$(num(3), 1, 1) = "-" THEN MID$(num(3), 1) = "N"
        exp$ = LTRIM$(DWD(LEFT$(exp$, s) + num(3) + MID$(exp$, E + 1)))
    END IF
    op = 0
LOOP
NEXT

END SUB


SUB Set_OrderOfOperations
    'PL sets our priortity level. 1 is highest to 65535 for the lowest.
    'I used a range here so I could add in new priority levels as needed.
    'OName ended up becoming the name of our commands, as I modified things.... Go figure!  LOL!
REDIM OName(10000) AS STRING, PL(10000) AS INTEGER
    'Constants get evaluated first, with a Priority Level of 1

    i = i + 1: OName$(i) = "C_UOF": PL(i) = 5 'convert to unsigned offset
    i = i + 1: OName$(i) = "C_OF": PL(i) = 5 'convert to offset
    i = i + 1: OName$(i) = "C_UBY": PL(i) = 5 'convert to unsigned byte
    i = i + 1: OName$(i) = "C_BY": PL(i) = 5 'convert to byte
    i = i + 1: OName$(i) = "C_UIN": PL(i) = 5 'convert to unsigned integer
    i = i + 1: OName$(i) = "C_IN": PL(i) = 5 'convert to integer
    i = i + 1: OName$(i) = "C_UIF": PL(i) = 5 'convert to unsigned int64
    i = i + 1: OName$(i) = "C_IF": PL(i) = 5 'convert to int64
    i = i + 1: OName$(i) = "C_ULO": PL(i) = 5 'convert to unsigned long
    i = i + 1: OName$(i) = "C_LO": PL(i) = 5 'convert to long
    i = i + 1: OName$(i) = "C_SI": PL(i) = 5 'convert to single
    i = i + 1: OName$(i) = "C_FL": PL(i) = 5 'convert to float
    i = i + 1: OName$(i) = "C_DO": PL(i) = 5 'convert to double
    i = i + 1: OName$(i) = "C_UBI": PL(i) = 5 'convert to unsigned bit
    i = i + 1: OName$(i) = "C_BI": PL(i) = 5 'convert to bit

    'Then Functions with PL 10
    i = i + 1:: OName$(i) = "_PI": PL(i) = 10
    i = i + 1: OName$(i) = "_ACOS": PL(i) = 10
    i = i + 1: OName$(i) = "_ASIN": PL(i) = 10
    i = i + 1: OName$(i) = "_ARCSEC": PL(i) = 10
    i = i + 1: OName$(i) = "_ARCCSC": PL(i) = 10
    i = i + 1: OName$(i) = "_ARCCOT": PL(i) = 10
    i = i + 1: OName$(i) = "_SECH": PL(i) = 10
    i = i + 1: OName$(i) = "_CSCH": PL(i) = 10
    i = i + 1: OName$(i) = "_COTH": PL(i) = 10
    i = i + 1: OName$(i) = "COS": PL(i) = 10
    i = i + 1: OName$(i) = "SIN": PL(i) = 10
    i = i + 1: OName$(i) = "TAN": PL(i) = 10
    i = i + 1: OName$(i) = "LOG": PL(i) = 10
    i = i + 1: OName$(i) = "EXP": PL(i) = 10
    i = i + 1: OName$(i) = "ATN": PL(i) = 10
    i = i + 1: OName$(i) = "_D2R": PL(i) = 10
    i = i + 1: OName$(i) = "_D2G": PL(i) = 10
    i = i + 1: OName$(i) = "_R2D": PL(i) = 10
    i = i + 1: OName$(i) = "_R2G": PL(i) = 10
    i = i + 1: OName$(i) = "_G2D": PL(i) = 10
    i = i + 1: OName$(i) = "_G2R": PL(i) = 10
    i = i + 1: OName$(i) = "ABS": PL(i) = 10
    i = i + 1: OName$(i) = "SGN": PL(i) = 10
    i = i + 1: OName$(i) = "INT": PL(i) = 10
    i = i + 1: OName$(i) = "_ROUND": PL(i) = 10
    i = i + 1: OName$(i) = "_CEIL": PL(i) = 10
    i = i + 1: OName$(i) = "FIX": PL(i) = 10
    i = i + 1: OName$(i) = "_SEC": PL(i) = 10
    i = i + 1: OName$(i) = "_CSC": PL(i) = 10
    i = i + 1: OName$(i) = "_COT": PL(i) = 10
    i = i + 1: OName$(i) = "ASC": PL(i) = 10
    i = i + 1: OName$(i) = "C_RG": PL(i) = 10 '_RGB32 converted
    i = i + 1: OName$(i) = "C_RA": PL(i) = 10 '_RGBA32 converted
    i = i + 1: OName$(i) = "_RGB": PL(i) = 10
    i = i + 1: OName$(i) = "_RGBA": PL(i) = 10
    i = i + 1: OName$(i) = "C_RX": PL(i) = 10 '_RED32 converted
    i = i + 1: OName$(i) = "C_GR": PL(i) = 10 ' _GREEN32 converted
    i = i + 1: OName$(i) = "C_BL": PL(i) = 10 '_BLUE32 converted
    i = i + 1: OName$(i) = "C_AL": PL(i) = 10 '_ALPHA32 converted
    i = i + 1: OName$(i) = "_RED": PL(i) = 10
    i = i + 1: OName$(i) = "_GREEN": PL(i) = 10
    i = i + 1: OName$(i) = "_BLUE": PL(i) = 10
    i = i + 1: OName$(i) = "_ALPHA": PL(i) = 10

    'Exponents with PL 20
    i = i + 1: OName$(i) = "^": PL(i) = 20
    i = i + 1: OName$(i) = "SQR": PL(i) = 20
    i = i + 1: OName$(i) = "ROOT": PL(i) = 20
    'Multiplication and Division PL 30
    i = i + 1: OName$(i) = "*": PL(i) = 30
    i = i + 1: OName$(i) = "/": PL(i) = 30
    'Integer Division PL 40
    i = i + 1: OName$(i) = "\": PL(i) = 40
    'MOD PL 50
    i = i + 1: OName$(i) = "MOD": PL(i) = 50
    'Addition and Subtraction PL 60
    i = i + 1: OName$(i) = "+": PL(i) = 60
    i = i + 1: OName$(i) = "-": PL(i) = 60

    'Relational Operators =, >, <, <>, <=, >=   PL 70
    i = i + 1: OName$(i) = "<>": PL(i) = 70 'These next three are just reversed symbols as an attempt to help process a common typo
    i = i + 1: OName$(i) = "><": PL(i) = 70
    i = i + 1: OName$(i) = "<=": PL(i) = 70
    i = i + 1: OName$(i) = ">=": PL(i) = 70
    i = i + 1: OName$(i) = "=<": PL(i) = 70 'I personally can never keep these things straight.  Is it < = or = <...
    i = i + 1: OName$(i) = "=>": PL(i) = 70 'Who knows, check both!
    i = i + 1: OName$(i) = ">": PL(i) = 70
    i = i + 1: OName$(i) = "<": PL(i) = 70
    i = i + 1: OName$(i) = "=": PL(i) = 70
    'Logical Operations PL 80+
    i = i + 1: OName$(i) = "NOT": PL(i) = 80
    i = i + 1: OName$(i) = "AND": PL(i) = 90
    i = i + 1: OName$(i) = "OR": PL(i) = 100
    i = i + 1: OName$(i) = "XOR": PL(i) = 110
    i = i + 1: OName$(i) = "EQV": PL(i) = 120
    i = i + 1: OName$(i) = "IMP": PL(i) = 130
    i = i + 1: OName$(i) = ",": PL(i) = 1000

REDIM _PRESERVE OName(i) AS STRING, PL(i) AS INTEGER

    'the operators of each level as a chain: ParseExpression compared every operator
    'with each of its 250 levels for every CONST
    REDIM PLNext(i) AS INTEGER
    FOR i = UBOUND(PL) TO 1 STEP -1
        IF PL(i) <= UBOUND(PLFirst) THEN PLNext(i) = PLFirst(PL(i)): PLFirst(PL(i)) = i
    NEXT
END SUB

FUNCTION Eval_FindOp& (fromPos AS LONG, exprText AS STRING, opName AS STRING)
    'Position of operator opName in exprText from fromPos. The OR inside XOR is not an OR:
    'CONST c = 3 AND 1 OR 4 XOR 2 was "Invalid CONST expression".
    DIM found AS LONG
    found = INSTR(fromPos, exprText, opName)
    IF opName = "OR" THEN
        DO WHILE found > 1
            IF MID$(exprText, found - 1, 1) <> "X" THEN EXIT DO
            found = INSTR(found + 1, exprText, opName)
        LOOP
    END IF
    Eval_FindOp& = found
END FUNCTION

FUNCTION Eval_NumText$ (v AS _FLOAT)
    'The text of an intermediate CONST value. STR$ gives 16 significant digits, one too
    'few for a DOUBLE: CONST s = 1 / 7 was not the 1 / 7 of an expression. A value with
    'a fraction is written with 19 significant digits here.
    DIM a AS _FLOAT, ip AS _FLOAT, frac AS _FLOAT
    DIM t AS STRING, f AS STRING, n AS LONG, i AS LONG, d AS LONG

    a = ABS(v)
    'A whole number below 2^64 is written with all its digits (a _FLOAT holds them):
    'STR$ gives 16, and CONST c&& = 1234567890123456789 + 1 ended in ...457000.
    IF a = INT(a) AND a >= 1E+15 AND a < 18446744073709551615## THEN
        DIM whole AS _UNSIGNED _INTEGER64
        whole = a
        t = LTRIM$(STR$(whole))
        IF v < 0 THEN t = "-" + t
        Eval_NumText$ = t: EXIT FUNCTION
    END IF
    IF a >= 1E+15 OR a < .00001 OR a = INT(a) THEN Eval_NumText$ = RTRIM$(LTRIM$(STR$(v))): EXIT FUNCTION
    ip = INT(a)
    frac = a - ip
    t = LTRIM$(STR$(ip))
    IF ip = 0 THEN n = 19 ELSE n = 19 - LEN(t)
    FOR i = 1 TO n
        frac = frac * 10
        d = INT(frac)
        IF d > 9 THEN d = 9
        IF d < 0 THEN d = 0
        frac = frac - d
        f = f + CHR$(48 + d)
        'leading zeros of a value below 1 are not significant digits
        IF ip = 0 AND d = 0 AND VAL(f) = 0 AND n < 40 THEN n = n + 1
    NEXT
    DO WHILE RIGHT$(f, 1) = "0": f = LEFT$(f, LEN(f) - 1): LOOP
    IF LEN(f) THEN t = t + "." + f
    IF v < 0 THEN t = "-" + t
    Eval_NumText$ = t
END FUNCTION

FUNCTION Eval_AngleConvert# (fname$, v AS DOUBLE)
    'The angle conversions as the runtime computes them (rt/builtins.rs math_call): the
    'argument as a DOUBLE times the same DOUBLE factor, so a folded CONST _R2G(1) is the
    'value _R2G(1) gives at run time. Keep the factors identical to the runtime's.
    SELECT CASE fname$
        CASE "_D2R": Eval_AngleConvert# = v * 0.017453292519943295#
        CASE "_R2D": Eval_AngleConvert# = v * 57.29577951308232#
        CASE "_D2G": Eval_AngleConvert# = v * 1.111111111111111#
        CASE "_G2D": Eval_AngleConvert# = v * 0.9#
        CASE "_R2G": Eval_AngleConvert# = v * 63.66197723675816#
        CASE "_G2R": Eval_AngleConvert# = v * 0.01570796326794896#
    END SELECT
END FUNCTION

FUNCTION Eval_RoundsToZero% (v AS _FLOAT)
    'True when the divisor of \ or MOD is 0 once rounded to an integer the way the
    'operation rounds it (half to even, as CINT): 0.5 rounds to 0, 0.6 to 1.
    Eval_RoundsToZero% = ABS(v) <= 0.5
END FUNCTION

FUNCTION EvaluateNumbers$ (p, num() AS STRING)
    DIM n1 AS _FLOAT, n2 AS _FLOAT, n3 AS _FLOAT
    DIM convUnsignedOffset AS _UNSIGNED _OFFSET
    DIM convUnsignedLong AS _UNSIGNED LONG
    DIM convUnsignedByte AS _UNSIGNED _BYTE
    DIM convUnsignedInteger AS _UNSIGNED INTEGER
    DIM convByte AS _BYTE
    DIM convInteger AS INTEGER
    DIM convUnsignedInt64 AS _UNSIGNED _INTEGER64
    DIM convOffset AS _OFFSET
    DIM convInt64 AS _INTEGER64
    DIM convLong AS LONG
    DIM convUnsignedBit AS _UNSIGNED _BIT
    DIM convBit AS _BIT
    DIM convFloat AS _FLOAT
    DIM convDouble AS DOUBLE
    DIM convSingle AS SINGLE
    'PRINT "EVALNUM:"; OName$(p), num(1), num(2)

    IF _TRIM$(num(1)) = "" THEN num(1) = "0"

    IF PL(p) >= 20 AND (LEN(_TRIM$(num(1))) = 0 OR LEN(_TRIM$(num(2))) = 0) THEN
        EvaluateNumbers$ = "ERROR - Missing operand": EXIT FUNCTION
    END IF

    IF INSTR(num(1), ",") THEN
        EvaluateNumbers$ = "ERROR - Invalid comma (" + num(1) + ")": EXIT FUNCTION
    END IF
    l2 = INSTR(num(2), ",")
    IF l2 THEN
        SELECT CASE OName$(p) 'only certain commands should pass a comma value
        CASE "C_RG", "C_RA", "_RGB", "_RGBA", "_RED", "_GREEN", "C_BL", "_ALPHA"
        CASE ELSE
            C$ = MID$(num(2), l2)
            num(2) = LEFT$(num(2), l2 - 1)
        END SELECT
    END IF

    SELECT CASE PL(p) 'divide up the work so we want do as much case checking
    CASE 5 'Type conversions
        'Note, these are special cases and work with the number BEFORE the command and not after
        SELECT CASE OName$(p) 'Depending on our operator..
        CASE "C_UOF"
            convUnsignedOffset = VAL(num(1))
            EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(convUnsignedOffset)))
        CASE "C_ULO"
            convUnsignedLong = VAL(num(1))
            EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(convUnsignedLong)))
        CASE "C_UBY"
            convUnsignedByte = VAL(num(1))
            EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(convUnsignedByte)))
        CASE "C_UIN"
            convUnsignedInteger = VAL(num(1))
            EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(convUnsignedInteger)))
        CASE "C_BY"
            convByte = VAL(num(1))
            EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(convByte)))
        CASE "C_IN"
            convInteger = VAL(num(1))
            EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(convInteger)))
        CASE "C_UIF"
            convUnsignedInt64 = VAL(num(1))
            EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(convUnsignedInt64)))
        CASE "C_OF"
            convOffset = VAL(num(1))
            EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(convOffset)))
        CASE "C_IF"
            convInt64 = VAL(num(1))
            EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(convInt64)))
        CASE "C_LO"
            convLong = VAL(num(1))
            EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(convLong)))
        CASE "C_UBI"
            convUnsignedBit = VAL(num(1))
            EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(convUnsignedBit)))
        CASE "C_BI"
            convBit = VAL(num(1))
            EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(convBit)))
        CASE "C_FL"
            convFloat = VAL(num(1))
            EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(convFloat)))
        CASE "C_DO"
            convDouble = VAL(num(1))
            EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(convDouble)))
        CASE "C_SI"
            convSingle = VAL(num(1))
            EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(convSingle)))
        END SELECT
        EXIT FUNCTION
    CASE 10 'functions
        SELECT CASE OName$(p) 'Depending on our operator..
        CASE "_PI"
            n1 = 3.14159265358979323846264338327950288## 'Future compatable in case something ever stores extra digits for PI
            IF num(2) <> "" THEN n1 = n1 * VAL(num(2))
        CASE "_ACOS": n1 = _ACOS(VAL(num(2)))
        CASE "_ASIN": n1 = _ASIN(VAL(num(2)))
        CASE "_ARCSEC": n1 = _ARCSEC(VAL(num(2)))
        CASE "_ARCCSC": n1 = _ARCCSC(VAL(num(2)))
        CASE "_ARCCOT": n1 = _ARCCOT(VAL(num(2)))
        CASE "_SECH": n1 = _SECH(VAL(num(2)))
        CASE "_CSCH": n1 = _CSCH(VAL(num(2)))
        CASE "_COTH": n1 = _COTH(VAL(num(2)))
        CASE "C_RG"
            n$ = num(2)
            IF n$ = "" THEN EvaluateNumbers$ = "ERROR - Invalid null _RGB32": EXIT FUNCTION
            c1 = INSTR(n$, ",")
            IF c1 THEN c2 = INSTR(c1 + 1, n$, ",")
            IF c2 THEN c3 = INSTR(c2 + 1, n$, ",")
            IF c3 THEN c4 = INSTR(c3 + 1, n$, ",")
            IF c1 = 0 THEN 'there's no comma in the command to parse.  It's a grayscale value
            n = VAL(num(2))
            n1 = _RGB32(n, n, n)
        ELSEIF c2 = 0 THEN 'there's one comma and not 2.  It's grayscale with alpha.
            n = VAL(LEFT$(num(2), c1))
            n2 = VAL(MID$(num(2), c1 + 1))
            n1 = _RGBA32(n, n, n, n2)
        ELSEIF c3 = 0 THEN 'there's two commas.  It's _RGB values
            n = VAL(LEFT$(num(2), c1))
            n2 = VAL(MID$(num(2), c1 + 1))
            n3 = VAL(MID$(num(2), c2 + 1))
            n1 = _RGB32(n, n2, n3)
        ELSEIF c4 = 0 THEN 'there's three commas.  It's _RGBA values
            n = VAL(LEFT$(num(2), c1))
            n2 = VAL(MID$(num(2), c1 + 1))
            n3 = VAL(MID$(num(2), c2 + 1))
            n4 = VAL(MID$(num(2), c3 + 1))
            n1 = _RGBA32(n, n2, n3, n4)
        ELSE 'we have more than three commas.  I have no idea WTH type of values got passed here!
            EvaluateNumbers$ = "ERROR - Invalid comma count (" + num(2) + ")": EXIT FUNCTION
        END IF
    CASE "C_RA"
        n$ = num(2)
        IF n$ = "" THEN EvaluateNumbers$ = "ERROR - Invalid null _RGBA32": EXIT FUNCTION
        c1 = INSTR(n$, ",")
        IF c1 THEN c2 = INSTR(c1 + 1, n$, ",")
        IF c2 THEN c3 = INSTR(c2 + 1, n$, ",")
        IF c3 THEN c4 = INSTR(c3 + 1, n$, ",")
        IF c3 = 0 OR c4 <> 0 THEN EvaluateNumbers$ = "ERROR - Invalid comma count (" + num(2) + ")": EXIT FUNCTION
        'we have to have 3 commas; not more, not less.
        n = VAL(LEFT$(num(2), c1))
        n2 = VAL(MID$(num(2), c1 + 1))
        n3 = VAL(MID$(num(2), c2 + 1))
        n4 = VAL(MID$(num(2), c3 + 1))
        n1 = _RGBA32(n, n2, n3, n4)
    CASE "_RGB"
        n$ = num(2)
        IF n$ = "" THEN EvaluateNumbers$ = "ERROR - Invalid null _RGB": EXIT FUNCTION
        c1 = INSTR(n$, ",")
        IF c1 THEN c2 = INSTR(c1 + 1, n$, ",")
        IF c2 THEN c3 = INSTR(c2 + 1, n$, ",")
        IF c3 THEN c4 = INSTR(c3 + 1, n$, ",")
        IF c3 = 0 OR c4 <> 0 THEN EvaluateNumbers$ = "ERROR - Invalid comma count (" + num(2) + "). _RGB requires 4 parameters for Red, Green, Blue, ScreenMode.": EXIT FUNCTION
        'we have to have 3 commas; not more, not less.
        n = VAL(LEFT$(num(2), c1))
        n2 = VAL(MID$(num(2), c1 + 1))
        n3 = VAL(MID$(num(2), c2 + 1))
        n4 = VAL(MID$(num(2), c3 + 1))
        SELECT CASE n4
        CASE 0 TO 2, 7 TO 13, 256, 32 'these are the good screen values
        CASE ELSE
            EvaluateNumbers$ = "ERROR - Invalid Screen Mode (" + STR$(n4) + ")": EXIT FUNCTION
        END SELECT
        t = _NEWIMAGE(1, 1, n4)
        n1 = _RGB(n, n2, n3, t)
        _FREEIMAGE t
    CASE "_RGBA"
        n$ = num(2)
        IF n$ = "" THEN EvaluateNumbers$ = "ERROR - Invalid null _RGBA": EXIT FUNCTION
        c1 = INSTR(n$, ",")
        IF c1 THEN c2 = INSTR(c1 + 1, n$, ",")
        IF c2 THEN c3 = INSTR(c2 + 1, n$, ",")
        IF c3 THEN c4 = INSTR(c3 + 1, n$, ",")
        IF c4 THEN c5 = INSTR(c4 + 1, n$, ",")
        IF c4 = 0 OR c5 <> 0 THEN EvaluateNumbers$ = "ERROR - Invalid comma count (" + num(2) + "). _RGBA requires 5 parameters for Red, Green, Blue, Alpha, ScreenMode.": EXIT FUNCTION
        'we have to have 4 commas; not more, not less.
        n = VAL(LEFT$(num(2), c1))
        n2 = VAL(MID$(num(2), c1 + 1))
        n3 = VAL(MID$(num(2), c2 + 1))
        n4 = VAL(MID$(num(2), c3 + 1))
        n5 = VAL(MID$(num(2), c4 + 1))
        SELECT CASE n5
        CASE 0 TO 2, 7 TO 13, 256, 32 'these are the good screen values
        CASE ELSE
            EvaluateNumbers$ = "ERROR - Invalid Screen Mode (" + STR$(n5) + ")": EXIT FUNCTION
        END SELECT
        t = _NEWIMAGE(1, 1, n5)
        n1 = _RGBA(n, n2, n3, n4, t)
        _FREEIMAGE t
    CASE "_RED", "_GREEN", "_BLUE", "_ALPHA"
        n$ = num(2)
        IF n$ = "" THEN EvaluateNumbers$ = "ERROR - Invalid null " + OName$(p): EXIT FUNCTION
        c1 = INSTR(n$, ",")
        IF c1 = 0 THEN EvaluateNumbers$ = "ERROR - " + OName$(p) + " requires 2 parameters for Color, ScreenMode.": EXIT FUNCTION
        IF c1 THEN c2 = INSTR(c1 + 1, n$, ",")
        IF c2 THEN EvaluateNumbers$ = "ERROR - " + OName$(p) + " requires 2 parameters for Color, ScreenMode.": EXIT FUNCTION
        n = VAL(LEFT$(num(2), c1))
        n2 = VAL(MID$(num(2), c1 + 1))
        SELECT CASE n2
        CASE 0 TO 2, 7 TO 13, 256, 32 'these are the good screen values
        CASE ELSE
            EvaluateNumbers$ = "ERROR - Invalid Screen Mode (" + STR$(n2) + ")": EXIT FUNCTION
        END SELECT
        t = _NEWIMAGE(1, 1, n4)
        SELECT CASE OName$(p)
        CASE "_RED": n1 = _RED(n, t)
        CASE "_BLUE": n1 = _BLUE(n, t)
        CASE "_GREEN": n1 = _GREEN(n, t)
        CASE "_ALPHA": n1 = _ALPHA(n, t)
        END SELECT
        _FREEIMAGE t
    CASE "C_RX", "C_GR", "C_BL", "C_AL"
        n$ = num(2)
        IF n$ = "" THEN EvaluateNumbers$ = "ERROR - Invalid null " + OName$(p): EXIT FUNCTION
        n = VAL(num(2))
        SELECT CASE OName$(p)
        CASE "C_RX": n1 = _RED32(n)
        CASE "C_BL": n1 = _BLUE32(n)
        CASE "C_GR": n1 = _GREEN32(n)
        CASE "C_AL": n1 = _ALPHA32(n)
        END SELECT
    CASE "COS": n1 = COS(VAL(num(2)))
    CASE "SIN": n1 = SIN(VAL(num(2)))
    CASE "TAN": n1 = TAN(VAL(num(2)))
    CASE "LOG": n1 = LOG(VAL(num(2)))
    CASE "EXP": n1 = EXP(VAL(num(2)))
    CASE "ATN": n1 = ATN(VAL(num(2)))
    CASE "_D2R", "_D2G", "_R2D", "_R2G", "_G2D", "_G2R"
        n1 = Eval_AngleConvert#(OName$(p), VAL(num(2)))
    CASE "ABS": n1 = ABS(VAL(num(2)))
    CASE "SGN": n1 = SGN(VAL(num(2)))
    CASE "INT": n1 = INT(VAL(num(2)))
    CASE "_ROUND": n1 = _ROUND(VAL(num(2)))
    CASE "_CEIL": n1 = _CEIL(VAL(num(2)))
    CASE "FIX": n1 = FIX(VAL(num(2)))
    CASE "_SEC": n1 = _SEC(VAL(num(2)))
    CASE "_CSC": n1 = _CSC(VAL(num(2)))
    CASE "_COT": n1 = _COT(VAL(num(2)))
    END SELECT
CASE 20 TO 60 'Math Operators
    SELECT CASE OName$(p) 'Depending on our operator..
    CASE "^": n1 = VAL(num(1)) ^ VAL(num(2))
    CASE "SQR": n1 = SQR(VAL(num(2)))
    CASE "ROOT"
        n1 = VAL(num(1)): n2 = VAL(num(2))
        IF n2 = 1 THEN EvaluateNumbers$ = RTRIM$(LTRIM$(STR$(n1))): EXIT FUNCTION
        IF n1 < 0 AND n2 >= 1 THEN sign = -1: n1 = -n1 ELSE sign = 1
        n3 = 1## / n2
        IF n3 <> INT(n3) AND n2 < 1 THEN sign = SGN(n1): n1 = ABS(n1)
        n1 = sign * (n1 ^ n3)
    CASE "*": n1 = VAL(num(1)) * VAL(num(2))
    CASE "/"
        IF VAL(num(2)) <> 0 THEN
            n1 = VAL(num(1)) / VAL(num(2))
        ELSE
            EvaluateNumbers$ = "ERROR - Division By Zero"
            EXIT FUNCTION
        END IF
    CASE "\"
        IF Eval_RoundsToZero%(VAL(num(2))) THEN
            EvaluateNumbers$ = "ERROR - Division By Zero"
            EXIT FUNCTION
        END IF

        n1 = VAL(num(1)) \ VAL(num(2))
    CASE "MOD"
        IF Eval_RoundsToZero%(VAL(num(2))) THEN
            EvaluateNumbers$ = "ERROR - Division By Zero"
            EXIT FUNCTION
        END IF

        n1 = VAL(num(1)) MOD VAL(num(2))

    CASE "+": n1 = VAL(num(1)) + VAL(num(2))
    CASE "-":
        n1 = VAL(num(1)) - VAL(num(2))
    END SELECT
CASE 70 'Relational Operators =, >, <, <>, <=, >=
    SELECT CASE OName$(p) 'Depending on our operator..
    CASE "=": n1 = VAL(num(1)) = VAL(num(2))
    CASE ">": n1 = VAL(num(1)) > VAL(num(2))
    CASE "<": n1 = VAL(num(1)) < VAL(num(2))
    CASE "<>", "><": n1 = VAL(num(1)) <> VAL(num(2))
    CASE "<=", "=<": n1 = VAL(num(1)) <= VAL(num(2))
    CASE ">=", "=>": n1 = VAL(num(1)) >= VAL(num(2))
    END SELECT
CASE ELSE 'a value we haven't processed elsewhere
    SELECT CASE OName$(p) 'Depending on our operator..
    CASE "NOT": n1 = NOT VAL(num(2))
    CASE "AND": n1 = VAL(num(1)) AND VAL(num(2))
    CASE "OR": n1 = VAL(num(1)) OR VAL(num(2))
    CASE "XOR": n1 = VAL(num(1)) XOR VAL(num(2))
    CASE "EQV": n1 = VAL(num(1)) EQV VAL(num(2))
    CASE "IMP": n1 = VAL(num(1)) IMP VAL(num(2))
    END SELECT
END SELECT

EvaluateNumbers$ = Eval_NumText$(n1) + C$
END FUNCTION

FUNCTION DWD$ (exp$) 'Deal With Duplicates
    'To deal with duplicate operators in our code.
    'Such as --  becomes a +
    '++ becomes a +
    '+- becomes a -
    '-+ becomes a -
    t$ = exp$
    DO
        bad = 0
        DO
            l = INSTR(t$, "++")
            IF l THEN t$ = LEFT$(t$, l - 1) + "+" + MID$(t$, l + 2): bad = -1
        LOOP UNTIL l = 0
        DO
            l = INSTR(t$, "+-")
            IF l THEN t$ = LEFT$(t$, l - 1) + "-" + MID$(t$, l + 2): bad = -1
        LOOP UNTIL l = 0
        DO
            l = INSTR(t$, "-+")
            IF l THEN t$ = LEFT$(t$, l - 1) + "-" + MID$(t$, l + 2): bad = -1
        LOOP UNTIL l = 0
        DO
            l = INSTR(t$, "--")
            IF l THEN t$ = LEFT$(t$, l - 1) + "+" + MID$(t$, l + 2): bad = -1
        LOOP UNTIL l = 0
    LOOP UNTIL NOT bad
    DWD$ = t$
END FUNCTION

FUNCTION PP_OperandEnd& (t$, s AS LONG)
    'position of the last character of the operand that starts at s in a CONST expression
    'without blanks: a number, a name, a function with its arguments or a bracketed
    'expression; s - 1 when there is none
    DIM i AS LONG
    DIM d AS LONG
    DIM c AS STRING
    DIM isNumber AS INTEGER

    PP_OperandEnd& = s - 1
    i = s
    IF MID$(t$, i, 1) <> "(" THEN
        c = MID$(t$, i, 1)
        IF (c >= "0" AND c <= "9") OR c = "." THEN isNumber = -1
        DO WHILE i <= LEN(t$)
            c = MID$(t$, i, 1)
            IF (c >= "0" AND c <= "9") OR (c >= "A" AND c <= "Z") OR c = "." OR c = "_" OR c = "&" OR c = "%" OR c = "!" OR c = "#" OR c = "$" OR c = "~" OR c = "`" THEN
                i = i + 1
            ELSEIF isNumber <> 0 AND i > s AND (c = "-" OR c = "+") AND (MID$(t$, i - 1, 1) = "E" OR MID$(t$, i - 1, 1) = "D") THEN
                i = i + 1 'the sign of an exponent: 1E-5
            ELSE
                EXIT DO
            END IF
        LOOP
        IF i = s THEN EXIT FUNCTION
        IF MID$(t$, i, 1) <> "(" THEN PP_OperandEnd& = i - 1: EXIT FUNCTION
    END IF
    DO WHILE i <= LEN(t$)
        c = MID$(t$, i, 1)
        IF c = "(" THEN d = d + 1
        IF c = ")" THEN
            d = d - 1
            IF d = 0 THEN PP_OperandEnd& = i: EXIT FUNCTION
        END IF
        i = i + 1
    LOOP
END FUNCTION

'The text of numeric CONST k in an expression. A negative value is in brackets: 2 * k ^ 2
'with k = -6 is 2 * (-6) ^ 2, not 2 * -6 ^ 2
FUNCTION ConstNames_Value$ (k AS LONG)
    DIM r AS STRING
    IF consttype(k) AND ISFLOAT THEN
        r = STR$(constfloat(k))
        r = N2S(r)
    ELSE
        IF consttype(k) AND ISUNSIGNED THEN r = STR$(constuinteger(k)) ELSE r = STR$(constinteger(k))
    END IF
    r = _TRIM$(r)
    IF LEFT$(r, 1) = "-" THEN r = "(" + r + ")"
    ConstNames_Value$ = r
END FUNCTION

'Replaces the names of numeric CONSTs in the upper-case expression t$ with their values: a
'name is a run of characters between those of sep$, with or without its type symbol, and
'stands for the first CONST that has it. The names are found through a hash index, as
'comparing every CONST with every new one made many CONSTs quadratic. False (t$ is
'unchanged) when a name is a string CONST, whose text can hold names itself.
FUNCTION ConstNames_Replace% (t$, sep$)
    DIM i AS LONG, j AS LONG, k AS LONG, x AS LONG, l AS LONG
    DIM w AS STRING, b AS STRING, r AS STRING
    IF constIndexed > constlast THEN ConstNames_Reset 'a new pass
    DO WHILE constIndexed < constlast
        constIndexed = constIndexed + 1
        IF constIndexed > UBOUND(constHashNext) THEN REDIM _PRESERVE constHashNext(constIndexed * 2) AS LONG
        b = constname(constIndexed) 'HashValue takes it BYREF
        x = HashValue&(b) AND UBOUND(constHashFirst)
        'at the end of its chain: the first CONST of a name is found first
        constHashNext(constIndexed) = -1
        IF constHashFirst(x) < 0 THEN constHashFirst(x) = constIndexed ELSE constHashNext(constHashLast(x)) = constIndexed
        constHashLast(x) = constIndexed
    LOOP
    l = LEN(t$)
    i = 1
    DO WHILE i <= l
        j = i
        DO WHILE j <= l
            IF INSTR(sep$, MID$(t$, j, 1)) THEN EXIT DO
            j = j + 1
        LOOP
        IF j > i THEN
            w = MID$(t$, i, j - i)
            b = w
            DO WHILE LEN(b)
                IF INSTR("~`%&!#$", RIGHT$(b, 1)) = 0 THEN EXIT DO
                b = LEFT$(b, LEN(b) - 1)
            LOOP
            IF LEN(b) THEN
                k = constHashFirst(HashValue&(b) AND UBOUND(constHashFirst))
                DO WHILE k >= 0
                    IF constname(k) = w THEN EXIT DO
                    IF LEN(w) > LEN(b) THEN
                        IF constname(k) + constnamesymbol(k) = w THEN EXIT DO
                    END IF
                    k = constHashNext(k)
                LOOP
                IF k >= 0 THEN
                    IF consttype(k) AND ISSTRING THEN EXIT FUNCTION
                    w = ConstNames_Value$(k)
                END IF
            END IF
            r = r + w
        END IF
        IF j <= l THEN r = r + MID$(t$, j, 1)
        i = j + 1
    LOOP
    t$ = r
    ConstNames_Replace% = -1
END FUNCTION

SUB ConstNames_Reset
    DIM i AS LONG
    FOR i = 0 TO UBOUND(constHashFirst): constHashFirst(i) = -1: NEXT
    constIndexed = -1
END SUB

SUB PreParse (e$)
    DIM f AS _FLOAT
    STATIC TotalPrefixedPP_TypeMod AS LONG, TotalPP_TypeMod AS LONG

    IF PP_TypeMod$(0) = "" THEN
REDIM PP_TypeMod(100) AS STRING, PP_ConvertedMod(100) AS STRING 'Large enough to hold all values to begin with
        PP_TypeMod$(0) = "Initialized" 'Set so we don't do this section over and over, as we keep the values in shared memory.
        'and the below is a conversion list so symbols don't get cross confused.
        i = i + 1: PP_TypeMod$(i) = "~`": PP_ConvertedMod$(i) = "C_UBI" 'unsigned bit
        i = i + 1: PP_TypeMod$(i) = "~%%": PP_ConvertedMod$(i) = "C_UBY" 'unsigned byte
        i = i + 1: PP_TypeMod$(i) = "~%&": PP_ConvertedMod$(i) = "C_UOF" 'unsigned offset
        i = i + 1: PP_TypeMod$(i) = "~%": PP_ConvertedMod$(i) = "C_UIN" 'unsigned integer
        i = i + 1: PP_TypeMod$(i) = "~&&": PP_ConvertedMod$(i) = "C_UIF" 'unsigned integer64
        i = i + 1: PP_TypeMod$(i) = "~&": PP_ConvertedMod$(i) = "C_ULO" 'unsigned long
        i = i + 1: PP_TypeMod$(i) = "`": PP_ConvertedMod$(i) = "C_BI" 'bit
        i = i + 1: PP_TypeMod$(i) = "%%": PP_ConvertedMod$(i) = "C_BY" 'byte
        i = i + 1: PP_TypeMod$(i) = "%&": PP_ConvertedMod$(i) = "C_OF" 'offset
        i = i + 1: PP_TypeMod$(i) = "%": PP_ConvertedMod$(i) = "C_IN" 'integer
        i = i + 1: PP_TypeMod$(i) = "&&": PP_ConvertedMod$(i) = "C_IF" 'integer64
        i = i + 1: PP_TypeMod$(i) = "&": PP_ConvertedMod$(i) = "C_LO" 'long
        i = i + 1: PP_TypeMod$(i) = "!": PP_ConvertedMod$(i) = "C_SI" 'single
        i = i + 1: PP_TypeMod$(i) = "##": PP_ConvertedMod$(i) = "C_FL" 'float
        i = i + 1: PP_TypeMod$(i) = "#": PP_ConvertedMod$(i) = "C_DO" 'double
        i = i + 1: PP_TypeMod$(i) = "_RGB32": PP_ConvertedMod$(i) = "C_RG" 'rgb32
        i = i + 1: PP_TypeMod$(i) = "_RGBA32": PP_ConvertedMod$(i) = "C_RA" 'rgba32
        i = i + 1: PP_TypeMod$(i) = "_RED32": PP_ConvertedMod$(i) = "C_RX" 'red32
        i = i + 1: PP_TypeMod$(i) = "_GREEN32": PP_ConvertedMod$(i) = "C_GR" 'green32
        i = i + 1: PP_TypeMod$(i) = "_BLUE32": PP_ConvertedMod$(i) = "C_BL" 'blue32
        i = i + 1: PP_TypeMod$(i) = "_ALPHA32": PP_ConvertedMod$(i) = "C_AL" 'alpha32
        TotalPrefixedPP_TypeMod = i
        i = i + 1: PP_TypeMod$(i) = "RGB32": PP_ConvertedMod$(i) = "C_RG" 'rgb32
        i = i + 1: PP_TypeMod$(i) = "RGBA32": PP_ConvertedMod$(i) = "C_RA" 'rgba32
        i = i + 1: PP_TypeMod$(i) = "RED32": PP_ConvertedMod$(i) = "C_RX" 'red32
        i = i + 1: PP_TypeMod$(i) = "GREEN32": PP_ConvertedMod$(i) = "C_GR" 'green32
        i = i + 1: PP_TypeMod$(i) = "BLUE32": PP_ConvertedMod$(i) = "C_BL" 'blue32
        i = i + 1: PP_TypeMod$(i) = "ALPHA32": PP_ConvertedMod$(i) = "C_AL" 'alpha32
        TotalPP_TypeMod = i
REDIM _PRESERVE PP_TypeMod(i) AS STRING, PP_ConvertedMod(i) AS STRING 'And then resized to just contain the necessary space in memory
    END IF
    t$ = e$

    'First strip all spaces
    t$ = ""
    FOR i = 1 TO LEN(e$)
        IF MID$(e$, i, 1) <> " " THEN t$ = t$ + MID$(e$, i, 1)
    NEXT

    t$ = UCASE$(t$)
    IF t$ = "" THEN e$ = "ERROR -- NULL string; nothing to evaluate": EXIT SUB

    'ERROR CHECK by counting our brackets
    l = 0
    DO
        l = INSTR(l + 1, t$, "("): IF l THEN c = c + 1
    LOOP UNTIL l = 0
    l = 0
    DO
        l = INSTR(l + 1, t$, ")"): IF l THEN c1 = c1 + 1
    LOOP UNTIL l = 0
    IF c <> c1 THEN e$ = "ERROR -- Bad Parenthesis:" + STR$(c) + "( vs" + STR$(c1) + ")": EXIT SUB

    'replace existing CONST values
    sep$ = "()+-*/\><=^"
    IF ConstNames_Replace%(t$, sep$) THEN GOTO constNamesReplaced
    FOR i2 = 0 TO constlast
        thisConstName$ = constname(i2)
        FOR replaceConstPass = 1 TO 2
            found = 0
            DO
                found = INSTR(found + 1, UCASE$(t$), thisConstName$)
                IF found THEN
                    IF found > 1 THEN
                        IF INSTR(sep$, MID$(t$, found - 1, 1)) = 0 THEN _CONTINUE
                    END IF
                    IF found + LEN(thisConstName$) <= LEN(t$) THEN
                        IF INSTR(sep$, MID$(t$, found + LEN(thisConstName$), 1)) = 0 THEN _CONTINUE
                    END IF
                    t = consttype(i2)
                    IF t AND ISSTRING THEN
                        r$ = conststring(i2)
                        i4 = _INSTRREV(r$, ",")
                        r$ = LEFT$(r$, i4 - 1)
                    ELSE
                        r$ = ConstNames_Value$(i2)
                    END IF
                    t$ = LEFT$(t$, found - 1) + _TRIM$(r$) + MID$(t$, found + LEN(thisConstName$))
                END IF
            LOOP UNTIL found = 0
            thisConstName$ = constname(i2) + constnamesymbol(i2)
        NEXT
    NEXT
    constNamesReplaced:

    'Modify so that NOT will process properly: NOT takes everything after it up to the
    'next AND, OR, XOR, EQV or IMP of its own bracket level (1 + NOT 2 + 1 is
    '1 + (NOT 2 + 1), (1 + NOT 0) * 3 is (1 + (NOT 0)) * 3), so it is put in brackets.
    '(This looked for "NOT " after the spaces were gone, so it never ran and NOT after
    'an operator was misread: 10 / NOT 1 was a division by zero.)
    l = 0
    DO
        l = INSTR(l + 1, t$, "NOT")
        IF l = 0 THEN EXIT DO
        c = 0
        FOR l1 = l + 3 TO LEN(t$)
            m$ = MID$(t$, l1, 1)
            IF m$ = "(" THEN
                c = c + 1
            ELSEIF m$ = ")" THEN
                IF c = 0 THEN EXIT FOR
                c = c - 1
            ELSEIF c = 0 THEN
                IF m$ = "," THEN EXIT FOR
                m$ = MID$(t$, l1, 3)
                IF m$ = "AND" OR m$ = "XOR" OR m$ = "EQV" OR m$ = "IMP" OR LEFT$(m$, 2) = "OR" THEN EXIT FOR
            END IF
        NEXT
        t$ = LEFT$(t$, l - 1) + "(" + MID$(t$, l, l1 - l) + ")" + MID$(t$, l1)
        l = l + 3
    LOOP
    c = 0: l1 = 0: m$ = ""

    uboundPP_TypeMod = TotalPrefixedPP_TypeMod
    IF qbnexprefix_set = 1 THEN uboundPP_TypeMod = TotalPP_TypeMod
    FOR j = 1 TO uboundPP_TypeMod
        l = 0
        DO
            l = INSTR(l + 1, t$, PP_TypeMod$(j))
            IF l = 0 THEN EXIT DO
            i = 0: l1 = 0: l2 = 0: lo = LEN(PP_TypeMod$(j))
            DO
                IF PL(i) > 10 THEN
                    l2 = _INSTRREV(l, t$, OName$(i))
                    IF l2 > 0 AND l2 > l1 THEN l1 = l2
                END IF
                i = i + lo
            LOOP UNTIL i > UBOUND(PL)
            l$ = LEFT$(t$, l1)
            m$ = MID$(t$, l1 + 1, l - l1 - 1)
            r$ = PP_ConvertedMod$(j) + MID$(t$, l + lo)
            IF j > 15 THEN
                t$ = l$ + m$ + r$ 'replacement routine for commands which might get confused with others, like _RGB and _RGB32
            ELSE
                'the first 15 commands need to properly place the parenthesis around the value we want to convert.
                t$ = l$ + "(" + m$ + ")" + r$
            END IF
            l = l + 2 + LEN(PP_TypeMod$(j)) 'move forward from the length of the symbol we checked + the new "(" and  ")"
        LOOP
    NEXT

    'A minus sign in front of a power negates the power: -2 ^ 2 is -(2 ^ 2) = -4. The
    'evaluator below takes the sign into the number first, so the power is put in brackets
    'here: (0-2^2). Not after ^ itself: in 2 ^ -3 the sign belongs to the exponent.
    l = 0
    DO
        l = INSTR(l + 1, t$, "-")
        IF l = 0 THEN EXIT DO
        good = 0
        IF l = 1 THEN
            good = -1
        ELSEIF INSTR("(*/\+-<>=,", MID$(t$, l - 1, 1)) THEN
            good = -1
        END IF
        IF good THEN
            E = PP_OperandEnd&(t$, l + 1)
            IF E > l AND MID$(t$, E + 1, 1) = "^" THEN
                DO WHILE MID$(t$, E + 1, 1) = "^"
                    c1 = E + 2
                    IF MID$(t$, c1, 1) = "-" OR MID$(t$, c1, 1) = "+" THEN c1 = c1 + 1
                    c = PP_OperandEnd&(t$, c1)
                    IF c < c1 THEN EXIT DO
                    E = c
                LOOP
                t$ = LEFT$(t$, l - 1) + "(0" + MID$(t$, l, E - l + 1) + ")" + MID$(t$, E + 1)
                l = l + 2
            END IF
        END IF
    LOOP
    c = 0: c1 = 0

    'Check for bad operators before a ( bracket
    l = 0
    DO
        l = INSTR(l + 1, t$, "(")
        IF l > 0 AND l > 2 THEN 'Don't check the starting bracket; there's nothing before it.
        good = 0
        FOR i = 1 TO UBOUND(OName)
            m$ = MID$(t$, l - LEN(OName$(i)), LEN(OName$(i)))
            IF m$ = OName$(i) THEN
                good = -1: EXIT FOR 'We found an operator after our ), and it's not a CONST (like PI)
            ELSE
                IF LEFT$(OName$(i), 1) = "_" AND qbnexprefix_set = 1 THEN
                    'try without prefix
                    m$ = MID$(t$, l - (LEN(OName$(i)) - 1), LEN(OName$(i)) - 1)
                    IF m$ = MID$(OName$(i), 2) THEN good = -1: EXIT FOR
                END IF
            END IF
        NEXT
        IF MID$(t$, l - 1, 1) = "(" THEN good = -1 'a bracket inside a bracket: (((1 + 2) * 3) + 1)
        IF NOT good THEN e$ = "ERROR - Improper operations before (.": EXIT SUB
        l = l + 1
    END IF
LOOP UNTIL l = 0

'Check for bad operators after a ) bracket
l = 0
DO
    l = INSTR(l + 1, t$, ")")
    IF l > 0 AND l < LEN(t$) THEN
        good = 0
        FOR i = 1 TO UBOUND(OName)
            m$ = MID$(t$, l + 1, LEN(OName$(i)))
            IF m$ = OName$(i) THEN
                good = -1: EXIT FOR 'We found an operator after our ), and it's not a CONST (like PI
            ELSE
                IF LEFT$(OName$(i), 1) = "_" AND qbnexprefix_set = 1 THEN
                    'try without prefix
                    m$ = MID$(t$, l + 1, LEN(OName$(i)) - 1)
                    IF m$ = MID$(OName$(i), 2) THEN good = -1: EXIT FOR
                END IF
            END IF
        NEXT
        IF MID$(t$, l + 1, 1) = ")" THEN good = -1
        IF NOT good THEN e$ = "ERROR - Improper operations after ).": EXIT SUB
        l = l + 1
    END IF
LOOP UNTIL l = 0 OR l = LEN(t$) 'last symbol is a bracket

'Turn all &H (hex) numbers into decimal values for the program to process properly
l = 0
DO
    l = INSTR(t$, "&H")
    IF l THEN
        E = l + 1: finished = 0
        DO
            E = E + 1
            comp$ = MID$(t$, E, 1)
            SELECT CASE comp$
            CASE "0" TO "9", "A" TO "F" 'All is good, our next digit is a number, continue to add to the hex$
            CASE ELSE
                good = 0
                FOR i = 1 TO UBOUND(OName)
                    IF MID$(t$, E, LEN(OName$(i))) = OName$(i) AND PL(i) > 1 AND PL(i) <= 250 THEN good = -1: EXIT FOR 'We found an operator after our ), and it's not a CONST (like PI)
                NEXT
                IF NOT good THEN e$ = "ERROR - Improper &H value. (" + comp$ + ")": EXIT SUB
                E = E - 1
                finished = -1
            END SELECT
        LOOP UNTIL finished OR E = LEN(t$)
        t$ = LEFT$(t$, l - 1) + LTRIM$(RTRIM$(STR$(VAL(MID$(t$, l, E - l + 1))))) + MID$(t$, E + 1)
    END IF
LOOP UNTIL l = 0

'Turn all &B (binary) numbers into decimal values for the program to process properly
l = 0
DO
    l = INSTR(t$, "&B")
    IF l THEN
        E = l + 1: finished = 0
        DO
            E = E + 1
            comp$ = MID$(t$, E, 1)
            SELECT CASE comp$
            CASE "0", "1" 'All is good, our next digit is a number, continue to add to the hex$
            CASE ELSE
                good = 0
                FOR i = 1 TO UBOUND(OName)
                    IF MID$(t$, E, LEN(OName$(i))) = OName$(i) AND PL(i) > 1 AND PL(i) <= 250 THEN good = -1: EXIT FOR 'We found an operator after our ), and it's not a CONST (like PI)
                NEXT
                IF NOT good THEN e$ = "ERROR - Improper &B value. (" + comp$ + ")": EXIT SUB
                E = E - 1
                finished = -1
            END SELECT
        LOOP UNTIL finished OR E = LEN(t$)
        BIN$ = MID$(t$, l + 2, E - l - 1)
        FOR i = 1 TO LEN(BIN$)
            IF MID$(BIN$, i, 1) = "1" THEN f = f + 2 ^ (LEN(BIN$) - i)
        NEXT
        t$ = LEFT$(t$, l - 1) + LTRIM$(RTRIM$(STR$(f))) + MID$(t$, E + 1)
    END IF
LOOP UNTIL l = 0


't$ = N2S(t$)
VerifyString t$
e$ = t$
END SUB


SUB VerifyString (t$)
    'ERROR CHECK for unrecognized operations
    j = 1
    DO
        comp$ = MID$(t$, j, 1)
        SELECT CASE comp$
        CASE "0" TO "9", ".", "(", ")", ",": j = j + 1
        CASE ELSE
            good = 0
            extrachar = 0
            FOR i = 1 TO UBOUND(OName)
                IF MID$(t$, j, LEN(OName$(i))) = OName$(i) THEN
                    good = -1: EXIT FOR 'We found an operator after our ), and it's not a CONST (like PI)
                ELSE
                    IF LEFT$(OName$(i), 1) = "_" AND qbnexprefix_set = 1 THEN
                        'try without prefix
                        IF MID$(t$, j, LEN(OName$(i)) - 1) = MID$(OName$(i), 2) THEN
                            good = -1: extrachar = 1: EXIT FOR
                        END IF
                    END IF
                END IF
            NEXT
            IF NOT good THEN t$ = "ERROR - Bad Operational value. (" + comp$ + ")": EXIT SUB
            j = j + (LEN(OName$(i)) - extrachar)
        END SELECT
    LOOP UNTIL j > LEN(t$)
END SUB

FUNCTION N2S$ (exp$) 'scientific Notation to String

    t$ = LTRIM$(RTRIM$(exp$))
    IF LEFT$(t$, 1) = "-" OR LEFT$(t$, 1) = "N" THEN sign$ = "-": t$ = MID$(t$, 2)

    dp = INSTR(t$, "D+"): dm = INSTR(t$, "D-")
    ep = INSTR(t$, "E+"): em = INSTR(t$, "E-")
    check1 = SGN(dp) + SGN(dm) + SGN(ep) + SGN(em)
    IF check1 < 1 OR check1 > 1 THEN N2S = exp$: EXIT FUNCTION 'If no scientic notation is found, or if we find more than 1 type, it's not SN!

    SELECT CASE l 'l now tells us where the SN starts at.
    CASE IS < dp: l = dp
    CASE IS < dm: l = dm
    CASE IS < ep: l = ep
    CASE IS < em: l = em
    END SELECT

    l$ = LEFT$(t$, l - 1) 'The left of the SN
    r$ = MID$(t$, l + 1): r&& = VAL(r$) 'The right of the SN, turned into a workable long


    IF INSTR(l$, ".") THEN 'Location of the decimal, if any
    IF r&& > 0 THEN
        r&& = r&& - LEN(l$) + 2
    ELSE
        r&& = r&& + 1
    END IF
    l$ = LEFT$(l$, 1) + MID$(l$, 3)
END IF

SELECT CASE r&&
CASE 0 'what the heck? We solved it already?
    'l$ = l$
CASE IS < 0
    FOR i = 1 TO -r&&
        l$ = "0" + l$
    NEXT
    l$ = "0." + l$
CASE ELSE
    FOR i = 1 TO r&&
        l$ = l$ + "0"
    NEXT
END SELECT

N2S$ = sign$ + l$
END FUNCTION

FUNCTION ConstOverflow% (srct AS LONG, dstt AS LONG, fv AS _FLOAT, iv AS _INTEGER64, uv AS _UNSIGNED _INTEGER64)
    'True when the value of a CONST does not fit the type its name's suffix gives (dstt):
    'CONST c% = 40000 is "Overflow" in QBasic. srct is the type of the value and fv, iv, uv
    'hold it as the CONST code does (iv is fv rounded when the value is a float). A negative
    'value for an unsigned type stands for its two's complement bits, as in QB64: CONST
    'white~& = &HFFFFFFFF, where &HFFFFFFFF is the LONG -1.
    DIM bits AS LONG, k AS LONG, neg AS LONG
    DIM mag AS _UNSIGNED _INTEGER64, lim AS _UNSIGNED _INTEGER64

    IF dstt AND ISSTRING THEN EXIT FUNCTION
    bits = dstt AND 511
    IF dstt AND ISFLOAT THEN
        IF (srct AND ISFLOAT) = 0 THEN EXIT FUNCTION 'every integer is in the range of a SINGLE
        IF bits = 32 AND ABS(fv) > 3.402823466E+38 THEN ConstOverflow% = -1
        IF bits = 64 AND ABS(fv) > 1.797693134862315D+308 THEN ConstOverflow% = -1
        EXIT FUNCTION
    END IF
    IF bits < 1 OR bits > 64 THEN EXIT FUNCTION

    'the value as sign and magnitude
    IF srct AND ISFLOAT THEN
        IF fv >= 18446744073709551616## OR fv < -9223372036854775808## THEN ConstOverflow% = -1: EXIT FUNCTION
        IF fv >= 9223372036854775808## THEN
            mag = fv
        ELSEIF iv < 0 THEN
            neg = -1: mag = -(iv + 1): mag = mag + 1
        ELSE
            mag = iv
        END IF
    ELSEIF (srct AND ISUNSIGNED) <> 0 AND (srct AND 511) = 64 THEN
        mag = uv
    ELSEIF iv < 0 THEN
        neg = -1: mag = -(iv + 1): mag = mag + 1
    ELSE
        mag = iv
    END IF

    lim = 1 '2 ^ (bits - 1)
    FOR k = 2 TO bits: lim = lim * 2: NEXT
    IF neg THEN
        IF mag > lim THEN ConstOverflow% = -1
    ELSEIF dstt AND ISUNSIGNED THEN
        IF bits < 64 THEN
            IF mag > lim * 2 - 1 THEN ConstOverflow% = -1
        END IF
    ELSE
        IF mag > lim - 1 THEN ConstOverflow% = -1
    END IF
END FUNCTION

SUB ConstToUnsigned (srct AS LONG, dstt AS LONG, fv AS _FLOAT, iv AS _INTEGER64, uv AS _UNSIGNED _INTEGER64)
    'The value of a CONST with an unsigned integer suffix, as that type holds it: a negative
    'value (ConstOverflow% let it through) is its two's complement bits (CONST c~& = -1 is
    '4294967295), and a float in the top half of an _UNSIGNED _INTEGER64 is not an _INTEGER64.
    DIM bits AS LONG, k AS LONG, w AS _INTEGER64
    IF (dstt AND ISUNSIGNED) = 0 OR (dstt AND (ISFLOAT + ISSTRING)) <> 0 THEN EXIT SUB
    bits = dstt AND 511
    IF srct AND ISFLOAT THEN
        IF fv >= 9223372036854775808## THEN uv = fv: EXIT SUB
    ELSEIF (srct AND ISUNSIGNED) <> 0 AND (srct AND 511) = 64 THEN
        EXIT SUB
    END IF
    IF iv >= 0 OR bits < 1 OR bits >= 64 THEN EXIT SUB
    w = 1
    FOR k = 1 TO bits: w = w * 2: NEXT
    iv = iv + w
    uv = iv
END SUB
