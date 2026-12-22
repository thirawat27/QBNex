' DIM, REDIM, STATIC and COMMON (part of qbnex.bas)

'DIM/REDIM/STATIC
IF n >= 2 THEN
    dimoption = 0: redimoption = 0: commonoption = 0
    IF firstelement$ = "DIM" THEN l$ = SCase$("Dim"): dimoption = 1
    IF firstelement$ = "REDIM" THEN
        l$ = SCase$("ReDim")
        dimoption = 2: redimoption = 1
        IF secondelement$ = "_PRESERVE" OR (secondelement$ = "PRESERVE" AND qbnexprefix_set = 1) THEN
            redimoption = 2
            IF secondelement$ = "_PRESERVE" THEN
                l$ = l$ + sp + SCase$("_Preserve")
            ELSE
                l$ = l$ + sp + SCase$("Preserve")
            END IF
            IF n = 2 THEN a$ = "Expected REDIM " + qbnexprefix$ + "PRESERVE ...": GOTO errmes
        END IF
    END IF
    IF firstelement$ = "STATIC" THEN l$ = SCase$("Static"): dimoption = 3
    IF firstelement$ = "COMMON" THEN l$ = SCase$("Common"): dimoption = 1: commonoption = 1
    IF dimoption THEN

        IF dimoption = 3 AND subfuncn = 0 THEN a$ = "STATIC must be used within a SUB/FUNCTION": GOTO errmes
        IF commonoption = 1 AND subfuncn <> 0 THEN a$ = "COMMON cannot be used within a SUB/FUNCTION": GOTO errmes

        i = 2
        IF redimoption = 2 THEN i = 3

        IF dimoption <> 3 THEN 'shared cannot be static
        a2$ = getelement(a$, i)
        IF a2$ = "SHARED" THEN
            IF subfuncn <> 0 THEN a$ = "DIM/REDIM SHARED invalid within a SUB/FUNCTION": GOTO errmes
            dimshared = 1
            i = i + 1
            l$ = l$ + sp + SCase$("Shared")
        END IF
    END IF

    IF dimoption = 3 THEN dimstatic = 1: AllowLocalName = 1

    'look for new dim syntax: DIM AS variabletype var1, var2, etc....
    e$ = getelement$(a$, i)
    IF e$ <> "AS" THEN
        'no "AS", so this is the traditional dim syntax
        dimnext:
        newDimSyntax = 0
        notype = 0
        listarray = 0



        varname$ = getelement(ca$, i): i = i + 1
        IF varname$ = "" THEN a$ = "Expected " + firstelement$ + " variable-name or " + firstelement$ + " AS type variable-list": GOTO errmes

        'get the next element
        IF i >= n + 1 THEN e$ = "" ELSE e$ = getelement(a$, i): i = i + 1

        'check if next element is a ( to create an array
        elements$ = ""

        IF e$ = "(" THEN
            B = 1
            FOR i = i TO n
                e$ = getelement(ca$, i)
                IF e$ = "(" THEN B = B + 1
                IF e$ = ")" THEN B = B - 1
                IF B = 0 THEN EXIT FOR
                IF LEN(elements$) THEN elements$ = elements$ + sp + e$ ELSE elements$ = e$
            NEXT
            IF B <> 0 THEN a$ = "Expected )": GOTO errmes
            i = i + 1 'set i to point to the next element

            IF commonoption THEN elements$ = "?"
            'DIM [SHARED] name() declares a dynamic array whose dimensions come with a later REDIM
            IF LEN(elements$) = 0 AND dimoption = 1 AND commonoption = 0 THEN elements$ = "?"



            'arrayname() means list array to it will automatically be static when it is formally dimensioned later
            'note: listed arrays are always created in dynamic memory, but their contents are not erased
            '      this differs from static arrays from SUB...STATIC and the unique QBNex method -> STATIC arrayname(100)
            IF dimoption = 3 THEN 'STATIC used
            IF LEN(elements$) = 0 THEN 'nothing between brackets
            listarray = 1 'add to static list
        END IF
    END IF

    'last element was ")"
    'get next element
    IF i >= n + 1 THEN e$ = "" ELSE e$ = getelement(a$, i): i = i + 1
END IF 'e$="("
d$ = e$

dimmethod = 0

appendname$ = "" 'the symbol to append to name returned by dim2
appendtype$ = "" 'eg. sp+AS+spINTEGER
dim2typepassback$ = ""

'does varname have an appended symbol?
s$ = removesymbol$(varname$)
IF Error_Happened THEN GOTO errmes
IF validname(varname$) = 0 THEN a$ = "Invalid variable name": GOTO errmes

IF s$ <> "" THEN
    typ$ = s$
    dimmethod = 1
    appendname$ = typ$
    GOTO dimgottyp
END IF

IF d$ = "AS" THEN
    appendtype$ = sp + SCase$("As")
    typ$ = ""
    FOR i = i TO n
        d$ = getelement(a$, i)
        IF d$ = "," THEN i = i + 1: EXIT FOR
        typ$ = typ$ + d$ + " "
        appendtype$ = appendtype$ + sp + d$
        d$ = ""
    NEXT
    appendtype$ = SCase2$(appendtype$) 'capitalise default types (udt override this later if necessary)
    typ$ = RTRIM$(typ$)
    GOTO dimgottyp
END IF

'auto-define type based on name
notype = 1
IF LEFT$(varname$, 1) = "_" THEN v = 27 ELSE v = ASC(UCASE$(varname$)) - 64
typ$ = defineaz(v)
dimmethod = 1
GOTO dimgottyp

dimgottyp:
IF d$ <> "" AND d$ <> "," THEN a$ = "DIM: Expected ,": GOTO errmes

'In QBASIC, if no type info is given it can refer to an expeicit/formally defined array
IF notype <> 0 AND dimoption <> 3 AND dimoption <> 1 THEN 'not DIM or STATIC which only create new content
IF LEN(elements$) THEN 'an array
IF FindArray(varname$) THEN
    IF LEN(RTRIM$(id.mayhave)) THEN 'explict/formally defined
    typ$ = id2fulltypename$ 'adopt type
    dimmethod = 0 'set as formally defined
END IF
END IF
END IF
END IF

NormalDimBlock:
IF dimoption = 3 AND LEN(elements$) THEN 'eg. STATIC a(100)
'does a conflicting array exist? (use findarray) if so again this should lead to duplicate definition
typ2$ = symbol2fulltypename$(typ$)
t = typname2typ(typ2$): ts = typname2typsize
'try name without any extension
IF FindArray(varname$) THEN 'name without any symbol
IF id.insubfuncn = subfuncn THEN 'global cannot conflict with static
IF LEN(RTRIM$(id.musthave)) THEN
    'if types match then fail
    IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
        IF ts = id.tsize THEN
            a$ = "Name already in use (" + varname$ + ")": GOTO errmes
        END IF
    END IF
ELSE
    IF dimmethod = 0 THEN
        a$ = "Name already in use (" + varname$ + ")": GOTO errmes 'explicit over explicit
    ELSE
        'if types match then fail
        IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
            IF ts = id.tsize THEN
                a$ = "Name already in use (" + varname$ + ")": GOTO errmes
            END IF
        END IF
    END IF
END IF
END IF
END IF
'add extension (if possible)
IF (t AND ISUDT) = 0 THEN
    s2$ = type2symbol$(typ2$)
    IF Error_Happened THEN GOTO errmes
    IF FindArray(varname$ + s2$) THEN
        IF id.insubfuncn = subfuncn THEN 'global cannot conflict with static
        IF LEN(RTRIM$(id.musthave)) THEN
            'if types match then fail
            IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
                IF ts = id.tsize THEN
                    a$ = "Name already in use (" + varname$ + s2$ + ")": GOTO errmes
                END IF
            END IF
        ELSE
            IF dimmethod = 0 THEN
                a$ = "Name already in use (" + varname$ + s2$ + ")": GOTO errmes 'explicit over explicit
            ELSE
                'if types match then fail
                IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
                    IF ts = id.tsize THEN
                        a$ = "Name already in use (" + varname$ + s2$ + ")": GOTO errmes
                    END IF
                END IF
            END IF
        END IF
    END IF
END IF
END IF 'not a UDT
END IF

IF listarray THEN 'eg. STATIC a()
'note: list is cleared by END SUB/FUNCTION

'is a conflicting array already listed? if so this should cause a duplicate definition error
'check for conflict within list:
xi = 1
FOR x = 1 TO staticarraylistn
    varname2$ = getelement$(staticarraylist, xi): xi = xi + 1
    typ2$ = getelement$(staticarraylist, xi): xi = xi + 1
    dimmethod2 = VAL(getelement$(staticarraylist, xi)): xi = xi + 1
    'check if they are similar
    IF UCASE$(varname$) = UCASE$(varname2$) THEN
        IF dimmethod2 = 1 THEN
            'old using symbol
            IF symbol2fulltypename$(typ$) = typ2$ THEN a$ = "Name already in use (" + varname$ + ")": GOTO errmes
        ELSE
            'old using AS
            IF dimmethod = 0 THEN
                a$ = "Name already in use (" + varname$ + ")": GOTO errmes
            ELSE
                IF symbol2fulltypename$(typ$) = typ2$ THEN a$ = "Name already in use (" + varname$ + ")": GOTO errmes
            END IF
        END IF
    END IF
NEXT

'does a conflicting array exist? (use findarray) if so again this should lead to duplicate definition
typ2$ = symbol2fulltypename$(typ$)
t = typname2typ(typ2$): ts = typname2typsize
'try name without any extension
IF FindArray(varname$) THEN 'name without any symbol
IF id.insubfuncn = subfuncn THEN 'global cannot conflict with static
IF LEN(RTRIM$(id.musthave)) THEN
    'if types match then fail
    IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
        IF ts = id.tsize THEN
            a$ = "Name already in use (" + varname$ + ")": GOTO errmes
        END IF
    END IF
ELSE
    IF dimmethod = 0 THEN
        a$ = "Name already in use (" + varname$ + ")": GOTO errmes 'explicit over explicit
    ELSE
        'if types match then fail
        IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
            IF ts = id.tsize THEN
                a$ = "Name already in use (" + varname$ + ")": GOTO errmes
            END IF
        END IF
    END IF
END IF
END IF
END IF
'add extension (if possible)
IF (t AND ISUDT) = 0 THEN
    s2$ = type2symbol$(typ2$)
    IF Error_Happened THEN GOTO errmes
    IF FindArray(varname$ + s2$) THEN
        IF id.insubfuncn = subfuncn THEN 'global cannot conflict with static
        IF LEN(RTRIM$(id.musthave)) THEN
            'if types match then fail
            IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
                IF ts = id.tsize THEN
                    a$ = "Name already in use (" + varname$ + s2$ + ")": GOTO errmes
                END IF
            END IF
        ELSE
            IF dimmethod = 0 THEN
                a$ = "Name already in use (" + varname$ + s2$ + ")": GOTO errmes 'explicit over explicit
            ELSE
                'if types match then fail
                IF (id.arraytype AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) = (t AND (ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH)) THEN
                    IF ts = id.tsize THEN
                        a$ = "Name already in use (" + varname$ + s2$ + ")": GOTO errmes
                    END IF
                END IF
            END IF
        END IF
    END IF
END IF
END IF 'not a UDT

'note: static list arrays cannot be created until they are formally [or informally] (RE)DIM'd later
IF LEN(staticarraylist) THEN staticarraylist = staticarraylist + sp
staticarraylist = staticarraylist + varname$ + sp + symbol2fulltypename$(typ$) + sp + str2(dimmethod)
IF Error_Happened THEN GOTO errmes
staticarraylistn = staticarraylistn + 1
l$ = l$ + sp + varname$ + appendname$ + sp2 + "(" + sp2 + ")" + appendtype$
'note: none of the following code is run, dim2 call is also skipped

ELSE

    olddimstatic = dimstatic

    'check if varname is on the static list
    IF LEN(elements$) THEN 'it's an array
    IF subfuncn THEN 'it's in a sub/function
    xi = 1
    FOR x = 1 TO staticarraylistn
        varname2$ = getelement$(staticarraylist, xi): xi = xi + 1
        typ2$ = getelement$(staticarraylist, xi): xi = xi + 1
        dimmethod2 = VAL(getelement$(staticarraylist, xi)): xi = xi + 1
        'check if they are similar
        IF UCASE$(varname$) = UCASE$(varname2$) THEN
            IF symbol2fulltypename$(typ$) = typ2$ THEN
                IF Error_Happened THEN GOTO errmes
                IF dimmethod = dimmethod2 THEN
                    'match found!
                    varname$ = varname2$
                    dimstatic = 3
                    IF dimoption = 3 THEN a$ = "Array already listed as STATIC": GOTO errmes
                END IF
            END IF 'typ
        END IF 'varname
    NEXT
END IF
END IF

'COMMON exception
'note: COMMON alone does not imply SHARED
'      if either(or both) COMMON & later DIM have SHARED, variable becomes shared
IF commonoption THEN
    IF LEN(elements$) THEN

        'add array to list
        IF LEN(commonarraylist) THEN commonarraylist = commonarraylist + sp
        'note: dimmethod distinguishes between a%(...) vs a(...) AS INTEGER
        commonarraylist = commonarraylist + varname$ + sp + symbol2fulltypename$(typ$) + sp + str2(dimmethod) + sp + str2(dimshared)
        IF Error_Happened THEN GOTO errmes
        commonarraylistn = commonarraylistn + 1
        IF Error_Happened THEN GOTO errmes

        x = 0

        v$ = varname$
        IF dimmethod = 1 THEN v$ = v$ + typ$
        try = findid(v$)
        IF Error_Happened THEN GOTO errmes
        DO WHILE try
            IF id.arraytype THEN

                t = typname2typ(typ$)
                IF Error_Happened THEN GOTO errmes
                s = typname2typsize
                match = 1
                'note: dimmethod 2 is already matched
                IF dimmethod = 0 THEN
                    t2 = id.arraytype
                    s2 = id.tsize
                    IF (t AND ISFLOAT) <> (t2 AND ISFLOAT) THEN match = 0
                    IF (t AND ISUNSIGNED) <> (t2 AND ISUNSIGNED) THEN match = 0
                    IF (t AND ISSTRING) <> (t2 AND ISSTRING) THEN match = 0
                    IF (t AND ISFIXEDLENGTH) <> (t2 AND ISFIXEDLENGTH) THEN match = 0
                    IF (t AND ISOFFSETINBITS) <> (t2 AND ISOFFSETINBITS) THEN match = 0
                    IF (t AND ISUDT) <> (t2 AND ISUDT) THEN match = 0
                    IF (t AND 511) <> (t2 AND 511) THEN match = 0
                    IF s <> s2 THEN match = 0
                    'check for implicit/explicit declaration match
                    oldmethod = 0: IF LEN(RTRIM$(id.musthave)) THEN oldmethod = 1
                    IF oldmethod <> dimmethod THEN match = 0
                END IF

                IF match THEN
                    x = currentid
                    IF dimshared THEN ids(x).share = 1: idMarkGen = idMarkGen + 1 'share if necessary
                    tlayout$ = RTRIM$(id.cn) + sp + "(" + sp2 + ")"

                    IF dimmethod = 0 THEN
                        IF t AND ISUDT THEN
                            dim2typepassback$ = RTRIM$(udtxcname(t AND 511))
                            IF UCASE$(typ$) = "MEM" AND qbnexprefix_set = 1 AND RTRIM$(udtxcname(t AND 511)) = "_MEM" THEN
                                dim2typepassback$ = MID$(RTRIM$(udtxcname(t AND 511)), 2)
                            END IF
                        ELSE
                            dim2typepassback$ = typ$
                            DO WHILE INSTR(dim2typepassback$, " ")
                                ASC(dim2typepassback$, INSTR(dim2typepassback$, " ")) = ASC(sp)
                            LOOP
                            dim2typepassback$ = SCase2$(dim2typepassback$)
                        END IF
                    END IF 'method 0

                    EXIT DO
                END IF 'match

            END IF 'arraytype
            IF try = 2 THEN findanotherid = 1: try = findid(v$) ELSE try = 0
            IF Error_Happened THEN GOTO errmes
        LOOP

        IF x = 0 THEN x = idn + 1

        'note: the following code only adds include directives, everything else is defered
        'include directive
        'create/clear include file

        'include directive
        'create/clear include file

        'note: elements$="?"
        IF x <> idn + 1 THEN GOTO skipdim 'array already exists
        GOTO dimcommonarray

    END IF
END IF

'is varname on common list?
'******
IF LEN(elements$) THEN 'it's an array
IF subfuncn = 0 THEN 'not in a sub/function


xi = 1
FOR x = 1 TO commonarraylistn
    varname2$ = getelement$(commonarraylist, xi): xi = xi + 1
    typ2$ = getelement$(commonarraylist, xi): xi = xi + 1
    dimmethod2 = VAL(getelement$(commonarraylist, xi)): xi = xi + 1
    dimshared2 = VAL(getelement$(commonarraylist, xi)): xi = xi + 1
    'check if they are similar
    IF varname$ = varname2$ THEN
        IF symbol2fulltypename$(typ$) = typ2$ THEN
            IF Error_Happened THEN GOTO errmes
            IF dimmethod = dimmethod2 THEN

                'match found!
                'enforce shared status (if necessary)
                IF dimshared2 THEN dimshared = dimshared OR 2 'temp force SHARED


            END IF 'method
        END IF 'typ
    END IF 'varname
NEXT
END IF
END IF

dimcommonarray:
retval = dim2(varname$, typ$, dimmethod, elements$)
IF Error_Happened THEN GOTO errmes
IrDimStmt currentid, elements$, redimoption, varname$, typ$
skipdim:
IF dimshared >= 2 THEN dimshared = dimshared - 2

'COMMON array: x is its id (found above, or the one dim2 just created)
IF commonoption <> 0 AND LEN(elements$) > 0 THEN
    IrCommonArr x, dimshared
END IF

'non-array COMMON variable
IF commonoption <> 0 AND LEN(elements$) = 0 THEN
    t = id.t
    e$ = RTRIM$(id.n)
    IF (t AND ISUDT) = 0 THEN
        IF t AND ISFIXEDLENGTH THEN
            e$ = e$ + "$" + str2$(id.tsize)
        ELSE
            e$ = e$ + typevalue2symbol$(t)
            IF Error_Happened THEN GOTO errmes
        END IF
    END IF
    IrCommonVar e$, dimshared
END IF

commonarraylisted:

IF LEN(appendtype$) > 0 AND newDimSyntax = -1 THEN
    IF LEN(dim2typepassback$) THEN appendtype$ = sp + SCase$("As") + sp + dim2typepassback$
    IF newDimSyntaxTypePassBack = 0 THEN
        newDimSyntaxTypePassBack = -1
        l$ = l$ + appendtype$
    END IF
END IF

n2 = numelements(tlayout$)
l$ = l$ + sp + getelement$(tlayout$, 1) + appendname$
IF n2 > 1 THEN
    l$ = l$ + sp2 + getelements$(tlayout$, 2, n2)
END IF

IF LEN(appendtype$) > 0 AND newDimSyntax = 0 THEN
    IF LEN(dim2typepassback$) THEN appendtype$ = sp + SCase$("As") + sp + dim2typepassback$
    l$ = l$ + appendtype$
END IF

'modify first element name to include symbol

dimstatic = olddimstatic

END IF 'listarray=0

IF newDimSyntax THEN RETURN

IF d$ = "," THEN l$ = l$ + sp2 + ",": GOTO dimnext

dimoption = 0
dimshared = 0
redimoption = 0
IF dimstatic = 1 THEN dimstatic = 0
AllowLocalName = 0

layoutdone = 1
IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$

GOTO finishedline
ELSE
    'yes, this is the new dim syntax.
    i = i + 1 'skip "AS"
    newDimSyntaxTypePassBack = 0

    'estabilish the data type:
    appendname$ = ""
    appendtype$ = sp + SCase$("As")
    typ$ = ""
    varname$ = ""
    previousElement$ = ""
    FOR i = i TO n
        d$ = getelement(a$, i)
        IF d$ = "," OR d$ = "(" THEN EXIT FOR
        varname$ = getelement(ca$, i)
        IF LEN(previousElement$) THEN
            typ$ = typ$ + previousElement$ + " "
            appendtype$ = appendtype$ + sp + previousElement$
        END IF
        previousElement$ = d$
        d$ = ""
    NEXT
    appendtype$ = SCase2$(appendtype$) 'capitalise default types (udt override this later if necessary)
    typ$ = RTRIM$(typ$)

    dimnext2:
    notype = 0
    listarray = 0

    IF typ$ = "" OR varname$ = "" THEN a$ = "Expected " + firstelement$ + " AS type variable-list or " + firstelement$ + " variable-name AS type": GOTO errmes

    'get the next element
    IF i >= n + 1 THEN e$ = "" ELSE e$ = getelement(a$, i): i = i + 1

    'check if next element is a ( to create an array
    elements$ = ""

    IF e$ = "(" THEN
        B = 1
        FOR i = i TO n
            e$ = getelement(ca$, i)
            IF e$ = "(" THEN B = B + 1
            IF e$ = ")" THEN B = B - 1
            IF B = 0 THEN EXIT FOR
            IF LEN(elements$) THEN elements$ = elements$ + sp + e$ ELSE elements$ = e$
        NEXT
        IF B <> 0 THEN a$ = "Expected )": GOTO errmes
        i = i + 1 'set i to point to the next element

        IF commonoption THEN elements$ = "?"
        'DIM [SHARED] name() declares a dynamic array whose dimensions come with a later REDIM
        IF LEN(elements$) = 0 AND dimoption = 1 AND commonoption = 0 THEN elements$ = "?"



        'arrayname() means list array to it will automatically be static when it is formally dimensioned later
        'note: listed arrays are always created in dynamic memory, but their contents are not erased
        '      this differs from static arrays from SUB...STATIC and the unique QBNex method -> STATIC arrayname(100)
        IF dimoption = 3 THEN 'STATIC used
        IF LEN(elements$) = 0 THEN 'nothing between brackets
        listarray = 1 'add to static list
    END IF
END IF

'last element was ")"
'get next element
IF i >= n + 1 THEN e$ = "" ELSE e$ = getelement(a$, i): i = i + 1
END IF 'e$="("
d$ = e$

dimmethod = 0

dim2typepassback$ = ""

'does varname have an appended symbol?
s$ = removesymbol$(varname$)
IF Error_Happened THEN GOTO errmes
IF validname(varname$) = 0 THEN a$ = "Invalid variable name": GOTO errmes

IF s$ <> "" THEN
    a$ = "Cannot use type symbol with " + firstelement$ + " AS type variable-list (" + s$ + ")"
    GOTO errmes
END IF

IF d$ <> "" AND d$ <> "," THEN a$ = "DIM: Expected ,": GOTO errmes

newDimSyntax = -1
GOSUB NormalDimBlock
newDimSyntax = 0

IF d$ = "," THEN
    l$ = l$ + sp2 + ","
    varname$ = getelement(ca$, i): i = i + 1
    GOTO dimnext2
END IF

dimoption = 0
dimshared = 0
redimoption = 0
IF dimstatic = 1 THEN dimstatic = 0
AllowLocalName = 0

layoutdone = 1
IF LEN(layout$) = 0 THEN layout$ = l$ ELSE layout$ = layout$ + sp + l$

GOTO finishedline
END IF
END IF
END IF


