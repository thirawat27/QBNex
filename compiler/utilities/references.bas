' References to variables, and what an operator takes and gives (part of qbnex.bas)

        SUB makeidrefer (ref$, typ AS LONG)
            ref$ = str2$(currentid)
            typ = id.t + ISREFERENCE
        END SUB

        'What the operator operator$ takes with a left operand of type typ on its left (lhs) and right side
        '(rhs) and gives (result): 1 integers, 2 floating point, 4 strings, 8 a boolean.
        'Returns 1 for an operator between two values, 2 for one before a value, 0 for no operator
        FUNCTION operatorusage (operator$, typ AS LONG, lhs AS LONG, rhs AS LONG, result AS LONG)
            operatorusage = 1
            IF typ AND ISSTRING THEN
                lhs = 4: rhs = 4
                SELECT CASE operator$
                    CASE "+": result = 4: EXIT FUNCTION
                    CASE "=", "<>", "<", ">", "<=", ">=": result = 8: EXIT FUNCTION
                END SELECT
            END IF

            lhs = 1 + 2: rhs = 1 + 2: result = 0
            SELECT CASE UCASE$(operator$)
                CASE "*", "+", "-"
                CASE "=", "<>", "<", ">", "<=", ">=", "_ANDALSO", "_ORELSE": result = 8
                CASE "^": result = 2
                CASE "/"
                    'one of the sides must be a float so the result is in floating point form
                    IF typ AND ISFLOAT THEN lhs = 2 ELSE rhs = 2
                    result = 2
                CASE "\", "MOD", "AND", "OR", "XOR", "EQV", "IMP": lhs = 1: rhs = 1: result = 1
                CASE "NOT": lhs = 1 + 2 + 4: rhs = 1: result = 1: operatorusage = 2
                CASE CHR$(241): operatorusage = 2 'negation
                CASE ELSE: operatorusage = 0
            END SELECT
        END FUNCTION

        FUNCTION refer$ (a2$, typ AS LONG, method AS LONG)
            typbak = typ
            'method: 0 resolve the reference to the value it holds: typ becomes the
            '          value's type and the result is a placeholder
            '        1 return the variable's internal name (the key of the used-variable
            '          list), typ is left unchanged

            a$ = a2$

            'retrieve ID
            i = INSTR(a$, sp3)
            IF i THEN
                idnumber = VAL(LEFT$(a$, i - 1)): a$ = RIGHT$(a$, LEN(a$) - i)
            ELSE
                idnumber = VAL(a$)
            END IF
            getid idnumber
            IF Error_Happened THEN EXIT FUNCTION

            'UDT?
            IF typ AND ISUDT THEN
                IF method = 1 THEN
                    n$ = "UDT_" + RTRIM$(id.n)
                    IF id.t = 0 THEN n$ = "ARRAY_" + n$
                    refer$ = scope$ + n$
                    EXIT FUNCTION
                END IF
                i = INSTR(a$, sp3): a$ = RIGHT$(a$, LEN(a$) - i): E = VAL(a$)
                IF E = 0 THEN Give_Error "User defined types in expressions are invalid": EXIT FUNCTION
                IF typ AND ISOFFSETINBITS THEN Give_Error "Cannot resolve bit-length variables inside user defined types": EXIT FUNCTION
                IF typ AND ISSTRING THEN
                    IF typ AND ISFIXEDLENGTH THEN
                        typ = STRINGTYPE + ISFIXEDLENGTH 'ISPOINTER retained, it is still a pointer!
                    ELSE
                        typ = STRINGTYPE
                    END IF
                ELSE
                    typ = typ - ISUDT - ISREFERENCE - ISPOINTER
                    IF typ AND ISARRAY THEN typ = typ - ISARRAY
                    IF Error_Happened THEN EXIT FUNCTION
                END IF
                refer$ = "@"
                EXIT FUNCTION
            END IF

            'array?
            IF id.arraytype THEN
                IF method = 1 THEN
                    refer$ = RTRIM$(id.callname)
                    typ = typbak
                    EXIT FUNCTION
                END IF
                typ = typ - ISPOINTER - ISREFERENCE 'typ now looks like a regular value
                IF (typ AND ISSTRING) = 0 AND (typ AND ISOFFSETINBITS) = 0 THEN
                    'the element's type: typkind$ has no value form for the array flag
                    IF typkind$(typ AND NOT ISARRAY, "") <> "num" THEN Give_Error "Unsupported array element type": EXIT FUNCTION
                END IF
                refer$ = "@"
                EXIT FUNCTION
            END IF 'array

            'variable?
            IF id.t THEN
                r$ = RTRIM$(id.n)
                t = id.t
                'remove irrelavant flags
                IF (t AND ISINCONVENTIONALMEMORY) THEN t = t - ISINCONVENTIONALMEMORY
                IF (t AND ISSTRING) THEN
                    IF (t AND ISFIXEDLENGTH) THEN
                        r$ = scope$ + "STRING" + str2(id.tsize) + "_" + r$
                    ELSE
                        r$ = scope$ + "STRING_" + r$
                    END IF
                ELSEIF (t AND ISOFFSETINBITS) THEN
                    IF (t AND ISUNSIGNED) THEN r$ = scope$ + "UBIT" + str2(t AND 511) + "_" + r$ ELSE r$ = scope$ + "BIT" + str2(t AND 511) + "_" + r$
                ELSE
                    n$ = ""
                    IF t = BYTETYPE THEN n$ = "BYTE_"
                    IF t = UBYTETYPE THEN n$ = "UBYTE_"
                    IF t = INTEGERTYPE THEN n$ = "INTEGER_"
                    IF t = UINTEGERTYPE THEN n$ = "UINTEGER_"
                    IF t = LONGTYPE THEN n$ = "LONG_"
                    IF t = ULONGTYPE THEN n$ = "ULONG_"
                    IF t = INTEGER64TYPE THEN n$ = "INTEGER64_"
                    IF t = UINTEGER64TYPE THEN n$ = "UINTEGER64_"
                    IF t = SINGLETYPE THEN n$ = "SINGLE_"
                    IF t = DOUBLETYPE THEN n$ = "DOUBLE_"
                    IF t = FLOATTYPE THEN n$ = "FLOAT_"
                    IF t = OFFSETTYPE THEN n$ = "OFFSET_"
                    IF t = UOFFSETTYPE THEN n$ = "UOFFSET_"
                    IF LEN(n$) THEN r$ = scope$ + n$ + r$
                END IF
                IF (t AND ISPOINTER) THEN t = t - ISPOINTER
                typ = t
                IF method = 1 THEN
                    typ = typbak
                    refer$ = r$
                ELSE
                    refer$ = "@"
                END IF
                EXIT FUNCTION
            END IF 'variable

        END FUNCTION


