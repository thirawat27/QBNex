' Built-in statements with a syntax of their own (inside sub_call.bas) (part of qbnex.bas)

IF firstelement$ = "CLOSE" OR firstelement$ = "RESET" THEN
    IF firstelement$ = "RESET" THEN
        IF n > 1 THEN a$ = "Syntax error - RESET takes no parameters": GOTO errmes
        l$ = SCase$("Reset")
    ELSE
        l$ = SCase$("Close")
    END IF

    IF n = 1 THEN
    ELSE
        l$ = l$ + sp
        B = 0
        s = 0
        a3$ = ""
        FOR x = 2 TO n
            a2$ = getelement$(ca$, x)
            IF a2$ = "(" THEN B = B + 1
            IF a2$ = ")" THEN B = B - 1
            IF a2$ = "#" AND B = 0 THEN
                IF s = 0 THEN s = 1 ELSE a$ = "Unexpected #": GOTO errmes
                l$ = l$ + "#" + sp2
                GOTO closenexta
            END IF

            IF a2$ = "," AND B = 0 THEN
                IF s = 2 THEN
                    e$ = fixoperationorder$(a3$)
                    IF Error_Happened THEN GOTO errmes
                    l$ = l$ + tlayout$ + sp2 + "," + sp
                    e$ = evaluatetotyp(e$, 64&)
                    IF Error_Happened THEN GOTO errmes
                    a3$ = ""
                    s = 0
                    GOTO closenexta
                ELSE
                    a$ = "Expected expression before ,": GOTO errmes
                END IF
            END IF

            s = 2
            IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$

            closenexta:
        NEXT

        IF s = 2 THEN
            e$ = fixoperationorder$(a3$)
            IF Error_Happened THEN GOTO errmes
            l$ = l$ + tlayout$
            e$ = evaluatetotyp(e$, 64&)
            IF Error_Happened THEN GOTO errmes
        ELSE
            l$ = LEFT$(l$, LEN(l$) - 1)
        END IF

    END IF
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    GOTO finishedline
END IF 'close


'data, restore, read
IF firstelement$ = "READ" THEN 'file input
xread ca$, n
IF Error_Happened THEN GOTO errmes
'note: layout done in xread sub
GOTO finishedline
END IF 'read


lineinput = 0
IF n >= 2 THEN
    IF firstelement$ = "LINE" AND secondelement$ = "INPUT" THEN
        lineinput = 1
        a$ = RIGHT$(a$, LEN(a$) - 5): ca$ = RIGHT$(ca$, LEN(ca$) - 5): n = n - 1 'remove "LINE"
        firstelement$ = "INPUT"
    END IF
END IF

IF firstelement$ = "INPUT" THEN 'file input
IF n > 1 THEN
    IF getelement$(a$, 2) = "#" THEN
        l$ = SCase$("Input") + sp + "#": IF lineinput THEN l$ = SCase$("Line") + sp + l$

        u$ = str2$(uniquenumber)
        'which file?
        IF n = 2 THEN a$ = "Expected # ... , ...": GOTO errmes
        a3$ = ""
        B = 0
        FOR i = 3 TO n
            a2$ = getelement$(ca$, i)
            IF a2$ = "(" THEN B = B + 1
            IF a2$ = ")" THEN B = B - 1
            IF a2$ = "," AND B = 0 THEN
                IF a3$ = "" THEN a$ = "Expected # ... , ...": GOTO errmes
                GOTO inputgotfn
            END IF
            IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
        NEXT
        inputgotfn:
        e$ = fixoperationorder$(a3$)
        IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp2 + tlayout$
        e$ = evaluatetotyp(e$, 64&)
        IF Error_Happened THEN GOTO errmes
        i = i + 1
        IF i > n THEN a$ = "Expected , ...": GOTO errmes
        a3$ = ""
        B = 0
        FOR i = i TO n
            a2$ = getelement$(ca$, i)
            IF a2$ = "(" THEN B = B + 1
            IF a2$ = ")" THEN B = B - 1
            IF i = n THEN
                IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
                a2$ = ",": B = 0
            END IF
            IF a2$ = "," AND B = 0 THEN
                IF a3$ = "" THEN a$ = "Expected , ...": GOTO errmes
                e$ = fixoperationorder$(a3$)
                IF Error_Happened THEN GOTO errmes
                l$ = l$ + sp2 + "," + sp + tlayout$
                e$ = evaluate(e$, t)
                IF Error_Happened THEN GOTO errmes
                IF (t AND ISREFERENCE) = 0 THEN a$ = "Expected variable-name": GOTO errmes
                IF (t AND ISSTRING) THEN
                    e$ = refer(e$, t, 0)
                    IF Error_Happened THEN GOTO errmes
                ELSE
                    IF lineinput THEN a$ = "Expected string-variable": GOTO errmes

                    'numeric variable: setrefer checks the target (the value comes from the runtime)
                    setrefer e$, t, "", 1
                    IF Error_Happened THEN GOTO errmes
                END IF
                IF i = n THEN EXIT FOR
                IF lineinput THEN a$ = "Too many variables": GOTO errmes
                a3$ = "": a2$ = ""
            END IF
            IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
        NEXT
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    END IF
END IF
END IF 'input#


IF firstelement$ = "INPUT" THEN
    l$ = SCase$("Input"): IF lineinput THEN l$ = SCase$("Line") + sp + l$
    commaneeded = 0
    i = 2

    IF getelement$(a$, i) = ";" THEN i = i + 1: l$ = l$ + sp + ";"

    a2$ = getelement$(ca$, i)
    IF LEFT$(a2$, 1) = CHR$(34) THEN
        e$ = fixoperationorder$(a2$): l$ = l$ + sp + tlayout$
        IF Error_Happened THEN GOTO errmes
        i = i + 1
        'MUST be followed by a ; or ,
        a2$ = getelement$(ca$, i)
        i = i + 1
        l$ = l$ + sp2 + a2$
        IF a2$ = ";" THEN
            IF lineinput THEN GOTO finishedpromptstring
            GOTO finishedpromptstring
        END IF
        IF a2$ = "," THEN
            GOTO finishedpromptstring
        END IF
        a$ = "Syntax error - Reference: INPUT [;] " + CHR$(34) + "[Question or statement text]" + CHR$(34) + "{,|;} variable[, ...] or INPUT ; variable[, ...]": GOTO errmes
    END IF
    'there was no promptstring, so print a ?
    finishedpromptstring:
    numvar = 0
    FOR i = i TO n
        IF commaneeded = 1 THEN
            a2$ = getelement$(ca$, i)
            IF a2$ <> "," THEN a$ = "Syntax error - comma expected": GOTO errmes
        ELSE

            B = 0
            e$ = ""
            FOR i2 = i TO n
                e2$ = getelement$(ca$, i2)
                IF e2$ = "(" THEN B = B + 1
                IF e2$ = ")" THEN B = B - 1
                IF e2$ = "," AND B = 0 THEN i2 = i2 - 1: EXIT FOR
                e$ = e$ + sp + e2$
            NEXT
            i = i2: IF i > n THEN i = n
            IF e$ = "" THEN a$ = "Expected variable": GOTO errmes
            e$ = RIGHT$(e$, LEN(e$) - 1)
            e$ = fixoperationorder$(e$)
            IF Error_Happened THEN GOTO errmes
            l$ = l$ + sp + tlayout$: IF i <> n THEN l$ = l$ + sp2 + ","
            e$ = evaluate(e$, t)
            IF Error_Happened THEN GOTO errmes
            IF (t AND ISREFERENCE) = 0 THEN a$ = "Expected variable": GOTO errmes

            IF (t AND ISSTRING) THEN
                e$ = refer(e$, t, 0)
                IF Error_Happened THEN GOTO errmes
                numvar = numvar + 1
                GOTO gotinputvar
            END IF

            IF lineinput THEN a$ = "Expected string variable": GOTO errmes
            IF (t AND ISARRAY) THEN
                IF (t AND ISOFFSETINBITS) THEN
                    a$ = "INPUT cannot handle BIT array elements": GOTO errmes
                END IF
            END IF
            e$ = refer(e$, t, 0)
            IF Error_Happened THEN GOTO errmes

            'assume it is a regular variable
            numvar = numvar + 1
            GOTO gotinputvar

        END IF
        gotinputvar:
        commaneeded = commaneeded + 1: IF commaneeded = 2 THEN commaneeded = 0
    NEXT
    IF numvar = 0 THEN a$ = "Syntax error - Reference: INPUT [;] " + CHR$(34) + "[Question or statement text]" + CHR$(34) + "{,|;} variable[, ...] or INPUT ; variable[, ...]": GOTO errmes
    IF lineinput = 1 AND numvar > 1 THEN a$ = "Too many variables": GOTO errmes
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    GOTO finishedline
END IF


IF firstelement$ = "WRITE" THEN 'file write
IF n > 1 THEN
    IF getelement$(a$, 2) = "#" THEN
        xfilewrite ca$, n
        IF Error_Happened THEN GOTO errmes
        GOTO finishedline
    END IF '#
END IF 'n>1
END IF '"write"

IF firstelement$ = "WRITE" THEN 'write
xwrite ca$, n
IF Error_Happened THEN GOTO errmes
GOTO finishedline
END IF '"write"

IF firstelement$ = "PRINT" THEN 'file print
IF n > 1 THEN
    IF getelement$(a$, 2) = "#" THEN
        xfileprint a$, ca$, n
        IF Error_Happened THEN GOTO errmes
        l$ = tlayout$
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    END IF '#
END IF 'n>1
END IF '"print"

IF firstelement$ = "PRINT" OR firstelement$ = "LPRINT" THEN
    IF secondelement$ <> "USING" THEN 'check to see if we need to auto-add semicolons
    elementon = 2
    redosemi:
    FOR i = elementon TO n - 1
        nextchar$ = getelement$(a$, i + 1)
        temp1$ = getelement$(a$, i)
        'no implied ; next to a relational/logical operator: PRINT a$ < "K", PRINT "abc" = "abc"
        IF INSTR(" = < > <> <= >= => =< AND OR XOR EQV IMP MOD NOT ", " " + nextchar$ + " ") THEN GOTO redosemi_next
        IF INSTR(" = < > <> <= >= => =< AND OR XOR EQV IMP MOD NOT * / \ ^ ", " " + temp1$ + " ") THEN GOTO redosemi_next
        IF nextchar$ <> ";" AND nextchar$ <> "," AND nextchar$ <> "+" AND nextchar$ <> ")" THEN
            beginpoint = INSTR(beginpoint, temp1$, CHR$(34))
            endpoint = INSTR(beginpoint + 1, temp1$, CHR$(34) + ",")
            IF beginpoint <> 0 AND endpoint <> 0 THEN 'if we have both positions
            'Quote without semicolon check (like PRINT "abc"123)
            textlength = endpoint - beginpoint - 1
            textvalue$ = MID$(temp1$, endpoint + 2, LEN(LTRIM$(STR$(textlength))))
            IF VAL(textvalue$) = textlength THEN
                insertelements a$, i, ";"
                insertelements ca$, i, ";"
                n = n + 1
                elementon = i + 2 'just a easy way to reduce redundant calls to the routine
                GOTO redosemi
            END IF
        END IF
        IF temp1$ <> "USING" THEN
            IF LEFT$(LTRIM$(nextchar$), 1) = CHR$(34) THEN
                IF temp1$ <> ";" AND temp1$ <> "," AND temp1$ <> "+" AND temp1$ <> "(" THEN
                    insertelements a$, i, ";"
                    insertelements ca$, i, ";"
                    n = n + 1
                    elementon = i + 2 'just a easy way to reduce redundant calls to the routine
                    GOTO redosemi
                END IF
            END IF
        END IF
    END IF
    redosemi_next:
NEXT
END IF

xprint a$, ca$, n
IF Error_Happened THEN GOTO errmes
l$ = tlayout$
layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
GOTO finishedline
END IF


IF firstelement$ = "CLEAR" THEN
    IF subfunc$ <> "" THEN a$ = "CLEAR cannot be used inside a SUB/FUNCTION": GOTO errmes
END IF

'LSET/RSET
IF firstelement$ = "LSET" OR firstelement$ = "RSET" THEN
    IF n = 1 THEN a$ = "Expected " + firstelement$ + " ...": GOTO errmes
    IF firstelement$ = "LSET" THEN l$ = SCase$("LSet") ELSE l$ = SCase$("RSet")
    dest$ = ""
    source$ = ""
    part = 1
    i = 2
    a3$ = ""
    B = 0
    DO
        IF i > n THEN
            IF part <> 2 OR a3$ = "" THEN a$ = "Expected LSET/RSET stringvariable=string": GOTO errmes
            source$ = a3$
            EXIT DO
        END IF
        a2$ = getelement$(ca$, i)
        IF a2$ = "(" THEN B = B + 1
        IF a2$ = ")" THEN B = B - 1
        IF a2$ = "=" AND B = 0 THEN
            IF part = 1 THEN dest$ = a3$: part = 2: a3$ = "": GOTO lrsetgotpart
        END IF
        IF LEN(a3$) THEN a3$ = a3$ + sp + a2$ ELSE a3$ = a2$
        lrsetgotpart:
        i = i + 1
    LOOP
    IF dest$ = "" THEN a$ = "Expected LSET/RSET stringvariable=string": GOTO errmes
    'check if it is a valid source string
    f$ = fixoperationorder$(dest$)
    IF Error_Happened THEN GOTO errmes
    l$ = l$ + sp + tlayout$ + sp + "="
    e$ = evaluate(f$, sourcetyp)
    IF Error_Happened THEN GOTO errmes
    IF LSetRecord&(e$, sourcetyp) THEN
        'record = record (QBasic): the bytes of the source TYPE, aligned and padded with spaces
        IF udtxvariable(LSetRecord&(e$, sourcetyp)) THEN a$ = "LSET/RSET cannot copy a TYPE that has a variable-length STRING field": GOTO errmes
        source$ = fixoperationorder$(source$)
        IF Error_Happened THEN GOTO errmes
        l$ = l$ + sp + tlayout$
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        e$ = evaluate(source$, sourcetyp)
        IF Error_Happened THEN GOTO errmes
        IF LSetRecord&(e$, sourcetyp) = 0 THEN a$ = "LSET/RSET of a TYPE variable expects a TYPE variable after =": GOTO errmes
        IF udtxvariable(LSetRecord&(e$, sourcetyp)) THEN a$ = "LSET/RSET cannot copy a TYPE that has a variable-length STRING field": GOTO errmes
        GOTO finishedline
    END IF
    IF (sourcetyp AND ISREFERENCE) = 0 OR (sourcetyp AND ISSTRING) = 0 THEN a$ = "LSET/RSET expects a string variable/array-element as its first argument": GOTO errmes
    dest$ = evaluatetotyp(f$, ISSTRING)
    IF Error_Happened THEN GOTO errmes
    source$ = fixoperationorder$(source$)
    IF Error_Happened THEN GOTO errmes
    l$ = l$ + sp + tlayout$
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    source$ = evaluatetotyp(source$, ISSTRING)
    IF Error_Happened THEN GOTO errmes
    GOTO finishedline
END IF

'SWAP
IF firstelement$ = "SWAP" THEN
    IF n < 4 THEN a$ = "Expected SWAP ... , ...": GOTO errmes
    B = 0
    ele = 1
    e1$ = ""
    e2$ = ""
    FOR i = 2 TO n
        e$ = getelement$(ca$, i)
        IF e$ = "(" THEN B = B + 1
        IF e$ = ")" THEN B = B - 1
        IF e$ = "," AND B = 0 THEN
            IF ele = 2 THEN a$ = "Expected SWAP ... , ...": GOTO errmes
            ele = 2
        ELSE
            IF ele = 1 THEN e1$ = e1$ + sp + e$ ELSE e2$ = e2$ + sp + e$
        END IF
    NEXT
    IF e2$ = "" THEN a$ = "Expected SWAP ... , ...": GOTO errmes
    e1$ = RIGHT$(e1$, LEN(e1$) - 1): e2$ = RIGHT$(e2$, LEN(e2$) - 1)

    e1$ = fixoperationorder(e1$)
    IF Error_Happened THEN GOTO errmes
    e1l$ = tlayout$
    e2$ = fixoperationorder(e2$)
    IF Error_Happened THEN GOTO errmes
    e2l$ = tlayout$
    e1$ = evaluate(e1$, e1typ): e2$ = evaluate(e2$, e2typ)
    IF Error_Happened THEN GOTO errmes
    IF (e1typ AND ISREFERENCE) = 0 OR (e2typ AND ISREFERENCE) = 0 THEN a$ = "Expected variable": GOTO errmes

    layoutdone = 1
    l$ = SCase$("Swap") + sp + e1l$ + sp2 + "," + sp + e2l$
    IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$

    'swap strings?
    IF (e1typ AND ISSTRING) THEN
        IF (e2typ AND ISSTRING) = 0 THEN a$ = "Type mismatch": GOTO errmes
        e1$ = refer(e1$, e1typ, 0): e2$ = refer(e2$, e2typ, 0)
        IF Error_Happened THEN GOTO errmes
        GOTO finishedline
    END IF

    'swap UDT?
    'note: entire UDTs, unlike thier elements cannot be swapped like standard variables
    '      as UDT sizes may vary, and to avoid a malloc operation, QBNex should allocate a buffer
    '      in global.txt for the purpose of swapping each UDT type

    IF e1typ AND ISUDT THEN
        a$ = e1$
        'retrieve ID
        i = INSTR(a$, sp3)
        IF i THEN
            idnumber = VAL(LEFT$(a$, i - 1)): a$ = RIGHT$(a$, LEN(a$) - i)
            getid idnumber
            IF Error_Happened THEN GOTO errmes
            u = VAL(a$)
            i = INSTR(a$, sp3): a$ = RIGHT$(a$, LEN(a$) - i): E = VAL(a$)
            i = INSTR(a$, sp3): o$ = RIGHT$(a$, LEN(a$) - i)
            n$ = "UDT_" + RTRIM$(id.n): IF id.t = 0 THEN n$ = "ARRAY_" + n$ + "[0]"
            IF E = 0 THEN 'not an element of UDT u
            lhsscope$ = scope$
            e$ = e2$: t2 = e2typ
            IF (t2 AND ISUDT) = 0 THEN a$ = "Expected SWAP with similar user defined type": GOTO errmes
            idnumber2 = VAL(e$)
            getid idnumber2
            IF Error_Happened THEN GOTO errmes
            n2$ = "UDT_" + RTRIM$(id.n): IF id.t = 0 THEN n2$ = "ARRAY_" + n2$ + "[0]"
            i = INSTR(e$, sp3): e$ = RIGHT$(e$, LEN(e$) - i): u2 = VAL(e$)
            i = INSTR(e$, sp3): e$ = RIGHT$(e$, LEN(e$) - i): e2 = VAL(e$)

            i = INSTR(e$, sp3): o2$ = RIGHT$(e$, LEN(e$) - i)
            'WARNING: u2 may need minor modifications based on e to see if they are the same
            IF u <> u2 OR e2 <> 0 THEN a$ = "Expected SWAP with similar user defined type": GOTO errmes
            GOTO finishedline
        END IF 'e=0
    END IF 'i
END IF 'isudt

'cull irrelavent flags to make comparison possible
e1typc = e1typ
IF e1typc AND ISPOINTER THEN e1typc = e1typc - ISPOINTER
IF e1typc AND ISINCONVENTIONALMEMORY THEN e1typc = e1typc - ISINCONVENTIONALMEMORY
IF e1typc AND ISARRAY THEN e1typc = e1typc - ISARRAY
IF e1typc AND ISUNSIGNED THEN e1typc = e1typc - ISUNSIGNED
IF e1typc AND ISUDT THEN e1typc = e1typc - ISUDT
e2typc = e2typ
IF e2typc AND ISPOINTER THEN e2typc = e2typc - ISPOINTER
IF e2typc AND ISINCONVENTIONALMEMORY THEN e2typc = e2typc - ISINCONVENTIONALMEMORY
IF e2typc AND ISARRAY THEN e2typc = e2typc - ISARRAY
IF e2typc AND ISUNSIGNED THEN e2typc = e2typc - ISUNSIGNED
IF e2typc AND ISUDT THEN e2typc = e2typc - ISUDT
IF e1typc <> e2typc THEN a$ = "Type mismatch": GOTO errmes
t = e1typ
IF t AND ISOFFSETINBITS THEN a$ = "Cannot SWAP bit-length variables": GOTO errmes
B = t AND 511
t$ = str2$(B): IF B > 64 THEN t$ = "float80"
e1$ = refer(e1$, e1typ, 0): e2$ = refer(e2$, e2typ, 0)
IF Error_Happened THEN GOTO errmes
GOTO finishedline
END IF

IF firstelement$ = "OPTION" THEN
    IF optionexplicit = 0 THEN e$ = " or OPTION " + qbnexprefix$ + "EXPLICIT" ELSE e$ = ""
    IF optionexplicitarray = 0 THEN e$ = e$ + " or OPTION " + qbnexprefix$ + "EXPLICITARRAY"
    IF n = 1 THEN a$ = "Expected OPTION BASE" + e$: GOTO errmes
    e$ = getelement$(a$, 2)
    SELECT CASE e$
    CASE "BASE"
        l$ = getelement$(a$, 3)
        IF l$ <> "0" AND l$ <> "1" THEN a$ = "Expected OPTION BASE 0 or 1": GOTO errmes
        IF l$ = "1" THEN optionbase = 1 ELSE optionbase = 0
        l$ = SCase$("Option" + sp + "Base") + sp + l$
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    CASE "EXPLICIT", "_EXPLICIT"
        IF e$ = "EXPLICIT" AND qbnexprefix$ = "_" THEN
            IF optionexplicit = 0 THEN e$ = " or OPTION " + qbnexprefix$ + "EXPLICIT" ELSE e$ = ""
            IF optionexplicitarray = 0 THEN e$ = e$ + " or OPTION " + qbnexprefix$ + "EXPLICITARRAY"
            a$ = "Expected OPTION BASE" + e$: GOTO errmes
        END IF

        opex_desiredState = -1
        IF optionexplicit = 0 THEN
            IF opex_recompileAttempts = 0 THEN
                opex_recompileAttempts = opex_recompileAttempts + 1
                GOTO do_recompile
            END IF
        END IF

        l$ = SCase$("Option") + sp
        IF e$ = "EXPLICIT" THEN l$ = l$ + SCase$("Explicit") ELSE l$ = l$ + SCase$("_Explicit")
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    CASE "EXPLICITARRAY", "_EXPLICITARRAY"
        IF e$ = "EXPLICITARRAY" AND qbnexprefix$ = "_" THEN
            IF optionexplicit = 0 THEN e$ = " or OPTION " + qbnexprefix$ + "EXPLICIT" ELSE e$ = ""
            IF optionexplicitarray = 0 THEN e$ = e$ + " or OPTION " + qbnexprefix$ + "EXPLICITARRAY"
            a$ = "Expected OPTION BASE" + e$: GOTO errmes
        END IF

        opexarray_desiredState = -1
        IF optionexplicitarray = 0 THEN
            IF opexarray_recompileAttempts = 0 THEN
                opexarray_recompileAttempts = opexarray_recompileAttempts + 1
                GOTO do_recompile
            END IF
        END IF

        l$ = SCase$("Option") + sp
        IF e$ = "EXPLICITARRAY" THEN l$ = l$ + SCase$("ExplicitArray") ELSE l$ = l$ + SCase$("_ExplicitArray")
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
        GOTO finishedline
    CASE ELSE
        IF optionexplicit = 0 THEN e$ = " or OPTION " + qbnexprefix$ + "EXPLICIT" ELSE e$ = ""
        IF optionexplicitarray = 0 THEN e$ = e$ + " or OPTION " + qbnexprefix$ + "EXPLICITARRAY"
        a$ = "Expected OPTION BASE" + e$: GOTO errmes
    END SELECT
END IF

