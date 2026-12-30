FUNCTION symboltype (s$) 'returns type or 0(not a valid symbol)
    'created: 2011 (fast & comprehensive)
    IF LEN(s$) = 0 THEN EXIT FUNCTION
    'treat common cases first
    a = ASC(s$)
    l = LEN(s$)
    IF a = 37 THEN '%
        IF l = 1 THEN symboltype = 16: EXIT FUNCTION
        IF l > 2 THEN EXIT FUNCTION
        IF ASC(s$, 2) = 37 THEN symboltype = 8: EXIT FUNCTION
        IF ASC(s$, 2) = 38 THEN symboltype = OFFSETTYPE - ISPOINTER: EXIT FUNCTION '%&
        EXIT FUNCTION
    END IF
    IF a = 38 THEN '&
        IF l = 1 THEN symboltype = 32: EXIT FUNCTION
        IF l > 2 THEN EXIT FUNCTION
        IF ASC(s$, 2) = 38 THEN symboltype = 64: EXIT FUNCTION
        EXIT FUNCTION
    END IF
    IF a = 33 THEN '!
        IF l = 1 THEN symboltype = 32 + ISFLOAT: EXIT FUNCTION
        EXIT FUNCTION
    END IF
    IF a = 35 THEN '#
        IF l = 1 THEN symboltype = 64 + ISFLOAT: EXIT FUNCTION
        IF l > 2 THEN EXIT FUNCTION
        IF ASC(s$, 2) = 35 THEN symboltype = 64 + ISFLOAT: EXIT FUNCTION
        EXIT FUNCTION
    END IF
    IF a = 36 THEN '$
        IF l = 1 THEN symboltype = ISSTRING: EXIT FUNCTION
        IF isuinteger(RIGHT$(s$, l - 1)) THEN
            IF l >= (1 + 10) THEN
                IF l > (1 + 10) THEN EXIT FUNCTION
                IF s$ > "$2147483647" THEN EXIT FUNCTION
            END IF
            symboltype = ISSTRING + ISFIXEDLENGTH
            EXIT FUNCTION
        END IF
        EXIT FUNCTION
    END IF
    IF a = 96 THEN '`
        IF l = 1 THEN symboltype = 1 + ISOFFSETINBITS: EXIT FUNCTION
        IF isuinteger(RIGHT$(s$, l - 1)) THEN
            IF l > 3 THEN EXIT FUNCTION
            n = VAL(RIGHT$(s$, l - 1))
            IF n > 64 THEN EXIT FUNCTION
            symboltype = n + ISOFFSETINBITS: EXIT FUNCTION
        END IF
        EXIT FUNCTION
    END IF
    IF a = 126 THEN '~
        IF l = 1 THEN EXIT FUNCTION
        a = ASC(s$, 2)
        IF a = 37 THEN '%
            IF l = 2 THEN symboltype = 16 + ISUNSIGNED: EXIT FUNCTION
            IF l > 3 THEN EXIT FUNCTION
            IF ASC(s$, 3) = 37 THEN symboltype = 8 + ISUNSIGNED: EXIT FUNCTION
            IF ASC(s$, 3) = 38 THEN symboltype = UOFFSETTYPE - ISPOINTER: EXIT FUNCTION '~%&
            EXIT FUNCTION
        END IF
        IF a = 38 THEN '&
            IF l = 2 THEN symboltype = 32 + ISUNSIGNED: EXIT FUNCTION
            IF l > 3 THEN EXIT FUNCTION
            IF ASC(s$, 3) = 38 THEN symboltype = 64 + ISUNSIGNED: EXIT FUNCTION
            EXIT FUNCTION
        END IF
        IF a = 96 THEN '`
            IF l = 2 THEN symboltype = 1 + ISOFFSETINBITS + ISUNSIGNED: EXIT FUNCTION
            IF isuinteger(RIGHT$(s$, l - 2)) THEN
                IF l > 4 THEN EXIT FUNCTION
                n = VAL(RIGHT$(s$, l - 2))
                IF n > 64 THEN EXIT FUNCTION
                symboltype = n + ISOFFSETINBITS + ISUNSIGNED: EXIT FUNCTION
            END IF
            EXIT FUNCTION
        END IF
    END IF '~
END FUNCTION

FUNCTION removesymbol$ (varname$)
    i = INSTR(varname$, "~"): IF i THEN GOTO foundsymbol
    i = INSTR(varname$, "`"): IF i THEN GOTO foundsymbol
    i = INSTR(varname$, "%"): IF i THEN GOTO foundsymbol
    i = INSTR(varname$, "&"): IF i THEN GOTO foundsymbol
    i = INSTR(varname$, "!"): IF i THEN GOTO foundsymbol
    i = INSTR(varname$, "#"): IF i THEN GOTO foundsymbol
    i = INSTR(varname$, "$"): IF i THEN GOTO foundsymbol
    EXIT FUNCTION
foundsymbol:
    IF i = 1 THEN Give_Error "Expected variable name before symbol": EXIT FUNCTION
    symbol$ = RIGHT$(varname$, LEN(varname$) - i + 1)
    IF symboltype(symbol$) = 0 THEN Give_Error "Invalid symbol": EXIT FUNCTION
    removesymbol$ = symbol$
    varname$ = LEFT$(varname$, i - 1)
END FUNCTION

FUNCTION scope$
    IF id.share THEN scope$ = module$ + "__": EXIT FUNCTION
    scope$ = module$ + "_" + subfunc$ + "_"
END FUNCTION

FUNCTION typkind$ (t AS LONG, tstr AS STRING)
    'The kind of value a type holds: "str", "udt", "num", or "" for an array type.
    'The type is either the typ value t (when tstr is empty) or type text in tstr:
    'a symbol (eg. "~%") or a name (eg. "_UNSIGNED INTEGER"); bad text is an error.
    IF tstr$ = "" THEN
        IF (t AND ISARRAY) THEN EXIT FUNCTION 'arrays have no value form
        IF (t AND ISSTRING) THEN typkind$ = "str": EXIT FUNCTION
        IF (t AND ISUDT) THEN typkind$ = "udt": EXIT FUNCTION
        b = t AND 511
        IF (t AND ISOFFSETINBITS) OR (t AND ISOFFSET) THEN typkind$ = "num": EXIT FUNCTION
        IF (t AND ISFLOAT) THEN
            IF b = 32 OR b = 64 OR b = 256 THEN typkind$ = "num"
        ELSE
            IF b = 8 OR b = 16 OR b = 32 OR b = 64 THEN typkind$ = "num"
        END IF
        EXIT FUNCTION
    END IF

    ts$ = tstr$
    IF ts$ = "$" THEN typkind$ = "str": EXIT FUNCTION
    IF ts$ = "!" OR ts$ = "#" OR ts$ = "##" THEN typkind$ = "num": EXIT FUNCTION
    IF LEFT$(ts$, 1) = "~" THEN ts$ = RIGHT$(ts$, LEN(ts$) - 1)
    IF LEFT$(ts$, 1) = "`" THEN
        n$ = RIGHT$(ts$, LEN(ts$) - 1)
        IF n$ <> "" THEN
            IF isuinteger(n$) = 0 THEN Give_Error "Invalid index after _BIT type": EXIT FUNCTION
            IF VAL(n$) > 64 THEN Give_Error "Invalid index after _BIT type": EXIT FUNCTION
        END IF
        typkind$ = "num": EXIT FUNCTION
    END IF
    IF ts$ = "%&" OR ts$ = "%%" OR ts$ = "%" OR ts$ = "&" OR ts$ = "&&" THEN typkind$ = "num": EXIT FUNCTION
    'is tstr$ a named type? (eg. 'LONG')
    s$ = type2symbol$(tstr$)
    IF Error_Happened THEN EXIT FUNCTION
    IF LEN(s$) THEN
        typkind$ = typkind$(0, s$)
        EXIT FUNCTION
    END IF

    Give_Error "Invalid type": EXIT FUNCTION
END FUNCTION

FUNCTION type2symbol$ (typ$)
    t$ = typ$
    FOR i = 1 TO LEN(t$)
        IF MID$(t$, i, 1) = sp THEN MID$(t$, i, 1) = " "
    NEXT
    e$ = "Cannot convert type (" + typ$ + ") to symbol"
    t2$ = "_UNSIGNED _BIT": s$ = "~`1": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "_UNSIGNED _BYTE": s$ = "~%%": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "_UNSIGNED LONG": s$ = "~&": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "_UNSIGNED _INTEGER64": s$ = "~&&": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "_UNSIGNED INTEGER": s$ = "~%": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "_UNSIGNED _OFFSET": s$ = "~%&": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "_BIT": s$ = "`1": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "_BYTE": s$ = "%%": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "LONG": s$ = "&": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "_INTEGER64": s$ = "&&": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "_OFFSET": s$ = "%&": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "SINGLE": s$ = "!": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "DOUBLE": s$ = "#": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "_FLOAT": s$ = "##": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "STRING": s$ = "$": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "UNSIGNED BIT": s$ = "~`1": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "UNSIGNED BYTE": s$ = "~%%": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "UNSIGNED LONG": s$ = "~&": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "UNSIGNED INTEGER64": s$ = "~&&": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "UNSIGNED INTEGER": s$ = "~%": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "UNSIGNED OFFSET": s$ = "~%&": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "UNSIGNED _BIT": s$ = "~`1": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "UNSIGNED _BYTE": s$ = "~%%": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "UNSIGNED _INTEGER64": s$ = "~&&": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "UNSIGNED _OFFSET": s$ = "~%&": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "_UNSIGNED BIT": s$ = "~`1": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "_UNSIGNED BYTE": s$ = "~%%": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "_UNSIGNED INTEGER64": s$ = "~&&": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "_UNSIGNED OFFSET": s$ = "~%&": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "BIT": s$ = "`1": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "BYTE": s$ = "%%": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "INTEGER64": s$ = "&&": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "INTEGER": s$ = "%": IF LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "OFFSET": s$ = "%&": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    t2$ = "FLOAT": s$ = "##": IF qbnexprefix_set = 1 AND LEFT$(t$, LEN(t2$)) = t2$ THEN GOTO t2sfound
    Give_Error e$: EXIT FUNCTION
t2sfound:
    type2symbol$ = s$
    IF LEN(t2$) <> LEN(t$) THEN
        IF s$ <> "$" AND s$ <> "~`1" AND s$ <> "`1" THEN Give_Error e$: EXIT FUNCTION
        t$ = RIGHT$(t$, LEN(t$) - LEN(t2$))
        IF LEFT$(t$, 3) <> " * " THEN Give_Error e$: EXIT FUNCTION
        t$ = RIGHT$(t$, LEN(t$) - 3)
        constref = -1
        IF s$ = "$" THEN v = FixedStringConstant&&(t$, constref): IF Error_Happened THEN EXIT FUNCTION
        IF constref < 0 THEN
            IF isuinteger(t$) = 0 THEN Give_Error e$: EXIT FUNCTION
            v = VAL(t$)
        END IF
        IF v = 0 THEN Give_Error e$: EXIT FUNCTION
        IF s$ <> "$" AND v > 64 THEN Give_Error e$: EXIT FUNCTION
        IF s$ = "$" THEN
            s$ = s$ + str2$(v)
        ELSE
            s$ = LEFT$(s$, LEN(s$) - 1) + str2$(v)
        END IF
        type2symbol$ = s$
    END IF
END FUNCTION

'The constant that this procedure or the main module has with the name name$, -1 for none
FUNCTION visibleconstant (name$)
    visibleconstant = -1
    hashname$ = name$
    hashres = HashFindRev(hashname$, HASHFLAG_CONSTANT + 0, hashresflags, hashresref)
    DO WHILE hashres
        IF constsubfunc(hashresref) = subfuncn OR constsubfunc(hashresref) = 0 THEN
            IF constdefined(hashresref) THEN visibleconstant = hashresref: EXIT FUNCTION
        END IF
        IF hashres <> 1 THEN hashres = HashFindCont(hashresflags, hashresref) ELSE hashres = 0
    LOOP
END FUNCTION


'The length a STRING * name$ has when name$ is a constant; constref is that constant, -1 when no
'constant of this procedure or the main module has the name.
FUNCTION FixedStringConstant&& (name$, constref)
    DIM bytes AS _INTEGER64
    constref = visibleconstant(name$)
    IF constref < 0 THEN EXIT FUNCTION

    t = consttype(constref)
    IF t AND ISSTRING THEN Give_Error "Expected STRING * numeric-constant": EXIT FUNCTION
    bytes = ConstNumber##(constref)
    IF bytes < 1 OR bytes > 2147483647 THEN Give_Error "STRING * out-of-range constant": EXIT FUNCTION
    FixedStringConstant&& = bytes
END FUNCTION

FUNCTION typname2typ& (t2$)
    typname2typsize = 0 'the default

    t$ = t2$

    'symbol?
    ts$ = t$
    IF ts$ = "$" THEN typname2typ& = STRINGTYPE: EXIT FUNCTION
    IF ts$ = "!" THEN typname2typ& = SINGLETYPE: EXIT FUNCTION
    IF ts$ = "#" THEN typname2typ& = DOUBLETYPE: EXIT FUNCTION
    IF ts$ = "##" THEN typname2typ& = FLOATTYPE: EXIT FUNCTION

    'fixed length string?
    IF LEFT$(ts$, 1) = "$" THEN
        n$ = RIGHT$(ts$, LEN(ts$) - 1)
        IF isuinteger(n$) = 0 THEN Give_Error "Invalid index after STRING * type": EXIT FUNCTION
        b = VAL(n$)
        IF b = 0 OR b > 2147483647 THEN Give_Error "Invalid index after STRING * type": EXIT FUNCTION
        typname2typsize = b
        typname2typ& = STRINGTYPE + ISFIXEDLENGTH
        EXIT FUNCTION
    END IF

    'unsigned?
    IF LEFT$(ts$, 1) = "~" THEN unsgn = 1: ts$ = RIGHT$(ts$, LEN(ts$) - 1)

    'bit-type?
    IF LEFT$(ts$, 1) = "`" THEN
        n$ = RIGHT$(ts$, LEN(ts$) - 1)
        b = 1
        IF n$ <> "" THEN
            IF isuinteger(n$) = 0 THEN Give_Error "Invalid index after _BIT type": EXIT FUNCTION
            b = VAL(n$)
            IF b > 64 THEN Give_Error "Invalid index after _BIT type": EXIT FUNCTION
        END IF
        IF unsgn THEN typname2typ& = UBITTYPE + (b - 1) ELSE typname2typ& = BITTYPE + (b - 1)
        EXIT FUNCTION
    END IF

    t = 0
    IF ts$ = "%%" THEN t = BYTETYPE
    IF ts$ = "%" THEN t = INTEGERTYPE
    IF ts$ = "&" THEN t = LONGTYPE
    IF ts$ = "&&" THEN t = INTEGER64TYPE
    IF ts$ = "%&" THEN t = OFFSETTYPE

    IF t THEN
        IF unsgn THEN t = t + ISUNSIGNED
        typname2typ& = t: EXIT FUNCTION
    END IF
    'not a valid symbol

    'type name?
    FOR i = 1 TO LEN(t$)
        IF MID$(t$, i, 1) = sp THEN MID$(t$, i, 1) = " "
    NEXT
    IF t$ = "STRING" THEN typname2typ& = STRINGTYPE: EXIT FUNCTION

    IF LEFT$(t$, 9) = "STRING * " THEN

        n$ = RIGHT$(t$, LEN(t$) - 9)

        b = FixedStringConstant&&(n$, constref)
        IF Error_Happened THEN EXIT FUNCTION
        IF constref >= 0 THEN GOTO constantlenstr

        IF isuinteger(n$) = 0 OR LEN(n$) > 10 THEN Give_Error "Invalid number/constant after STRING * type": EXIT FUNCTION
        b = VAL(n$)
        IF b = 0 OR VAL(n$) > 2147483647 THEN Give_Error "Invalid number after STRING * type": EXIT FUNCTION
constantlenstr:
        typname2typsize = b
        typname2typ& = STRINGTYPE + ISFIXEDLENGTH
        EXIT FUNCTION
    END IF

    IF t$ = "SINGLE" THEN typname2typ& = SINGLETYPE: EXIT FUNCTION
    IF t$ = "DOUBLE" THEN typname2typ& = DOUBLETYPE: EXIT FUNCTION
    IF t$ = "_FLOAT" OR (t$ = "FLOAT" AND qbnexprefix_set = 1) THEN typname2typ& = FLOATTYPE: EXIT FUNCTION
    IF LEFT$(t$, 10) = "_UNSIGNED " OR (LEFT$(t$, 9) = "UNSIGNED " AND qbnexprefix_set = 1) THEN
        u = 1
        t$ = MID$(t$, INSTR(t$, CHR$(32)) + 1)
    END IF
    IF LEFT$(t$, 4) = "_BIT" OR (LEFT$(t$, 3) = "BIT" AND qbnexprefix_set = 1) THEN
        IF t$ = "_BIT" OR (t$ = "BIT" AND qbnexprefix_set = 1) THEN
            IF u THEN typname2typ& = UBITTYPE ELSE typname2typ& = BITTYPE
            EXIT FUNCTION
        END IF
        n$ = MID$(t$, INSTR(t$, "BIT") + 3)
        IF LEFT$(n$, 3) <> " * " THEN Give_Error "Expected " + qbnexprefix$ + "BIT * number": EXIT FUNCTION
        n$ = MID$(n$, 4)
        IF isuinteger(n$) = 0 THEN Give_Error "Invalid size after " + qbnexprefix$ + "BIT *": EXIT FUNCTION
        b = VAL(n$)
        IF b = 0 OR b > 64 THEN Give_Error "Invalid size after " + qbnexprefix$ + "BIT *": EXIT FUNCTION
        t = BITTYPE - 1 + b: IF u THEN t = t + ISUNSIGNED
        typname2typ& = t
        EXIT FUNCTION
    END IF

    t = 0
    IF t$ = "_BYTE" OR (t$ = "BYTE" AND qbnexprefix_set = 1) THEN t = BYTETYPE
    IF t$ = "INTEGER" THEN t = INTEGERTYPE
    IF t$ = "LONG" THEN t = LONGTYPE
    IF t$ = "_INTEGER64" OR (t$ = "INTEGER64" AND qbnexprefix_set = 1) THEN t = INTEGER64TYPE
    IF t$ = "_OFFSET" OR (t$ = "OFFSET" AND qbnexprefix_set = 1) THEN t = OFFSETTYPE
    IF t THEN
        IF u THEN t = t + ISUNSIGNED
        typname2typ& = t
        EXIT FUNCTION
    END IF
    IF u THEN EXIT FUNCTION '_UNSIGNED (nothing)

    'UDT?
    i = UdtByName&(t$)
    IF i THEN
        typname2typ& = ISUDT + ISPOINTER + i
        EXIT FUNCTION
    END IF

    'return 0 (failed)
END FUNCTION

'The type of a binary operator's value: ltyp and rtyp are its operand types after conversion,
'result is the one of operatorusage. It is the largest float type, or a 64-bit integer.
FUNCTION OperatorType& (ltyp, rtyp, result)
    t = rtyp
    IF (ltyp AND ISSTRING) = 0 AND (rtyp AND ISSTRING) = 0 THEN
        IF (ltyp AND ISFLOAT) <> 0 OR (rtyp AND ISFLOAT) <> 0 THEN
            b = 0: IF ltyp AND ISFLOAT THEN b = ltyp AND 511
            IF rtyp AND ISFLOAT THEN
                b2 = rtyp AND 511: IF b2 > b THEN b = b2
            END IF
            t = ISFLOAT + b
        ELSE
            t = 64
            IF (ltyp AND 511) = 64 OR (rtyp AND 511) = 64 THEN
                IF (ltyp AND ISUNSIGNED) <> 0 AND (rtyp AND ISUNSIGNED) <> 0 THEN t = 64 + ISUNSIGNED
            END IF
        END IF
    END IF

    SELECT CASE result
        CASE 1: IF (t AND ISFLOAT) <> 0 OR (t AND ISSTRING) <> 0 THEN t = 64
        CASE 2: IF (t AND ISFLOAT) = 0 THEN t = ISFLOAT + 256
        CASE 4: t = ISSTRING
        CASE 8: t = 32 'bool
    END SELECT
    OperatorType& = t
END FUNCTION

'The size of the floating-point type in which QB calculates a power with an operand of the type typ.
'As in QB64, a base larger than INTEGER is a _FLOAT
FUNCTION powerbits (typ AS LONG, isbase)
    bits = typ AND 511
    IF (typ AND ISFLOAT) = 0 THEN
        SELECT CASE bits
            CASE IS <= 16: bits = 32
            CASE IS <= 32: IF isbase THEN bits = 256 ELSE bits = 64
            CASE ELSE: bits = 256
        END SELECT
    END IF
    powerbits = bits
END FUNCTION

'The type an operand of type typ is converted to for an operator that takes those of usage
'(see operatorusage)
FUNCTION operandtype& (typ AS LONG, usage AS LONG)
    operandtype& = typ
    IF typ AND ISSTRING THEN
        IF (usage AND 4) = 0 THEN Give_Error "Cannot convert string to number"
    ELSEIF usage = 4 THEN
        Give_Error "Cannot convert number to string"
    ELSEIF typ AND ISFLOAT THEN
        IF (usage AND 2) = 0 THEN operandtype& = 64&
    ELSE
        IF (usage AND 1) = 0 THEN operandtype& = 256& + ISFLOAT
    END IF
END FUNCTION

'0 without an _OFFSET in the two types, 2 when all of them are _UNSIGNED, or else 1
FUNCTION offsetusage (typ1 AS LONG, typ2 AS LONG)
    IF ((typ1 OR typ2) AND ISOFFSET) = 0 THEN EXIT FUNCTION
    offsetusage = 2
    IF (typ1 AND ISOFFSET) <> 0 AND (typ1 AND ISUNSIGNED) = 0 THEN offsetusage = 1
    IF (typ2 AND ISOFFSET) <> 0 AND (typ2 AND ISUNSIGNED) = 0 THEN offsetusage = 1
END FUNCTION

'The type of what the operator operator$ makes of values of the types ltyp and rtyp (a unary one only
'of the second), which become the types they are converted to for it
FUNCTION operationtype& (operator$, ltyp AS LONG, rtyp AS LONG)
    kind = operatorusage(operator$, ltyp, lhs&, rhs&, result&)
    IF kind = 0 THEN Give_Error "ERROR: Operator could not be applied correctly!": EXIT FUNCTION 'should never happen
    IF (ltyp AND ISSTRING) = 0 AND (rtyp AND ISSTRING) <> 0 THEN Give_Error "Cannot convert number to string": EXIT FUNCTION

    offsetmode = offsetusage(ltyp, rtyp)
    IF offsetmode THEN
        'both sides become integers, unless the operator is * / ^
        tofloat = 0
        SELECT CASE operator$
            CASE "/", "^": tofloat = 1 'no integer division
            CASE "*": tofloat = (ltyp OR rtyp) AND ISFLOAT
            CASE ELSE
                IF lhs& AND 2 THEN lhs& = 1
                IF rhs& AND 2 THEN rhs& = 1
        END SELECT
        IF tofloat THEN
            IF (ltyp AND ISFLOAT) = 0 THEN lhs& = 2
            IF (rtyp AND ISFLOAT) = 0 THEN rhs& = 2
        END IF
        IF result& = 2 THEN result& = 1
    END IF

    ltyp = operandtype&(ltyp, lhs&)
    IF Error_Happened THEN EXIT FUNCTION
    rtyp = operandtype&(rtyp, rhs&)
    IF Error_Happened THEN EXIT FUNCTION

    IF isoperator(operator$) = 7 AND (ltyp AND ISFLOAT) <> 0 AND (rtyp AND ISFLOAT) <> 0 THEN
        'two floating-point values are compared in the smaller of their types: with S = 2.1,
        'S = 2.1 is true. A DOUBLE out of the range of SINGLE becomes +/-1.#INF
        bits = ltyp AND 511
        IF (rtyp AND 511) < bits THEN bits = rtyp AND 511
        IF bits = 32 OR bits = 64 THEN ltyp = bits + ISFLOAT: rtyp = ltyp
    END IF

    IF operator$ = "^" THEN
        IF offsetmode THEN Give_Error "Operator '^' cannot be used with an _OFFSET": EXIT FUNCTION
        bits = powerbits(ltyp, 1)
        IF powerbits(rtyp, 0) > bits THEN bits = powerbits(rtyp, 0)
        t& = ISFLOAT + bits
    ELSEIF offsetmode <> 0 AND result& <> 8 THEN
        t& = OFFSETTYPE - ISPOINTER
        IF offsetmode = 2 THEN t& = t& + ISUNSIGNED
    ELSE
        t& = OperatorType&(ltyp, rtyp, result&)
    END IF
    operationtype& = t&
END FUNCTION

'The type of _IIF(c, a, b) for numbers of types ta and tb: one that holds both values.
FUNCTION IifType& (ta, tb)
    a = ta AND 511: b = tb AND 511
    IF (ta AND ISFLOAT) <> 0 OR (tb AND ISFLOAT) <> 0 THEN
        t = DOUBLETYPE
        IF (ta AND ISFLOAT) <> 0 AND (tb AND ISFLOAT) <> 0 AND a = 32 AND b = 32 THEN t = SINGLETYPE
        IF ((ta AND ISFLOAT) <> 0 AND a = 256) OR ((tb AND ISFLOAT) <> 0 AND b = 256) THEN t = FLOATTYPE
    ELSEIF (ta AND ISUNSIGNED) <> 0 AND (tb AND ISUNSIGNED) <> 0 AND (a = 64 OR b = 64) THEN
        t = UINTEGER64TYPE
    ELSEIF a <= 32 AND b <= 32 AND (ta AND ISUNSIGNED) = 0 AND (tb AND ISUNSIGNED) = 0 THEN
        t = LONGTYPE
    ELSE
        t = INTEGER64TYPE
    END IF
    IifType& = t - ISPOINTER
END FUNCTION

FUNCTION typevalue2symbol$ (t)

    IF t AND ISSTRING THEN
        IF t AND ISFIXEDLENGTH THEN Give_Error "Cannot convert expression type to symbol": EXIT FUNCTION
        typevalue2symbol$ = "$"
        EXIT FUNCTION
    END IF

    s$ = ""

    IF t AND ISUNSIGNED THEN s$ = "~"

    b = t AND 511

    IF t AND ISOFFSETINBITS THEN
        IF b > 1 THEN s$ = s$ + "`" + str2$(b) ELSE s$ = s$ + "`"
        typevalue2symbol$ = s$
        EXIT FUNCTION
    END IF

    IF t AND ISFLOAT THEN
        IF b = 32 THEN s$ = "!"
        IF b = 64 THEN s$ = "#"
        IF b = 256 THEN s$ = "##"
        typevalue2symbol$ = s$
        EXIT FUNCTION
    END IF

    IF t AND ISOFFSET THEN
        typevalue2symbol$ = s$ + "%&"
        EXIT FUNCTION
    END IF

    IF b = 8 THEN s$ = s$ + "%%"
    IF b = 16 THEN s$ = s$ + "%"
    IF b = 32 THEN s$ = s$ + "&"
    IF b = 64 THEN s$ = s$ + "&&"
    typevalue2symbol$ = s$

END FUNCTION

FUNCTION id2fulltypename$
    t = id.t
    IF t = 0 THEN t = id.arraytype
    size = id.tsize
    bits = t AND 511
    IF t AND ISUDT THEN
        a$ = RTRIM$(udtxcname(t AND 511))
        id2fulltypename$ = a$: EXIT FUNCTION
    END IF
    IF t AND ISSTRING THEN
        IF t AND ISFIXEDLENGTH THEN a$ = "STRING * " + str2(size) ELSE a$ = "STRING"
        id2fulltypename$ = a$: EXIT FUNCTION
    END IF
    IF t AND ISOFFSETINBITS THEN
        IF bits > 1 THEN a$ = qbnexprefix$ + "BIT * " + str2(bits) ELSE a$ = qbnexprefix$ + "BIT"
        IF t AND ISUNSIGNED THEN a$ = qbnexprefix$ + "UNSIGNED " + a$
        id2fulltypename$ = a$: EXIT FUNCTION
    END IF
    IF t AND ISFLOAT THEN
        IF bits = 32 THEN a$ = "SINGLE"
        IF bits = 64 THEN a$ = "DOUBLE"
        IF bits = 256 THEN a$ = qbnexprefix$ + "FLOAT"
    ELSE 'integer-based
        IF bits = 8 THEN a$ = qbnexprefix$ + "BYTE"
        IF bits = 16 THEN a$ = "INTEGER"
        IF bits = 32 THEN a$ = "LONG"
        IF bits = 64 THEN a$ = qbnexprefix$ + "INTEGER64"
        IF t AND ISUNSIGNED THEN a$ = qbnexprefix$ + "UNSIGNED " + a$
    END IF
    IF t AND ISOFFSET THEN
        a$ = qbnexprefix$ + "OFFSET"
        IF t AND ISUNSIGNED THEN a$ = qbnexprefix$ + "UNSIGNED " + a$
    END IF
    id2fulltypename$ = a$
END FUNCTION

FUNCTION symbol2fulltypename$ (s2$)
    'note: accepts both symbols and type names
    s$ = s2$

    IF LEFT$(s$, 1) = "~" THEN
        u = 1
        IF LEN(typ$) = 1 THEN Give_Error "Expected ~...": EXIT FUNCTION
        s$ = RIGHT$(s$, LEN(s$) - 1)
        u$ = qbnexprefix$ + "UNSIGNED "
    END IF

    IF s$ = "%%" THEN t$ = u$ + qbnexprefix$ + "BYTE": GOTO gotsym2typ
    IF s$ = "%" THEN t$ = u$ + "INTEGER": GOTO gotsym2typ
    IF s$ = "&" THEN t$ = u$ + "LONG": GOTO gotsym2typ
    IF s$ = "&&" THEN t$ = u$ + qbnexprefix$ + "INTEGER64": GOTO gotsym2typ
    IF s$ = "%&" THEN t$ = u$ + qbnexprefix$ + "OFFSET": GOTO gotsym2typ

    IF LEFT$(s$, 1) = "`" THEN
        IF LEN(s$) = 1 THEN
            t$ = u$ + qbnexprefix$ + "BIT * 1"
            GOTO gotsym2typ
        END IF
        n$ = RIGHT$(s$, LEN(s$) - 1)
        IF isuinteger(n$) = 0 THEN Give_Error "Expected number after symbol `": EXIT FUNCTION
        t$ = u$ + qbnexprefix$ + "BIT * " + n$
        GOTO gotsym2typ
    END IF

    IF u = 1 THEN Give_Error "Expected type symbol after ~": EXIT FUNCTION

    IF s$ = "!" THEN t$ = "SINGLE": GOTO gotsym2typ
    IF s$ = "#" THEN t$ = "DOUBLE": GOTO gotsym2typ
    IF s$ = "##" THEN t$ = qbnexprefix$ + "FLOAT": GOTO gotsym2typ
    IF s$ = "$" THEN t$ = "STRING": GOTO gotsym2typ

    IF LEFT$(s$, 1) = "$" THEN
        n$ = RIGHT$(s$, LEN(s$) - 1)
        IF isuinteger(n$) = 0 THEN Give_Error "Expected number after symbol $": EXIT FUNCTION
        t$ = "STRING * " + n$
        GOTO gotsym2typ
    END IF

    t$ = s$

gotsym2typ:

    IF RIGHT$(" " + t$, 5) = " _BIT" THEN t$ = t$ + " * 1" 'clarify (_UNSIGNED) _BIT as (_UNSIGNED) _BIT * 1

    FOR i = 1 TO LEN(t$)
        IF ASC(t$, i) = ASC(sp) THEN ASC(t$, i) = 32
    NEXT

    symbol2fulltypename$ = t$

END FUNCTION
