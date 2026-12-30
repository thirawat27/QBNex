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
            before$ = LEFT$(exp$, s - 2)
            IF INSTR(eval$, ",") THEN
                'a function with several arguments is evaluated while its list is known:
                'without the brackets those of _RED(_RGB32(1, 2, 3), 32) were one list
                FOR i = 1 TO UBOUND(OName)
                    IF PL(i) = 10 THEN
                        name$ = OName$(i)
                        IF RIGHT$(before$, LEN(name$)) <> name$ AND qbnexprefix_set = 1 AND LEFT$(name$, 1) = "_" THEN name$ = MID$(name$, 2)
                        IF RIGHT$(before$, LEN(name$)) = name$ THEN
                            before$ = LEFT$(before$, LEN(before$) - LEN(name$))
                            eval$ = name$ + eval$
                            ParseExpression eval$
                            EXIT FOR
                        END IF
                    END IF
                NEXT
            END IF
            IF LEFT$(eval$, 5) = "ERROR" THEN Evaluate_Expression$ = eval$: EXIT FUNCTION
            exp$ = DWD(before$ + eval$ + MID$(exp$, Eval_E + 1))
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
        IF PLFirst(J) = 0 THEN _CONTINUE 'no operator has this priority level
        DO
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

            IF op THEN
                c = LEN(OName$(OpOn)) - 1
                'a type conversion (level 5) works on the number in front of it only
                IF PL(OpOn) > 5 THEN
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
                END IF
                E = op + c

                c = 0
                DO
                    c = c + 1
                    SELECT CASE MID$(exp$, op - c, 1)
                        CASE "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", ".", "N" 'Valid digit
                        CASE "-" 'a minus after a number, else the sign of ours
                            IF op - c > 1 THEN
                                IF INSTR("0123456789.", MID$(exp$, op - c - 1, 1)) THEN EXIT DO 'We found our seperator
                            END IF
                        CASE ELSE 'Not a valid digit, we found our separator
                            EXIT DO
                    END SELECT
                LOOP UNTIL op - c <= 0
                s = op - c
                num(1) = MID$(exp$, s + 1, op - s - 1) 'Get our first number
                num(2) = MID$(exp$, op + LEN(OName$(OpOn)), E - op - LEN(OName$(OpOn)) + 1) 'Get our second number
                IF MID$(num(1), 1, 1) = "N" THEN MID$(num(1), 1) = "-"
                IF MID$(num(2), 1, 1) = "N" THEN MID$(num(2), 1) = "-"
                IF LEFT$(num(1), 2) = "-N" THEN num(1) = MID$(num(1), 3) 'minus a negative number
                IF LEFT$(num(2), 2) = "-N" THEN num(2) = MID$(num(2), 3)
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
    i = i + 1: OName$(i) = "SQR": PL(i) = 10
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
    'the minus in 1 AND -2 is a sign
    IF opName = "-" THEN
        DO WHILE found > 1
            IF MID$(exprText, found - 1, 1) < "A" THEN EXIT DO
            found = INSTR(found + 1, exprText, opName)
        LOOP
    END IF
    Eval_FindOp& = found
END FUNCTION

FUNCTION Eval_NumText$ (v AS _FLOAT)
    'The text of an intermediate CONST value. STR$ gives 16 significant digits, one too
    'few for a DOUBLE: CONST s = 1 / 7 was not the 1 / 7 of an expression. 19 digits are
    'written here, or all digits of a whole number below 2^64 (a _FLOAT holds them).
    DIM a AS _FLOAT, p AS _FLOAT, digits AS _UNSIGNED _INTEGER64
    DIM t AS STRING, x AS LONG

    a = ABS(v)
    IF a = 0 OR a - a <> 0 THEN Eval_NumText$ = LTRIM$(STR$(v)): EXIT FUNCTION 'zero, infinity, NaN
    IF a = INT(a) AND a < 18446744073709551616## THEN
        digits = a
        t = LTRIM$(STR$(digits))
    ELSE
        'a as a whole number of 19 digits times 10 ^ x; 10 ^ 27 is the last power of ten a
        '_FLOAT holds exactly
        DO WHILE a >= 1F+46: a = a / 1F+27: x = x + 27: LOOP
        DO WHILE a < 1F-9: a = a * 1F+27: x = x - 27: LOOP
        p = 1
        IF a >= 1F+18 THEN
            DO WHILE a / p >= 1F+19: p = p * 10: x = x + 1: LOOP
            digits = a / p
        ELSE
            DO WHILE a * p < 1F+18: p = p * 10: x = x - 1: LOOP
            digits = a * p
        END IF
        t = LTRIM$(STR$(digits))
        DO WHILE RIGHT$(t, 1) = "0": t = LEFT$(t, LEN(t) - 1): x = x + 1: LOOP
        IF x > 1 OR x < -25 THEN
            x = x + LEN(t) - 1
            IF LEN(t) > 1 THEN t = LEFT$(t, 1) + "." + MID$(t, 2)
            IF x > 0 THEN t = t + "E+" + LTRIM$(STR$(x)) ELSE t = t + "E-" + LTRIM$(STR$(-x))
        ELSEIF x > 0 THEN
            t = t + "0"
        ELSEIF x < 0 THEN
            IF LEN(t) < -x THEN t = STRING$(-x - LEN(t), "0") + t
            t = LEFT$(t, LEN(t) + x) + "." + RIGHT$(t, -x)
        END IF
    END IF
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

FUNCTION Eval_IntDivide## (op$, a AS _FLOAT, b AS _FLOAT)
    'a \ b or a MOD b, whose b does not round to 0. The magnitudes are divided as
    '_UNSIGNED _INTEGER64: values from 2^63 up are negative as an _INTEGER64.
    DIM x AS _UNSIGNED _INTEGER64, y AS _UNSIGNED _INTEGER64, r AS _FLOAT
    x = ABS(a): y = ABS(b)
    IF op$ = "\" THEN r = x \ y ELSE r = x MOD y
    IF op$ = "\" AND b < 0 THEN r = -r
    IF a < 0 THEN r = -r
    Eval_IntDivide## = r
END FUNCTION

FUNCTION Eval_Convert$ (op$, v AS _FLOAT)
    'The text of v after the type conversion op$
    DIM ub AS _UNSIGNED _BYTE, b AS _BYTE, ui AS _UNSIGNED INTEGER, i AS INTEGER
    DIM ul AS _UNSIGNED LONG, l AS LONG, uq AS _UNSIGNED _INTEGER64, q AS _INTEGER64
    DIM uo AS _UNSIGNED _OFFSET, o AS _OFFSET, ubit AS _UNSIGNED _BIT, sbit AS _BIT
    DIM d AS DOUBLE, s AS SINGLE, t AS STRING
    SELECT CASE op$
        CASE "C_UBY": ub = v: t = STR$(ub)
        CASE "C_BY": b = v: t = STR$(b)
        CASE "C_UIN": ui = v: t = STR$(ui)
        CASE "C_IN": i = v: t = STR$(i)
        CASE "C_ULO": ul = v: t = STR$(ul)
        CASE "C_LO": l = v: t = STR$(l)
        CASE "C_UIF": uq = v: t = STR$(uq)
        CASE "C_IF": q = v: t = STR$(q)
        CASE "C_UOF": uo = v: t = STR$(uo)
        CASE "C_OF": o = v: t = STR$(o)
        CASE "C_UBI": ubit = v: t = STR$(ubit)
        CASE "C_BI": sbit = v: t = STR$(sbit)
        CASE "C_FL": t = Eval_NumText$(v)
        CASE "C_DO"
            d = v: t = STR$(d)
            IF VAL(t) <> d THEN t = Eval_NumText$(d)
        CASE "C_SI": s = v: t = STR$(s)
    END SELECT
    Eval_Convert$ = LTRIM$(t)
END FUNCTION

FUNCTION Eval_Colour$ (op$, text$, v AS _FLOAT)
    'The colour function op$ of the values in text$, apart by commas: its result in v, or the
    'text of an error
    DIM c(1 TO 5) AS LONG, n AS LONG, needed AS LONG, start AS LONG, comma AS LONG, image AS LONG

    IF text$ = "" THEN
        SELECT CASE op$
            CASE "C_RG": Eval_Colour$ = "Invalid null _RGB32"
            CASE "C_RA": Eval_Colour$ = "Invalid null _RGBA32"
            CASE ELSE: Eval_Colour$ = "Invalid null " + op$
        END SELECT
        EXIT FUNCTION
    END IF
    start = 1
    DO
        n = n + 1
        IF n <= UBOUND(c) THEN c(n) = VAL(MID$(text$, start))
        comma = INSTR(start, text$, ",")
        start = comma + 1
    LOOP WHILE comma

    'the functions of 32-bit colours
    SELECT CASE op$
        CASE "C_RX": v = _RED32(c(1))
        CASE "C_GR": v = _GREEN32(c(1))
        CASE "C_BL": v = _BLUE32(c(1))
        CASE "C_AL": v = _ALPHA32(c(1))
        CASE "C_RG", "C_RA"
            IF n > 4 OR (op$ = "C_RA" AND n < 4) THEN Eval_Colour$ = "Invalid comma count (" + text$ + ")": EXIT FUNCTION
            SELECT CASE n
                CASE 1: v = _RGB32(c(1), c(1), c(1)) 'grayscale
                CASE 2: v = _RGBA32(c(1), c(1), c(1), c(2)) 'grayscale with alpha
                CASE 3: v = _RGB32(c(1), c(2), c(3))
                CASE 4: v = _RGBA32(c(1), c(2), c(3), c(4))
            END SELECT
        CASE "_RGB": needed = 4
        CASE "_RGBA": needed = 5
        CASE ELSE: needed = 2
    END SELECT
    IF needed = 0 THEN EXIT FUNCTION

    'the functions whose last value is a screen mode: the colours of an image of that mode
    IF n <> needed THEN
        SELECT CASE op$
            CASE "_RGB": Eval_Colour$ = "Invalid comma count (" + text$ + "). _RGB requires 4 parameters for Red, Green, Blue, ScreenMode."
            CASE "_RGBA": Eval_Colour$ = "Invalid comma count (" + text$ + "). _RGBA requires 5 parameters for Red, Green, Blue, Alpha, ScreenMode."
            CASE ELSE: Eval_Colour$ = op$ + " requires 2 parameters for Color, ScreenMode."
        END SELECT
        EXIT FUNCTION
    END IF
    SELECT CASE c(n)
        CASE 0 TO 2, 7 TO 13, 256, 32
        CASE ELSE: Eval_Colour$ = "Invalid Screen Mode (" + STR$(c(n)) + ")": EXIT FUNCTION
    END SELECT
    image = _NEWIMAGE(1, 1, c(n))
    SELECT CASE op$
        CASE "_RGB": v = _RGB(c(1), c(2), c(3), image)
        CASE "_RGBA": v = _RGBA(c(1), c(2), c(3), c(4), image)
        CASE "_RED": v = _RED(c(1), image)
        CASE "_GREEN": v = _GREEN(c(1), image)
        CASE "_BLUE": v = _BLUE(c(1), image)
        CASE "_ALPHA": v = _ALPHA(c(1), image)
    END SELECT
    _FREEIMAGE image
END FUNCTION

FUNCTION Eval_Function$ (op$, text$, v AS _FLOAT)
    'The function op$ of the value(s) in text$: its result in v, or the text of an error
    DIM x AS _FLOAT
    CONST EXP_MAX = 11356 'the largest whole x whose EXP(x) a _FLOAT holds
    x = VAL(text$)
    SELECT CASE op$
        CASE "_PI"
            v = 3.14159265358979323846264338327950288## 'more digits than any type has now
            IF text$ <> "" THEN v = v * x
        CASE "C_RG", "C_RA", "C_RX", "C_GR", "C_BL", "C_AL", "_RGB", "_RGBA", "_RED", "_GREEN", "_BLUE", "_ALPHA"
            Eval_Function$ = Eval_Colour$(op$, text$, v)
        CASE "LOG"
            IF x <= 0 THEN Eval_Function$ = "LOG of a number that is not above 0" ELSE v = LOG(x)
        CASE "SQR"
            IF x < 0 THEN Eval_Function$ = "SQR of a negative number" ELSE v = SQR(x)
        CASE "EXP"
            IF x > EXP_MAX THEN Eval_Function$ = "EXP overflow" ELSE v = EXP(x)
        CASE "_D2R", "_D2G", "_R2D", "_R2G", "_G2D", "_G2R": v = Eval_AngleConvert#(op$, x)
        CASE "COS": v = COS(x)
        CASE "SIN": v = SIN(x)
        CASE "TAN": v = TAN(x)
        CASE "ATN": v = ATN(x)
        CASE "_SEC": v = _SEC(x)
        CASE "_CSC": v = _CSC(x)
        CASE "_COT": v = _COT(x)
        CASE "_ACOS": v = _ACOS(x)
        CASE "_ASIN": v = _ASIN(x)
        CASE "_ARCSEC": v = _ARCSEC(x)
        CASE "_ARCCSC": v = _ARCCSC(x)
        CASE "_ARCCOT": v = _ARCCOT(x)
        CASE "_SECH": v = _SECH(x)
        CASE "_CSCH": v = _CSCH(x)
        CASE "_COTH": v = _COTH(x)
        CASE "ABS": v = ABS(x)
        CASE "SGN": v = SGN(x)
        CASE "INT": v = INT(x)
        CASE "FIX": v = FIX(x)
        CASE "_ROUND": v = _ROUND(x)
        CASE "_CEIL": v = _CEIL(x)
    END SELECT
END FUNCTION

FUNCTION Eval_Operator$ (a AS _FLOAT, op$, b AS _FLOAT, v AS _FLOAT)
    'a op$ b: its result in v, or the text of an error
    DIM power AS _FLOAT, sign AS LONG
    SELECT CASE op$
        CASE "^"
            IF a < 0 AND b <> INT(b) THEN Eval_Operator$ = "Fractional power of a negative number" ELSE v = a ^ b
        CASE "ROOT"
            power = 1## / b
            sign = 1
            IF (a < 0 AND b >= 1) OR (power <> INT(power) AND b < 1) THEN sign = SGN(a)
            IF sign = 1 THEN v = a ^ power ELSE v = sign * ABS(a) ^ power
        CASE "*": v = a * b
        CASE "/"
            IF b = 0 THEN Eval_Operator$ = "Division By Zero" ELSE v = a / b
        CASE "\", "MOD"
            IF Eval_RoundsToZero%(b) THEN Eval_Operator$ = "Division By Zero" ELSE v = Eval_IntDivide##(op$, a, b)
        CASE "+": v = a + b
        CASE "-": v = a - b
        CASE "=": v = a = b
        CASE ">": v = a > b
        CASE "<": v = a < b
        CASE "<>", "><": v = a <> b
        CASE "<=", "=<": v = a <= b
        CASE ">=", "=>": v = a >= b
        CASE "NOT": v = NOT b
        CASE "AND": v = a AND b
        CASE "OR": v = a OR b
        CASE "XOR": v = a XOR b
        CASE "EQV": v = a EQV b
        CASE "IMP": v = a IMP b
    END SELECT
END FUNCTION

FUNCTION EvaluateNumbers$ (p, num() AS STRING)
    'The text of num(1) OName$(p) num(2), or "ERROR - ..."
    CONST LEVEL_CONVERT = 5, LEVEL_FUNCTION = 10, LEVEL_OPERATOR = 20 'PL(): the order of the operations
    DIM v AS _FLOAT, comma AS LONG, others AS STRING, failure AS STRING

    IF _TRIM$(num(1)) = "" THEN num(1) = "0"
    IF PL(p) >= LEVEL_OPERATOR AND LEN(_TRIM$(num(2))) = 0 THEN
        EvaluateNumbers$ = "ERROR - Missing operand": EXIT FUNCTION
    END IF
    IF INSTR(num(1), ",") THEN
        EvaluateNumbers$ = "ERROR - Invalid comma (" + num(1) + ")": EXIT FUNCTION
    END IF
    comma = INSTR(num(2), ",")
    IF comma THEN
        SELECT CASE OName$(p)
            CASE "C_RG", "C_RA", "_RGB", "_RGBA", "_RED", "_GREEN", "_BLUE", "_ALPHA" 'these take several values
            CASE ELSE
                others = MID$(num(2), comma)
                num(2) = LEFT$(num(2), comma - 1)
        END SELECT
    END IF

    SELECT CASE PL(p)
        CASE LEVEL_CONVERT 'works with the number BEFORE the command and not after
            EvaluateNumbers$ = N2S(Eval_Convert$(OName$(p), VAL(num(1)))): EXIT FUNCTION
        CASE LEVEL_FUNCTION: failure = Eval_Function$(OName$(p), num(2), v)
        CASE ELSE: failure = Eval_Operator$(VAL(num(1)), OName$(p), VAL(num(2)), v)
    END SELECT
    IF LEN(failure) THEN EvaluateNumbers$ = "ERROR - " + failure ELSE EvaluateNumbers$ = N2S(Eval_NumText$(v)) + others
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
        r = N2S(Eval_NumText$(constfloat(k)))
    ELSE
        IF consttype(k) AND ISUNSIGNED THEN r = STR$(constuinteger(k)) ELSE r = STR$(constinteger(k))
    END IF
    r = _TRIM$(r)
    IF LEFT$(r, 1) = "-" THEN r = "(" + r + ")"
    ConstNames_Value$ = r
END FUNCTION

'Replaces the names of numeric CONSTs in the upper-case expression t$ with their values: a
'name is a run of characters between those of sep$, with or without its type symbol, and
'stands for the CONST of this procedure that has it, else for that of the main module. The
'names are found through a hash index, as comparing every CONST with every new one made many
'CONSTs quadratic. False (t$ is unchanged) when a name is a string CONST, whose text can
'hold names itself.
FUNCTION ConstNames_Replace% (t$, sep$)
    DIM i AS LONG, j AS LONG, k AS LONG, x AS LONG, l AS LONG, found AS LONG, hit AS LONG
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
                found = -1
                k = constHashFirst(HashValue&(b) AND UBOUND(constHashFirst))
                DO WHILE k >= 0
                    IF constsubfunc(k) = subfuncn OR (constsubfunc(k) = 0 AND found < 0) THEN
                        hit = (constname(k) = w)
                        IF hit = 0 AND LEN(w) > LEN(b) THEN hit = (constname(k) + constnamesymbol(k) = w)
                        IF hit THEN
                            found = k
                            IF constsubfunc(k) = subfuncn THEN EXIT DO
                        END IF
                    END IF
                    k = constHashNext(k)
                LOOP
                IF found >= 0 THEN
                    IF consttype(found) AND ISSTRING THEN EXIT FUNCTION
                    w = ConstNames_Value$(found)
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

FUNCTION ConstDefinition% (ca$, n, i, constantName$, typeoverride, e$)
    'name = expression from element i on: the name without its type symbol, the type that gives
    '(0 for none) and the expression. Returns 1, with i after the comma, when another follows.
    DIM symbol$, x$, depth AS LONG, k AS LONG
    constantName$ = getelement$(ca$, i): i = i + 1
    typeoverride = 0
    symbol$ = removesymbol$(constantName$)
    IF Error_Happened THEN EXIT FUNCTION
    IF symbol$ <> "" THEN
        typeoverride = typname2typ(symbol$)
        IF Error_Happened THEN EXIT FUNCTION
        IF typeoverride = 0 OR (typeoverride AND ISFIXEDLENGTH) <> 0 THEN Give_Error "Invalid constant type": EXIT FUNCTION
    END IF

    IF getelement$(ca$, i) <> "=" THEN Give_Error "Expected =": EXIT FUNCTION
    i = i + 1

    e$ = ""
    FOR k = i TO n
        x$ = getelement$(ca$, k)
        IF x$ = "(" THEN depth = depth + 1
        IF x$ = ")" THEN depth = depth - 1
        IF x$ = "," AND depth = 0 THEN
            i = k + 1
            IF i > n - 2 THEN Give_Error "Expected CONST ... , name = value/expression": EXIT FUNCTION
            ConstDefinition% = 1
            EXIT FUNCTION
        END IF
        IF LEN(e$) = 0 THEN e$ = x$ ELSE e$ = e$ + sp + x$
    NEXT
END FUNCTION

FUNCTION ConstReadable$ (e$)
    'e$ as it is written, for Evaluate_Expression$: the length after a string literal
    '("abc",3) and the value before a number (1000,1E3) are left out
    DIM x$, r$, k AS LONG
    FOR k = 1 TO numelements(e$)
        x$ = getelement$(e$, k)
        IF LEN(x$) > 1 THEN
            IF ASC(x$, 1) = 34 THEN x$ = LEFT$(x$, _INSTRREV(x$, ",") - 1) ELSE x$ = MID$(x$, INSTR(x$, ",") + 1)
        END IF
        IF LEN(r$) = 0 THEN r$ = x$ ELSE r$ = r$ + " " + x$
    NEXT
    ConstReadable$ = r$
END FUNCTION

SUB JoinPeriods (a$, ca$)
    'a . b as one name in both forms of the line
    DIM i AS LONG
    i = INSTR(a$, sp + "." + sp)
    DO WHILE i
        a$ = LEFT$(a$, i - 1) + fix046$ + RIGHT$(a$, LEN(a$) - i - 2)
        ca$ = LEFT$(ca$, i - 1) + fix046$ + RIGHT$(ca$, LEN(ca$) - i - 2)
        i = INSTR(a$, sp + "." + sp)
    LOOP
END SUB

FUNCTION PP_PlainNumbers$ (e$)
    'The numbers with an exponent (1E6, 2.5D-3) of the upper-case expression e$ written out, for
    'the evaluator below reads digits only. An expression without a function or _PI is left as
    'it is: evaluateconst does those, and keeps the SINGLE or DOUBLE type of the number.
    CONST DIGITS = "0123456789", LARGEST_EXPONENT = 4932
    DIM r AS STRING, w AS STRING, i AS LONG, j AS LONG, k AS LONG, calls AS LONG, x AS LONG
    PP_PlainNumbers$ = e$
    i = 1
    DO WHILE i <= LEN(e$)
        j = i
        IF INSTR(DIGITS + ".", MID$(e$, i, 1)) THEN
            DO WHILE j <= LEN(e$) AND INSTR(DIGITS + ".", MID$(e$, j, 1)) > 0: j = j + 1: LOOP
            w = MID$(e$, i, j - i)
            IF MID$(e$, j, 1) = "E" OR MID$(e$, j, 1) = "D" THEN
                k = j + 1
                IF INSTR("+-", MID$(e$, k, 1)) > 0 THEN k = k + 1
                IF k <= LEN(e$) AND INSTR(DIGITS, MID$(e$, k, 1)) > 0 THEN
                    DO WHILE k <= LEN(e$) AND INSTR(DIGITS, MID$(e$, k, 1)) > 0: k = k + 1: LOOP
                    x = VAL(MID$(e$, j + 1, k - j - 1))
                    IF ABS(x) > LARGEST_EXPONENT THEN EXIT FUNCTION
                    w = PP_ShiftPoint$(w, x)
                    j = k
                END IF
            END IF
            r = r + w
        ELSEIF PP_IsNameChar%(MID$(e$, i, 1)) THEN
            DO WHILE PP_IsNameChar%(MID$(e$, j, 1)): j = j + 1: LOOP
            w = MID$(e$, i, j - i)
            IF w = "_PI" OR w = "PI" THEN
                calls = -1
            ELSEIF LEFT$(LTRIM$(MID$(e$, j)), 1) = "(" THEN
                IF INSTR("|AND|OR|XOR|NOT|MOD|EQV|IMP|", "|" + w + "|") = 0 THEN calls = -1
            END IF
            r = r + w
        ELSE
            j = i + 1
            r = r + MID$(e$, i, 1)
        END IF
        i = j
    LOOP
    IF calls THEN PP_PlainNumbers$ = r
END FUNCTION

FUNCTION PP_IsNameChar% (c$)
    IF LEN(c$) THEN PP_IsNameChar% = INSTR("ABCDEFGHIJKLMNOPQRSTUVWXYZ_0123456789", c$) > 0
END FUNCTION

FUNCTION PP_ShiftPoint$ (number$, places AS LONG)
    'the digits of number$ with the point moved places to the right (to the left when negative)
    DIM digits AS STRING, p AS LONG, fraction AS LONG
    digits = number$
    p = INSTR(digits, ".")
    IF p THEN fraction = LEN(digits) - p: digits = LEFT$(digits, p - 1) + MID$(digits, p + 1)
    fraction = fraction - places
    IF fraction <= 0 THEN PP_ShiftPoint$ = digits + STRING$(-fraction, "0"): EXIT FUNCTION
    IF LEN(digits) <= fraction THEN digits = STRING$(fraction - LEN(digits) + 1, "0") + digits
    PP_ShiftPoint$ = LEFT$(digits, LEN(digits) - fraction) + "." + RIGHT$(digits, fraction)
END FUNCTION

FUNCTION PP_RadixNumbers$ (e$)
    'The &H, &O and &B numbers of the upper-case expression e$ as decimal ones. It needs the
    'spaces (&HF AND 3) and comes before the & and % after a number are taken for type symbols.
    'lineformat$ has put a minus in front of one whose value is negative (- &HFFFF for -1), so
    'its magnitude is written here.
    DIM t AS STRING, digits AS STRING, s AS STRING, l AS LONG, l2 AS LONG, d AS LONG, bits AS LONG
    DIM v AS _UNSIGNED _INTEGER64
    t = e$
    DO
        l = INSTR(l + 1, t, "&")
        IF l = 0 THEN EXIT DO
        SELECT CASE MID$(t, l + 1, 1)
            CASE "H": digits = "0123456789ABCDEF"
            CASE "O": digits = "01234567"
            CASE "B": digits = "01"
            CASE ELSE: _CONTINUE
        END SELECT
        v = 0: l2 = l + 2
        DO WHILE l2 <= LEN(t)
            d = INSTR(digits, MID$(t, l2, 1))
            IF d = 0 THEN EXIT DO
            v = v * LEN(digits) + d - 1: l2 = l2 + 1
        LOOP
        IF l2 = l + 2 THEN _CONTINUE 'no digits
        'the type symbol gives the size, else the value does
        bits = 64
        IF v <= 4294967295 THEN bits = 32
        IF v <= 65535 THEN bits = 16
        s = MID$(t, l2, 2)
        SELECT CASE LEFT$(s, 1)
            CASE "%": IF s = "%%" THEN bits = 8 ELSE bits = 16
            CASE "&": IF s = "&&" THEN bits = 64 ELSE bits = 32
            CASE "`": bits = VAL(MID$(t, l2 + 1)): IF bits = 0 THEN bits = 1
        END SELECT
        IF LEFT$(s, 1) <> "~" THEN
            IF bits = 64 THEN
                IF v > 9223372036854775807 THEN v = 18446744073709551615~&& - v + 1
            ELSEIF v >= 2 ^ (bits - 1) THEN
                v = 2 ^ bits - v
            END IF
        END IF
        t = LEFT$(t, l - 1) + LTRIM$(STR$(v)) + MID$(t, l2)
    LOOP
    'a value of `n or ~`n bits is right as it is; the n was read as digits of the value
    l = 0
    DO
        l = INSTR(l + 1, t, "`")
        IF l = 0 THEN EXIT DO
        l2 = l + 1
        DO WHILE INSTR("0123456789", MID$(t, l2, 1)) > 0 AND l2 <= LEN(t): l2 = l2 + 1: LOOP
        IF l2 > l + 1 THEN
            IF l > 1 THEN IF MID$(t, l - 1, 1) = "~" THEN l = l - 1
            t = LEFT$(t, l - 1) + MID$(t, l2)
        END IF
    LOOP
    PP_RadixNumbers$ = t
END FUNCTION

SUB PreParse (e$)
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
    'The names of CONSTs become values while blanks still part them from words: without
    'blanks a AND b is one name
    w$ = PP_PlainNumbers$(PP_RadixNumbers$(UCASE$(e$)))
    sep$ = "()+-*/\><=^, "
    IF ConstNames_Replace%(w$, sep$) = 0 THEN e$ = "ERROR - Not a numeric expression": EXIT SUB

    'strip all spaces
    t$ = ""
    FOR i = 1 TO LEN(w$)
        IF MID$(w$, i, 1) <> " " THEN t$ = t$ + MID$(w$, i, 1)
    NEXT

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
            'l1: the last character of the operator or bracket in front of the value
            lo = LEN(PP_TypeMod$(j))
            l1 = _INSTRREV(l, t$, "(")
            FOR i = 1 TO UBOUND(PL)
                IF PL(i) > 10 THEN
                    l2 = _INSTRREV(l, t$, OName$(i))
                    IF l2 > 0 THEN l2 = l2 + LEN(OName$(i)) - 1
                    IF l2 > l1 THEN l1 = l2
                END IF
            NEXT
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
    ELSEIF r&& < 0 THEN
        r&& = r&& + 1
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
