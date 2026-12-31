FUNCTION allocarray (elements$)
    dimsharedlast = dimshared: dimshared = 0


    e$ = elements$

    IF ASC(e$) = 63 THEN '?
        undefined = -1
        nume = 1
        IF LEN(e$) = 1 THEN GOTO undefinedarray
        undefined = 1
        nume = VAL(RIGHT$(e$, LEN(e$) - 1))
        GOTO undefinedarray
    END IF


    'work out how many elements there are (critical to later calculations)
    nume = 1
    n = numelements(e$)
    FOR i = 1 TO n
        e2$ = getelement(e$, i)
        IF e2$ = "(" THEN b = b + 1
        IF b = 0 AND e2$ = "," THEN nume = nume + 1
        IF e2$ = ")" THEN b = b - 1
    NEXT

    descstatic = 0
    IF arraydesc THEN
        IF id.arrayelements <> nume THEN

            IF id.arrayelements = -1 THEN 'unknown
                IF arrayelementslist(currentid) <> 0 AND nume <> arrayelementslist(currentid) THEN Give_Error "Cannot change the number of elements an array has!": EXIT FUNCTION
                IF nume = 1 THEN id.arrayelements = 1: ids(currentid).arrayelements = 1 'lucky guess!
                arrayelementslist(currentid) = nume
            ELSE
                Give_Error "Cannot change the number of elements an array has!": EXIT FUNCTION
            END IF

        END IF
        IF id.staticarray THEN descstatic = 1
    END IF


    constdimensions = 1
    e3$ = "": e3base$ = ""
    FOR i = 1 TO n
        e2$ = getelement(e$, i)
        IF e2$ = "(" THEN b = b + 1
        IF (e2$ = "," AND b = 0) OR i = n THEN
            IF i = n THEN e3$ = e3$ + sp + e2$
            e3$ = RIGHT$(e3$, LEN(e3$) - 1)
            IF e3base$ <> "" THEN e3base$ = RIGHT$(e3base$, LEN(e3base$) - 1)
            'PRINT e3base$ + "[TO]" + e3$
            'set the base

            IF e3base$ = "" THEN e3base$ = str2$(optionbase + 0)
            constequation = 1

            e3base$ = fixoperationorder$(e3base$)
            IF Error_Happened THEN EXIT FUNCTION
            e3base$ = evaluatetotyp$(e3base$, 64&)
            IF Error_Happened THEN EXIT FUNCTION

            IF constequation = 0 THEN constdimensions = 0
            'set the number of indexes
            constequation = 1

            e3$ = fixoperationorder$(e3$)
            IF Error_Happened THEN EXIT FUNCTION
            e3$ = evaluatetotyp$(e3$, 64&)
            IF Error_Happened THEN EXIT FUNCTION

            IF constequation = 0 THEN constdimensions = 0
            e3$ = "": e3base$ = ""
            GOTO aanexte
        END IF
        IF e2$ = ")" THEN b = b - 1
        IF UCASE$(e2$) = "TO" AND b = 0 THEN
            e3base$ = e3$
            e3$ = ""
        ELSE
            e3$ = e3$ + sp + e2$
        END IF
aanexte:
    NEXT

undefinedarray:

    staticarray = constdimensions
    IF subfuncn <> 0 AND dimstatic = 0 THEN staticarray = 0 'arrays in SUBS/FUNCTIONS are DYNAMIC
    IF dimstatic = 3 THEN staticarray = 0 'STATIC arrayname() listed arrays keep thier values but are dynamic in memory
    IF DynamicMode THEN staticarray = 0
    IF redimoption THEN staticarray = 0
    IF dimoption = 3 THEN staticarray = 0 'STATIC a(100) arrays are still dynamic

    IF arraydesc THEN
        IF staticarray = 1 THEN
            IF descstatic THEN Give_Error "Cannot redefine a static array!": EXIT FUNCTION
            staticarray = 0
        END IF
    END IF

    IF staticarray THEN
        allocarray = nume + 65536 'flags a static array
    ELSE
        allocarray = nume
        IF undefined = -1 THEN allocarray = -1
    END IF

    dimshared = dimsharedlast

END FUNCTION

SUB assign (a$, n)
    FOR i = 1 TO n
        c = ASC(getelement$(a$, i))
        IF c = 40 THEN b = b + 1 '(
        IF c = 41 THEN b = b - 1 ')
        IF c = 61 AND b = 0 THEN '=
            IF i = 1 THEN Give_Error "Expected ... =": EXIT SUB
            IF i = n THEN Give_Error "Expected = ...": EXIT SUB

            a2$ = fixoperationorder(getelements$(a$, 1, i - 1))
            IF Error_Happened THEN EXIT SUB
            irlhs$ = a2$

            'note: evaluating a2$ will fail if it is setting a function's return value without this check (as the function, not the return-variable) will be found by evaluate)
            IF i = 2 THEN 'lhs has only 1 element
                try = findid(a2$)
                IF Error_Happened THEN EXIT SUB
                DO WHILE try
                    IF id.t THEN
                        IF subfuncn = id.insubfuncn THEN 'avoid global before local
                            IF IrIsClass%(id.t) THEN
                                a2$ = str2$(currentid) + sp3 + str2$(id.t AND 511) + sp3 + "0" + sp3 + "0"
                                typ = (id.t AND (ISUDT + 511)) + ISREFERENCE
                                GOTO assignsimplevariable
                            ELSEIF (id.t AND ISUDT) = 0 THEN
                                makeidrefer a2$, typ
                                GOTO assignsimplevariable
                            END IF
                        END IF
                    END IF
                    try = findnextid&(try, a2$)
                    IF Error_Happened THEN EXIT SUB
                LOOP
            END IF

            a2$ = evaluate$(a2$, typ): IF Error_Happened THEN EXIT SUB
assignsimplevariable:
            IF (typ AND ISREFERENCE) = 0 THEN Give_Error "Expected variable =": EXIT SUB
            setrefer a2$, typ, getelements$(a$, i + 1, n), 0
            IF Error_Happened THEN EXIT SUB
            IrAssign irlhs$, getelements$(a$, i + 1, n)

            EXIT SUB

        END IF '=,b=0
    NEXT
    Give_Error "Expected =": EXIT SUB
END SUB

SUB clearid
    id = cleariddata
END SUB

FUNCTION dim2 (varname$, typ2$, method, elements$)

    'notes: (DO NOT REMOVE THESE IMPORTANT USAGE NOTES)
    '
    '(shared)dimsfarray: Creates an ID only
    '                    Adds an index/'link' to the sub/function's argument
    '                        ID.sfid=glinkid
    '                        ID.sfarg=glinkarg
    '                    Sets arrayelements=-1 'unknown' (if elements$="?") otherwise val(elements$)
    '                    ***Does not refer to arrayelementslist()***
    '
    '(argument)method: 0 being created by a DIM name AS type
    '                  1 being created by a DIM name+symbol
    '                  or automatically without the use of DIM
    '
    'elements$="?": (see also dimsfarray for that special case)
    '               Checks arrayelementslist() and;
    '               if unknown(=0), creates an ID only
    '               if known, registers a DYNAMIC array so it can be used later
    typ$ = typ2$
    dim2 = 1 'success

    cvarname$ = varname$
    varname$ = UCASE$(varname$)

    IF LEN(typ$) = 0 THEN Give_Error "DIM2: No type specified!": EXIT FUNCTION

    'is it a udt?
    FOR i = UdtByName&(typ$) TO lasttype
        IF i = 0 THEN EXIT FOR
        IF typ$ = RTRIM$(udtxname(i)) OR (typ$ = "MEM" AND RTRIM$(udtxname(i)) = "_MEM" AND qbnexprefix_set = 1) THEN
            DimRegister cvarname$, varname$, method, elements$, UDTTYPE + i, "UDT_", "", 0
            EXIT FUNCTION
        END IF
    NEXT
    'it isn't a udt

    typ$ = symbol2fulltypename$(typ$)
    IF Error_Happened THEN EXIT FUNCTION

    t = DimTypeInfo(typ$, namestart$, symbol$, bytes)
    IF Error_Happened THEN EXIT FUNCTION
    IF LEN(elements$) <> 0 AND (t AND ISOFFSETINBITS) <> 0 AND (t AND 511) > 63 THEN Give_Error "Cannot create a bit array of size > 63 bits": EXIT FUNCTION
    DimRegister cvarname$, varname$, method, elements$, t, namestart$, symbol$, bytes
END FUNCTION

'The type flags of typ$, a full type name that is not a TYPE. namestart$ is what the names of its
'variables start with, symbol$ its type symbol, bytes the length of a STRING * n.
FUNCTION DimTypeInfo& (typ$, namestart$, symbol$, bytes)
    bytes = 0

    'check if _UNSIGNED was specified
    unsgn = 0
    IF LEFT$(typ$, 10) = "_UNSIGNED " OR (LEFT$(typ$, 9) = "UNSIGNED " AND qbnexprefix_set = 1) THEN
        unsgn = 1
        typ$ = MID$(typ$, INSTR(typ$, CHR$(32)) + 1)
        IF LEN(typ$) = 0 THEN Give_Error "Expected more type information after " + qbnexprefix$ + "UNSIGNED!": EXIT FUNCTION
    END IF

    IF LEFT$(typ$, 6) = "STRING" THEN
        IF LEN(typ$) = 6 THEN
            namestart$ = "STRING_": symbol$ = "$": DimTypeInfo& = STRINGTYPE
            EXIT FUNCTION
        END IF
        IF LEFT$(typ$, 9) <> "STRING * " THEN Give_Error "Expected STRING * number/constant": EXIT FUNCTION
        c$ = RIGHT$(typ$, LEN(typ$) - 9)
        bytes = FixedStringConstant&&(c$, constref)
        IF Error_Happened THEN EXIT FUNCTION
        IF constref < 0 THEN
            IF isuinteger(c$) = 0 THEN Give_Error "Number/Constant expected after *": EXIT FUNCTION
            IF LEN(c$) > 10 THEN Give_Error "Too many characters in number after *": EXIT FUNCTION
            bytes = VAL(c$)
            IF bytes = 0 THEN Give_Error "Cannot create a fixed string of length 0": EXIT FUNCTION
            IF VAL(c$) > 2147483647 THEN Give_Error "Cannot create a fixed string longer than 2147483647 bytes": EXIT FUNCTION
        END IF
        namestart$ = "STRING" + str2(bytes) + "_": symbol$ = "$" + str2(bytes): DimTypeInfo& = STRINGTYPE + ISFIXEDLENGTH
        EXIT FUNCTION
    END IF

    IF LEFT$(typ$, 4) = "_BIT" OR (LEFT$(typ$, 3) = "BIT" AND qbnexprefix_set = 1) THEN
        bits = 1
        IF typ$ <> "_BIT" AND typ$ <> "BIT" THEN
            IF LEFT$(typ$, 7) <> "_BIT * " AND LEFT$(typ$, 6) <> "BIT * " THEN Give_Error "Expected " + qbnexprefix$ + "BIT * number": EXIT FUNCTION
            c$ = MID$(typ$, INSTR(typ$, " * ") + 3)
            IF isuinteger(c$) = 0 THEN Give_Error "Number expected after *": EXIT FUNCTION
            IF LEN(c$) > 2 THEN Give_Error "Cannot create a bit variable of size > 64 bits": EXIT FUNCTION
            bits = VAL(c$)
            IF bits = 0 THEN Give_Error "Cannot create a bit variable of size 0 bits": EXIT FUNCTION
            IF bits > 64 THEN Give_Error "Cannot create a bit variable of size > 64 bits": EXIT FUNCTION
        END IF
        namestart$ = "BIT" + str2(bits) + "_": symbol$ = "`" + str2(bits): t = BITTYPE - 1 + bits
    ELSE
        plain$ = typ$
        IF LEFT$(plain$, 1) = "_" THEN plain$ = MID$(plain$, 2)
        SELECT CASE plain$
            CASE "BYTE": symbol$ = "%%": t = BYTETYPE
            CASE "INTEGER": symbol$ = "%": t = INTEGERTYPE
            CASE "OFFSET": symbol$ = "%&": t = OFFSETTYPE
            CASE "LONG": symbol$ = "&": t = LONGTYPE
            CASE "INTEGER64": symbol$ = "&&": t = INTEGER64TYPE
            CASE "SINGLE": symbol$ = "!": t = SINGLETYPE
            CASE "DOUBLE": symbol$ = "#": t = DOUBLETYPE
            CASE "FLOAT": symbol$ = "##": t = FLOATTYPE
            CASE ELSE: t = 0
        END SELECT
        'the names of QBNex carry an underscore, which $NOPREFIX makes optional; those of QBasic have none
        SELECT CASE plain$
            CASE "INTEGER", "LONG", "SINGLE", "DOUBLE": known = (typ$ = plain$)
            CASE ELSE: known = (t <> 0) AND (typ$ <> plain$ OR qbnexprefix_set = 1)
        END SELECT
        IF unsgn <> 0 AND (known = 0 OR (t AND ISFLOAT) <> 0) THEN Give_Error "Type cannot be unsigned": EXIT FUNCTION
        IF known = 0 THEN Give_Error "Unknown type": EXIT FUNCTION
        namestart$ = plain$ + "_"
    END IF

    IF unsgn THEN namestart$ = "U" + namestart$: symbol$ = "~" + symbol$: t = t + ISUNSIGNED
    DimTypeInfo& = t
END FUNCTION

'Registers the variable or (elements$ <> "") array varname$ that dim2 declares. t, namestart$, symbol$
'and bytes describe its type as DimTypeInfo& does; a TYPE has no symbol.
SUB DimRegister (cvarname$, varname$, method, elements$, t, namestart$, symbol$, bytes)
    scope2$ = module$ + "_" + subfunc$ + "_"
    'Note: when REDIMing a SHARED array in dynamic memory scope2$ must be modified

    IF LEN(elements$) = 0 THEN
        clearid
        id.t = t
        'a bit variable lives in conventional memory whether cmemlist asks for it or not
        IF cmemlist(idn + 1) <> 0 OR (t AND ISOFFSETINBITS) <> 0 THEN id.t = id.t + ISINCONVENTIONALMEMORY
        n$ = scope2$ + namestart$ + varname$
    ELSE
        IF dimsfarray = 1 THEN
            clearid
            IF elements$ = "?" THEN
                nume = -1
                id.linkid = glinkid
            ELSE
                nume = VAL(elements$)
            END IF
            arraydesc = 0
        ELSE
            'an array of this name and type that exists is dimensioned again
            findname$ = varname$ + symbol$
            IF t AND ISFIXEDLENGTH THEN findname$ = varname$ + "$"
            arraydesc = 0
            try = findid(findname$)
            IF Error_Happened THEN EXIT SUB
            DO WHILE try
                IF (id.arraytype) THEN
                    arraydesc = currentid: scope2$ = scope$
                    EXIT DO
                END IF
                try = findnextid&(try, findname$)
                IF Error_Happened THEN EXIT SUB
            LOOP

            IF elements$ = "?" THEN
                E = arrayelementslist(idn + 1): IF E THEN elements$ = elements$ + str2$(E) 'eg. "?3" for a 3 dimensional array
            END IF
            nume = allocarray(elements$)
            IF Error_Happened THEN EXIT SUB
            IF arraydesc THEN EXIT SUB
            clearid
        END IF

        n$ = scope2$ + "ARRAY_" + namestart$ + varname$
        id.arraytype = t
        IF cmemlist(idn + 1) THEN id.arraytype = id.arraytype + ISINCONVENTIONALMEMORY
        IF nume > 65536 THEN nume = nume - 65536: id.staticarray = 1
        id.arrayelements = nume
    END IF

    id.n = cvarname$
    id.callname = n$
    id.tsize = bytes
    IF method = 0 THEN id.mayhave = symbol$
    IF method = 1 THEN id.musthave = symbol$
    regid
    IF Error_Happened THEN EXIT SUB
    createdVariable$ = n$
    AddVariable id.cn, n$

    IF dimsfarray THEN
        ids(idn).sfid = glinkid
        ids(idn).sfarg = glinkarg
    END IF
END SUB

'If the variable or array id cannot have the name of the SUB or FUNCTION ref
FUNCTION clasheswithprocedure (ref)
    IF ids(ref).internal_subfunc = 0 THEN clasheswithprocedure = 1: EXIT FUNCTION 'QBASIC doesn't allow a variable of the same name as a user-defined sub/func
    IF RTRIM$(id.n) = "WIDTH" AND ids(ref).subfunc = 2 THEN EXIT FUNCTION
    clash = 0
    needsdollar = (RTRIM$(ids(ref).musthave) = "$")
    IF ASC(id.musthave) = 32 THEN
        'Implicitly defined variables cannot conflict with sub/func names, but a sub/func requiring "$"
        'can co-exist with implicit numeric variables and, as in QBasic, with DIM name AS STRING when it
        'is a built-in function with arguments (DIM LCASE AS STRING next to LCASE$(x$)): name$( is then
        'always the call, as a scalar cannot be indexed
        IF needsdollar = 0 THEN
            clash = 1
        ELSEIF INSTR(id.mayhave, "$") THEN
            IF id.arraytype <> 0 OR ids(ref).subfunc <> 1 OR ids(ref).args = 0 THEN clash = 1
        END IF
    ELSEIF INSTR(id.musthave, "$") THEN
        clash = needsdollar 'A sub/function name already exists as a string
    ELSE
        clash = (needsdollar = 0) 'A non-"$" sub/func name already exists with this name
    END IF
    clasheswithprocedure = clash
END FUNCTION

'If id, of type typ, cannot have the name of the variable or array ref, of type reftyp
FUNCTION clasheswithvariable (ref, typ AS LONG, reftyp AS LONG)
    IF ids(ref).insubfuncn <> subfuncn THEN EXIT FUNCTION
    astype = (ASC(id.musthave) = 32) '"AS type" declaration?
    IF astype <> 0 AND ASC(ids(ref).musthave) = 32 THEN clasheswithvariable = 1
    IF typ = reftyp AND id.tsize = ids(ref).tsize THEN clasheswithvariable = 1
    'will astype'd fixed STRING-variable mask a non-fixed string?
    IF astype <> 0 AND (typ AND ISFIXEDLENGTH) <> 0 THEN
        IF (reftyp AND ISSTRING) <> 0 AND (reftyp AND ISFIXEDLENGTH) = 0 THEN clasheswithvariable = 1
    END IF
END FUNCTION

'Gives an error when something of the kinds hashchkflags has the name n$ of id already
SUB checknamefree (n$, hashchkflags)
    hashres = HashFind(n$, hashchkflags, hashresflags, hashresref)
    DO WHILE hashres
        clash = 0
        isprocedure = hashresflags AND (HASHFLAG_FUNCTION + HASHFLAG_SUB)
        IF id.subfunc THEN
            'Note: Numeric sub/function names like 'mid' do not clash with Internal string sub/function names
            '      like 'MID$' because MID$ always requires a '$'. For user defined string sub/function names
            '      the '$' would be optional so the rule should not be applied there.
            clash = 1
            IF isprocedure THEN
                IF RTRIM$(ids(hashresref).musthave) = "$" AND INSTR(id.mayhave, "$") = 0 THEN clash = 0
            END IF
        ELSE
            'All reserved words can be used as variables in QBASIC if "$" is appended to the variable name!
            IF (hashresflags AND HASHFLAG_RESERVED) <> 0 AND INSTR(id.musthave, "$") = 0 THEN clash = 1
            IF isprocedure THEN
                IF clasheswithprocedure(hashresref) THEN clash = 1
            END IF
            IF hashresflags AND HASHFLAG_CONSTANT THEN
                scope1 = constsubfunc(hashresref)
                IF (scope1 = 0 AND AllowLocalName = 0) OR scope1 = subfuncn THEN clash = 1
            END IF
            IF hashresflags AND HASHFLAG_VARIABLE THEN
                IF clasheswithvariable(hashresref, id.t, ids(hashresref).t) THEN clash = 1
            END IF
            IF hashresflags AND HASHFLAG_ARRAY THEN
                IF clasheswithvariable(hashresref, id.arraytype, ids(hashresref).arraytype) THEN clash = 1
            END IF
        END IF
        IF clash THEN Give_Error "Name already in use (" + n$ + ")": EXIT SUB
        IF hashres <> 1 THEN hashres = HashFindCont(hashresflags, hashresref) ELSE hashres = 0
    LOOP
END SUB

'Registers id: a variable, array, SUB or FUNCTION
SUB regid
    idn = idn + 1

    IF idn > ids_max THEN
        ids_max = ids_max * 2
        REDIM _PRESERVE ids(1 TO ids_max) AS idstruct
        REDIM _PRESERVE cmemlist(1 TO ids_max + 1) AS INTEGER
        REDIM _PRESERVE sfcmemargs(1 TO ids_max + 1) AS STRING * 100
        REDIM _PRESERVE arrayelementslist(1 TO ids_max + 1) AS INTEGER
        REDIM _PRESERVE idMarkedGen(1 TO ids_max) AS LONG
        REDIM _PRESERVE idMarkedSub(1 TO ids_max) AS STRING
    END IF
    idMarkGen = idMarkGen + 1

    n$ = RTRIM$(id.n)

    IF reginternalsubfunc = 0 THEN
        IF validname(n$) = 0 THEN Give_Error "Invalid name": EXIT SUB
    END IF

    'register case sensitive name if none given
    IF ASC(id.cn) = 32 THEN
        n$ = RTRIM$(id.n)
        id.n = UCASE$(n$)
        id.cn = n$
    END IF

    'a bit type is looked up with its size: ` is `1
    IF RIGHT$(RTRIM$(id.mayhave), 1) = "`" THEN id.mayhave = RTRIM$(id.mayhave) + "1"

    id.insubfunc = subfunc
    id.insubfuncn = subfuncn

    'note: cannot be STATIC and SHARED at the same time
    IF dimshared THEN
        id.share = dimshared
    ELSE
        IF dimstatic THEN id.staticscope = 1
    END IF

    ids(idn) = id

    currentid = idn

    'prepare hash flags and check for conflicts
    hashflags = 1
    'Note: QBASIC does not allow: Internal type names (INTEGER,LONG,...)
    IF id.subfunc THEN
        ids(currentid).internal_subfunc = reginternalsubfunc
        IF id.subfunc = 1 THEN kind = HASHFLAG_FUNCTION ELSE kind = HASHFLAG_SUB
        hashflags = hashflags + kind
        IF reginternalsubfunc = 0 THEN 'allow internal definition of subs/functions without checks
            checknamefree n$, HASHFLAG_RESERVED + HASHFLAG_CONSTANT + kind
            IF Error_Happened THEN EXIT SUB
        END IF
    END IF
    IF id.t THEN
        hashflags = hashflags + HASHFLAG_VARIABLE
        IF reginternalvariable = 0 THEN
            checknamefree n$, HASHFLAG_RESERVED + HASHFLAG_SUB + HASHFLAG_FUNCTION + HASHFLAG_CONSTANT + HASHFLAG_VARIABLE
            IF Error_Happened THEN EXIT SUB
        END IF
    END IF
    IF id.arraytype THEN
        hashflags = hashflags + HASHFLAG_ARRAY
        checknamefree n$, HASHFLAG_RESERVED + HASHFLAG_SUB + HASHFLAG_FUNCTION + HASHFLAG_ARRAY
        IF Error_Happened THEN EXIT SUB
    END IF

    'add it to the hash table
    HashAdd n$, hashflags, currentid
    IF LEN(subfunc) <> 0 AND id.subfunc = 0 THEN localHashItems$ = localHashItems$ + MKL$(HashListNext - 1)
END SUB

'The "(...)" after a name in DIM, REDIM, STATIC and COMMON: elements$ is what is between the
'brackets ("" without them, "?" when a later REDIM gives the dimensions), i and e$ move on to what
'follows, listarray is 1 for STATIC name().
SUB DimElements (a$, ca$, n, i, e$, elements$, listarray, commonoption)
    elements$ = ""
    IF e$ <> "(" THEN EXIT SUB

    B = 1
    FOR i = i TO n
        e$ = getelement(ca$, i)
        IF e$ = "(" THEN B = B + 1
        IF e$ = ")" THEN B = B - 1
        IF B = 0 THEN EXIT FOR
        IF LEN(elements$) THEN elements$ = elements$ + sp + e$ ELSE elements$ = e$
    NEXT
    IF B <> 0 THEN Give_Error "Expected )": EXIT SUB
    i = i + 1 'the element after ")"

    IF commonoption THEN elements$ = "?"
    'DIM [SHARED] name() declares a dynamic array whose dimensions come with a later REDIM
    IF LEN(elements$) = 0 AND dimoption = 1 THEN elements$ = "?"

    'name() means: the array will be static when it is formally dimensioned later
    'note: listed arrays are always created in dynamic memory, but their contents are not erased
    '      this differs from static arrays from SUB...STATIC and the unique QBNex method -> STATIC arrayname(100)
    IF dimoption = 3 AND LEN(elements$) = 0 THEN listarray = 1

    IF i >= n + 1 THEN e$ = "" ELSE e$ = getelement(a$, i): i = i + 1
END SUB

'An error if this SUB already has an array of the same name that is not told apart by its type
SUB CheckArrayName (varname$, typ$, dimmethod)
    typeBits = ISFLOAT + ISUDT + 511 + ISUNSIGNED + ISSTRING + ISFIXEDLENGTH
    DIM pass AS LONG

    typ2$ = symbol2fulltypename$(typ$)
    t = typname2typ(typ2$): ts = typname2typsize
    n$ = varname$
    FOR pass = 1 TO 2 'without a type symbol, then with it
        IF FindArray(n$) THEN
            IF id.insubfuncn = subfuncn THEN 'global cannot conflict with static
                conflict = (id.arraytype AND typeBits) = (t AND typeBits) AND ts = id.tsize
                IF LEN(RTRIM$(id.musthave)) = 0 AND dimmethod = 0 THEN conflict = -1 'explicit over explicit
                IF conflict THEN Give_Error "Name already in use (" + n$ + ")": EXIT SUB
            END IF
        END IF
        IF t AND ISUDT THEN EXIT SUB
        n$ = varname$ + type2symbol$(typ2$)
        IF Error_Happened THEN EXIT SUB
    NEXT
END SUB
