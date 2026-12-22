' References to variables, and what an operator takes and gives (part of qbnex.bas)

        SUB makeidrefer (ref$, typ AS LONG)
            ref$ = str2$(currentid)
            typ = id.t + ISREFERENCE
        END SUB

        FUNCTION operatorusage (operator$, typ AS LONG, info$, lhs AS LONG, rhs AS LONG, result AS LONG)
            lhs = 7: rhs = 7: result = 0
            'return values
            '1 = use info$ as the operator without any other changes
            '2 = use the function returned in info$ to apply this operator
            '    upon left and right side of equation
            '3=  bracket left and right side with negation and change operator to info$
            '4=  BINARY NOT l.h.s, then apply operator in info$
            '5=  UNARY, bracket up rhs, apply operator info$ to left, rebracket again

            'lhs & rhs bit-field values
            '1=integeral
            '2=floating point
            '4=string
            '8=bool

            'string operator
            IF (typ AND ISSTRING) THEN
                lhs = 4: rhs = 4
                result = 4
                IF operator$ = "+" THEN info$ = "qbs_add": operatorusage = 2: EXIT FUNCTION
                result = 8
                IF operator$ = "=" THEN info$ = "qbs_equal": operatorusage = 2: EXIT FUNCTION
                IF operator$ = "<>" THEN info$ = "qbs_notequal": operatorusage = 2: EXIT FUNCTION
                IF operator$ = ">" THEN info$ = "qbs_greaterthan": operatorusage = 2: EXIT FUNCTION
                IF operator$ = "<" THEN info$ = "qbs_lessthan": operatorusage = 2: EXIT FUNCTION
                IF operator$ = ">=" THEN info$ = "qbs_greaterorequal": operatorusage = 2: EXIT FUNCTION
                IF operator$ = "<=" THEN info$ = "qbs_lessorequal": operatorusage = 2: EXIT FUNCTION
                            END IF

            'assume numeric operator
            lhs = 1 + 2: rhs = 1 + 2
            IF operator$ = "^" THEN result = 2: info$ = "pow2": operatorusage = 2: EXIT FUNCTION
            IF operator$ = CHR$(241) THEN info$ = "-": operatorusage = 5: EXIT FUNCTION
            IF operator$ = "/" THEN
                info$ = "/ ": operatorusage = 1
                'for / division, either the lhs or the rhs must be a float so the
                'result is in floating point form
                IF (typ AND ISFLOAT) THEN
                    'lhs is a float
                    lhs = 2
                    rhs = 1 + 2
                ELSE
                    'lhs isn't a float!
                    lhs = 1 + 2
                    rhs = 2
                END IF
                result = 2
                EXIT FUNCTION
            END IF
            IF operator$ = "*" THEN info$ = "*": operatorusage = 1: EXIT FUNCTION
            IF operator$ = "+" THEN info$ = "+": operatorusage = 1: EXIT FUNCTION
            IF operator$ = "-" THEN info$ = "-": operatorusage = 1: EXIT FUNCTION

            result = 8
            IF operator$ = "=" THEN info$ = "==": operatorusage = 3: EXIT FUNCTION
            IF operator$ = ">" THEN info$ = ">": operatorusage = 3: EXIT FUNCTION
            IF operator$ = "<" THEN info$ = "<": operatorusage = 3: EXIT FUNCTION
            IF operator$ = "<>" THEN info$ = "!=": operatorusage = 3: EXIT FUNCTION
            IF operator$ = "<=" THEN info$ = "<=": operatorusage = 3: EXIT FUNCTION
            IF operator$ = ">=" THEN info$ = ">=": operatorusage = 3: EXIT FUNCTION
            'short-circuit: && / || give 1/0, usage 3 negates to the BASIC -1/0
            IF UCASE$(operator$) = "_ANDALSO" THEN info$ = "&&": operatorusage = 3: EXIT FUNCTION
            IF UCASE$(operator$) = "_ORELSE" THEN info$ = "||": operatorusage = 3: EXIT FUNCTION

            lhs = 1: rhs = 1: result = 1
            operator$ = UCASE$(operator$)
            IF operator$ = "MOD" THEN info$ = "%": operatorusage = 1: EXIT FUNCTION
            IF operator$ = "\" THEN info$ = "/ ": operatorusage = 1: EXIT FUNCTION
            IF operator$ = "IMP" THEN info$ = "|": operatorusage = 4: EXIT FUNCTION
            IF operator$ = "EQV" THEN info$ = "^": operatorusage = 4: EXIT FUNCTION
            IF operator$ = "XOR" THEN info$ = "^": operatorusage = 1: EXIT FUNCTION
            IF operator$ = "OR" THEN info$ = "|": operatorusage = 1: EXIT FUNCTION
            IF operator$ = "AND" THEN info$ = "&": operatorusage = 1: EXIT FUNCTION

            lhs = 7
            IF operator$ = "NOT" THEN info$ = "~": operatorusage = 5: EXIT FUNCTION

            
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
                u = VAL(a$)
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
                    t$ = typkind$(typ, "")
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


