FUNCTION arrayreference$ (indexes$, typ)
    '*returns an array reference: idnumber | index$
    '*does not take into consideration the type of the array

    '*expects array id to be passed in the global id structure


    idnumber$ = str2(currentid)

    DIM id2 AS idstruct

    id2 = id

    a$ = indexes$
    typ = id2.arraytype + ISARRAY + ISREFERENCE

    IF a$ = "" THEN 'no indexes passed eg. a()
        r$ = "0"
        GOTO gotarrayindex
    END IF

    'the object of a cast (class_objects.bas) stands where an index would
    IF LEFT$(id2.n, 12) = "__QBNEX0_AT_" THEN
        e$ = evaluate(a$, sourcetyp&)
        IF Error_Happened THEN EXIT FUNCTION
        u = UdtValue&(e$, sourcetyp&)
        IF u = 0 THEN Give_Error "Expected an object": EXIT FUNCTION
        IF UdtFits%(typ AND 511, CLNG(u)) = 0 THEN Give_Error "Expected = similar user defined type": EXIT FUNCTION
        r$ = ""
        GOTO gotarrayindex
    END IF

    n = numelements(a$)

    'find number of elements supplied
    elements = 1
    b = 0
    FOR i = 1 TO n
        a = ASC(getelement(a$, i))
        IF a = 40 THEN b = b + 1
        IF a = 41 THEN b = b - 1
        IF a = 44 AND b = 0 THEN elements = elements + 1
    NEXT

    IF id2.arrayelements = -1 THEN
        IF arrayelementslist(currentid) <> 0 AND elements <> arrayelementslist(currentid) THEN Give_Error "Cannot change the number of elements an array has!": EXIT FUNCTION
        IF elements = 1 THEN id2.arrayelements = 1: ids(currentid).arrayelements = 1 'lucky guess
        arrayelementslist(currentid) = elements
    ELSE
        IF elements <> id2.arrayelements THEN Give_Error "Cannot change the number of elements an array has!": EXIT FUNCTION
    END IF

    firsti = 1
    FOR i = 1 TO n
        l$ = getelement(a$, i)
        IF l$ = "(" THEN b = b + 1
        IF l$ = ")" THEN b = b - 1
        IF (l$ = "," AND b = 0) OR (i = n) THEN
            IF i = n THEN
                IF l$ = "," THEN Give_Error "Array index missing": EXIT FUNCTION
                e$ = evaluatetotyp(getelements$(a$, firsti, i), 64&)
                IF Error_Happened THEN EXIT FUNCTION
            ELSE
                e$ = evaluatetotyp(getelements$(a$, firsti, i - 1), 64&)
                IF Error_Happened THEN EXIT FUNCTION
            END IF
            IF e$ = "" THEN Give_Error "Array index missing": EXIT FUNCTION
            firsti = i + 1
        END IF
    NEXT
    'an element reference carries no index text; only a whole array (no indexes) has the index 0
    r$ = ""
gotarrayindex:

    r$ = idnumber$ + sp3 + r$
    arrayreference$ = r$
    'PRINT "arrayreference returning:" + r$

END FUNCTION

FUNCTION udtreference$ (o$, a$, typ AS LONG)
    'UDT REFERENCE FORMAT
    'idno|udtno|udtelementno|byteoffset
    '     ^udt of the element, not of the id

    obak$ = o$

    'PRINT "called udtreference!"


    r$ = str2$(currentid) + sp3


    o = 0 'the fixed/known part of the offset

    incmem = 0
    IF id.t THEN
        u = id.t AND 511
        IF id.t AND ISINCONVENTIONALMEMORY THEN incmem = 1
    ELSE
        u = id.arraytype AND 511
        IF id.arraytype AND ISINCONVENTIONALMEMORY THEN incmem = 1
    END IF
    E = 0

    n = numelements(a$)
    IF n = 0 THEN GOTO fulludt

    i = 1
udtfindelenext:
    IF getelement$(a$, i) <> "." THEN Give_Error "Expected .": EXIT FUNCTION
    i = i + 1
    n$ = getelement$(a$, i)
    nsym$ = removesymbol(n$): IF LEN(nsym$) THEN ntyp = typname2typ(nsym$): ntypsize = typname2typsize
    IF Error_Happened THEN EXIT FUNCTION

    IF n$ = "" THEN Give_Error "Expected .elementname": EXIT FUNCTION
    n2$ = UdtPadded$(n$)
udtfindele:
    IF E = 0 THEN E = udtxnext(u) ELSE E = udtenext(E)
    IF E = 0 THEN Give_Error "Element not defined": EXIT FUNCTION
    IF udtebytealign(E) THEN
        IF o MOD 8 THEN o = o + (8 - (o MOD 8))
    END IF

    IF udtename(E) <> n2$ THEN
        'increment fixed offset
        o = o + udtesize(E)
        GOTO udtfindele
    END IF

    'check symbol after element's name (if given) is correct
    IF LEN(nsym$) THEN

        IF udtetype(E) AND ISUDT THEN Give_Error "Invalid symbol after user defined type": EXIT FUNCTION
        IF ntyp <> udtetype(E) OR ntypsize <> udtetypesize(E) THEN
            IF nsym$ = "$" AND ((udtetype(E) AND ISFIXEDLENGTH) <> 0) THEN GOTO correctsymbol
            Give_Error "Incorrect symbol after element name": EXIT FUNCTION
        END IF
    END IF
correctsymbol:

    'Move into another UDT structure?
    IF i <> n THEN
        IF (udtetype(E) AND ISUDT) = 0 THEN Give_Error "Expected user defined type": EXIT FUNCTION
        u = udtetype(E) AND 511
        E = 0
        i = i + 1
        GOTO udtfindelenext
    END IF

    'Change e reference to u | 0 reference?
    IF udtetype(E) AND ISUDT THEN
        u = udtetype(E) AND 511
        E = 0
    END IF

fulludt:

    r$ = r$ + str2$(u) + sp3 + str2$(E) + sp3

    IF o MOD 8 THEN Give_Error "QBNex cannot handle bit offsets within user defined types": EXIT FUNCTION
    o = o \ 8

    IF o$ <> "" THEN
        IF o <> 0 THEN 'dont add an unnecessary 0
            o$ = o$ + "+" + str2$(o)
        END IF
    ELSE
        o$ = str2$(o)
    END IF

    r$ = r$ + o$

    udtreference$ = r$
    typ = udtetype(E) + ISUDT + ISREFERENCE

    'full udt override:
    IF E = 0 THEN
        typ = u + ISUDT + ISREFERENCE
    END IF

    IF obak$ <> "" THEN typ = typ + ISARRAY
    IF incmem THEN typ = typ + ISINCONVENTIONALMEMORY

    'print "UDTREF:"+r$+","+str2$(typ)

END FUNCTION

'The symbol of the type that DEFLNG, _DEFINE... give to the name n$, which has none
FUNCTION defaultsymbol$ (n$)
    IF LEFT$(n$, 1) = "_" THEN v = 27 ELSE v = ASC(UCASE$(n$)) - 64
    defaultsymbol$ = defineextaz(v)
END FUNCTION

'The name n$ with the symbol of its default type, if it has none
FUNCTION withdefaultsymbol$ (n$)
    withdefaultsymbol$ = n$
    l$ = n$
    IF LEN(removesymbol$(l$)) THEN EXIT FUNCTION
    IF isoperator(l$) THEN EXIT FUNCTION
    IF isvalidvariable(l$) THEN withdefaultsymbol$ = l$ + defaultsymbol$(l$)
END FUNCTION

'The position of the ) of a$ (which has n elements) that closes the bracket which is open before element i.
'commas: how many there are between the two outside other brackets
FUNCTION matchingbracket (a$, i, n, commas)
    commas = 0: depth = 0
    FOR p = i TO n
        SELECT CASE getelement$(a$, p)
            CASE "(": depth = depth + 1
            CASE ")": depth = depth - 1: IF depth = -1 THEN EXIT FOR
            CASE ",": IF depth = 0 THEN commas = commas + 1
        END SELECT
    NEXT
    matchingbracket = p
END FUNCTION

'The reference to a variable of a TYPE (id; o$: the offset of an array element) with the elements that
'follow element i of a$, which has n. i becomes the position of the last of them
FUNCTION evaluateudt$ (a$, i, n, o$, typ AS LONG)
    depth = 0
    FOR last = i + 1 TO n
        l$ = getelement$(a$, last)
        IF l$ = "(" THEN depth = depth + 1
        IF depth = 0 THEN
            IF l$ = ")" OR isoperator(l$) THEN EXIT FOR
        END IF
        IF l$ = ")" THEN depth = depth - 1
    NEXT
    last = last - 1
    IF last > i THEN e$ = getelements$(a$, i + 1, last)
    evaluateudt$ = udtreference(o$, e$, typ)
    IF Error_Happened THEN EXIT FUNCTION
    i = last
END FUNCTION

'The reference to the element of the array id whose indexes start at element i + 2 of a$, which has n.
'i becomes the position of the last element of the reference
FUNCTION evaluatearray$ (a$, i, n, typ AS LONG)
    arrayid = currentid
    last = matchingbracket(a$, i + 2, n, commas)
    r$ = arrayreference(getelements$(a$, i + 2, last - 1), typ)
    IF Error_Happened THEN EXIT FUNCTION
    i = last
    IF typ AND ISUDT THEN
        getid arrayid
        IF Error_Happened THEN EXIT FUNCTION
        'the offset in bytes
        u = typ AND 511
        s = udtxsize(u)
        IF udtxbytealign(u) THEN s = (s + 7) \ 8
        r$ = evaluateudt$(a$, i, n, "(" + MID$(r$, INSTR(r$, sp3) + 1) + ")*" + str2$(s), typ)
    END IF
    evaluatearray$ = r$
END FUNCTION

'The value (r$, of type typ) of the array, variable or function that the name in element i of a$ (which
'has n) stands for; i becomes the position of the last element that belongs to it.
'0 when nothing has this name; l$ then is the name with its type symbol
FUNCTION evaluatename (a$, i, n, l$, r$, typ AS LONG)
    written$ = getelement$(a$, i)
    IF i < n THEN bracket = (getelement$(a$, i + 1) = "(")
    FOR try_method = 1 TO 4
        l$ = written$
        IF try_method = 2 OR try_method = 4 THEN l$ = withdefaultsymbol$(written$): Error_Happened = 0
        try = findid(l$)
        IF Error_Happened THEN EXIT FUNCTION
        DO WHILE try
            evaluatename = 1
            IF try_method >= 3 OR subfuncn = id.insubfuncn THEN
                constequation = 0
                IF bracket THEN
                    IF id.arraytype THEN r$ = evaluatearray$(a$, i, n, typ): EXIT FUNCTION
                ELSEIF id.t AND ISUDT THEN
                    r$ = evaluateudt$(a$, i, n, "", typ)
                    EXIT FUNCTION
                ELSEIF id.t THEN
                    makeidrefer r$, typ
                    EXIT FUNCTION
                END IF
            END IF
            own = 0
            IF id.subfunc = 1 AND bracket = 0 THEN own = IrIsOwnObject%
            IF id.subfunc = 1 AND own = 0 THEN
                constequation = 0
                IF bracket = 0 THEN r$ = evaluatefunc("", 0, typ): EXIT FUNCTION
                last = matchingbracket(a$, i + 2, n, commas)
                IF last = i + 2 THEN Give_Error "Expected (...)": EXIT FUNCTION
                r$ = evaluatefunc(getelements$(a$, i + 2, last - 1), commas + 1, typ)
                i = last
                EXIT FUNCTION
            END IF
            evaluatename = 0
            try = findnextid&(try, l$)
            IF Error_Happened THEN EXIT FUNCTION
        LOOP
    NEXT
END FUNCTION

'Dimensions the array l$ (written$: as written), which nothing did before its use at element i of a$.
'0 when a$ has no array there
FUNCTION dimusedarray (a$, i, n, l$, written$)
    IF i = n THEN EXIT FUNCTION
    IF getelement$(a$, i + 1) <> "(" THEN EXIT FUNCTION
    IF isoperator(l$) THEN EXIT FUNCTION
    IF isvalidvariable(l$) = 0 THEN EXIT FUNCTION
    dtyp$ = removesymbol(l$)
    IF Error_Happened THEN EXIT FUNCTION
    IF optionexplicit OR optionexplicitarray THEN Give_Error "Array '" + l$ + "' (" + symbol2fulltypename$(dtyp$) + ") not defined": EXIT FUNCTION

    ignore = matchingbracket(a$, i + 2, n, commas)
    indexes$ = "10": FOR x = 1 TO commas: indexes$ = indexes$ + sp + "," + sp + "10": NEXT
    olddimstatic = dimstatic
    method = 1
    IF subfuncn THEN
        'static array declared by STATIC name()?
        xi = 1
        FOR x = 1 TO staticarraylistn
            varname2$ = getelement$(staticarraylist, xi)
            typ2$ = getelement$(staticarraylist, xi + 1)
            dimmethod2 = VAL(getelement$(staticarraylist, xi + 2))
            xi = xi + 3
            IF UCASE$(l$) = UCASE$(varname2$) THEN
                name$ = written$: s$ = removesymbol(name$)
                IF symbol2fulltypename$(dtyp$) = typ2$ OR (dimmethod2 = 0 AND s$ = "") THEN
                    IF Error_Happened THEN EXIT FUNCTION
                    l$ = varname2$
                    dtyp$ = typ2$
                    method = dimmethod2
                    dimstatic = 3
                END IF
                IF Error_Happened THEN EXIT FUNCTION
            END IF
        NEXT
    END IF
    ignore = dim2(l$, dtyp$, method, indexes$)
    IF Error_Happened THEN EXIT FUNCTION
    dimstatic = olddimstatic
    dimusedarray = 1
END FUNCTION

'Splits the expression a$ into blocks: operators, numbers, text and names nothing has yet as they are
'(evaledblock 0), and the values of brackets (1), variables and functions (2). Returns their number
FUNCTION splitexpression (a$, block() AS STRING, evaledblock() AS INTEGER, blocktype() AS LONG)
    n = numelements(a$)
    b = 0 'bracketting level
    FOR i = 1 TO n
        l$ = getelement$(a$, i)
        found = 0
        IF b = 0 THEN 'don't evaluate anything within brackets
            'an operator, bracket, comma, number or string is no name: findid would find
            'nothing (a name starts with a letter or _), so only its "not found" stays
            IF LEN(l$) THEN c = ASC(l$) ELSE c = 65
            IF (c < 65 OR c > 90) AND (c < 97 OR c > 122) AND c <> 95 THEN
                findidsecondarg = "": findanotherid = 0: findidinternal = 0: currentid = -1
            ELSE
                DO
                    found = evaluatename(a$, i, n, name$, e$, typ2&)
                    IF Error_Happened THEN EXIT FUNCTION
                    IF found THEN EXIT DO
                    dimensioned = dimusedarray(a$, i, n, name$, l$)
                    IF Error_Happened THEN EXIT FUNCTION
                LOOP WHILE dimensioned
            END IF
        END IF
        IF found THEN
            blockn = blockn + 1
            block(blockn) = e$
            evaledblock(blockn) = 2
            blocktype(blockn) = typ2&
        END IF

        IF l$ = "(" THEN
            IF b = 0 THEN i1 = i + 1
            b = b + 1
        END IF
        IF b = 0 AND found = 0 THEN
            blockn = blockn + 1
            block(blockn) = l$
            evaledblock(blockn) = 0
        END IF
        IF l$ = ")" THEN
            b = b - 1
            IF b = 0 THEN
                e$ = evaluate(getelements$(a$, i1, i - 1), typ2&)
                IF Error_Happened THEN EXIT FUNCTION
                blockn = blockn + 1
                IF typ2& AND ISPOINTER THEN block(blockn) = e$ ELSE block(blockn) = "@"
                evaledblock(blockn) = 1
                blocktype(blockn) = typ2&
            END IF
        END IF
    NEXT
    splitexpression = blockn
END FUNCTION

'The type of the number num$
FUNCTION numbertype& (num$)
    IF INSTR(num$, "E") THEN
        numbertype& = SINGLETYPE - ISPOINTER
    ELSEIF INSTR(num$, "D") THEN
        numbertype& = DOUBLETYPE - ISPOINTER
    ELSEIF INSTR(num$, "F") THEN
        numbertype& = FLOATTYPE - ISPOINTER
    ELSE
        n$ = num$
        t = typname2typ(removesymbol$(n$))
        IF t AND ISPOINTER THEN t = t - ISPOINTER
        numbertype& = t
    END IF
END FUNCTION

'The reference (r$, of type typ) to the variable l$, which is made here unless this expression already
'did (a=b+b)
SUB usevariable (l$, r$, typ AS LONG)
    n$ = l$
    typ$ = removesymbol$(n$)
    IF Error_Happened THEN EXIT SUB
    IF LEN(typ$) = 0 THEN typ$ = defaultsymbol$(n$)

    try = findid(n$ + typ$)
    IF Error_Happened THEN EXIT SUB
    DO WHILE try
        IF id.t <> 0 AND (id.t AND ISUDT) = 0 THEN EXIT DO
        try = findnextid&(try, n$ + typ$)
        IF Error_Happened THEN EXIT SUB
    LOOP
    IF try = 0 THEN
        IF optionexplicit THEN Give_Error "Variable '" + n$ + "' (" + symbol2fulltypename$(typ$) + ") not defined": EXIT SUB
        ignore = dim2(n$, typ$, 1, "")
        MarkVariableUsed createdVariable$
        IF Error_Happened THEN EXIT SUB
    END IF
    constequation = 0
    makeidrefer r$, typ
END SUB

'The value (r$, of type typ) of a number, text or variable not in use yet
SUB evaluateliteral (l$, r$, typ AS LONG)
    c = ASC(LEFT$(l$, 1))
    IF c = 45 OR (c >= 48 AND c <= 57) THEN
        typ = numbertype&(l$)
        r$ = "@"
    ELSEIF c = 34 THEN
        typ = ISSTRING
        r$ = "@"
    ELSEIF isvalidvariable(l$) THEN
        usevariable l$, r$, typ
    ELSE
        Give_Error "Invalid expression"
    END IF
END SUB

'The value of the expression a2$: "@", or what refer$ takes for a reference. typ becomes its type
FUNCTION evaluate$ (a2$, typ AS LONG)
    typ = -1
    IF a2$ = "" THEN Give_Error "Syntax error": EXIT FUNCTION

    'the blocks never outnumber the elements
    blockmax = numelements(a2$) + 1
    DIM block(blockmax) AS STRING
    DIM evaledblock(blockmax) AS INTEGER
    DIM blocktype(blockmax) AS LONG
    blockn = splitexpression(a2$, block(), evaledblock(), blocktype())
    IF Error_Happened THEN EXIT FUNCTION

    FOR i = 1 TO blockn
        IF isoperator(block(i)) = 0 THEN
            IF evaledblock(i) = 0 THEN
                evaluateliteral block(i), e$, t&
                IF Error_Happened THEN EXIT FUNCTION
                block(i) = e$
                blocktype(i) = t&
                evaledblock(i) = 1
            END IF
            IF blockn > 1 AND (blocktype(i) AND ISUDT) <> 0 THEN
                IF UdtIsValue%(block(i), blocktype(i)) THEN Give_Error "User defined types in expressions are invalid": EXIT FUNCTION
            END IF
            IF blocktype(i) AND ISREFERENCE THEN
                IF blockn = 1 THEN
                    typ = blocktype(1)
                    evaluate$ = block(1)
                    EXIT FUNCTION
                END IF
                t& = blocktype(i)
                block(i) = refer(block(i), t&, 0)
                blocktype(i) = t&
                IF Error_Happened THEN EXIT FUNCTION
            END IF
        END IF
    NEXT

    IF isoperator(block(1)) THEN typ = blocktype(2) ELSE typ = blocktype(1)
    nonop = 0 'values one after the other
    FOR i = 1 TO blockn
        isop = 0
        IF evaledblock(i) = 0 THEN isop = isoperator(block(i))
        IF isop THEN
            o$ = block(i)
            IF operatorusage(o$, typ, lhs&, rhs&, result&) = 2 THEN 'unary: its operand is one more value
                nonop = nonop + 1
            ELSE
                nonop = 1
                IF i > 1 THEN before = evaledblock(i - 1) ELSE before = 0
                IF before = 0 THEN
                    IF blockn = 1 AND o$ = "-" THEN where$ = "after" ELSE where$ = "before"
                    Give_Error "Expected variable/value " + where$ + " '" + UCASE$(o$) + "'": EXIT FUNCTION
                END IF
                block(i - 1) = ""
            END IF
            IF i < blockn THEN after = evaledblock(i + 1) ELSE after = 0
            IF after = 0 THEN Give_Error "Expected variable/value after '" + OperatorName$(o$) + "'": EXIT FUNCTION
            t& = blocktype(i + 1)
            typ = operationtype&(o$, (typ), t&)
            IF Error_Happened THEN EXIT FUNCTION
            'the result is a new value, in the place of the right one
            block(i) = ""
            i = i + 1
            block(i) = "@"
        ELSE
            nonop = nonop + 1
        END IF
        IF nonop > 1 THEN Give_Error "Expected operator in equation": EXIT FUNCTION
    NEXT

    FOR i = 1 TO blockn
        r$ = r$ + block(i)
    NEXT
    evaluate$ = r$
END FUNCTION

'The value of _IIF(condition, a, b), which evaluates only the chosen value (like a conditional
'expression), or of _TOSTR$(x), which is x for a string and LTRIM$(STR$(x)) for a number
'(string interpolation). n$ is the function's name, a$ its arguments
FUNCTION evaluatechoice$ (n$, a$, typ AS LONG)
    DIM argvalue(1 TO 3) AS STRING
    DIM argtyp(1 TO 3) AS LONG
    argn = 0: b = 0: firsti = 1
    n = numelements(a$)
    FOR i = 1 TO n
        l$ = getelement(a$, i)
        IF l$ = "(" THEN b = b + 1
        IF l$ = ")" THEN b = b - 1
        IF (l$ = "," AND b = 0) OR i = n THEN
            argn = argn + 1
            IF argn > 3 THEN EXIT FOR
            IF i = n THEN e$ = getelements$(a$, firsti, i) ELSE e$ = getelements$(a$, firsti, i - 1)
            e$ = evaluate(e$, sourcetyp)
            IF Error_Happened THEN EXIT FUNCTION
            readplainvalue e$, sourcetyp, "in " + n$
            IF Error_Happened THEN EXIT FUNCTION
            argvalue(argn) = e$: argtyp(argn) = sourcetyp
            firsti = i + 1
        END IF
    NEXT

    IF n$ = "_TOSTR" THEN
        IF argn <> 1 THEN Give_Error "Expected _TOSTR$(value)": EXIT FUNCTION
        typ = STRINGTYPE - ISPOINTER
        IF argtyp(1) AND ISSTRING THEN evaluatechoice$ = argvalue(1) ELSE evaluatechoice$ = "@"
        EXIT FUNCTION
    END IF

    IF argn <> 3 THEN Give_Error "Expected _IIF(condition, value-if-true, value-if-false)": EXIT FUNCTION
    IF argtyp(1) AND ISSTRING THEN Give_Error "_IIF condition must be numeric": EXIT FUNCTION
    IF (argtyp(2) AND ISSTRING) <> (argtyp(3) AND ISSTRING) THEN Give_Error "_IIF values must both be strings or both be numbers": EXIT FUNCTION
    IF argtyp(2) AND ISSTRING THEN typ = STRINGTYPE - ISPOINTER ELSE typ = IifType&(argtyp(2), argtyp(3))
    evaluatechoice$ = "@"
END FUNCTION

'Reads the evaluated e$ as a number or a string: a whole TYPE value or array is refused,
'an element or a field of a TYPE (p.x) is read. where$ ends the error message
SUB readplainvalue (e$, sourcetyp AS LONG, where$)
    IF (sourcetyp AND ISARRAY) <> 0 AND RIGHT$(e$, 2) = sp3 + "0" THEN Give_Error "Expected a number or a string " + where$: EXIT SUB
    IF (sourcetyp AND ISREFERENCE) THEN e$ = refer(e$, sourcetyp, 0)
    IF Error_Happened THEN EXIT SUB
    IF (sourcetyp AND ISUDT) THEN Give_Error "Expected a number or a string " + where$
END SUB

'The type of the value that _MK$ or _CV converts, from its type symbol; 0 when it is not a number type
FUNCTION packedtype& (symbol$)
    t = typname2typ(symbol$)
    IF t = 0 OR (t AND (ISSTRING + ISUDT)) <> 0 THEN EXIT FUNCTION
    IF t AND ISOFFSETINBITS THEN 'a _BIT value is packed as 64 bits
        IF t AND ISUNSIGNED THEN t = UINTEGER64TYPE ELSE t = INTEGER64TYPE
    END IF
    packedtype& = t - ISPOINTER
END FUNCTION

'The type symbol of a function that packs a number into a string or unpacks it (MKI$, CVI ...);
'"" for _MK$ and _CV, whose first argument names the type
FUNCTION packedsymbol$ (n$)
    SELECT CASE n$
        CASE "MKI", "CVI": packedsymbol$ = "%"
        CASE "MKL", "CVL": packedsymbol$ = "&"
        CASE "MKS", "CVS": packedsymbol$ = "!"
        CASE "MKD", "CVD": packedsymbol$ = "#"
    END SELECT
END FUNCTION

'The type _MEMGET(block, offset, type) reads; e$ is the type as written
FUNCTION memgettype& (e$)
    e$ = UCASE$(e$)
    IF INSTR(e$, sp + "*" + sp) THEN 'multiplier will have an appended %,& or && symbol
        IF RIGHT$(e$, 2) = "&&" THEN
            e$ = LEFT$(e$, LEN(e$) - 2)
        ELSE
            IF RIGHT$(e$, 1) = "&" OR RIGHT$(e$, 1) = "%" THEN e$ = LEFT$(e$, LEN(e$) - 1)
        END IF
    END IF
    'the elements are joined by the separator, the type name is written with blanks
    '(STRING * 4 was "Invalid number/constant after STRING * type")
    DO WHILE INSTR(e$, sp): MID$(e$, INSTR(e$, sp), 1) = " ": LOOP
    t = typname2typ(e$)
    IF t = 0 THEN Give_Error "Invalid TYPE name": EXIT FUNCTION
    IF t AND ISOFFSETINBITS THEN Give_Error qbnexprefix$ + "BIT TYPE unsupported": EXIT FUNCTION
    IF t AND ISSTRING THEN
        IF (t AND ISFIXEDLENGTH) = 0 THEN Give_Error "Expected STRING * ...": EXIT FUNCTION
    ELSEIF t AND ISUDT THEN
        t = ISUDT + ISPOINTER + (t AND 511)
    ELSE
        IF t AND ISPOINTER THEN t = t - ISPOINTER
    END IF
    memgettype& = t
END FUNCTION

'The type of a function of one number that has a type of its own (INT, CINT, HEX$ ...), after
'reading its evaluated argument e$; 0 when n$ is another function. dollar: the name ends in $
FUNCTION numberfunctype& (n$, dollar, e$, sourcetyp AS LONG)
    SELECT CASE n$
        CASE "CDBL", "CSNG", "CLNG", "CINT"
            IF (sourcetyp AND ISOFFSET) THEN Give_Error "Cannot convert _OFFSET type to other types": EXIT FUNCTION
        CASE "_BIN", "OCT", "HEX"
            IF dollar = 0 THEN EXIT FUNCTION
        CASE "EXP", "INT", "FIX", "_ROUND"
        CASE ELSE
            EXIT FUNCTION
    END SELECT

    IF (sourcetyp AND ISSTRING) THEN Give_Error "Expected numeric value": EXIT FUNCTION
    IF (sourcetyp AND ISREFERENCE) THEN e$ = refer(e$, sourcetyp, 0)
    IF Error_Happened THEN EXIT FUNCTION

    SELECT CASE n$
        CASE "_BIN", "OCT", "HEX": numberfunctype& = STRINGTYPE - ISPOINTER
        CASE "CDBL": numberfunctype& = DOUBLETYPE - ISPOINTER
        CASE "CSNG": numberfunctype& = SINGLETYPE - ISPOINTER
        CASE "CLNG": numberfunctype& = LONGTYPE - ISPOINTER
        CASE "CINT": numberfunctype& = INTEGERTYPE - ISPOINTER
        CASE "INT", "FIX": numberfunctype& = sourcetyp
        CASE "_ROUND"
            numberfunctype& = INTEGER64TYPE - ISPOINTER
            IF (sourcetyp AND ISOFFSET) THEN
                IF sourcetyp AND ISUNSIGNED THEN numberfunctype& = UOFFSETTYPE - ISPOINTER ELSE numberfunctype& = OFFSETTYPE - ISPOINTER
            END IF
        CASE "EXP"
            'SINGLE for a SINGLE or an up to 16-bit integer argument, otherwise _FLOAT
            bits = sourcetyp AND 511
            IF (sourcetyp AND ISFLOAT) THEN
                small = (bits = 32)
            ELSE
                small = (bits <= 16 AND (sourcetyp AND ISOFFSETINBITS) = 0)
            END IF
            IF small THEN numberfunctype& = SINGLETYPE - ISPOINTER ELSE numberfunctype& = FLOATTYPE - ISPOINTER
    END SELECT
END FUNCTION

'The value of SADD, VARPTR, VARPTR$ or VARSEG of the evaluated argument e$; "" when n$ is another
'function. dollar: the name ends in $
FUNCTION addressfunc$ (n$, dollar, e$, sourcetyp AS LONG, typ AS LONG)
    SELECT CASE n$
        CASE "SADD"
            IF (sourcetyp AND ISREFERENCE) = 0 OR (sourcetyp AND ISFIXEDLENGTH) <> 0 THEN
                Give_Error "SADD only accepts variable-length string variables": EXIT FUNCTION
            END IF
        CASE "VARPTR", "VARSEG"
            'VARPTR$ of a string expression: the back end stores the value and points at it,
            'so DRAW "X" + VARPTR$(a$ + "...") and PLAY "X" + VARPTR$(...) work
            IF n$ = "VARPTR" AND dollar <> 0 AND (sourcetyp AND ISREFERENCE) = 0 AND (sourcetyp AND ISSTRING) <> 0 THEN
                typ = ISSTRING
                addressfunc$ = "@"
                EXIT FUNCTION
            END IF
            IF (sourcetyp AND ISREFERENCE) = 0 THEN Give_Error "Expected reference to a variable/array": EXIT FUNCTION
        CASE ELSE
            EXIT FUNCTION
    END SELECT

    IF n$ = "VARPTR" AND dollar <> 0 THEN typ = ISSTRING ELSE typ = 64&
    addressfunc$ = "@"
    id1 = VAL(e$)

    IF (sourcetyp AND ISINCONVENTIONALMEMORY) = 0 THEN
        recompile = 1
        cmemlist(id1) = 1
        addressfunc$ = "[CONVENTIONAL_MEMORY_REQUIRED]"
        EXIT FUNCTION
    END IF

    IF n$ = "SADD" THEN
        ignore$ = refer(e$, sourcetyp, 0)
    ELSEIF n$ = "VARSEG" THEN
        'variable-length strings, and single variables other than SUB/FUNCTION arguments, are in DBLOCK
        getid id1
        IF Error_Happened THEN EXIT FUNCTION
        IF (sourcetyp AND ISARRAY) THEN
            IF (sourcetyp AND ISSTRING) <> 0 AND (sourcetyp AND ISFIXEDLENGTH) = 0 THEN addressfunc$ = "80"
        ELSEIF id.sfarg = 0 OR (sourcetyp AND ISSTRING) <> 0 THEN
            addressfunc$ = "80"
        END IF
    ELSEIF (sourcetyp AND ISARRAY) THEN
        IF dollar THEN 'VARPTR$
            IF (sourcetyp AND ISSTRING) = 0 OR (sourcetyp AND ISFIXEDLENGTH) <> 0 THEN Give_Error "VARPTR$ only accepts variable-length string arrays": EXIT FUNCTION
        ELSE
            IF (sourcetyp AND ISOFFSETINBITS) THEN Give_Error "VARPTR cannot reference _BIT type arrays": EXIT FUNCTION
        END IF
    END IF
END FUNCTION

'The variable must be in conventional memory when the parameter argn of SUB/FUNCTION targetid is:
'compile again with it there
SUB matchconventional (targetid, argn, idnum)
    IF MID$(sfcmemargs(targetid), argn, 1) <> CHR$(1) THEN EXIT SUB
    IF cmemlist(idnum) THEN EXIT SUB
    cmemlist(idnum) = 1
    recompile = 1
END SUB

'Whether the array reference e$ is arrayname() and not an element
FUNCTION iswholearray (e$, typ AS LONG)
    IF typ AND ISUDT THEN 'id, u, e and the offset
        x = INSTR(INSTR(INSTR(e$, sp3) + 1, e$, sp3) + 1, e$, sp3)
        iswholearray = (MID$(e$, x + 1, 4) = "(0)*")
    ELSE
        iswholearray = (RIGHT$(e$, 2) = sp3 + "0")
    END IF
END FUNCTION

'Passes the whole array e$ to the parameter argn of targetid, whose description is id2. kind$: "sub" or "function"
SUB passarray (kind$, id2 AS idstruct, targetid, argn, targettyp AS LONG, e$, sourcetyp AS LONG)
    IF (sourcetyp AND ISREFERENCE) = 0 OR (sourcetyp AND ISARRAY) = 0 THEN Give_Error "Expected arrayname()": EXIT SUB

    'check arrays are of same type
    elementflags = 511 + ISOFFSETINBITS + ISUDT + ISSTRING + ISFIXEDLENGTH + ISFLOAT
    IF (sourcetyp AND elementflags) <> (targettyp AND elementflags) THEN Give_Error "Incorrect array type passed to " + kind$: EXIT SUB

    IF iswholearray(e$, sourcetyp) = 0 THEN Give_Error "Expected arrayname()": EXIT SUB

    idnum = VAL(e$)
    getid idnum
    IF Error_Happened THEN EXIT SUB

    IF targettyp AND ISFIXEDLENGTH THEN
        IF id.tsize <> CVL(MID$(id2.argsize, argn * 4 - 3, 4)) THEN Give_Error "Incorrect array type passed to " + kind$: EXIT SUB
    END IF

    matchconventional targetid, argn, idnum

    IF id.linkid = 0 THEN
        'if id.linkid is 0, it means the number of array elements is definietly
        'known of the array being passed, this is not some "fake"/unknown array.
        'using the numer of array elements of a fake array would be dangerous!
        nelereq = ASC(id2.nelereq, argn)
        IF nelereq = 0 THEN
            'the number of array elements required is unknown: this array sets it
            IF id.arrayelements > 0 THEN MID$(id2.nelereq, argn, 1) = CHR$(id.arrayelements)
            ids(targetid) = id2: idMarkGen = idMarkGen + 1
        ELSEIF id.arrayelements = -1 AND (arrayelementslist(idnum) = 0 OR arrayelementslist(idnum) = nelereq) THEN
            'DIM a(): the parameter tells the number of its array elements
            IF nelereq = 1 THEN ids(idnum).arrayelements = 1
            arrayelementslist(idnum) = nelereq
        ELSE
            IF id.arrayelements <> nelereq THEN Give_Error "Passing arrays with a differing number of elements to a SUB/FUNCTION is not supported": EXIT SUB
        END IF
    END IF

    e$ = refer(e$, sourcetyp, 1)
END SUB

'Passes e$ by reference to the parameter argn of targetid when it is a variable or element of the
'parameter's type, or an array. Returns 0 when the value must be passed instead
FUNCTION passbyreference (kind$, id2 AS idstruct, targetid, argn, targettyp AS LONG, e$, sourcetyp AS LONG)
    IF (targettyp AND ISARRAY) THEN
        passbyreference = 1
        passarray kind$, id2, targetid, argn, targettyp, e$, sourcetyp
        EXIT FUNCTION
    END IF
    IF (sourcetyp AND ISREFERENCE) = 0 THEN EXIT FUNCTION
    IF sourcetyp AND ISARRAY THEN
        IF iswholearray(e$, sourcetyp) THEN Give_Error "The array " + CHR$(34) + RTRIM$(ids(VAL(e$)).n) + "()" + CHR$(34) + " is passed to " + kind$ + ", which takes a single value here": EXIT FUNCTION
    END IF
    idnum = VAL(e$) 'id# of sourcetyp

    IF (targettyp AND ISSTRING) = 0 THEN
        'compare types without the flags that do not matter
        '(ISPOINTER, ISREFERENCE, ISINCONVENTIONALMEMORY, ISARRAY)
        valueflags = 511 + ISOFFSETINBITS + ISUDT + ISFLOAT + ISSTRING
        t = sourcetyp AND valueflags
        IF (targettyp AND ISUDT) = 0 AND (t AND ISUDT) <> 0 THEN t = t - ISUDT
        IF t <> (targettyp AND valueflags) THEN
            IF (targettyp AND ISUDT) = 0 THEN EXIT FUNCTION
            IF UdtFits%(targettyp AND 511, UdtValue&(e$, sourcetyp)) = 0 THEN EXIT FUNCTION
        END IF
        passbyreference = 1

        IF sourcetyp AND ISUDT THEN 'udt/udt array
            getid idnum
        ELSEIF sourcetyp AND ISARRAY THEN
            IF (t AND ISOFFSETINBITS) THEN Give_Error "Cannot pass BIT array offsets": EXIT FUNCTION
            e$ = refer(e$, sourcetyp, 0)
        ELSE
            e$ = refer(e$, sourcetyp, 1)
        END IF
        IF Error_Happened THEN EXIT FUNCTION
    END IF

    matchconventional targetid, argn, idnum
END FUNCTION

'Passes the value of e$: its type must fit the parameter, and a reference is read. nth is the number
'of the argument in messages, args the number the SUB/FUNCTION takes, anynumber set when any number type is right
SUB passbyvalue (kind$, procName$, nth, args, targettyp AS LONG, anynumber, e$, sourcetyp AS LONG)
    DIM shown AS LONG, own AS LONG
    'the object a method is called for is no argument in the messages
    shown = nth: own = args
    IF LEFT$(procName$, 8) = "__QBNEX_" OR LEFT$(procName$, 13) = "__QBNEX0_LET_" THEN shown = nth - 1: own = args - 1

    'an object that a FUNCTION gives, or one in brackets
    IF (targettyp AND ISUDT) <> 0 AND anynumber = 0 THEN
        u = UdtValue&(e$, sourcetyp)
        IF udtxclass(u) THEN
            IF UdtFits%(targettyp AND 511, CLNG(u)) THEN EXIT SUB
        END IF
    END IF

    IF (targettyp AND ISSTRING) <> (sourcetyp AND ISSTRING) THEN
        IF targettyp AND ISSTRING THEN need$ = "string" ELSE need$ = "number"
        IF own = 1 THEN
            Give_Error UCASE$(LEFT$(need$, 1)) + MID$(need$, 2) + " required for " + kind$
        ELSE
            Give_Error str_nth$(shown) + " " + kind$ + " argument requires a " + need$
        END IF
        EXIT SUB
    END IF

    'change to "non-pointer" value
    IF (sourcetyp AND ISREFERENCE) THEN e$ = refer(e$, sourcetyp, 0)
    IF Error_Happened THEN EXIT SUB

    IF (targettyp AND ISUDT) = 0 AND (sourcetyp AND ISUDT) <> 0 THEN Give_Error "User defined types in expressions are invalid": EXIT SUB
    IF anynumber THEN
        IF sourcetyp AND ISUDT THEN Give_Error "Number required for " + kind$
        EXIT SUB
    END IF
    IF (targettyp AND ISUDT) = 0 THEN EXIT SUB

    x$ = RTRIM$(udtxcname(targettyp AND 511))
    IF qbnexprefix_set <> 0 AND x$ = "_MEM" THEN x$ = "MEM"
    IF own = 1 THEN
        Give_Error "TYPE '" + x$ + "' required for " + kind$
    ELSE
        Give_Error str_nth$(shown) + " " + kind$ + " argument requires TYPE '" + x$ + "'"
    END IF
END SUB

'Reports a wrong number of arguments of the function id2
SUB wrongargcount (id2 AS idstruct)
    IF LEN(id2.hr_syntax) > 0 THEN
        Give_Error "Incorrect number of arguments - Reference: " + id2.hr_syntax
    ELSE
        Give_Error "Incorrect number of arguments passed to function"
    END IF
END SUB

'Whether the function id2 (n$) without a special format can be called with args arguments
FUNCTION argcountfits (id2 AS idstruct, n$, args)
    IF id2.args = args THEN argcountfits = 1: EXIT FUNCTION
    IF n$ = "ASC" AND args = 2 THEN argcountfits = 1: EXIT FUNCTION
    'a variadic DECLARE LIBRARY function (last parameter ...): more arguments may follow
    IF id2.ccall <> 0 AND args > id2.args THEN
        IF INSTR(IrVarArgs, CHR$(1) + LTRIM$(RTRIM$(removecast$(RTRIM$(id2.callname)))) + CHR$(1)) THEN argcountfits = 1: EXIT FUNCTION
    END IF
    IF id2.overloaded = -1 AND (args >= id2.minargs AND args <= id2.args) THEN argcountfits = 1
END FUNCTION

'Checks the argument e$ (the elements as written) of the function id2 for its parameter argn. Returns 1
'when it settles the value of the function: r$ and its type typ. sourcetyp becomes the argument's type.
'symbol$ is the type symbol of a function that packs or unpacks numbers (MKI$, _CV ...)
FUNCTION evaluatefuncarg (id2 AS idstruct, n$, targetid, args AS LONG, argn, nth, symbol$, e$, sourcetyp AS LONG, r$, typ AS LONG)
    dollar = (RTRIM$(id2.musthave) = "$")
    IF LEFT$(e$, 2) = "(" + sp THEN dereference = 1 ELSE dereference = 0

    IF n$ = "INPUT" AND dollar <> 0 AND argn = 2 THEN
        IF LEFT$(e$, 2) = "#" + sp THEN e$ = RIGHT$(e$, LEN(e$) - 2)
    END IF

    IF n$ = "ASC" AND argn = 2 THEN
        e$ = evaluatetotyp$(e$, 32&)
        typ = LONGTYPE - ISPOINTER
        evaluatefuncarg = 1: EXIT FUNCTION
    END IF

    '_OFFSET(name) of a SUB/FUNCTION is the address of a C function that runs it (a callback for
    'library code)
    IF n$ = "_OFFSET" THEN
        IF LEN(IrProcAddrName$(e$)) THEN
            IF IrProcAddrBad THEN Give_Error "_OFFSET of a SUB/FUNCTION: its parameters must be numbers or variable-length strings": EXIT FUNCTION
            r$ = "@": typ = UOFFSETTYPE - ISPOINTER
            evaluatefuncarg = 1: EXIT FUNCTION
        END IF
    END IF

    e2$ = e$
    e$ = evaluate(e$, sourcetyp)
    IF Error_Happened THEN EXIT FUNCTION

    'the ... part of a variadic DECLARE LIBRARY function: any number or string
    IF argn > id2.args THEN readplainvalue e$, sourcetyp, "after the declared arguments": EXIT FUNCTION
    targettyp = CVL(MID$(id2.arg, argn * 4 - 3, 4))

    SELECT CASE n$
        CASE "_MEM", "_OFFSET", "VARPTR", "VARSEG"
            IF udtxclass(UdtValue&(e$, sourcetyp)) THEN Give_Error "The address of an object cannot be taken": EXIT FUNCTION
    END SELECT
    SELECT CASE n$
        CASE "_MEM"
            IF argn = 1 THEN
                IF args = 1 THEN targettyp = -7
                IF args = 2 AND (sourcetyp AND ISOFFSET) = 0 THEN Give_Error "Expected _MEM(_OFFSET-value,...)": EXIT FUNCTION
            END IF

        CASE "_OFFSET"
            IF (sourcetyp AND ISREFERENCE) = 0 THEN Give_Error qbnexprefix$ + "OFFSET expects the name of a variable/array": EXIT FUNCTION
            IF (sourcetyp AND ISARRAY) <> 0 AND (sourcetyp AND ISOFFSETINBITS) <> 0 THEN Give_Error qbnexprefix$ + "OFFSET cannot reference _BIT type arrays": EXIT FUNCTION
            ignore$ = evaluatetotyp$(e2$, -6)
            r$ = "@": typ = UOFFSETTYPE - ISPOINTER
            evaluatefuncarg = 1: EXIT FUNCTION

        CASE "MKSMBF", "MKDMBF"
            IF (sourcetyp AND ISOFFSET) <> 0 AND dollar <> 0 THEN Give_Error "Cannot convert _OFFSET type to other types": EXIT FUNCTION

        CASE "ENVIRON"
            IF sourcetyp AND ISSTRING THEN
                IF sourcetyp AND ISREFERENCE THEN e$ = refer(e$, sourcetyp, 0)
                EXIT FUNCTION
            END IF

        CASE "LEN"
            typ = LONGTYPE - ISPOINTER
            evaluatefuncarg = 1
            IF (sourcetyp AND ISREFERENCE) THEN
                r$ = evaluatetotyp$(e2$, -5) 'use evaluatetotyp to get 'element' size
            ELSEIF sourcetyp AND ISSTRING THEN
                r$ = "@" 'a string expression
            ELSE
                Give_Error "String expression or variable name required in LEN statement"
            END IF
            EXIT FUNCTION

        CASE "MKI", "MKL", "MKS", "MKD", "_MK"
            targettyp = packedtype&(symbol$)
            IF targettyp = 0 THEN Give_Error qbnexprefix$ + "MK only accepts numeric types": EXIT FUNCTION

        CASE "CVI", "CVL", "CVS", "CVD", "_CV"
            IF (sourcetyp AND ISSTRING) = 0 THEN Give_Error RTRIM$(id2.n) + " requires a STRING argument": EXIT FUNCTION
            IF (sourcetyp AND ISREFERENCE) THEN e$ = refer(e$, sourcetyp, 0)
            IF Error_Happened THEN EXIT FUNCTION
            typ = packedtype&(symbol$)
            IF typ = 0 THEN Give_Error qbnexprefix$ + "CV cannot return STRING type!": EXIT FUNCTION
            r$ = "@"
            evaluatefuncarg = 1: EXIT FUNCTION

        CASE "STRING" 'the character can be given as a string
            IF argn = 2 AND (sourcetyp AND ISSTRING) <> 0 THEN
                IF (sourcetyp AND ISREFERENCE) THEN e$ = refer(e$, sourcetyp, 0)
                IF Error_Happened THEN EXIT FUNCTION
                sourcetyp = 64&
                e$ = "@"
            END IF
    END SELECT

    t = numberfunctype&(n$, dollar, e$, sourcetyp)
    IF Error_Happened THEN EXIT FUNCTION
    IF t THEN r$ = "@": typ = t: evaluatefuncarg = 1: EXIT FUNCTION

    address$ = addressfunc$(n$, dollar, e$, sourcetyp, typ)
    IF Error_Happened THEN EXIT FUNCTION
    IF LEN(address$) THEN r$ = address$: evaluatefuncarg = 1: EXIT FUNCTION

    passfuncarg id2, targetid, argn, nth, targettyp, dereference, e2$, e$, sourcetyp
END FUNCTION

'Passes the evaluated argument e$ (e2$ as written) to the parameter argn, of the type targettyp, of the
'function id2. dereference: the argument is in brackets, so its value is passed
SUB passfuncarg (id2 AS idstruct, targetid, argn, nth, targettyp AS LONG, dereference, e2$, e$, sourcetyp AS LONG)
    SELECT CASE targettyp
        CASE -2, -7, -8 'a block over a variable: evaluatetotyp$ knows these types
            e$ = evaluatetotyp(e2$, targettyp)
            EXIT SUB
    END SELECT

    IF (sourcetyp AND ISOFFSET) <> 0 AND (targettyp AND ISOFFSET) = 0 THEN
        IF id2.internal_subfunc = 0 THEN Give_Error "Cannot convert _OFFSET type to other types": EXIT SUB
    END IF

    anynumber = (targettyp = -1) 'functions like STR$ take every number type
    IF anynumber THEN
        IF (sourcetyp AND ISSTRING) THEN Give_Error "Number required for function": EXIT SUB
        targettyp = sourcetyp
        IF (targettyp AND ISPOINTER) THEN targettyp = targettyp - ISPOINTER
    END IF

    IF (targettyp AND ISPOINTER) <> 0 AND dereference = 0 THEN
        IF passbyreference("function", id2, targetid, argn, targettyp, e$, sourcetyp) THEN EXIT SUB
    END IF

    'FRE takes a number or a string: FRE(text$) asks for the free string space, as FRE(0) does
    IF (sourcetyp AND ISSTRING) <> 0 AND RTRIM$(id2.callname) = "func_fre" THEN sourcetyp = LONGTYPE - ISPOINTER
    passbyvalue "function", id2.n, nth, id2.args, targettyp, anynumber, e$, sourcetyp
END SUB

'The arguments a function with the special format f$ can leave out: firstomit to lastomit, both 0 when none
SUB omittableargs (f$, firstomit, lastomit)
    firstomit = 0: lastomit = 0
    argn = 0: inbrackets = 0
    FOR i = 1 TO LEN(f$)
        SELECT CASE MID$(f$, i, 1)
            CASE "?"
                argn = argn + 1
                IF inbrackets <> 0 AND firstomit = 0 THEN firstomit = argn
            CASE "[": inbrackets = 1
            CASE "]": inbrackets = 0: lastomit = argn
        END SELECT
    NEXT
END SUB

'The name of the SUB or FUNCTION id2 in capitals, as the compiler and the emitter know it: a built-in
'one that a $NOPREFIX program may also name without its _ (the syntax text has it) with the _
FUNCTION commandname$ (id2 AS idstruct)
    n$ = UCASE$(RTRIM$(id2.n))
    IF LEFT$(id2.hr_syntax, 1) = "_" AND LEFT$(n$, 1) <> "_" THEN n$ = "_" + n$
    commandname$ = n$
END FUNCTION

'Checks a call of the function in the global id with the arguments a2$; typ becomes the type of its value
FUNCTION evaluatefunc$ (a2$, args AS LONG, typ AS LONG)
    DIM id2 AS idstruct
    a$ = a2$
    id2 = id
    targetid = currentid
    typ = id2.ret
    n$ = commandname$(id2)

    IF AutoConsoleOnlyEligible THEN
        IF RequiresGuiCore%(n$) THEN IrNeedsWindow
    END IF

    IF RTRIM$(id2.callname) = "func_stub" THEN Give_Error "Command not implemented": EXIT FUNCTION

    firstomit = 0: lastomit = 0: omitted = 0
    f$ = RTRIM$(id2.specialformat)
    IF LEN(f$) THEN
        IF args <> id2.args THEN
            omittableargs f$, firstomit, lastomit
            omitted = lastomit - firstomit + 1
            IF args <> id2.args - omitted THEN wrongargcount id2: EXIT FUNCTION
        END IF
    ELSE
        IF argcountfits(id2, n$, args) = 0 THEN wrongargcount id2: EXIT FUNCTION
    END IF

    IF UCASE$(n$) = "_IIF" OR UCASE$(n$) = "_TOSTR" THEN
        evaluatefunc$ = evaluatechoice$(UCASE$(n$), a$, typ)
        EXIT FUNCTION
    END IF

    'the PRINT statement looks for TAB and SPC calls by this callname prefix
    r$ = RTRIM$(id2.callname) + "("

    symbol$ = packedsymbol$(n$)
    typefirst = (n$ = "_CV" OR (n$ = "_MK" AND RTRIM$(id2.musthave) = "$"))
    bounds = (n$ = "UBOUND" OR n$ = "LBOUND")
    argn = 1: firsti = 1: b = 0
    IF id2.args THEN n = numelements(a$) ELSE n = 0
    FOR i = 1 TO n
        IF argn >= firstomit AND argn <= lastomit THEN
            argn = argn + omitted
            IF i = n THEN EXIT FOR
        END IF

        l$ = getelement(a$, i)
        IF l$ = "(" THEN b = b + 1
        IF l$ = ")" THEN b = b - 1
        IF (l$ = "," AND b = 0) OR i = n THEN
            IF i = n THEN e$ = getelements$(a$, firsti, i) ELSE e$ = getelements$(a$, firsti, i - 1)

            IF argn = 1 AND typefirst <> 0 THEN
                symbol$ = type2symbol$(e$)
            ELSEIF argn = 1 AND bounds <> 0 THEN
                'perform a "fake" evaluation of the array
                IF LEN(e$) = 0 THEN Give_Error "Expected array-name": EXIT FUNCTION
                e$ = evaluate(e$ + sp + "(" + sp + ")", sourcetyp)
                IF Error_Happened THEN EXIT FUNCTION
                IF (sourcetyp AND ISREFERENCE) = 0 OR (sourcetyp AND ISARRAY) = 0 THEN Give_Error "Expected array-name": EXIT FUNCTION
            ELSEIF argn = 3 AND n$ = "_MEMGET" THEN
                typ = memgettype&(e$)
                IF Error_Happened THEN EXIT FUNCTION
                ignore$ = evaluatetotyp(memoffset$, OFFSETTYPE - ISPOINTER)
                ignore$ = evaluatetotyp(memblock$, -6)
                r$ = "@"
                EXIT FOR
            ELSE
                IF argn = 1 THEN memblock$ = e$ ELSE memoffset$ = e$
                nth = argn: IF lastomit <> 0 AND nth > lastomit THEN nth = nth - 1
                IF evaluatefuncarg(id2, n$, targetid, args, argn, nth, symbol$, e$, sourcetyp, r$, typ) THEN EXIT FOR
            END IF
            IF Error_Happened THEN EXIT FUNCTION

            firsti = i + 1
            argn = argn + 1
        END IF
    NEXT

    SELECT CASE n$
        CASE "UBOUND", "LBOUND"
            r$ = "@"
            typ = INTEGER64TYPE - ISPOINTER
        CASE "ABS"
            typ = sourcetyp 'the type of the argument
        CASE "SIN", "COS", "TAN", "ATN", "SQR", "LOG"
            'QB-like conversion of math functions returning floating point values: _FLOAT unless
            'the argument fits a smaller type
            b = sourcetyp AND 511
            IF sourcetyp AND ISFLOAT THEN
                IF b = 64 THEN typ = DOUBLETYPE - ISPOINTER
                IF b = 32 THEN typ = SINGLETYPE - ISPOINTER
            ELSE
                IF b <= 32 THEN typ = DOUBLETYPE - ISPOINTER
                IF b <= 16 THEN typ = SINGLETYPE - ISPOINTER
            END IF
    END SELECT

    evaluatefunc$ = r$
END FUNCTION

'Checks that the reference e$ of type sourcetyp can be the block of bytes targettyp asks for:
'-2 a whole variable/array, -4 a variable/element (-5 its size in bytes, -6 its offset),
'-7 _MEM of a whole variable/array, -8 _MEMELEMENT of a variable/element
SUB checkbyteblock (e$, sourcetyp AS LONG, targettyp AS LONG)
    IF (sourcetyp AND ISREFERENCE) = 0 THEN Give_Error "Expected variable name/array element": EXIT SUB
    IF sourcetyp AND ISOFFSETINBITS THEN Give_Error "Variable/element cannot be BIT aligned": EXIT SUB

    IF sourcetyp AND ISUDT THEN
        IF targettyp <= -4 AND targettyp >= -6 THEN
            IF udtxvariable(sourcetyp AND 511) THEN Give_Error "UDT must have fixed size": EXIT SUB
        END IF
        getid VAL(e$)
        EXIT SUB
    END IF

    IF (sourcetyp AND ISSTRING) <> 0 AND (sourcetyp AND ISFIXEDLENGTH) = 0 THEN
        inarray = sourcetyp AND ISARRAY
        IF inarray <> 0 AND targettyp <> -2 AND targettyp <> -7 AND RIGHT$(e$, 2) = sp3 + "0" THEN
            Give_Error "Cannot pass array of variable-length strings": EXIT SUB
        END IF
        IF targettyp = -8 THEN Give_Error qbnexprefix$ + "MEMELEMENT cannot reference variable-length strings": EXIT SUB
        IF inarray <> 0 AND targettyp = -7 THEN
            Give_Error qbnexprefix$ + "MEM cannot reference a variable-length STRING array (its elements are not stored together); use _MEM of one STRING variable": EXIT SUB
        END IF
    END IF
    ignore$ = refer(e$, sourcetyp, 0) 'its other checks
END SUB

'The value of a2$ converted to the type targettyp, or "@" for the blocks of bytes (targettyp < 0) of
'checkbyteblock
FUNCTION evaluatetotyp$ (a2$, targettyp AS LONG)
    'note: 'evaluatetotyp' no longer performs 'fixoperationorder' on a2$ (in many cases, this has already been done)
    a$ = a2$
    e$ = evaluate(a$, sourcetyp)
    IF Error_Happened THEN EXIT FUNCTION

    SELECT CASE targettyp
        CASE -8 TO -4, -2
            checkbyteblock e$, sourcetyp, targettyp
            IF Error_Happened = 0 THEN evaluatetotyp$ = "@"
            EXIT FUNCTION
    END SELECT

    IF sourcetyp AND ISUDT THEN
        IF UdtIsValue%(e$, sourcetyp) THEN Give_Error "User defined types in expressions are invalid": EXIT FUNCTION
    END IF
    IF (sourcetyp AND ISOFFSET) <> 0 AND (targettyp AND ISOFFSET) = 0 AND targettyp >= 0 THEN
        Give_Error "Cannot convert _OFFSET type to other types": EXIT FUNCTION
    END IF
    IF (sourcetyp AND ISSTRING) <> (targettyp AND ISSTRING) THEN
        Give_Error "Illegal string-number conversion": EXIT FUNCTION
    END IF
    IF (targettyp AND ISPOINTER) <> 0 AND (sourcetyp AND ISSTRING) = 0 THEN
        Give_Error "evaluatetotyp received a request for a pointer (unsupported)": EXIT FUNCTION
    END IF

    IF sourcetyp AND ISREFERENCE THEN
        e$ = refer(e$, sourcetyp, 0)
        IF Error_Happened THEN EXIT FUNCTION
    END IF
    evaluatetotyp$ = e$
    IF sourcetyp AND ISSTRING THEN EXIT FUNCTION
    IF sourcetyp AND ISPOINTER THEN
        Give_Error "evaluatetotyp couldn't convert pointer type!": EXIT FUNCTION
    END IF
    'a float rounded to an integer is a new value
    IF (sourcetyp AND ISFLOAT) <> 0 AND (targettyp AND ISFLOAT) = 0 THEN evaluatetotyp$ = "@"
END FUNCTION

'Sets the pass rules of the optional elements TempList(1 TO templistn) of one [...] block
SUB PassRulesOfBlock (templistn, MustPassOpt, MustPassOptNeedsFlag, PassFlag)
    IF MustPassOpt <> 0 AND MustPassOptNeedsFlag = 0 THEN
        'The MustPassOpt is a {}block which doesn't need a flag, so everything else needs to
        'reference it
        FOR x = 1 TO templistn
            IF TempList(x) <> MustPassOpt THEN PassRule(TempList(x)) = -MustPassOpt
        NEXT
        EXIT SUB
    END IF

    'one flag for everything in the block: the one the MustPassOpt requires, or a unique one
    FOR x = 1 TO templistn: PassRule(TempList(x)) = PassFlag: NEXT
    IF MustPassOpt <> 0 OR templistn <> 0 THEN PassFlag = PassFlag * 2
END SUB

'Adds an entry with kind options (0: a value) to the lastt entries of a format, at this level of brackets
'and with this lowest level since the entry before it
SUB addformatentry (lastt, level, ditchlevel, kind)
    lastt = lastt + 1
    Lev(lastt) = level
    PassRule(lastt) = 0
    T(lastt) = kind
    DitchLev(lastt) = ditchlevel: ditchlevel = level 'store & reset ditch level

    EntryLev(lastt) = level 'default level when continuing a previously entered level
    IF LevelEntered(level) = 0 THEN
        EntryLev(lastt) = 0
        FOR l = 1 TO level - 1
            IF LevelEntered(l) = 1 THEN EntryLev(lastt) = l
        NEXT
    END IF
    LevelEntered(level) = 1
END SUB

'Reads the format of a statement or function into the arrays of its entries: [ ] around what may be left
'out, {A|B C} for one of some words, ? for a value, and other symbols. Returns the number of entries
FUNCTION readformat (fmt$)
    FOR i = 1 TO LEN(fmt$)
        c$ = MID$(fmt$, i, 1)
        SELECT CASE c$
            CASE "["
                level = level + 1
                LevelEntered(level) = 0
            CASE "]"
                level = level - 1
                IF level < ditchlevel THEN ditchlevel = level
            CASE "?"
                addformatentry lastt, level, ditchlevel, 0
            CASE "{"
                last = INSTR(i, fmt$, "}")
                options = 0
                DO
                    p = INSTR(i + 1, fmt$, "|")
                    IF p = 0 OR p > last THEN p = last
                    options = options + 1
                    words$ = MID$(fmt$, i + 1, p - i - 1)
                    Opt$(lastt + 1, options) = words$
                    OptWords(lastt + 1, options) = 1
                    FOR x = 1 TO LEN(words$)
                        IF ASC(words$, x) = 32 THEN OptWords(lastt + 1, options) = OptWords(lastt + 1, options) + 1
                    NEXT
                    i = p
                LOOP UNTIL i = last
                addformatentry lastt, level, ditchlevel, options
                'there is no choice as to which word to use
                IF options = 1 AND level = 0 THEN DontPass(lastt) = 1
            CASE ELSE 'a symbol (like ( ) , . - etc.)
                addformatentry lastt, level, ditchlevel, 1
                Opt$(lastt, 1) = c$: OptWords(lastt, 1) = 1
                DontPass(lastt) = 1
        END SELECT
    NEXT
    readformat = lastt
END FUNCTION

'Sets how the presence of each optional block of the format's lastt entries is passed (PassRule).
'Returns the first flag that is not in use: 1 without flags
FUNCTION setpassrules (lastt)
    PassFlag = 1
    'Note: For something like [{HELLO}x] a choice between passing 'hello' or passing a flag to signify x was specified
    '      has to be made, in such cases, a flag is preferable to wasting a full new int32 on 'hello'
    DO
        l = l + 1
        inblock = 0
        deeper = 0
        FOR x = 1 TO lastt
            IF Lev(x) > l THEN deeper = 1
            IF inblock <> 0 AND EntryLev(x) < l THEN 'end of block reached
                PassRulesOfBlock templistn, MustPassOpt, MustPassOptNeedsFlag, PassFlag
                inblock = 0
            END IF
            IF Lev(x) = l THEN
                IF EntryLev(x) < l THEN 'just (re)entered this level (not continuing along it)
                    inblock = 1
                    MustPassOpt = 0 'the FIRST entry in the block which must be passed
                    templistn = 0
                END IF
                IF inblock THEN
                    IF T(x) <> 1 THEN
                        'neither a symbol nor a {}block with only one option: it must be passed. A {}block
                        'saves a flag, which a ? needs (Consider [{A|B}?], where a flag is not required)
                        IF MustPassOpt = 0 THEN
                            MustPassOpt = x: MustPassOptNeedsFlag = (T(x) = 0)
                        ELSEIF MustPassOptNeedsFlag <> 0 AND T(x) > 1 THEN
                            MustPassOpt = x: MustPassOptNeedsFlag = 0
                        END IF
                        templistn = templistn + 1: TempList(templistn) = x
                    ELSEIF DontPass(x) = 0 THEN
                        'a {}block with only one option MAY not need to be passed, depending on if anything
                        'else in this block could make the existance of it assumed
                        templistn = templistn + 1: TempList(templistn) = x: DontPass(x) = 1
                    END IF
                END IF
            END IF
        NEXT
        IF inblock THEN PassRulesOfBlock templistn, MustPassOpt, MustPassOptNeedsFlag, PassFlag
    LOOP WHILE deeper
    setpassrules = PassFlag
END FUNCTION

'The position of the first text of the format's entry x in the elements first to last of a$ (which has
'n), outside brackets and not after a comma; 0 for none. which: the number of this text in the entry
FUNCTION findoption (a$, x, first, last, n, which)
    FOR o = 1 TO T(x)
        words = OptWords(x, o)
        wanted$ = UCASE$(RTRIM$(Opt$(x, o)))
        depth = 0
        FOR p = first TO last
            IF p + words - 1 > n THEN EXIT FOR 'not enough elements exist
            c$ = getelement$(a$, p)
            IF depth = 0 THEN
                FOR w = 2 TO words
                    c$ = c$ + " " + getelement$(a$, p + w - 1)
                NEXT
                IF c$ = wanted$ OR (qbnexprefix_set = 1 AND "_" + c$ = wanted$) THEN
                    IF found = 0 OR p < found THEN found = p: which = o
                    EXIT FOR
                END IF
            END IF
            SELECT CASE ASC(c$)
                CASE 40: depth = depth + 1 '(
                CASE 41 ')
                    depth = depth - 1
                    IF depth = -1 THEN EXIT FOR
                CASE 44: IF depth = 0 THEN EXIT FOR ',
            END SELECT
        NEXT
    NEXT
    findoption = found
END FUNCTION

'If the elements of a$ from first on can be one value: no comma outside brackets, all of them closed
FUNCTION isonevalue (a$, first, n)
    FOR p = first TO n
        SELECT CASE getelement$(a$, p)
            CASE "(": depth = depth + 1
            CASE ")": depth = depth - 1: IF depth = -1 THEN EXIT FUNCTION
            CASE ",": IF depth = 0 THEN EXIT FUNCTION
        END SELECT
    NEXT
    isonevalue = (depth = 0)
END FUNCTION

'The message for the arguments a$ which do not fit the format of id
FUNCTION formaterror$ (a$, n)
    IF LEN(id.hr_syntax) > 0 THEN
        formaterror$ = "Syntax error - Reference: " + id.hr_syntax
        EXIT FUNCTION
    END IF
    formaterror$ = "Syntax error"
    IF id.internal_subfunc = 0 THEN 'a SUB of the program: its arguments have a comma between them
        args = SGN(LEN(a$))
        FOR i = 1 TO n
            SELECT CASE getelement$(a$, i)
                CASE "(": depth = depth + 1
                CASE ")": depth = depth - 1
                CASE ",": IF depth = 0 THEN args = args + 1
            END SELECT
        NEXT
        IF args <> id.args THEN formaterror$ = "Incorrect number of arguments passed to SUB"
    END IF
END FUNCTION

'Fits the arguments a$ (ca$ as written) to the lastt entries of the format of id: separgs$() gets the
'value of each ? entry, CHR$(0) and the number of the text found of the others, and "n-ll" for what is
'left out. 0 when they do not fit
FUNCTION matchformat (a$, ca$, lastt)
    'Consider: "?,[?]"
    'Notes: The comma is mandatory but the second ? is entirely optional
    'Consider: "[?[{B}?]{A}]?"
    'Notes: As unlikely as the above is, it is still valid, but pivots on the outcome of {A} being present
    'Consider: "[?]{A}"
    'Consider: "[?{A}][?{B}][?{C}]?"
    'Notes: The trick here is to realize {A} has greater priority than {B}, so all lines of enquiry must
    '       be exhausted before considering {B}

    'Each optional entry is a branch which is taken first (this usually involves moving up a level) and
    'left out when what follows does not fit
    DIM BranchFormatPos(1 TO 100) AS LONG
    DIM BranchTaken(1 TO 100) AS LONG
    DIM BranchInputPos(1 TO 100) AS LONG
    DIM BranchWithExpression(1 TO 100) AS LONG 'the value expected before the entry, 0 for none
    DIM BranchLevel(1 TO 100) AS LONG 'Level before this branch was/wasn't taken

    FOR x = 1 TO lastt: separgs$(x) = "n-ll": NEXT
    n = numelements(ca$)
    i = 1 'Position within ca$
    x = 1
    DO
        fits = 1
        IF x > lastt THEN
            IF Expression THEN 'the last value
                fits = (i <= n)
                IF fits THEN separgs$(Expression) = getelements$(ca$, i, n): fits = isonevalue(a$, i, n)
            ELSE
                fits = (i = n + 1) 'Trailing content?
            END IF
            IF fits THEN EXIT DO
        ELSE
            IF DitchLev(x) < level THEN level = DitchLev(x) 'we can only go as low as the 'ditch' will allow us
            IF EntryLev(x) <= level THEN 'possible to enter level
                IF T(x) = 0 AND Expression <> 0 THEN
                    fits = 0 'a value before this one, which we assumed would be present, was not
                ELSE
                    'But was this optional or were we forced to be on this level?
                    IF EntryLev(x) < Lev(x) AND level <= EntryLev(x) THEN
                        Branches = Branches + 1
                        BranchFormatPos(Branches) = x
                        BranchTaken(Branches) = 1
                        BranchInputPos(Branches) = i
                        BranchWithExpression(Branches) = Expression
                        BranchLevel(Branches) = level
                        IF T(x) = 0 THEN level = Lev(x)
                    END IF
                    IF T(x) = 0 THEN
                        Expression = x
                    ELSE
                        IF Expression THEN last = n ELSE last = i
                        position = 0
                        IF i <= n THEN position = findoption(a$, x, i, last, n, which)
                        IF position > 0 AND (Expression = 0 OR position > i) THEN
                            level = Lev(x)
                            IF Expression THEN separgs$(Expression) = getelements$(ca$, i, position - 1): Expression = 0
                            i = position + OptWords(x, which)
                            separgs$(x) = CHR$(0) + str2(which)
                        ELSEIF position > 0 THEN
                            'no value before the word: LOCK #1, TO 3 (it would be read as the value)
                            fits = 0
                            IF Lev(x) > EntryLev(x) THEN BranchTaken(Branches) = 0
                        ELSEIF Lev(x) > EntryLev(x) THEN
                            BranchTaken(Branches) = 0 'don't enter the optional higher level and continue as normal
                        ELSE
                            fits = 0
                        END IF
                    END IF
                END IF
            END IF
        END IF

        IF fits = 0 THEN
            'back to the last branch that was taken, which now is not
            DO WHILE Branches
                IF BranchTaken(Branches) THEN EXIT DO
                Branches = Branches - 1 'it has already been tried both ways
            LOOP
            IF Branches = 0 THEN EXIT FUNCTION
            BranchTaken(Branches) = 0
            Expression = BranchWithExpression(Branches)
            i = BranchInputPos(Branches)
            x = BranchFormatPos(Branches)
            level = BranchLevel(Branches)
            IF Expression THEN separgs$(Expression) = "n-ll"
            FOR x2 = x TO lastt: separgs$(x2) = "n-ll": NEXT
        END IF
        x = x + 1
    LOOP
    matchformat = 1
END FUNCTION

'Splits the arguments a$ (ca$ as written) of the statement or function id by its format into separgs$(),
'"N-LL" for one that is left out. pass&: the flags for which optional parts are there. Returns 1 when
'there are such flags. seperateargs_error is set when the arguments do not fit
FUNCTION seperateargs (a$, ca$, pass&)
    pass& = 0

    'clear what the last call filled: one entry for each character of its format at most,
    'and one after them
    FOR i = 1 TO separgsUsed
        separgs$(i) = ""
        IF i <= OptMax THEN DontPass(i) = 0
    NEXT
    separgsUsed = 0
    IF id.args = 0 THEN EXIT FUNCTION 'no arguments!

    fmt$ = RTRIM$(id.specialformat)
    IF fmt$ = "" THEN
        fmt$ = "?"
        FOR i = 2 TO id.args: fmt$ = fmt$ + ",?": NEXT
    END IF
    separgsUsed = LEN(fmt$) + 1: IF separgsUsed > OptMax + 1 THEN separgsUsed = OptMax + 1

    lastt = readformat(fmt$)
    PassFlag = setpassrules(lastt)
    IF matchformat(a$, ca$, lastt) = 0 THEN
        seperateargs_error = 1
        seperateargs_error_message = formaterror$(a$, numelements(a$))
        EXIT FUNCTION
    END IF
    IF PassFlag <> 1 THEN seperateargs = 1

    'compact the entries to the function's arguments
    x = 1
    FOR i = 1 TO lastt
        IF PassRule(i) > 0 AND separgs$(i) <> "n-ll" THEN pass& = pass& OR PassRule(i)
        IF DontPass(i) = 0 THEN
            s$ = separgs$(i)
            IF LEFT$(s$, 1) = CHR$(0) THEN s$ = MID$(s$, 2)
            IF s$ = "n-ll" THEN s$ = "N-LL"
            separgs$(x) = s$
            x = x + 1
        END IF
    NEXT
END FUNCTION

'LSET/RSET: the TYPE number when the evaluated reference e$ (of type typ) is a whole
'TYPE value (a variable, an array element or a field that is itself a TYPE), else 0
FUNCTION LSetRecord& (e$, typ AS LONG)
    DIM a$, i AS LONG, u AS LONG
    IF (typ AND ISREFERENCE) = 0 OR (typ AND ISUDT) = 0 THEN EXIT FUNCTION
    a$ = e$
    i = INSTR(a$, sp3): IF i = 0 THEN EXIT FUNCTION
    getid VAL(LEFT$(a$, i - 1))
    IF Error_Happened THEN EXIT FUNCTION
    a$ = MID$(a$, i + 1): u = VAL(a$)
    i = INSTR(a$, sp3): IF i = 0 THEN EXIT FUNCTION
    a$ = MID$(a$, i + 1)
    IF VAL(a$) <> 0 THEN EXIT FUNCTION 'a field that is not a TYPE
    i = INSTR(a$, sp3)
    'a whole array of TYPEs, name()
    IF id.arraytype <> 0 AND LEFT$(MID$(a$, i + 1), 3) = "(0)" THEN EXIT FUNCTION
    LSetRecord& = u
END FUNCTION
