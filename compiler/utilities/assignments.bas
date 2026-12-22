' Assignment to a reference (part of qbnex.bas)

        SUB setrefer (a2$, typ2 AS LONG, e2$, method AS LONG)
            'Checks an assignment of e2$ to the reference a2$ (and declares what the
            'evaluation needs); the QIR for it comes from the IrRhs* state set here.
            'method: 0 evaluate e$ to the reference's type
            '        1 only check the reference (the value comes from elsewhere; e2$ is not used)
            a$ = a2$: typ = typ2: e$ = e2$
            IF method <> 1 THEN e$ = fixoperationorder$(e$)
            IF Error_Happened THEN EXIT SUB
            tl$ = tlayout$
            IrRhsState = ""
            IF method <> 1 THEN IrRhsSrc = e2$: IrRhsFixed = e$: IrRhsLayout = tl$: IrRhsState = IrSymState$

            'retrieve ID
            i = INSTR(a$, sp3)
            IF i THEN
                idnumber = VAL(LEFT$(a$, i - 1)): a$ = RIGHT$(a$, LEN(a$) - i)
            ELSE
                idnumber = VAL(a$)
            END IF
            getid idnumber
            IF Error_Happened THEN EXIT SUB

            'UDT?
            IF typ AND ISUDT THEN
                u = VAL(a$)
                i = INSTR(a$, sp3): a$ = RIGHT$(a$, LEN(a$) - i): E = VAL(a$)

                IF E <> 0 AND u = 1 THEN 'Setting _MEM type elements is not allowed!
                Give_Error "Cannot set read-only element of _MEM TYPE": EXIT SUB
            END IF

            IF E = 0 THEN
                'the whole UDT: the right side must be the same type
                IF method <> 0 THEN Give_Error "Unexpected internal code reference to UDT": EXIT SUB
                lhsscope$ = scope$
                e$ = evaluate(e$, t2)
                IF Error_Happened THEN EXIT SUB
                IF (t2 AND ISUDT) = 0 THEN Give_Error "Expected = similar user defined type": EXIT SUB

                IF (t2 AND ISREFERENCE) = 0 THEN
                    e2 = 0: u2 = t2 AND 511
                ELSE
                    idnumber2 = VAL(e$)
                    getid idnumber2
                    IF Error_Happened THEN EXIT SUB
                    i = INSTR(e$, sp3): e$ = RIGHT$(e$, LEN(e$) - i): u2 = VAL(e$)
                    i = INSTR(e$, sp3): e$ = RIGHT$(e$, LEN(e$) - i): e2 = VAL(e$)
                END IF
                IF u <> u2 OR e2 <> 0 THEN Give_Error "Expected = similar user defined type": EXIT SUB
                tlayout$ = tl$
                EXIT SUB
            END IF 'e=0

            IF typ AND ISOFFSETINBITS THEN Give_Error "Cannot resolve bit-length variables inside user defined types": EXIT SUB
            IF typ AND ISSTRING THEN
                IF method = 0 THEN e$ = evaluatetotyp(e$, STRINGTYPE - ISPOINTER)
                IF Error_Happened THEN EXIT SUB
            ELSE
                typ = typ - ISUDT - ISREFERENCE - ISPOINTER
                IF typ AND ISARRAY THEN typ = typ - ISARRAY
                IF method = 0 THEN e$ = evaluatetotyp(e$, typ)
                IF Error_Happened THEN EXIT SUB
            END IF
            tlayout$ = tl$
            EXIT SUB
        END IF

        'array?
        IF id.arraytype THEN
            typ = typ - ISPOINTER - ISREFERENCE 'typ now looks like a regular value
            IF (typ AND ISSTRING) = 0 AND (typ AND ISOFFSETINBITS) = 0 THEN
                'a numeric element must be one of the stored sizes
                b = typ AND 511: ok = 0
                IF typ AND ISFLOAT THEN
                    IF b = 32 OR b = 64 OR b = 256 THEN ok = 1
                ELSE
                    IF b = 8 OR b = 16 OR b = 32 OR b = 64 THEN ok = 1
                    IF typ AND ISOFFSET THEN ok = 1
                END IF
                IF ok = 0 THEN Give_Error "Unsupported array element type": EXIT SUB
            END IF
            IF method = 0 THEN
                e$ = evaluatetotyp(e$, typ)
                IF Error_Happened THEN EXIT SUB
            END IF
            tlayout$ = tl$
            EXIT SUB
        END IF 'array

        'variable?
        IF id.t THEN
            t = id.t
            'remove irrelavant flags
            IF (t AND ISINCONVENTIONALMEMORY) THEN t = t - ISINCONVENTIONALMEMORY
            typ = t
            IF method = 0 THEN
                IF (t AND ISSTRING) THEN
                    e$ = evaluatetotyp(e$, ISSTRING)
                ELSEIF (t AND ISOFFSETINBITS) THEN
                    IF (t AND ISUNSIGNED) THEN e$ = evaluatetotyp(e$, 64& + ISUNSIGNED) ELSE e$ = evaluatetotyp(e$, 64&)
                ELSE
                    e$ = evaluatetotyp(e$, t - ISPOINTER)
                END IF
                IF Error_Happened THEN EXIT SUB
            END IF
            tlayout$ = tl$
            EXIT SUB
        END IF 'variable

        tlayout$ = tl$
    END SUB

