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

    IF firstelement$ = "VWATCH" THEN
        a$ = "Cannot call SUB VWATCH directly": GOTO errmes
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
    IF RequiresGuiCore%(RTRIM$(id2.n)) THEN AutoConsoleOnlyEligible = 0
END IF

IF RTRIM$(id2.callname) = "sub_stub" THEN a$ = "Command not implemented": GOTO errmes

IF n > 1 THEN
    IF id2.args = 0 THEN a$ = "SUB does not require any arguments": GOTO errmes
END IF

SetDependency id2.Dependency

seperateargs_error = 0
passedneeded = seperateargs(getelements(a$, 2, n), getelements(ca$, 2, n), passed&)
IF seperateargs_error THEN a$ = seperateargs_error_message: GOTO errmes

'backup args to local string array space before calling evaluate
FOR i = 1 TO id2.args
    separgs_local$(i) = separgs$(i)
NEXT
FOR i = 1 TO id2.args + 1
    separgslayout_local$(i) = separgslayout$(i)
NEXT




'note: seperateargs finds the arguments to pass and sets passed& as necessary
'      FIXOPERTIONORDER is not called on these args yet
'      what we need it to do is build a second array of layout info at the same time
'   ref:DIM SHARED separgslayout(100) AS STRING
'   the above array stores what layout info (if any) goes BEFORE the arg in question
'       it has one extra index which is the arg after

IF usecall THEN
    IF id.internal_subfunc THEN
        IF usecall = 1 THEN l$ = SCase$("Call") + sp + SCase$(RTRIM$(id.cn)) + RTRIM$(id.musthave) + sp2 + "(" + sp2
        IF usecall = 2 THEN l$ = SCase$("Call") + sp + SCase$(RTRIM$(id.cn)) + RTRIM$(id.musthave) + sp 'sp at end for easy parsing
    ELSE
        IF usecall = 1 THEN l$ = SCase$("Call") + sp + RTRIM$(id.cn) + RTRIM$(id.musthave) + sp2 + "(" + sp2
        IF usecall = 2 THEN l$ = SCase$("Call") + sp + RTRIM$(id.cn) + RTRIM$(id.musthave) + sp 'sp at end for easy parsing
    END IF
ELSE
    IF id.internal_subfunc THEN
        l$ = SCase$(RTRIM$(id.cn)) + RTRIM$(id.musthave) + sp
    ELSE
        l$ = RTRIM$(id.cn) + RTRIM$(id.musthave) + sp
    END IF
END IF

addedlayout = 0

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

IF RTRIM$(id2.callname) = "sub_timer" OR RTRIM$(id2.callname) = "sub_key" THEN 'spacing exception
IF usecall = 0 THEN
    l$ = LEFT$(l$, LEN(l$) - 1) + sp2
END IF
END IF

FOR i = 1 TO id2.args
    targettyp = CVL(MID$(id2.arg, -3 + i * 4, 4))
    nele = ASC(MID$(id2.nele, i, 1))
    nelereq = ASC(MID$(id2.nelereq, i, 1))

    addlayout = 1 'omits option values in layout (eg. BINARY="2")
    convertspacing = 0 'if an 'equation' is next, it will be preceeded by a space
    x$ = separgslayout_local$(i)
    DO WHILE LEN(x$)
        x = ASC(x$)
        IF x THEN
            convertspacing = 0
            x2$ = MID$(x$, 2, x)
            x$ = RIGHT$(x$, LEN(x$) - x - 1)

            s = 0
            an = 0
            x3$ = RIGHT$(l$, 1)
            IF x3$ = sp THEN s = 1
            IF x3$ = sp2 THEN
                s = 2
                IF alphanumeric(ASC(RIGHT$(l$, 2))) THEN an = 1
            ELSE
                IF alphanumeric(ASC(x3$)) THEN an = 1
            END IF
            s1 = s

            IF alphanumeric(ASC(x2$)) THEN convertspacing = 1


            IF x2$ = "LPRINT" THEN

                'x2$="LPRINT"
                'x$=CHR$(0)
                'x3$=[sp] from WIDTH[sp]
                'therefore...
                's=1
                'an=0
                'convertspacing=1



            END IF


            IF (an = 1 OR addedlayout = 1) AND alphanumeric(ASC(x2$)) <> 0 THEN


                s = 1 'force space
                x2$ = x2$ + sp2
                GOTO customlaychar
            END IF

            IF x2$ = "=" THEN
                s = 1
                x2$ = x2$ + sp
                GOTO customlaychar
            END IF

            IF x2$ = "#" THEN
                s = 1
                x2$ = x2$ + sp2
                GOTO customlaychar
            END IF

            IF x2$ = "," THEN x2$ = x2$ + sp: GOTO customlaychar


            IF x$ = CHR$(0) THEN 'substitution
            IF x2$ = "STEP" THEN x2$ = x2$ + sp2: GOTO customlaychar
            x2$ = x2$ + sp: GOTO customlaychar
        END IF

        'default solution sp2+?+sp2
        x2$ = x2$ + sp2


        customlaychar:
        IF s = 0 THEN s = 2
        IF s <> s1 THEN
            IF s1 THEN l$ = LEFT$(l$, LEN(l$) - 1)
            IF s = 1 THEN l$ = l$ + sp
            IF s = 2 THEN l$ = l$ + sp2
        END IF

        IF (RTRIM$(id2.callname) = "sub_timer" OR RTRIM$(id2.callname) = "sub_key") AND i = id2.args THEN 'spacing exception
        IF x2$ <> ")" + sp2 THEN
            l$ = LEFT$(l$, LEN(l$) - 1) + sp
        END IF
    END IF

    l$ = l$ + x2$

ELSE
    addlayout = 0
    x$ = RIGHT$(x$, LEN(x$) - 1)
END IF
addedlayout = 0
LOOP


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
            IF try = 2 THEN findanotherid = 1: try = findid(try_string$) ELSE try = 0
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
IF convertspacing = 1 AND addlayout = 1 THEN l$ = LEFT$(l$, LEN(l$) - 1) + sp
IF addlayout THEN l$ = l$ + tlayout$: addedlayout = 1
e$ = evaluatetotyp(e$, -2)
IF Error_Happened THEN GOTO errmes
GOTO sete
END IF '-3


IF targettyp = -2 THEN
    e$ = fixoperationorder$(e$)
    IF Error_Happened THEN GOTO errmes
    IF convertspacing = 1 AND addlayout = 1 THEN l$ = LEFT$(l$, LEN(l$) - 1) + sp
    IF addlayout THEN l$ = l$ + tlayout$: addedlayout = 1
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
    IF convertspacing = 1 AND addlayout = 1 THEN l$ = LEFT$(l$, LEN(l$) - 1) + sp
    IF addlayout THEN l$ = l$ + tlayout$: addedlayout = 1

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
    IF convertspacing = 1 AND addlayout = 1 THEN l$ = LEFT$(l$, LEN(l$) - 1) + sp
    IF addlayout THEN l$ = l$ + tlayout$: addedlayout = 1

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

    'pass by reference
    IF (targettyp AND ISPOINTER) THEN
        IF dereference = 0 THEN 'check deferencing wasn't used

        'note: array pointer
        IF (targettyp AND ISARRAY) THEN
            IF (sourcetyp AND ISREFERENCE) = 0 THEN a$ = "Expected arrayname()": GOTO errmes
            IF (sourcetyp AND ISARRAY) = 0 THEN a$ = "Expected arrayname()": GOTO errmes

            'check arrays are of same type
            targettyp2 = targettyp: sourcetyp2 = sourcetyp
            targettyp2 = targettyp2 AND (511 + ISOFFSETINBITS + ISUDT + ISSTRING + ISFIXEDLENGTH + ISFLOAT)
            sourcetyp2 = sourcetyp2 AND (511 + ISOFFSETINBITS + ISUDT + ISSTRING + ISFIXEDLENGTH + ISFLOAT)
            IF sourcetyp2 <> targettyp2 THEN a$ = "Incorrect array type passed to sub": GOTO errmes

            'check arrayname was followed by '()'
            IF targettyp AND ISUDT THEN
                'get UDT info
                udtrefid = VAL(e$)
                getid udtrefid
                IF Error_Happened THEN GOTO errmes
                udtrefi = INSTR(e$, sp3) 'end of id
                udtrefi2 = INSTR(udtrefi + 1, e$, sp3) 'end of u
                udtrefu = VAL(MID$(e$, udtrefi + 1, udtrefi2 - udtrefi - 1))
                udtrefi3 = INSTR(udtrefi2 + 1, e$, sp3) 'skip e
                udtrefe = VAL(MID$(e$, udtrefi2 + 1, udtrefi3 - udtrefi2 - 1))
                o$ = RIGHT$(e$, LEN(e$) - udtrefi3)
                'note: most of the UDT info above is not required
                IF LEFT$(o$, 4) <> "(0)*" THEN a$ = "Expected arrayname()": GOTO errmes
            ELSE
                IF RIGHT$(e$, 2) <> sp3 + "0" THEN a$ = "Expected arrayname()": GOTO errmes
            END IF

            idnum = VAL(e$)
            getid idnum
            IF Error_Happened THEN GOTO errmes

            IF targettyp AND ISFIXEDLENGTH THEN
                targettypsize = CVL(MID$(id2.argsize, i * 4 - 4 + 1, 4))
                IF id.tsize <> targettypsize THEN a$ = "Incorrect array type passed to sub": GOTO errmes
            END IF

            IF MID$(sfcmemargs(targetid), i, 1) = CHR$(1) THEN 'cmem required?
            IF cmemlist(idnum) = 0 THEN
                cmemlist(idnum) = 1
                recompile = 1
            END IF
        END IF

        IF id.linkid = 0 THEN
            'if id.linkid is 0, it means the number of array elements is definietly
            'known of the array being passed, this is not some "fake"/unknown array.
            'using the numer of array elements of a fake array would be dangerous!


            IF nelereq = 0 THEN
                'only continue if the number of array elements required is unknown
                'and it needs to be set

                IF id.arrayelements > 0 THEN '2009

                nelereq = id.arrayelements
                MID$(id2.nelereq, i, 1) = CHR$(nelereq)

            END IF

            'print rtrim$(id2.n)+">nelereq=";nelereq

            ids(targetid) = id2: idMarkGen = idMarkGen + 1

        ELSE

            'the number of array elements required is known AND
            'the number of elements in the array to be passed is known

            IF id.arrayelements <> nelereq THEN a$ = "Passing arrays with a differing number of elements to a SUB/FUNCTION is not supported": GOTO errmes


        END IF
    END IF

    e$ = refer(e$, sourcetyp, 1)
    IF Error_Happened THEN GOTO errmes
    GOTO sete

END IF 'target is an array

'note: not an array...
'target is not an array

IF (targettyp AND ISSTRING) = 0 THEN
    IF (sourcetyp AND ISREFERENCE) THEN
        idnum = VAL(e$) 'id# of sourcetyp

        targettyp2 = targettyp: sourcetyp2 = sourcetyp

        'get info about source/target
        arr = 0: IF (sourcetyp2 AND ISARRAY) THEN arr = 1
        passudtelement = 0: IF (targettyp2 AND ISUDT) = 0 AND (sourcetyp2 AND ISUDT) <> 0 THEN passudtelement = 1: sourcetyp2 = sourcetyp2 - ISUDT

        'remove flags irrelevant for comparison... ISPOINTER,ISREFERENCE,ISINCONVENTIONALMEMORY,ISARRAY
        targettyp2 = targettyp2 AND (511 + ISOFFSETINBITS + ISUDT + ISFLOAT + ISSTRING)
        sourcetyp2 = sourcetyp2 AND (511 + ISOFFSETINBITS + ISUDT + ISFLOAT + ISSTRING)

        'compare types
        IF sourcetyp2 = targettyp2 THEN

            IF sourcetyp AND ISUDT THEN
                'udt/udt array
                getid VAL(e$)
                IF Error_Happened THEN GOTO errmes
            ELSE
                'not a udt
                IF arr THEN
                    IF (sourcetyp2 AND ISOFFSETINBITS) THEN a$ = "Cannot pass BIT array offsets": GOTO errmes
                    e$ = refer(e$, sourcetyp, 0)
                    IF Error_Happened THEN GOTO errmes
                ELSE
                    e$ = refer(e$, sourcetyp, 1)
                    IF Error_Happened THEN GOTO errmes
                END IF
            END IF 'udt?

            IF MID$(sfcmemargs(targetid), i, 1) = CHR$(1) THEN 'cmem required?
            IF cmemlist(idnum) = 0 THEN
                cmemlist(idnum) = 1
                recompile = 1
            END IF
        END IF

        GOTO sete
    END IF 'similar
END IF 'reference
ELSE 'not a string
    'its a string
    IF (sourcetyp AND ISREFERENCE) THEN
        idnum = VAL(e$) 'id# of sourcetyp
        IF MID$(sfcmemargs(targetid), i, 1) = CHR$(1) THEN 'cmem required?
        IF cmemlist(idnum) = 0 THEN
            cmemlist(idnum) = 1
            recompile = 1
        END IF
    END IF
END IF 'reference
END IF 'its a string

END IF 'dereference check
END IF 'target is a pointer

'note: Target is not a pointer...

'String-numeric mismatch?
IF targettyp AND ISSTRING THEN
    IF (sourcetyp AND ISSTRING) = 0 THEN
        nth = i
        IF ids(targetid).args = 1 THEN a$ = "String required for sub": GOTO errmes
        a$ = str_nth$(nth) + " sub argument requires a string": GOTO errmes
    END IF
END IF
IF (targettyp AND ISSTRING) = 0 THEN
    IF sourcetyp AND ISSTRING THEN
        nth = i
        IF ids(targetid).args = 1 THEN a$ = "Number required for sub": GOTO errmes
        a$ = str_nth$(nth) + " sub argument requires a number": GOTO errmes
    END IF
END IF

'change to "non-pointer" value
IF (sourcetyp AND ISREFERENCE) THEN
    e$ = refer(e$, sourcetyp, 0)
    IF Error_Happened THEN GOTO errmes
END IF

IF explicitreference = 0 THEN
    IF targettyp AND ISUDT THEN
        nth = i
        IF qbnexprefix_set AND udtxcname(targettyp AND 511) = "_MEM" THEN
            x$ = "'" + MID$(RTRIM$(udtxcname(targettyp AND 511)), 2) + "'"
        ELSE
            x$ = "'" + RTRIM$(udtxcname(targettyp AND 511)) + "'"
        END IF
        IF ids(targetid).args = 1 THEN a$ = "TYPE " + x$ + " required for sub": GOTO errmes
        a$ = str_nth$(nth) + " sub argument requires TYPE " + x$: GOTO errmes
    END IF
ELSE
    IF sourcetyp AND ISUDT THEN a$ = "Number required for sub": GOTO errmes
END IF

IF (targettyp AND ISPOINTER) THEN 'pointer required
    'a numeric value passed by reference takes a unique number, as its temporary once did,
    'so the numbers (and QIR labels) that follow stay the same
    IF (targettyp AND ISSTRING) = 0 THEN u = uniquenumber
END IF

END IF 'not "NULL"

sete:
NEXT

'note: i=id.args+1
x$ = separgslayout_local$(i)
DO WHILE LEN(x$)
    x = ASC(x$)
    IF x THEN
        x2$ = MID$(x$, 2, x)
        x$ = RIGHT$(x$, LEN(x$) - x - 1)

        s = 0
        an = 0
        x3$ = RIGHT$(l$, 1)
        IF x3$ = sp THEN s = 1
        IF x3$ = sp2 THEN
            s = 2
            IF alphanumeric(ASC(RIGHT$(l$, 2))) THEN an = 1
            'if asc(right$(l$,2))=34 then an=1
        ELSE
            IF alphanumeric(ASC(x3$)) THEN an = 1
            'if asc(x3$)=34 then an=1
        END IF
        s1 = s

        IF (an = 1 OR addedlayout = 1) AND alphanumeric(ASC(x2$)) <> 0 THEN
            s = 1 'force space
            x2$ = x2$ + sp2
            GOTO customlaychar2
        END IF

        IF x2$ = "=" THEN
            s = 1
            x2$ = x2$ + sp
            GOTO customlaychar2
        END IF

        IF x2$ = "#" THEN
            s = 1
            x2$ = x2$ + sp2
            GOTO customlaychar2
        END IF

        IF x2$ = "," THEN x2$ = x2$ + sp: GOTO customlaychar2

        IF x$ = CHR$(0) THEN 'substitution
        IF x2$ = "STEP" THEN x2$ = SCase$("Step") + sp2: GOTO customlaychar2
        x2$ = x2$ + sp: GOTO customlaychar2
    END IF

    'default solution sp2+?+sp2
    x2$ = x2$ + sp2
    customlaychar2:
    IF s = 0 THEN s = 2
    IF s <> s1 THEN
        IF s1 THEN l$ = LEFT$(l$, LEN(l$) - 1)
        IF s = 1 THEN l$ = l$ + sp
        IF s = 2 THEN l$ = l$ + sp2
    END IF
    l$ = l$ + x2$

ELSE
    addlayout = 0
    x$ = RIGHT$(x$, LEN(x$) - 1)
END IF
addedlayout = 0
LOOP


FOR i = 1 TO id2.args: IrArgs(i) = separgs_local$(i): NEXT
IrSubCall targetid, id2.args, passed&

layoutdone = 1
x$ = RIGHT$(l$, 1): IF x$ = sp OR x$ = sp2 THEN l$ = LEFT$(l$, LEN(l$) - 1)
IF usecall = 1 THEN l$ = l$ + sp2 + ")"
IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$
GOTO finishedline


END IF

IF try = 2 THEN
    findidsecondarg = "": IF n >= 2 THEN findidsecondarg = getelement$(a$, 2)
    findanotherid = 1
    try = findid(firstelement$)
    IF Error_Happened THEN GOTO errmes
ELSE
    try = 0
END IF
LOOP

END IF

