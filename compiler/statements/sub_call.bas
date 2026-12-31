' A statement that is the name of a SUB, built-in or of the program (part of qbnex.bas)

'sub?
IF n >= 1 THEN

    IF firstelement$ = "?" THEN firstelement$ = "PRINT"

    findidsecondarg = "": IF n >= 2 THEN findidsecondarg = getelement$(a$, 2)
    try = findid(firstelement$)
    IF Error_Happened THEN GOTO errmes
    DO WHILE try
        IF id.subfunc = 2 THEN

            'check symbol
            s$ = removesymbol$(firstelement$ + "")
            IF Error_Happened THEN GOTO errmes
            IF ASC(id.musthave) = 36 THEN '="$"
                IF s$ <> "$" THEN GOTO notsubcall 'missing musthave "$"
            ELSE
                IF LEN(s$) THEN GOTO notsubcall 'unrequired symbol added
            END IF
            'check for variable assignment
            IF n > 1 THEN
                IF ASC(id.specialformat) <> 61 THEN '<>"="
                    IF ASC(getelement$(a$, 2)) = 61 THEN GOTO notsubcall 'assignment, not sub call
                END IF
            END IF
            'check for array assignment
            IF n > 2 THEN
                IF firstelement$ <> "PRINT" AND firstelement$ <> "LPRINT" THEN
                    IF getelement$(a$, 2) = "(" THEN
                        B = 1
                        FOR i = 3 TO n
                            e$ = getelement$(a$, i)
                            IF e$ = "(" THEN B = B + 1
                            IF e$ = ")" THEN
                                B = B - 1
                                IF B = 0 THEN
                                    IF i = n THEN EXIT FOR
                                    IF getelement$(a$, i + 1) = "=" THEN GOTO notsubcall
                                END IF
                            END IF
                        NEXT
                    END IF
                END IF
            END IF


            'generate error on driect _GL call
            IF firstelement$ = "_GL" THEN
                a$ = "Cannot call SUB _GL directly": GOTO errmes
            END IF

            IF firstelement$ = "OPEN" THEN
                'gwbasic or qbasic version?
                B = 0
                FOR x = 2 TO n
                    a2$ = getelement$(a$, x)
                    IF a2$ = "(" THEN B = B + 1
                    IF a2$ = ")" THEN B = B - 1
                    IF a2$ = "FOR" OR a2$ = "AS" THEN EXIT FOR 'qb style open verified
                    IF B = 0 AND a2$ = "," THEN 'the gwbasic version includes a comma after the first string expression
                        findanotherid = 1
                        try = findid(firstelement$) 'id of sub_open_gwbasic
                        IF Error_Happened THEN GOTO errmes
                        EXIT FOR
                    END IF
                NEXT
            END IF


            'IF findid(firstelement$) THEN
            'IF id.subfunc = 2 THEN


            '$INCLUDE:'builtin_statements.bas'

            'any other "unique" subs can be processed above

            id2 = id

            targetid = currentid

            IF AutoConsoleOnlyEligible THEN
                IF RequiresGuiCore%(commandname$(id2)) THEN IrNeedsWindow
            END IF

            IF RTRIM$(id2.callname) = "sub_stub" THEN a$ = "Command not implemented": GOTO errmes

            IF n > 1 THEN
                IF id2.args = 0 THEN a$ = "SUB does not require any arguments": GOTO errmes
            END IF


            seperateargs_error = 0
            passedneeded = seperateargs(getelements(a$, 2, n), getelements(ca$, 2, n), passed&)
            IF seperateargs_error THEN a$ = seperateargs_error_message: GOTO errmes

            'backup args to local string array space before calling evaluate
            FOR i = 1 TO id2.args
                separgs_local$(i) = separgs$(i)
            NEXT


            fieldcall = 0
            'GET/PUT field exception
            IF RTRIM$(id2.callname) = "sub_get" OR RTRIM$(id2.callname) = "sub_put" THEN
                IF passed AND 2 THEN
                    'regular GET/PUT call with variable provided
                    passed = passed - 2 'for complience with existing methods, remove 'passed' flag for the passing of a variable
                ELSE
                    'FIELD GET/PUT call with variable omited
                    IF RTRIM$(id2.callname) = "sub_get" THEN fieldcall = 1 ELSE fieldcall = 2
                END IF
            END IF 'field exception

            FOR i = 1 TO id2.args
                targettyp = CVL(MID$(id2.arg, -3 + i * 4, 4))

                '---better sub syntax checking begins here---


                IF targettyp = -3 THEN
                    IF separgs_local$(i) = "N-LL" THEN a$ = "Expected array name": GOTO errmes
                    'names of numeric arrays have ( ) automatically appended (nothing else)
                    e$ = separgs_local$(i)

                    IF INSTR(e$, sp) = 0 THEN 'one element only
                        try_string$ = e$
                        try = findid(try_string$)
                        IF Error_Happened THEN GOTO errmes
                        DO
                            IF try THEN
                                IF id.arraytype THEN
                                    IF (id.arraytype AND ISSTRING) = 0 THEN
                                        e$ = e$ + sp + "(" + sp + ")"
                                        EXIT DO
                                    END IF
                                END IF
                                '---
                                try = findnextid&(try, try_string$)
                                IF Error_Happened THEN GOTO errmes
                            END IF 'if try
                            IF try = 0 THEN 'add symbol?
                                IF LEN(removesymbol$(try_string$)) = 0 THEN
                                    IF Error_Happened THEN GOTO errmes
                                    a = ASC(try_string$)
                                    IF a >= 97 AND a <= 122 THEN a = a - 32
                                    IF a = 95 THEN a = 91
                                    a = a - 64
                                    'only a name (A-Z or _) has a DEFtype suffix; a number written where the array belongs has none
                                    IF a >= 1 AND a <= 27 THEN
                                        IF LEN(defineextaz(a)) THEN try_string$ = try_string$ + defineextaz(a): try = findid(try_string$)
                                    END IF
                                    IF Error_Happened THEN GOTO errmes
                                END IF
                            END IF 'try=0
                        LOOP UNTIL try = 0
                    END IF 'one element only


                    e$ = fixoperationorder$(e$)
                    IF Error_Happened THEN GOTO errmes
                    e$ = evaluatetotyp(e$, -2)
                    IF Error_Happened THEN GOTO errmes
                    GOTO sete
                END IF '-3


                IF targettyp = -2 THEN
                    e$ = fixoperationorder$(e$)
                    IF Error_Happened THEN GOTO errmes
                    e$ = evaluatetotyp(e$, -2)
                    IF Error_Happened THEN GOTO errmes
                    GOTO sete
                END IF '-2

                IF targettyp = -4 THEN

                    IF fieldcall THEN
                        i = id2.args + 1
                        EXIT FOR
                    END IF

                    IF separgs_local$(i) = "N-LL" THEN a$ = "Expected variable name/array element": GOTO errmes
                    e$ = fixoperationorder$(separgs_local$(i))
                    IF Error_Happened THEN GOTO errmes

                    'GET/PUT RANDOM-ACCESS override
                    IF firstelement$ = "GET" OR firstelement$ = "PUT" THEN
                        e2$ = e$ 'backup
                        e$ = evaluate(e$, sourcetyp)
                        IF Error_Happened THEN GOTO errmes
                        IF (sourcetyp AND ISSTRING) THEN
                            IF (sourcetyp AND ISFIXEDLENGTH) = 0 THEN
                                'GET into a variable-length string takes the string itself; PUT falls through,
                                'except for a whole array, which both take element by element
                                IF firstelement$ = "GET" OR ((sourcetyp AND ISARRAY) <> 0 AND RIGHT$(e$, 2) = sp3 + "0") THEN
                                    e$ = refer(e$, sourcetyp, 0)
                                    IF Error_Happened THEN GOTO errmes
                                    GOTO sete
                                END IF
                            END IF
                        END IF
                        e$ = e2$ 'restore
                    END IF 'override

                    e$ = evaluatetotyp(e$, -4)
                    IF Error_Happened THEN GOTO errmes
                    GOTO sete
                END IF '-4

                IF separgs_local$(i) <> "N-LL" THEN 'an omitted argument needs no checks

                    e2$ = fixoperationorder$(separgs_local$(i))
                    IF Error_Happened THEN GOTO errmes

                    e$ = evaluate(e2$, sourcetyp)
                    IF Error_Happened THEN GOTO errmes

                    IF sourcetyp AND ISOFFSET THEN
                        IF (targettyp AND ISOFFSET) = 0 THEN
                            IF id2.internal_subfunc = 0 THEN a$ = "Cannot convert _OFFSET type to other types": GOTO errmes
                        END IF
                    END IF

                    IF RTRIM$(id2.callname) = "sub_paint" THEN
                        IF i = 3 THEN
                            IF (sourcetyp AND ISSTRING) THEN
                                targettyp = ISSTRING
                            END IF
                        END IF
                    END IF

                    IF LEFT$(separgs_local$(i), 2) = "(" + sp THEN dereference = 1 ELSE dereference = 0

                    IF (targettyp AND ISPOINTER) <> 0 AND dereference = 0 THEN
                        passed_byref = passbyreference("sub", id2, targetid, i, targettyp, e$, sourcetyp)
                        IF Error_Happened THEN GOTO errmes
                        IF passed_byref THEN GOTO sete
                    END IF

                    passbyvalue "sub", id2.n, i, id2.args, targettyp, 0, e$, sourcetyp
                    IF Error_Happened THEN GOTO errmes

                END IF 'not "NULL"

sete:
            NEXT

            FOR i = 1 TO id2.args: IrArgs(i) = separgs_local$(i): NEXT
            IrSubCall targetid, id2.args, passed&

            GOTO finishedline


        END IF

        IF try = 2 AND n >= 2 THEN findidsecondarg = getelement$(a$, 2)
        try = findnextid&(try, firstelement$)
        IF Error_Happened THEN GOTO errmes
    LOOP

END IF

