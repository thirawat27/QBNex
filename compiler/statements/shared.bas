' SHARED in a procedure (part of qbnex.bas)

'SHARED (SUB)
IF n >= 1 THEN
    IF firstelement$ = "SHARED" THEN
        IF n = 1 THEN a$ = "Expected SHARED ...": GOTO errmes
        i = 2
        IF subfuncn = 0 THEN a$ = "SHARED must be used within a SUB/FUNCTION": GOTO errmes


        subfuncshr:

        'get variable name
        n$ = getelement$(ca$, i): i = i + 1

        IF n$ = "" THEN a$ = "Expected SHARED variable-name or SHARED AS type variable-list": GOTO errmes

        IF UCASE$(n$) <> "AS" THEN
            'traditional dim syntax for SHARED
            newSharedSyntax = 0
            s$ = removesymbol(n$)
            IF Error_Happened THEN GOTO errmes

            'array?
            a = 0
            IF getelement$(a$, i) = "(" THEN
                IF getelement$(a$, i + 1) <> ")" THEN a$ = "Expected ()": GOTO errmes
                i = i + 2
                a = 1
            END IF

            method = 1

            'specific type?
            t$ = ""
            ts$ = ""
            IF getelement$(a$, i) = "AS" THEN
                getshrtyp:
                i = i + 1
                t2$ = getelement$(a$, i)
                IF t2$ <> "," AND t2$ <> "" THEN
                    IF t$ = "" THEN t$ = t2$ ELSE t$ = t$ + " " + t2$
                    GOTO getshrtyp
                END IF
                IF t$ = "" THEN a$ = "Expected AS type": GOTO errmes

                GOSUB SharedType

            END IF 'as

            IF LEN(s$) <> 0 AND LEN(t$) <> 0 THEN a$ = "Expected symbol or AS type after variable name": GOTO errmes

            'no symbol of type specified, apply default
            IF s$ = "" AND t$ = "" THEN s$ = defaultsymbol$(n$)

            NormalSharedBlock:
            'switch to main module
            oldsubfunc$ = subfunc$
            subfunc$ = ""

            'use 'try' to locate the variable (if it already exists)
            n2$ = n$ + s$ + ts$ 'note: either ts$ or s$ will exist unless it is a UDT
            try = findid(n2$)
            IF Error_Happened THEN GOTO errmes
            DO WHILE try
                IF a THEN
                    'an array

                    IF id.arraytype THEN
                        IF LEN(t$) = 0 THEN GOTO shrfound
                        t2 = id.arraytype: t2size = id.tsize
                        IF t2 AND ISINCONVENTIONALMEMORY THEN t2 = t2 - ISINCONVENTIONALMEMORY
                        IF t2 AND ISPOINTER THEN t2 = t2 - ISPOINTER
                        IF t2 AND ISREFERENCE THEN t2 = t2 - ISREFERENCE
                        IF t = t2 AND tsize = t2size THEN GOTO shrfound
                    END IF

                ELSE
                    'not an array

                    IF id.t THEN
                        IF LEN(t$) = 0 THEN GOTO shrfound
                        t2 = id.t: t2size = id.tsize
                        IF t2 AND ISINCONVENTIONALMEMORY THEN t2 = t2 - ISINCONVENTIONALMEMORY
                        IF t2 AND ISPOINTER THEN t2 = t2 - ISPOINTER
                        IF t2 AND ISREFERENCE THEN t2 = t2 - ISREFERENCE


                        IF t = t2 AND tsize = t2size THEN GOTO shrfound
                    END IF

                END IF

                IF try = 2 THEN findanotherid = 1: try = findid(n2$) ELSE try = 0
                IF Error_Happened THEN GOTO errmes
            LOOP
            'unknown variable
            IF a THEN a$ = "Array '" + n$ + "' not defined": GOTO errmes
            'create variable
            IF LEN(s$) THEN typ$ = s$ ELSE typ$ = t$
            IF optionexplicit THEN a$ = "Variable '" + n$ + "' (" + symbol2fulltypename$(typ$) + ") not defined": GOTO errmes
            retval = dim2(n$, typ$, method, "")
            MarkVariableUsed createdVariable$
            IF Error_Happened THEN GOTO errmes
            'note: variable created!

            shrfound:
            IF (ids(currentid).share AND 2) = 0 THEN tempSharedIds$ = tempSharedIds$ + MKL$(currentid)
            ids(currentid).share = ids(currentid).share OR 2: idMarkGen = idMarkGen + 1 'set as temporarily shared

            'method must apply to the current sub/function regardless of how the variable was defined in 'main'
            lmay = LEN(RTRIM$(id.mayhave)): lmust = LEN(RTRIM$(id.musthave))
            IF lmay <> 0 OR lmust <> 0 THEN
                IF (method = 1 AND lmust = 0) OR (method = 0 AND lmay = 0) THEN
                    revertmaymusthaven = revertmaymusthaven + 1
                    revertmaymusthave(revertmaymusthaven) = currentid
                    SWAP ids(currentid).musthave, ids(currentid).mayhave
                END IF
            END IF

            'switch back to sub/func
            subfunc$ = oldsubfunc$

            IF newSharedSyntax THEN RETURN

            IF getelement$(a$, i) = "," THEN i = i + 1: GOTO subfuncshr
            IF getelement$(a$, i) <> "" THEN a$ = "Expected ,": GOTO errmes

            GOTO finishedline
        ELSE
            'new dim syntax for SHARED!
            i = i - 1 'relocate back to "AS"

            'estabilish the data type:
            t$ = ""
            ts$ = ""
            n$ = ""
            previousElement$ = ""
            getshrtyp2:
            i = i + 1
            t2$ = getelement$(a$, i)
            IF t2$ <> "," AND t2$ <> "(" AND t2$ <> "" THEN
                'get first variable name
                n$ = getelement$(ca$, i)

                IF LEN(previousElement$) THEN
                    IF t$ = "" THEN t$ = previousElement$ ELSE t$ = t$ + " " + previousElement$
                END IF
                previousElement$ = t2$
                GOTO getshrtyp2
            END IF
            IF t$ = "" THEN a$ = "Expected SHARED AS type variable-list or SHARED variable-name AS type": GOTO errmes

            GOSUB SharedType

            subfuncshr2:
            s$ = removesymbol(n$)
            IF Error_Happened THEN GOTO errmes
            IF s$ <> "" THEN
                a$ = "Cannot use type symbol with SHARED AS type variable-list (" + s$ + ")"
                GOTO errmes
            END IF

            'array?
            a = 0
            IF getelement$(a$, i) = "(" THEN
                IF getelement$(a$, i + 1) <> ")" THEN a$ = "Expected ()": GOTO errmes
                i = i + 2
                a = 1
            END IF

            newSharedSyntax = -1
            GOSUB NormalSharedBlock
            newSharedSyntax = 0

            IF getelement$(a$, i) = "," THEN
                i = i + 1

                'get next variable name
                n$ = getelement$(ca$, i): i = i + 1
                GOTO subfuncshr2
            END IF
            IF getelement$(a$, i) <> "" THEN a$ = "Expected ,": GOTO errmes

            GOTO finishedline

            SharedType:
            'the type t$ after AS: t and tsize, and its symbol ts$ (none for a TYPE)
            t = typname2typ(t$)
            IF Error_Happened THEN GOTO errmes
            IF t AND ISINCONVENTIONALMEMORY THEN t = t - ISINCONVENTIONALMEMORY
            IF t AND ISPOINTER THEN t = t - ISPOINTER
            IF t AND ISREFERENCE THEN t = t - ISREFERENCE
            tsize = typname2typsize
            method = 0
            IF (t AND ISUDT) = 0 THEN ts$ = type2symbol$(t$)
            IF Error_Happened THEN GOTO errmes
            RETURN
        END IF
    END IF
END IF

