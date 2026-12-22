' PRINT, WRITE and READ, to the screen and to files; GOSUB and ON ... GOTO (part of qbnex.bas)

    SUB xfileprint (a$, ca$, n)
        u$ = str2$(uniquenumber)
        IF n = 2 THEN Give_Error "Expected # ... , ...": EXIT SUB
        a3$ = ""
        b = 0
        FOR i = 3 TO n
            a2$ = getelement$(ca$, i)
            IF a2$ = "(" THEN b = b + 1
            IF a2$ = ")" THEN b = b - 1
            IF a2$ = "," AND b = 0 THEN
                IF a3$ = "" THEN Give_Error "Expected # ... , ...": EXIT SUB
                GOTO printgotfn
            END IF
            IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
        NEXT
        Give_Error "Expected # ... ,": EXIT SUB
        printgotfn:
        e$ = fixoperationorder$(a3$)
        IF Error_Happened THEN EXIT SUB
        l$ = SCase$("Print") + sp + "#" + sp2 + tlayout$ + sp2 + ","
        e$ = evaluatetotyp(e$, 64&)
        IF Error_Happened THEN EXIT SUB
        i = i + 1

        'PRINT USING? (file)
        IF n >= i THEN
            IF getelement(a$, i) = "USING" THEN
                'get format string
                fpujump:
                l$ = l$ + sp + SCase$("Using")
                e$ = "": b = 0: puformat$ = ""
                FOR i = i + 1 TO n
                    a2$ = getelement(ca$, i)
                    IF a2$ = "(" THEN b = b + 1
                    IF a2$ = ")" THEN b = b - 1
                    IF b = 0 THEN
                        IF a2$ = "," THEN Give_Error "Expected PRINT USING #filenumber, formatstring ; ...": EXIT SUB
                        IF a2$ = ";" THEN
                            e$ = fixoperationorder$(e$)
                            IF Error_Happened THEN EXIT SUB
                            l$ = l$ + sp + tlayout$ + sp2 + ";"
                            e$ = evaluate(e$, typ)
                            IF Error_Happened THEN EXIT SUB
                            IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                            IF Error_Happened THEN EXIT SUB
                            IF (typ AND ISSTRING) = 0 THEN Give_Error "Expected PRINT USING #filenumber, formatstring ; ...": EXIT SUB
                            puformat$ = e$
                            EXIT FOR
                        END IF ';
                    END IF 'b
                    IF LEN(e$) THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
                NEXT
                IF puformat$ = "" THEN Give_Error "Expected PRINT USING #filenumber, formatstring ; ...": EXIT SUB
                IF i = n THEN Give_Error "Expected PRINT USING #filenumber, formatstring ; ...": EXIT SUB
                'print expressions
                b = 0
                e$ = ""
                last = 0
                FOR i = i + 1 TO n
                    a2$ = getelement(ca$, i)
                    IF a2$ = "(" THEN b = b + 1
                    IF a2$ = ")" THEN b = b - 1
                    IF b = 0 THEN
                        IF a2$ = ";" OR a2$ = "," THEN
                            fprintulast:
                            e$ = fixoperationorder$(e$)
                            IF Error_Happened THEN EXIT SUB
                            IF last THEN l$ = l$ + sp + tlayout$ ELSE l$ = l$ + sp + tlayout$ + sp2 + a2$
                            e$ = evaluate(e$, typ)
                            IF Error_Happened THEN EXIT SUB
                            IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                            IF Error_Happened THEN EXIT SUB
                            e$ = ""
                            IF last THEN EXIT FOR
                            GOTO fprintunext
                        END IF
                    END IF
                    IF LEN(e$) THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
                    fprintunext:
                NEXT
                IF e$ <> "" THEN a2$ = "": last = 1: GOTO fprintulast
                tlayout$ = l$
                EXIT SUB
            END IF
        END IF
        'end of print using code

        IF i > n THEN
            GOTO printblankline
        END IF
        b = 0
        e$ = ""
        last = 0
        FOR i = i TO n
            a2$ = getelement(ca$, i)
            IF a2$ = "(" THEN b = b + 1
            IF a2$ = ")" THEN b = b - 1
            IF b = 0 THEN
                IF a2$ = ";" OR a2$ = "," OR UCASE$(a2$) = "USING" THEN
                    printfilelast:

                    IF UCASE$(a2$) = "USING" THEN
                        IF e$ <> "" THEN gotofpu = 1 ELSE GOTO fpujump
                    END IF

                    IF LEN(e$) THEN
                        ebak$ = e$
                        pnrtnum = 0
                        printfilenumber:
                        e$ = fixoperationorder$(e$)
                        IF Error_Happened THEN EXIT SUB
                        IF pnrtnum = 0 THEN
                            IF last THEN l$ = l$ + sp + tlayout$ ELSE l$ = l$ + sp + tlayout$ + sp2 + a2$
                        END IF
                        e$ = evaluate(e$, typ)
                        IF Error_Happened THEN EXIT SUB
                        IF (typ AND ISSTRING) = 0 THEN
                            e$ = "STR$" + sp + "(" + sp + ebak$ + sp + ")"
                            pnrtnum = 1
                            GOTO printfilenumber 'force re-evaluation
                        END IF
                        IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                        IF Error_Happened THEN EXIT SUB
                    ELSE 'len(e$)=0
                        IF a2$ = "," THEN l$ = l$ + sp + a2$
                        IF a2$ = ";" THEN
                            IF RIGHT$(l$, 1) <> ";" THEN l$ = l$ + sp + a2$ 'concat ;; to ;
                        END IF
                    END IF 'len(e$)

                    e$ = ""
                    IF gotofpu THEN GOTO fpujump
                    IF last THEN EXIT FOR
                    GOTO printfilenext
                END IF ', or ;
            END IF 'b=0
            IF e$ <> "" THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
            printfilenext:
        NEXT
        IF e$ <> "" THEN a2$ = "": last = 1: GOTO printfilelast
        printblankline:
        tlayout$ = l$
    END SUB

    SUB xfilewrite (ca$, n)
        l$ = SCase$("Write") + sp + "#"
        u$ = str2$(uniquenumber)
        IF n = 2 THEN Give_Error "Expected # ...": EXIT SUB
        a3$ = ""
        b = 0
        FOR i = 3 TO n
            a2$ = getelement$(ca$, i)
            IF a2$ = "(" THEN b = b + 1
            IF a2$ = ")" THEN b = b - 1
            IF a2$ = "," AND b = 0 THEN
                IF a3$ = "" THEN Give_Error "Expected # ... , ...": EXIT SUB
                GOTO writegotfn
            END IF
            IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
        NEXT
        Give_Error "Expected # ... ,": EXIT SUB
        writegotfn:
        e$ = fixoperationorder$(a3$)
        IF Error_Happened THEN EXIT SUB
        l$ = l$ + sp2 + tlayout$ + sp2 + ","
        e$ = evaluatetotyp(e$, 64&)
        IF Error_Happened THEN EXIT SUB
        i = i + 1
        IF i > n THEN
            GOTO writeblankline
        END IF
        b = 0
        e$ = ""
        last = 0
        FOR i = i TO n
            a2$ = getelement(ca$, i)
            IF a2$ = "(" THEN b = b + 1
            IF a2$ = ")" THEN b = b - 1
            IF b = 0 THEN
                IF a2$ = "," THEN
                    writefilelast:
                    ebak$ = e$
                    reevaled = 0
                    writefilenumber:
                    e$ = fixoperationorder$(e$)
                    IF Error_Happened THEN EXIT SUB
                    IF reevaled = 0 THEN
                        l$ = l$ + sp + tlayout$
                        IF last = 0 THEN l$ = l$ + sp2 + ","
                    END IF
                    e$ = evaluate(e$, typ)
                    IF Error_Happened THEN EXIT SUB
                    IF reevaled = 0 THEN
                        IF (typ AND ISSTRING) = 0 THEN
                            e$ = "LTRIM$" + sp + "(" + sp + "STR$" + sp + "(" + sp + ebak$ + sp + ")" + sp + ")"
                            IF last = 0 THEN e$ = e$ + sp + "+" + sp + CHR$(34) + "," + CHR$(34) + ",1"
                            reevaled = 1
                            GOTO writefilenumber 'force re-evaluation
                        ELSE
                            e$ = CHR$(34) + "\042" + CHR$(34) + ",1" + sp + "+" + sp + ebak$ + sp + "+" + sp + CHR$(34) + "\042" + CHR$(34) + ",1"
                            IF last = 0 THEN e$ = e$ + sp + "+" + sp + CHR$(34) + "," + CHR$(34) + ",1"
                            reevaled = 1
                            GOTO writefilenumber 'force re-evaluation
                        END IF
                    END IF
                    IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                    IF Error_Happened THEN EXIT SUB
                    e$ = ""
                    IF last THEN EXIT FOR
                    GOTO writefilenext
                END IF ',
            END IF 'b=0
            IF e$ <> "" THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
            writefilenext:
        NEXT
        IF e$ <> "" THEN a2$ = ",": last = 1: GOTO writefilelast
        writeblankline:
        layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    END SUB

    SUB xgosub (ca$)
        a2$ = getelement(ca$, 2)
        IF validlabel(a2$) = 0 THEN Give_Error "Invalid label": EXIT SUB

        v = HashFind(a2$, HASHFLAG_LABEL, ignore, r)
        x = 1
        labchk200:
        IF v THEN
            s = Labels(r).Scope
            IF s = subfuncn OR s = -1 THEN 'same scope?
            IF s = -1 THEN Labels(r).Scope = subfuncn 'acquire scope
            x = 0 'already defined
            tlayout$ = RTRIM$(Labels(r).cn)
        ELSE
            IF v = 2 THEN v = HashFindCont(ignore, r): GOTO labchk200
        END IF
    END IF
    IF x THEN
        'does not exist
        nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
        Labels(nLabels) = Empty_Label
        HashAdd a2$, HASHFLAG_LABEL, nLabels
        r = nLabels
        Labels(r).State = 0
        Labels(r).cn = a2$
        Labels(r).Scope = subfuncn
        Labels(r).Error_Line = linenumber
    END IF 'x

    l$ = SCase$("GoSub") + sp + tlayout$
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
    'note: This code fragment also used by ON ... GOTO/GOSUB
    'assume label is reachable (revise)
    IrGosub a2$
    'add return point jump
    gosubid = gosubid + 1
END SUB

SUB xongotogosub (a$, ca$, n)
    IF n < 4 THEN Give_Error "Expected ON expression GOTO/GOSUB label,label,...": EXIT SUB
    l$ = SCase$("On")
    b = 0
    FOR i = 2 TO n
        e2$ = getelement$(a$, i)
        IF e2$ = "(" THEN b = b + 1
        IF e2$ = ")" THEN b = b - 1
        IF e2$ = "GOTO" OR e2$ = "GOSUB" THEN EXIT FOR
    NEXT
    IF i >= n OR i = 2 THEN Give_Error "Expected ON expression GOTO/GOSUB label,label,...": EXIT SUB
    e$ = getelements$(ca$, 2, i - 1)

    g = 0: IF e2$ = "GOSUB" THEN g = 1
    e$ = fixoperationorder(e$)
    IF Error_Happened THEN EXIT SUB
    l$ = l$ + sp + tlayout$
    IrFix = e$
    e$ = evaluate(e$, typ)
    IF Error_Happened THEN EXIT SUB
    IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
    IF Error_Happened THEN EXIT SUB
    IF (typ AND ISSTRING) THEN Give_Error "Expected numeric expression": EXIT SUB
    l$ = l$ + sp + e2$
    u$ = str2$(uniquenumber)
    IrOnStart IrFix
    ln = 1
    labelwaslast = 0
    FOR i = i + 1 TO n
        e$ = getelement$(ca$, i)
        IF e$ = "," THEN
            l$ = l$ + sp2 + ","
            IF i = n THEN Give_Error "Trailing , invalid": EXIT SUB
            ln = ln + 1
            labelwaslast = 0
        ELSE
            IF labelwaslast THEN Give_Error "Expected ,": EXIT SUB
            IF validlabel(e$) = 0 THEN Give_Error "Invalid label!": EXIT SUB

            v = HashFind(e$, HASHFLAG_LABEL, ignore, r)
            x = 1
            labchk507:
            IF v THEN
                s = Labels(r).Scope
                IF s = subfuncn OR s = -1 THEN 'same scope?
                IF s = -1 THEN Labels(r).Scope = subfuncn 'acquire scope
                x = 0 'already defined
                tlayout$ = RTRIM$(Labels(r).cn)
            ELSE
                IF v = 2 THEN v = HashFindCont(ignore, r): GOTO labchk507
            END IF
        END IF
        IF x THEN
            'does not exist
            nLabels = nLabels + 1: IF nLabels > Labels_Ubound THEN Labels_Ubound = Labels_Ubound * 2: REDIM _PRESERVE Labels(1 TO Labels_Ubound) AS Label_Type
            Labels(nLabels) = Empty_Label
            HashAdd e$, HASHFLAG_LABEL, nLabels
            r = nLabels
            Labels(r).State = 0
            Labels(r).cn = e$
            Labels(r).Scope = subfuncn
            Labels(r).Error_Line = linenumber
        END IF 'x

        l$ = l$ + sp + tlayout$
        IF g THEN 'gosub
        lb$ = e$
        IrOnItem 1, ln, lb$, u$
        'note: This code fragment also used by ON ... GOTO/GOSUB
        'assume label is reachable (revise)
        'add return point jump
        gosubid = gosubid + 1
    ELSE 'goto
        IrOnItem 0, ln, e$, u$
    END IF
    labelwaslast = 1
END IF
NEXT
IrOnEnd u$
layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
END SUB

SUB xprint (a$, ca$, n)
    u$ = str2$(uniquenumber)

    l$ = SCase$("Print")
    IF ASC(a$) = 76 THEN lp = 1: l$ = SCase$("LPrint"): DEPENDENCY(DEPENDENCY_PRINTER) = 1 '"L"

    'PRINT USING?
    IF n >= 2 THEN
        IF getelement(a$, 2) = "USING" THEN
            'get format string
            i = 3
            pujump:
            l$ = l$ + sp + SCase$("Using")
            e$ = "": b = 0: puformat$ = ""
            FOR i = i TO n
                a2$ = getelement(ca$, i)
                IF a2$ = "(" THEN b = b + 1
                IF a2$ = ")" THEN b = b - 1
                IF b = 0 THEN
                    IF a2$ = "," THEN Give_Error "Expected PRINT USING formatstring ; ...": EXIT SUB
                    IF a2$ = ";" THEN
                        e$ = fixoperationorder$(e$)
                        IF Error_Happened THEN EXIT SUB
                        IrFix2 = e$
                        l$ = l$ + sp + tlayout$ + sp2 + ";"
                        e$ = evaluate(e$, typ)
                        IF Error_Happened THEN EXIT SUB
                        IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                        IF Error_Happened THEN EXIT SUB
                        IF (typ AND ISSTRING) = 0 THEN Give_Error "Expected PRINT USING formatstring ; ...": EXIT SUB
                        puformat$ = e$
                        EXIT FOR
                    END IF ';
                END IF 'b
                IF LEN(e$) THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
            NEXT
            IF puformat$ = "" THEN Give_Error "Expected PRINT USING formatstring ; ...": EXIT SUB
            IF i = n THEN Give_Error "Expected PRINT USING formatstring ; ...": EXIT SUB
            IrE "rt USINGBEGIN " + IrI32$(-lp) + " " + IrEvalTo$(IrFix2, ISSTRING)

            'print expressions
            b = 0
            e$ = ""
            last = 0
            FOR i = i + 1 TO n
                a2$ = getelement(ca$, i)
                IF a2$ = "(" THEN b = b + 1
                IF a2$ = ")" THEN b = b - 1
                IF b = 0 THEN
                    IF a2$ = ";" OR a2$ = "," THEN
                        printulast:
                        e$ = fixoperationorder$(e$)
                        IF Error_Happened THEN EXIT SUB
                        IrUsingItem e$
                        IF last THEN l$ = l$ + sp + tlayout$ ELSE l$ = l$ + sp + tlayout$ + sp2 + a2$
                        e$ = evaluate(e$, typ)
                        IF Error_Happened THEN EXIT SUB
                        IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                        IF Error_Happened THEN EXIT SUB
                        e$ = ""
                        IF last THEN EXIT FOR
                        GOTO printunext
                    END IF
                END IF
                IF LEN(e$) THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
                printunext:
            NEXT
            IF e$ <> "" THEN a2$ = "": last = 1: GOTO printulast
            IrE "rt USINGEND"
            IF a2$ <> "," AND a2$ <> ";" THEN IrRtCh "PRINTNL", str2$(-lp)
            tlayout$ = l$
            EXIT SUB
        END IF
    END IF
    'end of print using code

    b = 0
    e$ = ""
    last = 0
    FOR i = 2 TO n
        a2$ = getelement(ca$, i)
        IF a2$ = "(" THEN b = b + 1
        IF a2$ = ")" THEN b = b - 1
        IF b = 0 THEN
            IF a2$ = ";" OR a2$ = "," OR UCASE$(a2$) = "USING" THEN
                printlast:

                IF UCASE$(a2$) = "USING" THEN
                    IF e$ <> "" THEN gotopu = 1 ELSE i = i + 1: GOTO pujump
                END IF

                IF LEN(e$) THEN
                    ebak$ = e$
                    pnrtnum = 0
                    printnumber:
                    e$ = fixoperationorder$(e$)
                    IF Error_Happened THEN EXIT SUB
                    IrFix = e$
                    IF pnrtnum = 0 THEN
                        IF last THEN l$ = l$ + sp + tlayout$ ELSE l$ = l$ + sp + tlayout$ + sp2 + a2$
                    END IF
                    e$ = evaluate(e$, typ)
                    IF Error_Happened THEN EXIT SUB
                    IF (typ AND ISSTRING) = 0 THEN
                        'not a string expresion!
                        e$ = "STR$" + sp + "(" + sp + ebak$ + sp + ")" + sp + "+" + sp + CHR$(34) + " " + CHR$(34)
                        pnrtnum = 1
                        GOTO printnumber
                    END IF
                    IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                    IF Error_Happened THEN EXIT SUB
                    IrPrintStr str2$(-lp), IrFix
                ELSE
                    IF a2$ = "," THEN l$ = l$ + sp + a2$
                    IF a2$ = ";" THEN
                        IF RIGHT$(l$, 1) <> ";" THEN l$ = l$ + sp + a2$ 'concat ;; to ;
                    END IF
                END IF 'len(e$)
                IF a2$ = "," THEN IrRtCh "PRINTZONE", str2$(-lp)
                e$ = ""

                IF gotopu THEN i = i + 1: GOTO pujump

                IF last THEN
                    IrRtCh "PRINTNL", str2$(-lp)
                    EXIT FOR
                END IF

                GOTO printnext
            END IF 'a2$
        END IF 'b=0

        IF LEN(e$) THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
        printnext:
    NEXT
    IF LEN(e$) THEN a2$ = "": last = 1: GOTO printlast
    IF n = 1 THEN IrRtCh "PRINTNL", str2$(-lp)
    tlayout$ = l$
END SUB


SUB xread (ca$, n)
    l$ = SCase$("Read")
    IF n = 1 THEN Give_Error "Expected variable": EXIT SUB
    i = 2
    IF i > n THEN Give_Error "Expected , ...": EXIT SUB
    a3$ = ""
    b = 0
    FOR i = i TO n
        a2$ = getelement$(ca$, i)
        IF a2$ = "(" THEN b = b + 1
        IF a2$ = ")" THEN b = b - 1
        IF (a2$ = "," AND b = 0) OR i = n THEN
            IF i = n THEN
                IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
            END IF
            IF a3$ = "" THEN Give_Error "Expected , ...": EXIT SUB
            e$ = fixoperationorder$(a3$)
            IF Error_Happened THEN EXIT SUB
            IrFix = e$
            l$ = l$ + sp + tlayout$: IF i <> n THEN l$ = l$ + sp2 + ","
            e$ = evaluate(e$, t)
            IF Error_Happened THEN EXIT SUB
            IF (t AND ISREFERENCE) = 0 THEN Give_Error "Expected variable": EXIT SUB

            IF (t AND ISSTRING) THEN
                e$ = refer(e$, t, 0)
                IF Error_Happened THEN EXIT SUB
            ELSE
                'numeric variable: setrefer checks the target (the value comes from the runtime)
                setrefer e$, t, "", 1
                IF Error_Happened THEN EXIT SUB
            END IF 'string/numeric
            IrRead IrFix
            IF i = n THEN EXIT FOR
            a3$ = "": a2$ = ""
        END IF
        IF a3$ = "" THEN a3$ = a2$ ELSE a3$ = a3$ + sp + a2$
    NEXT
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
END SUB

SUB xwrite (ca$, n)
    l$ = SCase$("Write")
    u$ = str2$(uniquenumber)
    IF n = 1 THEN
        GOTO writeblankline2
    END IF
    b = 0
    e$ = ""
    last = 0
    FOR i = 2 TO n
        a2$ = getelement(ca$, i)
        IF a2$ = "(" THEN b = b + 1
        IF a2$ = ")" THEN b = b - 1
        IF b = 0 THEN
            IF a2$ = "," THEN
                writelast:
                ebak$ = e$
                reevaled = 0
                writechecked:
                e$ = fixoperationorder$(e$)
                IF Error_Happened THEN EXIT SUB
                IF reevaled = 0 THEN
                    l$ = l$ + sp + tlayout$
                    IF last = 0 THEN l$ = l$ + sp2 + ","
                END IF
                e$ = evaluate(e$, typ)
                IF Error_Happened THEN EXIT SUB
                IF reevaled = 0 THEN
                    IF (typ AND ISSTRING) = 0 THEN
                        e$ = "LTRIM$" + sp + "(" + sp + "STR$" + sp + "(" + sp + ebak$ + sp + ")" + sp + ")"
                        IF last = 0 THEN e$ = e$ + sp + "+" + sp + CHR$(34) + "," + CHR$(34) + ",1"
                        reevaled = 1
                        GOTO writechecked 'force re-evaluation
                    ELSE
                        e$ = CHR$(34) + "\042" + CHR$(34) + ",1" + sp + "+" + sp + ebak$ + sp + "+" + sp + CHR$(34) + "\042" + CHR$(34) + ",1"
                        IF last = 0 THEN e$ = e$ + sp + "+" + sp + CHR$(34) + "," + CHR$(34) + ",1"
                        reevaled = 1
                        GOTO writechecked 'force re-evaluation
                    END IF
                END IF
                IF (typ AND ISREFERENCE) THEN e$ = refer(e$, typ, 0)
                IF Error_Happened THEN EXIT SUB
                e$ = ""
                IF last THEN EXIT FOR
                GOTO writenext
            END IF ',
        END IF 'b=0
        IF e$ <> "" THEN e$ = e$ + sp + a2$ ELSE e$ = a2$
        writenext:
    NEXT
    IF e$ <> "" THEN a2$ = ",": last = 1: GOTO writelast
    writeblankline2:
    layoutdone = 1: IF LEN(layout$) THEN layout$ = layout$ + sp + l$ ELSE layout$ = l$
END SUB


