FUNCTION fixoperationorder$ (savea$)
    STATIC uboundlbound AS _BYTE

    a$ = savea$

    fooindwel = fooindwel + 1

    n = numelements(a$) 'n is maintained throughout function

    IF fooindwel = 1 THEN 'actions to take on the initial call only
        uboundlbound = 0
        PrepareSigns a$, n
        IF Error_Happened THEN EXIT FUNCTION
    END IF

    BracketPowers a$, n, pownegused
    BracketOperators a$, n, pownegused
    IF Error_Happened THEN EXIT FUNCTION
    rewritten = 0
    IdentifyElements a$, n, uboundlbound, rewritten
    IF Error_Happened THEN EXIT FUNCTION
    IF rewritten THEN
        fixoperationorder$ = fixoperationorder$(a$)
        fooindwel = fooindwel - 1
        EXIT FUNCTION
    END IF

    '----------------I. Pass (){}bracketed items (if any) to fixoperationorder & build return----------------
    'note: items seperated by commas are done seperately

    b = 0
    p1 = 0 'where level 1 began
    aa$ = ""
    n = numelements(a$)
    FOR i = 1 TO n

        a2$ = getelement(a$, i)

        c = ASC(a2$)

        IF c = 40 OR c = 123 THEN '({
            b = b + 1

            IF b = 1 THEN

                p1 = i + 1
                aa$ = aa$ + "(" + sp

            END IF

            GOTO foopass

        END IF '({

        IF c = 44 THEN ',
            IF b = 1 THEN
                GOTO foopassit
            END IF
        END IF

        IF c = 41 OR c = 125 THEN ')}
            IF uboundlbound THEN uboundlbound = uboundlbound - 1
            b = b - 1

            IF b = 0 THEN
foopassit:
                IF p1 <> i THEN
                    foo$ = fixoperationorder(getelements(a$, p1, i - 1))
                    IF Error_Happened THEN EXIT FUNCTION
                    IF LEN(foo$) THEN
                        aa$ = aa$ + foo$ + sp
                    END IF
                END IF
                IF c = 44 THEN aa$ = aa$ + "," + sp ELSE aa$ = aa$ + ")" + sp
                p1 = i + 1
            END IF

            GOTO foopass
        END IF ')}

        IF b = 0 THEN
            'the numbers get their type symbol here, where the expression is written once: replacing
            'them one by one in a$ made a long expression quadratic
            IF (c >= 48 AND c <= 57) OR c = 45 THEN a2$ = NumberElement$(a2$)
            aa$ = aa$ + a2$ + sp
        END IF

foopass:
    NEXT

    IF LEN(aa$) THEN aa$ = LEFT$(aa$, LEN(aa$) - 1)

    fixoperationorder$ = aa$

    fooindwel = fooindwel - 1

END FUNCTION

'The first call for an expression: checks its brackets and joins the signs + and - to what follows.
'n is the number of elements of a$ (kept up to date by this and the next procedures).
SUB PrepareSigns (a$, n)
    CheckDoubledOperators a$
    IF Error_Happened THEN EXIT SUB
    CheckBrackets a$
    IF Error_Happened THEN EXIT SUB
    DropExtraSigns a$, n
    MarkNegations a$, n
END SUB

'An error for a binary operator written twice (a AND AND b): the first such pair of the line.
'No element contains the separator, so a match is a pair of whole elements.
SUB CheckDoubledOperators (a$)
    uppercasea$ = sp + UCASE$(a$) + sp
    dupat = 0: dupop$ = ""
    FOR i = 1 TO 5
        operator$ = RTRIM$(MID$("AND OR  XOR IMP EQV ", i * 4 - 3, 4))
        x = INSTR(uppercasea$, sp + operator$ + sp + operator$ + sp)
        IF x <> 0 AND (dupat = 0 OR x < dupat) THEN dupat = x: dupop$ = operator$
    NEXT
    IF dupat THEN Give_Error "Error: " + dupop$ + " " + dupop$
END SUB

'An error for a bracket without its partner.
SUB CheckBrackets (a$)
    a2$ = sp + a$ + sp
    b = 0
    i = 1
    DO
        opens = INSTR(i, a2$, sp + "(" + sp)
        closes = INSTR(i, a2$, sp + ")" + sp)
        IF opens = 0 AND closes = 0 THEN EXIT DO
        IF closes = 0 OR (opens <> 0 AND opens < closes) THEN
            b = b + 1
            i = opens + 2
        ELSE
            b = b - 1
            i = closes + 2
        END IF
        IF b < 0 THEN Give_Error "Missing (": EXIT SUB
    LOOP
    IF b > 0 THEN Give_Error "Missing )"
END SUB

'Signs that do nothing: ++ is +, -+ is -, two minus signs where a value starts go, and so does a
'unary plus (QBasic accepts x = +5, PRINT +5, 2 * +3 and f(+1)). A "+" with nothing after it is
'kept, so the usual error is still reported.
SUB DropExtraSigns (a$, n)
    DropPlusAfter a$, n, "+"
    DropPlusAfter a$, n, "-"

    IF INSTR(sp + a$ + sp, sp + "-" + sp + "-" + sp) THEN
        i = 1
        DO WHILE i <= n - 2
            drop = 0
            IF getelement(a$, i) = "-" AND getelement(a$, i + 1) = "-" THEN drop = IsUnaryAt(a$, i)
            IF drop THEN
                removeelements a$, i, i + 1, 0
                n = n - 2
            ELSE
                i = i + 1
            END IF
        LOOP
    END IF

    IF INSTR(sp + a$ + sp, sp + "+" + sp) THEN
        i = 1
        DO WHILE i <= n - 1
            drop = 0
            IF getelement(a$, i) = "+" THEN drop = IsUnaryAt(a$, i)
            IF drop THEN
                removeelements a$, i, i, 0
                n = n - 1
            ELSE
                i = i + 1
            END IF
        LOOP
    END IF
END SUB

'Takes away every "+" that comes right after sign$.
SUB DropPlusAfter (a$, n, sign$)
    a2$ = sp + a$ + sp
    DO
        i = INSTR(a2$, sp + sign$ + sp + "+" + sp)
        IF i = 0 THEN EXIT DO
        a2$ = LEFT$(a2$, i + 2) + MID$(a2$, i + 5)
        n = n - 1
    LOOP
    a$ = MID$(a2$, 2, LEN(a2$) - 2)
END SUB

'Whether a sign that is element i of a$ belongs to what follows it: it is the first element, or
'comes after an operator, "(" or ",".
FUNCTION IsUnaryAt (a$, i)
    IF i = 1 THEN IsUnaryAt = 1: EXIT FUNCTION
    e$ = getelement(a$, i - 1)
    IF e$ = "(" OR e$ = "," THEN IsUnaryAt = 1: EXIT FUNCTION
    IF isoperator(e$) THEN IsUnaryAt = 1
END FUNCTION

'A minus sign that is a negation is joined to the number after it. In front of a variable, and
'of a number with a ^ after it (they get brackets along with the ^ later), it becomes the
'element CHR$(241).
SUB MarkNegations (a$, n)
    'only elements starting with "-" change here: none, no scan
    IF INSTR(sp + a$, sp + "-") = 0 THEN EXIT SUB
    i = 1
    DO WHILE i <= n - 1 'n changes
        neg = 0
        IF ASC(getelement(a$, i)) = 45 THEN neg = IsUnaryAt(a$, i)
        IF neg THEN
            a2$ = getelement(a$, i + 1)
            c = ASC(a2$)
            isnumber = (c >= 48 AND c <= 57)
            IF isnumber <> 0 AND i < n - 1 THEN isnumber = (ASC(getelement(a$, i + 2)) <> 94) 'not ^
            IF isnumber THEN
                i2 = INSTR(a2$, ",")
                IF i2 THEN
                    '&H/&O/&B values don't need the assumed negation
                    IF ASC(a2$, i2 + 1) <> 38 THEN a2$ = LEFT$(a2$, i2) + "-" + MID$(a2$, i2 + 1)
                END IF
                removeelements a$, i, i + 1, 0
                insertelements a$, i - 1, "-" + a2$
                n = n - 1
            ELSE
                replaceelement a$, i, CHR$(241)
            END IF
        END IF
        i = i + 1
    LOOP
END SUB

'Puts {} around the right side of ^ where it starts with a negation. pownegused: brackets were added.
SUB BracketPowers (a$, n, pownegused)
    pownegused = 0
powneg:
    IF INSTR(a$, "^" + sp + CHR$(241)) THEN 'quick check
        b = 0
        b1 = 0
        FOR i = 1 TO n
            a2$ = getelement(a$, i)
            c = ASC(a2$)
            IF c = 40 THEN b = b + 1
            IF c = 41 THEN b = b - 1
            IF b = 0 THEN
                IF b1 THEN
                    IF isoperator(a2$) THEN
                        IF a2$ <> "^" AND a2$ <> CHR$(241) THEN
                            insertelements a$, i - 1, "}"
                            insertelements a$, b1, "{"
                            n = n + 2
                            GOTO powneg
                        END IF
                    END IF
                END IF
                IF c = 94 THEN '^
                    IF getelement$(a$, i + 1) = CHR$(241) THEN b1 = i: i = i + 1
                END IF
            END IF 'b=0
        NEXT i
        IF b1 THEN
            insertelements a$, b1, "{"
            a$ = a$ + sp + "}"
            n = n + 2
            pownegused = 1
            GOTO powneg
        END IF

    END IF 'quick check
END SUB

'Puts {} around the parts of the bottom bracket level, by the priority of their operators.
SUB BracketOperators (a$, n, pownegused)
    '----------------E. Find lowest & highest operator level in bottom bracket level----------------
NOT_recheck:
    lco = 255
    hco = 0
    b = 0
    FOR i = 1 TO n
        a2$ = getelement(a$, i)
        c = ASC(a2$)
        IF c = 40 OR c = 123 THEN b = b + 1
        IF c = 41 OR c = 125 THEN b = b - 1
        IF b = 0 THEN
            op = isoperator(a2$)
            IF op THEN
                IF op < lco THEN lco = op
                IF op > hco THEN hco = op
            END IF
        END IF
    NEXT

    '----------------F. Add operator {}bracketting----------------
    'apply bracketting only if required
    IF hco <> 0 THEN 'operators were used
        IF lco <> hco THEN
            'brackets needed

            IF lco = 6 THEN 'NOT exception
                'Step 1: Add brackets as follows ~~~ ( NOT ( ~~~ NOT ~~~ NOT ~~~ NOT ~~~ ))
                'Step 2: Recheck line from beginning
                IF n = 1 THEN Give_Error "Expected NOT ...": EXIT SUB
                b = 0
                FOR i = 1 TO n
                    a2$ = getelement(a$, i)
                    c = ASC(a2$)
                    IF c = 40 OR c = 123 THEN b = b + 1
                    IF c = 41 OR c = 125 THEN b = b - 1
                    IF b = 0 THEN
                        IF UCASE$(a2$) = "NOT" THEN
                            IF i = n THEN Give_Error "Expected NOT ...": EXIT SUB
                            IF i = 1 THEN a$ = "NOT" + sp + "{" + sp + getelements$(a$, 2, n) + sp + "}": n = n + 2: GOTO lco_bracketting_done
                            a$ = getelements$(a$, 1, i - 1) + sp + "{" + sp + "NOT" + sp + "{" + sp + getelements$(a$, i + 1, n) + sp + "}" + sp + "}"
                            n = n + 4
                            GOTO NOT_recheck
                        END IF 'not
                    END IF 'b=0
                NEXT
            END IF 'NOT exception

            n2 = n
            b = 0
            a3$ = "{"
            n = 1
            FOR i = 1 TO n2
                a2$ = getelement(a$, i)
                c = ASC(a2$)
                IF c = 40 OR c = 123 THEN b = b + 1
                IF c = 41 OR c = 125 THEN b = b - 1
                IF b = 0 THEN
                    op = isoperator(a2$)
                    IF op = lco THEN
                        IF i = 1 THEN
                            a3$ = a2$ + sp + "{"
                            n = 2
                        ELSE
                            IF i = n2 THEN Give_Error "Expected variable/value after '" + UCASE$(a2$) + "'": EXIT SUB
                            a3$ = a3$ + sp + "}" + sp + a2$ + sp + "{"
                            n = n + 3
                        END IF
                        GOTO fixop0
                    END IF

                END IF 'b=0
                a3$ = a3$ + sp + a2$
                n = n + 1
fixop0:
            NEXT
            a3$ = a3$ + sp + "}"
            n = n + 1
            a$ = a3$

lco_bracketting_done:

            '--------(F)G. Remove indwelling {}bracketting from power-negation--------
            IF pownegused THEN
                b = 0
                i = 0
                DO
                    i = i + 1
                    IF i > n THEN EXIT DO
                    c = ASC(getelement(a$, i))
                    IF c = 41 OR c = 125 THEN b = b - 1
                    IF (c = 123 OR c = 125) AND b <> 0 THEN
                        removeelements a$, i, i, 0
                        n = n - 1
                        i = i - 1
                    END IF
                    IF c = 40 OR c = 123 THEN b = b + 1
                LOOP
            END IF 'pownegused

        END IF 'lco <> hco
    END IF 'hco <> 0

    '--------Bracketting of multiple NOT/negation unary operators--------
    IF LEFT$(a$, 4) = CHR$(241) + sp + CHR$(241) + sp THEN
        a$ = CHR$(241) + sp + "{" + sp + getelements$(a$, 2, n) + sp + "}": n = n + 2
    END IF
    IF UCASE$(LEFT$(a$, 8)) = "NOT" + sp + "NOT" + sp THEN
        a$ = "NOT" + sp + "{" + sp + getelements$(a$, 2, n) + sp + "}": n = n + 2
    END IF
END SUB

FUNCTION NumberElement$ (e$)
    'the number e$ without the text it was written as (after a comma); a whole number that
    'has no type symbol gets that of the smallest type that holds it
    DIM x AS LONG, c AS LONG
    x = INSTR(e$, ",")
    IF x THEN NumberElement$ = LEFT$(e$, x - 1): EXIT FUNCTION
    NumberElement$ = e$
    c = ASC(e$, LEN(e$))
    IF c < 48 OR c > 57 THEN EXIT FUNCTION 'extension given
    IF INSTR(e$, "`") <> 0 OR INSTR(e$, ".") <> 0 THEN EXIT FUNCTION '`n, or a float
    'past the 64-bit integers it is a _FLOAT, as at run time (IrNumLit$)
    IF ASC(e$) = 45 THEN x = 2: l$ = "9223372036854775808" ELSE x = 1: l$ = "18446744073709551615"
    DO WHILE MID$(e$, x, 1) = "0": x = x + 1: LOOP
    c = LEN(e$) - x + 1
    IF c > LEN(l$) OR (c = LEN(l$) AND MID$(e$, x) > l$) THEN NumberElement$ = e$ + "F+0": EXIT FUNCTION
    IF ASC(e$) = 45 THEN
        s$ = "&&"
        IF (e$ < "-2147483648" AND LEN(e$) = 11) OR LEN(e$) < 11 THEN s$ = "&"
        IF (e$ <= "-32768" AND LEN(e$) = 6) OR LEN(e$) < 6 THEN s$ = "%"
    ELSE
        s$ = "~&&"
        IF (e$ <= "9223372036854775807" AND LEN(e$) = 19) OR LEN(e$) < 19 THEN s$ = "&&"
        IF (e$ <= "2147483647" AND LEN(e$) = 10) OR LEN(e$) < 10 THEN s$ = "&"
        IF (e$ <= "32767" AND LEN(e$) = 5) OR LEN(e$) < 5 THEN s$ = "%"
    END IF
    NumberElement$ = e$ + s$
END FUNCTION

'The code of the first character of element i of a$, which has n; 0 past the last one
FUNCTION elementcode (a$, i, n)
    IF i <= n THEN elementcode = ASC(getelement$(a$, i))
END FUNCTION

'The name f$ as id was declared, with the type symbol it has here, in capitals
FUNCTION declaredname$ (f$)
    n$ = f$
    s$ = removesymbol$(n$)
    declaredname$ = UCASE$(RTRIM$(id.cn) + s$)
END FUNCTION

'The elements of a variable of the TYPE of t: element i of a$ (which has n) is the one before the first
'period, and becomes the last. first: where the variable starts. A method call rewrites a$ (rewritten)
SUB identifyudtelements (a$, i, n, t, first, rewritten)
    DO
        E = udtxnext(t AND 511) 'next element to check
        i = i + 2
        IF i > n THEN Give_Error "Expected .element": EXIT SUB
        f$ = getelement$(a$, i)
        s$ = removesymbol$(f$)
        IF Error_Happened THEN EXIT SUB
        padded$ = UCASE$(f$) + SPACE$(256 - LEN(f$)) 'fast scanning
        nextc = elementcode(a$, i + 1, n)
        DO UNTIL udtename(E) = padded$
            IF nextc = 40 THEN
                method$ = ClassSyntax_FindGeneratedMethod$(RTRIM$(udtxname(t AND 511)), f$)
                IF LEN(method$) THEN
                    a$ = ClassSyntax_RewriteMethodCall$(a$, first, i, method$)
                    rewritten = -1
                    EXIT SUB
                END IF
            END IF
            E = udtenext(E)
            IF E = 0 THEN Give_Error "Element not defined": EXIT SUB
        LOOP
        'todo: check symbol(s$) matches element's type
        replaceelement a$, i, UCASE$(RTRIM$(udtecname(E)) + s$)
        IF nextc <> 46 THEN EXIT SUB 'no sub-elements referenced
        t = udtetype(E)
        IF (t AND ISUDT) = 0 THEN Give_Error "Invalid . after element": EXIT SUB
    LOOP
END SUB

'Writes the name in element i of a$ (which has n) as it was declared; i becomes the last element that
'belongs to it. uboundlbound: 1 when the name is the array of UBOUND or LBOUND, 2 after one of these
FUNCTION identifyvariable (a$, i, n, uboundlbound AS _BYTE, rewritten)
    f$ = getelement$(a$, i)
    first = i
    nextc = elementcode(a$, i + 1, n)
    FOR try_method = 1 TO 4
        name$ = f$
        IF try_method = 2 OR try_method = 4 THEN name$ = withdefaultsymbol$(f$)
        try = findid(name$)
        IF Error_Happened THEN EXIT FUNCTION
        DO WHILE try
            IF try_method >= 3 OR subfuncn = id.insubfuncn THEN
                IF nextc = 40 OR uboundlbound <> 0 THEN '(
                    uboundlbound = 0
                    IF id.arraytype <> 0 OR id.subfunc = 1 THEN
                        'note: even if it's an array of UDTs, the bracketted index will follow immediately
                        name$ = declaredname$(f$)
                        IF Error_Happened THEN EXIT FUNCTION
                        IF id.internal_subfunc <> 0 AND (name$ = "UBOUND" OR name$ = "LBOUND") THEN uboundlbound = 2
                        replaceelement a$, i, name$
                        i = matchingbracket(a$, i + 2, n, commas)
                        t = id.arraytype
                        IF (t AND ISUDT) <> 0 AND elementcode(a$, i + 1, n) = 46 THEN identifyudtelements a$, i, n, t, first, rewritten
                        identifyvariable = 1
                        EXIT FUNCTION
                    END IF
                END IF
                IF nextc <> 40 AND (id.t <> 0 OR id.subfunc = 1) THEN 'simple variable or function (without parameters)
                    name$ = declaredname$(f$)
                    IF Error_Happened THEN EXIT FUNCTION
                    replaceelement a$, i, name$
                    identifyvariable = 1
                    t = id.t
                    IF id.subfunc = 1 AND nextc = 46 THEN
                        IF IrIsClass%(id.ret) THEN t = id.ret 'the variable of the result (evaluatename)
                    END IF
                    'note: a UDT may or may not be followed by a period (eg. if whole udt is being referred to)
                    IF (t AND ISUDT) <> 0 AND nextc = 46 THEN identifyudtelements a$, i, n, t, first, rewritten
                    EXIT FUNCTION
                END IF
            END IF
            try = findnextid&(try, name$)
            IF Error_Happened THEN EXIT FUNCTION
        LOOP
    NEXT
END FUNCTION

'Puts the value of the constant that element i of a$ names in its place; 0 when it names none
FUNCTION identifyconstant (a$, i)
    e$ = UCASE$(getelement$(a$, i))
    es$ = removesymbol$(e$)
    IF Error_Happened THEN EXIT FUNCTION
    ref = visibleconstant(e$)
    IF ref < 0 THEN EXIT FUNCTION
    IF SimpleVariableExists%(e$, es$) THEN EXIT FUNCTION 'is a STATIC variable overriding this constant?
    IF Error_Happened THEN EXIT FUNCTION
    e$ = ConstantElement$(ref, es$)
    IF Error_Happened THEN EXIT FUNCTION
    replaceelement a$, i, e$
    identifyconstant = 1
END FUNCTION

'Identifies the elements of the bottom bracket level: constants become their value, names the spelling
'they are declared with. rewritten: a$ is a new expression, with a method call turned into a function call.
SUB IdentifyElements (a$, n, uboundlbound AS _BYTE, rewritten)
    CONST NOTHING = 0, LITERAL = 1, NUMBER = 2, OPERATOR = 3, NAMED = 4
    b = 0
    c = 0
    lastt = NOTHING: lastti = 0 'what the last element outside brackets was, and where
    FOR i = 1 TO n
        f$ = getelement$(a$, i)
        lastc = c
        c = ASC(f$)
        IF c = 40 OR c = 123 THEN
            b = b + 1
        ELSEIF c = 41 OR c = 125 THEN
            b = b - 1
            'check for "("+sp+")" after literal-string, operator, number or nothing
            IF b = 0 AND c = 41 AND lastc = 40 AND (lastti = i - 2 OR lastti = 0) AND lastt <> NAMED THEN
                Give_Error "Unexpected (": EXIT SUB
            END IF
        ELSEIF b = 0 THEN
            IF c = 34 THEN '"
                lastt = LITERAL: lastti = i
            ELSEIF (c >= 48 AND c <= 57) OR c = 45 THEN
                lastt = NUMBER: lastti = i
            ELSEIF isoperator(f$) THEN
                lastt = OPERATOR: lastti = i
                IF LEN(f$) > 1 AND f$ <> SCase2$(f$) THEN replaceelement a$, i, SCase2$(f$)
            ELSEIF alphanumeric(c) THEN
                lastt = NAMED: lastti = i
                'note: nothing can share the same name as a function except a label
                identified = 0
                IF elementcode(a$, i + 1, n) <> 40 AND lastc <> 46 THEN 'neither an array nor an element of a UDT
                    identified = identifyconstant(a$, i)
                    IF Error_Happened THEN EXIT SUB
                END IF
                IF identified = 0 THEN
                    identified = identifyvariable(a$, i, n, uboundlbound, rewritten)
                    IF Error_Happened <> 0 OR rewritten <> 0 THEN EXIT SUB
                    'the name of a type?
                    IF identified = 0 THEN IF IsTypeWord%(UCASE$(f$)) THEN replaceelement a$, i, UCASE$(f$)
                END IF
            END IF
        END IF
    NEXT
END SUB

'The value of a numeric constant: a _FLOAT holds every 64-bit integer exactly.
FUNCTION ConstNumber## (constref)
    IF consttype(constref) AND ISFLOAT THEN
        ConstNumber## = constfloat(constref)
    ELSEIF consttype(constref) AND ISUNSIGNED THEN
        ConstNumber## = constuinteger(constref)
    ELSE
        ConstNumber## = constinteger(constref)
    END IF
END FUNCTION

'The value of a constant as an element of an expression. suffix$ is the type symbol after its name.
FUNCTION ConstantElement$ (constref, es$)
    t = consttype(constref)
    IF t AND ISSTRING THEN
        IF LEN(es$) > 0 AND es$ <> "$" THEN Give_Error "Type mismatch": EXIT FUNCTION
        e$ = conststring(constref)
    ELSE 'not a string
        IF LEN(es$) THEN et = typname2typ(es$) ELSE et = 0
        IF Error_Happened THEN EXIT FUNCTION
        IF et AND ISSTRING THEN Give_Error "Type mismatch": EXIT FUNCTION
        'convert value to general formats
        v## = ConstNumber##(constref)
        v~&& = v##
        v&& = v~&&
        'apply type conversion if necessary
        IF et THEN t = et
        '(todo: range checking)
        'convert value into string for returning
        IF t AND ISFLOAT THEN
            e$ = Eval_NumText$(v##) '19 digits: STR$ gives 16, one too few for a DOUBLE
        ELSE
            IF t AND ISUNSIGNED THEN
                e$ = LTRIM$(RTRIM$(STR$(v~&&)))
            ELSE
                e$ = LTRIM$(RTRIM$(STR$(v&&)))
            END IF
        END IF

        'floats returned by str$ must be converted to qbnex standard format
        IF t AND ISFLOAT THEN
            t2 = t AND 511
            'find E,D or F
            s$ = ""
            IF INSTR(e$, "E") THEN s$ = "E"
            IF INSTR(e$, "D") THEN s$ = "D"
            IF INSTR(e$, "F") THEN s$ = "F"
            IF LEN(s$) THEN
                'E,D,F found
                x = INSTR(e$, s$)
                'as incorrect type letter may have been returned by STR$, override it
                IF t2 = 32 THEN s$ = "E"
                IF t2 = 64 THEN s$ = "D"
                IF t2 = 256 THEN s$ = "F"
                MID$(e$, x, 1) = s$
                IF INSTR(e$, ".") = 0 THEN e$ = LEFT$(e$, x - 1) + ".0" + RIGHT$(e$, LEN(e$) - x + 1): x = x + 2
                IF LEFT$(e$, 1) = "." THEN e$ = "0" + e$
                IF LEFT$(e$, 2) = "-." THEN e$ = "-0" + RIGHT$(e$, LEN(e$) - 1)
                IF INSTR(e$, "+") = 0 AND INSTR(e$, "-") = 0 THEN
                    e$ = LEFT$(e$, x) + "+" + RIGHT$(e$, LEN(e$) - x)
                END IF
            ELSE
                'E,D,F not found
                IF INSTR(e$, ".") = 0 THEN e$ = e$ + ".0"
                IF LEFT$(e$, 1) = "." THEN e$ = "0" + e$
                IF LEFT$(e$, 2) = "-." THEN e$ = "-0" + RIGHT$(e$, LEN(e$) - 1)
                IF t2 = 32 THEN e$ = e$ + "E+0"
                IF t2 = 64 THEN e$ = e$ + "D+0"
                IF t2 = 256 THEN e$ = e$ + "F+0"
            END IF
        ELSE
            s$ = typevalue2symbol$(t)
            IF Error_Happened THEN EXIT FUNCTION
            e$ = e$ + s$ 'simply append symbol to integer
        END IF

    END IF
    ConstantElement$ = e$
END FUNCTION

'Whether the name e$ with the type symbol es$ is known as something other than an array.
FUNCTION SimpleVariableExists% (e$, es$)
    DIM pass AS LONG
    n$ = e$ + es$
    FOR pass = 1 TO 2
        try = findid(n$)
        IF Error_Happened THEN EXIT FUNCTION
        DO WHILE try
            IF id.arraytype = 0 THEN SimpleVariableExists% = -1: EXIT FUNCTION
            try = findnextid&(try, n$)
            IF Error_Happened THEN EXIT FUNCTION
        LOOP
        IF LEN(es$) THEN EXIT FUNCTION
        'add the symbol of its first letter and try again
        n$ = e$ + defaultsymbol$(e$)
    NEXT
END FUNCTION

'Whether an upper-case word is part of the name of a built-in type.
FUNCTION IsTypeWord% (w$)
    SELECT CASE w$
        CASE "STRING", "INTEGER", "LONG", "SINGLE", "DOUBLE", "_UNSIGNED", "_BIT", "_BYTE", "_INTEGER64", "_FLOAT", "_OFFSET"
            IsTypeWord% = -1
        CASE "UNSIGNED", "BIT", "BYTE", "INTEGER64", "FLOAT", "OFFSET"
            IsTypeWord% = (qbnexprefix_set = 1)
    END SELECT
END FUNCTION

'The characters of a$ from position i on that are in valid$; i goes past them
FUNCTION charrun$ (a$, i, valid$)
    first = i
    DO WHILE i <= LEN(a$)
        IF INSTR(valid$, MID$(a$, i, 1)) = 0 THEN EXIT DO
        i = i + 1
    LOOP
    charrun$ = MID$(a$, first, i - first)
END FUNCTION

'The number s$ without its leading zeros ("" for zero)
FUNCTION withoutleadingzeros$ (s$)
    i = 1
    DO WHILE MID$(s$, i, 1) = "0": i = i + 1: LOOP
    withoutleadingzeros$ = MID$(s$, i)
END FUNCTION

'The largest unsigned number of the given number of bits
FUNCTION allbits~&& (bits)
    v~&& = 0
    FOR i = 1 TO bits
        IF i > 64 THEN EXIT FOR
        v~&& = v~&& * 2 + 1
    NEXT
    allbits~&& = v~&&
END FUNCTION

'The quoted text at position i of a$ (ca$ in the case it was written in) as one token
'"content",len, so getelement/evaluatefunc do not split the opening quote from the literal
'(avoids Illegal string-number conversion). A missing closing quote is added
FUNCTION formatquoted$ (a$, ca$, i, n)
    r$ = CHR$(34)
    first = i + 1: p = first
    FOR i2 = first TO n - 2
        c = ASC(a$, i2)
        IF c = 34 THEN
            formatquoted$ = r$ + MID$(ca$, p, i2 - p + 1) + "," + str2$(i2 - first)
            i = i2 + 1
            EXIT FUNCTION
        END IF
        IF c = 92 OR c < 32 OR c > 126 THEN
            IF c = 92 THEN code$ = "\" ELSE code$ = RIGHT$("00" + OCT$(c), 3)
            r$ = r$ + MID$(ca$, p, i2 - p) + "\" + code$
            p = i2 + 1
        END IF
    NEXT
    formatquoted$ = r$ + MID$(ca$, p, n - 1 - p) + CHR$(34) + "," + str2$(n - 1 - first)
    i = n - 1
END FUNCTION

'The type symbol of a whole number at position i of a$, which goes past it; "" when there is none.
'bitn$: the number of bits after `
FUNCTION numbersymbol$ (a$, i, bitn$)
    bitn$ = ""
    e$ = MID$(a$, i, 3)
    IF e$ = "~%&" OR LEFT$(e$, 2) = "%&" THEN Give_Error "Cannot use _OFFSET symbols after numbers": EXIT FUNCTION
    IF e$ <> "~%%" AND e$ <> "~&&" THEN
        e$ = LEFT$(e$, 2)
        SELECT CASE e$
            CASE "%%", "~%", "&&", "~&", "~`"
            CASE ELSE
                e$ = LEFT$(e$, 1)
                IF e$ <> "%" AND e$ <> "&" AND e$ <> "`" THEN EXIT FUNCTION
        END SELECT
    END IF
    i = i + LEN(e$)
    IF RIGHT$(e$, 1) = "`" THEN
        bitn$ = charrun$(a$, i, DECIMAL_DIGITS)
        IF bitn$ = "" THEN bitn$ = "1"
        bitn$ = withoutleadingzeros$(bitn$)
    END IF
    numbersymbol$ = e$
END FUNCTION

'The type a floating-point number without a type symbol gets from its digits: 1 SINGLE, 2 DOUBLE, 3 _FLOAT
FUNCTION assumedfloat (whole$, frac$)
    'first significant digit offset & number of significant digits
    IF whole$ <> "" THEN
        offset = LEN(whole$) - 1
        sigdig$ = whole$ + frac$
    ELSE
        sigdig$ = withoutleadingzeros$(frac$)
        IF frac$ <> "" THEN offset = LEN(sigdig$) - LEN(frac$) - 1 ELSE offset = 0 'number is 0
    END IF

    'QBASIC interprets anything with more than 7 sig. digits as a DOUBLE
    IF LEN(sigdig$) <= 7 AND ABS(offset) <= 38 THEN
        IF (offset < 38 OR sigdig$ <= "3402823") AND (offset > -38 OR sigdig$ >= "1175494") THEN assumedfloat = 1: EXIT FUNCTION
    END IF
    'QBNex handles DOUBLES with 16-digit precision
    IF LEN(sigdig$) <= 16 AND ABS(offset) <= 308 THEN
        IF (offset < 308 OR sigdig$ <= "1797693134862315") AND (offset > -308 OR sigdig$ >= "2225073858507201") THEN assumedfloat = 2: EXIT FUNCTION
    END IF
    assumedfloat = 3
END FUNCTION

'The decimal number at position i of a$ as whole[.frac][E|D|F(+|-)exponent][symbol][,as written]
FUNCTION formatnumber$ (a$, i)
    first = i
    whole$ = withoutleadingzeros$(charrun$(a$, i, DECIMAL_DIGITS))
    IF MID$(a$, i, 1) = "." THEN
        dp = 1
        i = i + 1
        frac$ = charrun$(a$, i, DECIMAL_DIGITS)
        DO WHILE RIGHT$(frac$, 1) = "0": frac$ = LEFT$(frac$, LEN(frac$) - 1): LOOP
    END IF
    ed = INSTR("EDF", MID$(a$, i, 1)) 'E=1, D=2, F=3
    pm$ = "+"
    IF ed THEN
        i = i + 1
        IF MID$(a$, i, 1) = "-" THEN pm$ = "-"
        IF MID$(a$, i, 1) = "-" OR MID$(a$, i, 1) = "+" THEN i = i + 1
        ex$ = withoutleadingzeros$(charrun$(a$, i, DECIMAL_DIGITS))
    END IF
    float = (dp <> 0 OR ed <> 0)

    symbolgiven = 1
    IF ed = 0 THEN 'no extensions valid after E/D/F specified
        IF MID$(a$, i, 2) = "##" THEN
            ed = 3: i = i + 2
        ELSEIF MID$(a$, i, 1) = "!" THEN
            ed = 1: i = i + 1
        ELSEIF MID$(a$, i, 1) = "#" THEN
            ed = 2: i = i + 1
        ELSE
            IF float = 0 OR MID$(a$, i, 1) = "`" OR MID$(a$, i, 2) = "~`" THEN
                e$ = numbersymbol$(a$, i, bitn$)
                IF Error_Happened THEN EXIT FUNCTION
            END IF
            IF e$ = "" THEN
                IF float THEN ed = assumedfloat(whole$, frac$) ELSE symbolgiven = 0
            END IF
        END IF
    END IF

    'make sure a leading numeric character exists, and of a float also the others
    IF whole$ = "" THEN whole$ = "0"
    r$ = whole$
    IF float THEN
        IF frac$ = "" THEN frac$ = "0"
        r$ = r$ + "." + frac$
    END IF
    IF ed THEN
        IF ex$ = "" THEN ex$ = "0": pm$ = "+"
        r$ = r$ + MID$("EDF", ed, 1) + pm$ + ex$
    END IF
    r$ = r$ + e$ + bitn$
    IF symbolgiven THEN r$ = r$ + "," + MID$(a$, first, i - first)
    formatnumber$ = r$
END FUNCTION

'The number &H..., &O... or &B... at position i of a$ as its decimal value (with a minus in front of
'a negative one, in brackets before a ^, which would come before the minus), its type symbol and
',as written
FUNCTION formatradix$ (a$, i)
    SELECT CASE MID$(a$, i + 1, 1)
        CASE "H": digitbits = 4: radix = 16
        CASE "O": digitbits = 3: radix = 8
        CASE "B": digitbits = 1: radix = 2
        CASE ELSE: Give_Error "Expected &H... or &O...": EXIT FUNCTION
    END SELECT
    first = i
    i = i + 2
    hx$ = withoutleadingzeros$(charrun$(a$, i, LEFT$(HEX_DIGITS, radix)))
    aswritten$ = MID$(a$, first, i - first)

    'the bits of the value: those of the first digit and all of the others
    valuebits = 0
    IF LEN(hx$) THEN
        d = INSTR(HEX_DIGITS, LEFT$(hx$, 1)) - 1
        DO WHILE d: valuebits = valuebits + 1: d = d \ 2: LOOP
        valuebits = valuebits + (LEN(hx$) - 1) * digitbits
    END IF

    e$ = numbersymbol$(a$, i, bitn$)
    IF Error_Happened THEN EXIT FUNCTION
    aswritten$ = aswritten$ + e$ + bitn$
    IF e$ = "" THEN
        'the value, not the number of digits, sets the default type
        'as in QBASIC, signed values must be used
        e$ = "&&"
        IF valuebits <= 32 THEN e$ = "&"
        IF valuebits <= 16 THEN e$ = "%"
    END IF
    IF valuebits > 64 THEN Give_Error "Overflow": EXIT FUNCTION

    v~&& = 0
    FOR i2 = 1 TO LEN(hx$)
        v~&& = v~&& * radix + (INSTR(HEX_DIGITS, MID$(hx$, i2, 1)) - 1)
    NEXT

    num$ = str2u64$(v~&&) 'correct for unsigned values (overflow of unsigned can be checked later)
    IF LEFT$(e$, 1) <> "~" THEN 'note: range checking will be performed later in fixop.order
        SELECT CASE e$
            CASE "%%": bits = 8
            CASE "%": bits = 16
            CASE "&": bits = 32
            CASE "&&": bits = 64
            CASE "`": bits = VAL(bitn$)
        END SELECT
        IF v~&& > allbits~&&(bits - 1) THEN
            IF v~&& > allbits~&&(bits) THEN Give_Error "Overflow": EXIT FUNCTION
            v~&& = ((NOT v~&&) AND allbits~&&(bits)) + 1
            num$ = "-" + sp + str2u64$(v~&&)
        END IF
    END IF
    num$ = num$ + e$ + bitn$ + "," + aswritten$
    IF LEFT$(num$, 1) = "-" THEN
        i2 = i
        DO WHILE MID$(a$, i2, 1) = " " OR MID$(a$, i2, 1) = CHR$(9): i2 = i2 + 1: LOOP
        IF MID$(a$, i2, 1) = "^" THEN num$ = "(" + sp + num$ + sp + ")"
    END IF
    formatradix$ = num$
END FUNCTION

'DATA from position i of a$ (after the word, ca$ in the case it was written in) to the end of the
'statement: _ and the hex digits of its items, each with a comma; "" in the prepass
FUNCTION formatdata$ (a$, ca$, i, n)
    quoted = 0: afterquoted = 0: started = 0
    p1 = 0: p2 = 0 'the item without the spaces around it
    DO
        atend = (i >= n)
        IF atend THEN c = 58 ELSE c = ASC(a$, i)
        IF atend <> 0 OR (quoted = 0 AND (c = 58 OR c = 44)) THEN ': or ,
            IF prepass = 0 THEN
                IF p1 THEN x$ = x$ + MID$(ca$, p1, p2 - p1 + 1)
                IF quoted THEN x$ = x$ + CHR$(34) 'assume closing "
                x$ = x$ + ","
            END IF
            IF c = 58 THEN EXIT DO
            quoted = 0: afterquoted = 0: started = 0
            p1 = 0: p2 = 0
        ELSEIF started <> 0 OR (c <> 9 AND c <> 32) THEN
            IF afterquoted <> 0 AND c <> 32 AND c <> 9 THEN Give_Error "Expected , after quoted string in DATA statement": EXIT FUNCTION
            IF c = 34 THEN
                IF quoted THEN afterquoted = 1: quoted = 0
                IF started = 0 THEN quoted = 1
            END IF
            started = 1
            IF p1 = 0 THEN p1 = i
            IF c <> 9 AND c <> 32 THEN p2 = i
        END IF
        i = i + 1
    LOOP
    IF prepass THEN EXIT FUNCTION

    n2 = LEN(x$) - 1
    IF n2 = 0 THEN EXIT FUNCTION
    e$ = SPACE$(n2 * 2)
    IF LEN(IrHexTabR) = 0 THEN IrHexTables
    FOR ec = 1 TO n2
        '2 chr hex encode each character (low digit first)
        MID$(e$, ec * 2 - 1, 2) = MID$(IrHexTabR, ASC(x$, ec) * 2 + 1, 2)
    NEXT
    formatdata$ = "_" + e$
END FUNCTION

'The position of the last character of the name that starts at first: a trailing _ is not part of it
'(it is treated as a seperate line extension); 0 for a name of underscores only
FUNCTION nameend (a$, first, n)
    IF ASC(a$, first) <> 95 THEN last = first
    FOR i = first + 1 TO n
        c = ASC(a$, i)
        IF NOT alphanumeric(c) THEN EXIT FOR
        IF c <> 95 THEN last = i
    NEXT
    nameend = last
END FUNCTION

'The type symbol of a name at position i of a$, which goes past it; "" when there is none
FUNCTION namesymbol$ (a$, i)
    e$ = MID$(a$, i, 3)
    IF e$ <> "~&&" AND e$ <> "~%%" AND e$ <> "~%&" THEN
        e$ = LEFT$(e$, 2)
        SELECT CASE e$
            CASE "~&", "~%", "~`", "%%", "%&", "&&", "##"
            CASE ELSE
                e$ = LEFT$(e$, 1)
                IF INSTR("%&!#$`", e$) = 0 THEN EXIT FUNCTION
        END SELECT
    END IF
    i = i + LEN(e$)
    IF RIGHT$(e$, 1) = "$" OR RIGHT$(e$, 1) = "`" THEN e$ = e$ + charrun$(a$, i, DECIMAL_DIGITS)
    namesymbol$ = e$
END FUNCTION

'What follows a name of n2 characters at position i of a$: its type symbol, or more parts with a "."
'of an unusual name or label (a.0b%)
FUNCTION nametail$ (a$, ca$, i, n, n2)
    r$ = ""
    DO
        IF n2 > NAME_MAX + 9 THEN Give_Error "Identifier longer than" + STR$(NAME_MAX) + " character limit": EXIT FUNCTION
        e$ = namesymbol$(a$, i)
        IF LEN(e$) THEN r$ = r$ + e$: EXIT DO
        IF ASC(a$, i) <> 46 THEN EXIT DO
        c = ASC(a$, i + 1)
        IF c < 48 OR c > 57 THEN EXIT DO
        p2 = nameend(a$, i + 1, n)
        r$ = r$ + sp + "." + sp + MID$(ca$, i + 1, p2 - i) 'case sensitive
        n2 = n2 + 1 + p2 - i
        i = p2 + 1
    LOOP
    nametail$ = r$
END FUNCTION

'The name in :'name' after the metacommand keyword$ of the comment c$ (written$ in the case it was
'written in). x is the first position after the keyword and becomes that of the opening quote
FUNCTION metaname$ (c$, written$, x, keyword$)
    message$ = "Expected " + keyword$
    FOR k = 1 TO 2 'skip spaces until : and then until '
        ac = ASC(":'", k)
        DO WHILE x <= LEN(c$)
            c = ASC(c$, x)
            IF c = ac THEN EXIT DO
            IF c <> 32 AND c <> 9 THEN Give_Error message$: EXIT FUNCTION
            x = x + 1
        LOOP
        IF k = 1 THEN x = x + 1
    NEXT
    last = INSTR(x + 1, c$, "'")
    'a generated import file names a package's file by its full path, which may have a '
    'in it (C:\Users\O'Neil\...): there the name ends at the last ' of the line
    IF last > 0 AND inclevel > 0 AND LEFT$(keyword$, 8) = "$INCLUDE" THEN
        IF StdLib_IsGeneratedFile%(incname$(inclevel)) THEN last = _INSTRREV(c$, "'")
    END IF
    IF last = 0 THEN Give_Error message$: EXIT FUNCTION
    metaname$ = MID$(written$, x + 1, last - x - 1)
END FUNCTION

'Acts on the metacommands of a comment, from its position i of a$ (ca$ in the case it was written in)
SUB readmetacommands (a$, ca$, i)
    c$ = LTRIM$(MID$(a$, i))
    'note: any non-whitespace character between the comment leader and the
    '      first '$' renders this a plain comment
    '    : the leading '$' does NOT have to be part of a valid metacommand.
    '      E.g., REM $FOO $DYNAMIC is a valid metacommand line
    IF LEFT$(c$, 1) <> "$" THEN EXIT SUB
    written$ = LTRIM$(MID$(ca$, i))
    memmode = 0
    x = 1
    DO
        'note: metacommands may appear on a line any number of times but only
        '      the last appearance of $INCLUDE, and either $STATIC or $DYNAMIC,
        '      is processed
        '    : metacommands do not need to be terminated by word boundaries.
        '      E.g., $STATICanychars$DYNAMIC is valid
        IF MID$(c$, x, 7) = "$STATIC" THEN
            memmode = 1
        ELSEIF MID$(c$, x, 8) = "$DYNAMIC" THEN
            memmode = 2
        ELSEIF MID$(c$, x, 12) = "$INCLUDEONCE" THEN
            '(QB64-PE) the file this line is in is included the first time only: the include
            'managers skip it later (IncludeOnce_Seen%); in the main source it does nothing
            IF inclevel > 0 THEN IncludeOnce_Mark incname$(inclevel)
        ELSEIF MID$(c$, x, 8) = "$INCLUDE" THEN
            'note: INCLUDE adds the file AFTER the line it is on has been processed
            x = x + 8
            addmetainclude$ = metaname$(c$, written$, x, "$INCLUDE:'filename'")
            IF Error_Happened THEN EXIT SUB
            IF addmetainclude$ = "" THEN Give_Error "Expected $INCLUDE:'filename'": EXIT SUB
        ELSEIF MID$(c$, x, 7) = "$IMPORT" THEN
            x = x + 7
            e$ = metaname$(c$, written$, x, "$IMPORT:'module.name'")
            IF Error_Happened THEN EXIT SUB
            addmetainclude$ = StdLib_QueueImport$(e$)
            IF Error_Happened THEN EXIT SUB
        END IF
        x = INSTR(x + 1, c$, "$")
    LOOP WHILE x <> 0
    IF memmode = 1 THEN addmetastatic = 1
    IF memmode = 2 THEN addmetadynamic = 1
END SUB

'Adds the elements of one source line to r$: a$ is the line in capitals, ca$ as written, both with two
'spaces at the end. Returns 1 when the line ends in a comment
FUNCTION formatsourceline (a$, ca$, r$)
    n = LEN(a$)
    i = 1
    DO WHILE i < n
        c = ASC(a$, i)
        p2 = 0
        IF (c >= 65 AND c <= 90) OR c = 95 THEN p2 = nameend(a$, i, n) 'A-Z(a-z) or _
        IF p2 THEN
            n2 = p2 - i + 1
            word$ = ""
            'rem.Variable and data.Variable are valid variable names in QB45
            IF n2 <= 4 THEN
                IF ASC(a$, p2 + 1) <> 46 THEN word$ = MID$(a$, i, n2)
            END IF
            IF word$ = "REM" THEN
                'note: In QBASIC 'IF cond THEN REM comment' counts as a single line IF statement, however use of ' instead of REM does not
                IF UCASE$(RIGHT$(r$, 5)) = sp + "THEN" THEN r$ = r$ + sp + "'" 'add nop
                readmetacommands a$, ca$, p2 + 1
                formatsourceline = 1
                EXIT FUNCTION
            END IF
            i = i + n2
            IF word$ = "DATA" THEN
                e$ = formatdata$(a$, ca$, i, n)
                r$ = r$ + sp + "DATA"
                IF LEN(e$) THEN r$ = r$ + sp + e$
            ELSE
                r$ = r$ + sp + MID$(ca$, i - n2, n2)
                r$ = r$ + nametail$(a$, ca$, i, n, n2)
            END IF
        ELSE
            SELECT CASE c
                CASE 32, 9
                    i = i + 1
                CASE 34 '"
                    r$ = r$ + sp + formatquoted$(a$, ca$, i, n)
                CASE 38 '&
                    r$ = r$ + sp + formatradix$(a$, i)
                CASE 39 ''
                    readmetacommands a$, ca$, i + 1
                    formatsourceline = 1
                    EXIT FUNCTION
                CASE 60, 61, 62 '< = >: two of them, with spaces between them or not, are one operator
                    count = 0
                    DO
                        count = count + 1
                        IF i + count >= n - 2 THEN EXIT DO
                    LOOP UNTIL ASC(a$, i + count) <> 32
                    SELECT CASE CHR$(c) + MID$(a$, i + count, 1)
                        CASE "<=", "=<": e$ = "<="
                        CASE ">=", "=>": e$ = ">="
                        CASE "<>", "><": e$ = "<>"
                        CASE ELSE: e$ = CHR$(c): count = 0
                    END SELECT
                    r$ = r$ + sp + e$
                    i = i + count + 1
                CASE ELSE
                    number = (c >= 48 AND c <= 57)
                    IF c = 46 THEN
                        c2 = ASC(a$, i + 1)
                        number = (c2 >= 48 AND c2 <= 57)
                    END IF
                    IF number THEN
                        'handle 'IF a=1 THEN a=2 ELSE 100' by assuming numeric after ELSE to be a line number
                        IF RIGHT$(r$, 5) = sp + "ELSE" THEN r$ = r$ + sp + "GOTO"
                        r$ = r$ + sp + formatnumber$(a$, i)
                    ELSE
                        IF lfsinglechar(c) = 0 OR (c = 36 AND LEN(r$) <> 0) THEN Give_Error "Unexpected character on line": EXIT FUNCTION
                        r$ = r$ + sp + CHR$(c)
                        i = i + 1
                    END IF
            END SELECT
        END IF
        IF Error_Happened THEN EXIT FUNCTION
    LOOP
END FUNCTION

'The deepest level of brackets in the elements a$, those inside quoted text left out
FUNCTION bracketdepth (a$)
    IF INSTR(a$, "(") = 0 THEN EXIT FUNCTION
    depth = 0: deepest = 0: quoted = 0
    FOR i = 1 TO LEN(a$)
        c = ASC(a$, i)
        IF c = 34 THEN quoted = 1 - quoted
        IF quoted = 0 THEN
            IF c = 40 THEN depth = depth + 1: IF depth > deepest THEN deepest = depth
            IF c = 41 THEN depth = depth - 1
        END IF
    NEXT
    bracketdepth = deepest
END FUNCTION

'The source line a$, with the lines it continues on, as elements with separators between them.
'a$ becomes the last of these lines in capitals
FUNCTION lineformat$ (a$)
    r$ = ""
    DO
        a$ = a$ + "  " 'add 2 extra spaces to make reading next char easier
        ca$ = a$
        a$ = UCASE$(a$)
        comment = formatsourceline(a$, ca$, r$)
        IF Error_Happened THEN EXIT FUNCTION
        IF comment <> 0 OR RIGHT$(r$, 1) <> "_" THEN EXIT DO

        'line continuation: remove _ from the end of the building string
        r$ = LEFT$(r$, LEN(r$) - 1)
        IF RIGHT$(r$, 1) = sp THEN r$ = LEFT$(r$, LEN(r$) - 1)
        IF inclevel THEN
            fh = 99 + inclevel
            IF EOF(fh) THEN EXIT DO
            LINE INPUT #fh, a$
            inclinenumber(inclevel) = inclinenumber(inclevel) + 1 'note: should not increase linenumber
        ELSE
            a$ = lineinput3$
            IF a$ = CHR$(13) THEN EXIT DO
            linenumber = linenumber + 1
        END IF
    LOOP
    IF LEFT$(r$, 1) = sp THEN r$ = RIGHT$(r$, LEN(r$) - 1)

    'fix for trailing : error
    IF RIGHT$(r$, 1) = ":" THEN r$ = r$ + sp + "'" 'add nop

    'The expression evaluator recurses once per bracket level; thousands of
    'nested brackets overflowed the native stack (crash)
    IF bracketdepth(r$) > 255 THEN Give_Error "Expression is nested too deeply (the limit is 255 brackets)": EXIT FUNCTION
    lineformat$ = r$
END FUNCTION

FUNCTION evaluateconst$ (a2$, t AS LONG)
    'a2$ is a CONST expression as fixoperationorder$ returns it: brackets make the order of
    'evaluation explicit, so the elements inside one bracket are evaluated left to right
    '(evaluateconstlinear$). The innermost bracket is evaluated first and replaced, in place,
    'by one evaluated block: its value stays a binary _MK$ string with its type in btype() and
    'is never turned back into text (re-parsing those bytes as a literal gave wrong values).
    a$ = a2$

    n = numelements(a$)
    IF n = 0 THEN Give_Error "Invalid CONST expression.2": EXIT FUNCTION
    DIM block(1 TO n) AS STRING
    DIM status(1 TO n) AS INTEGER
    '0=unprocessed (can be "")
    '1=processed
    DIM btype(1 TO n) AS LONG 'for status=1 blocks
    FOR i = 1 TO n
        block(i) = getelement$(a$, i)
    NEXT

    DO
        'find the first bracket of the highest level
        l = 0: b = 0: i1 = 0
        FOR i = 1 TO n
            IF status(i) = 0 THEN
                IF block(i) = "(" THEN
                    b = b + 1
                    IF b > l THEN l = b: i1 = i
                END IF
                IF block(i) = ")" THEN b = b - 1
            END IF
        NEXT
        IF l = 0 THEN EXIT DO

        'its closing bracket (no bracket opens in between)
        i2 = 0
        FOR i = i1 + 1 TO n
            IF status(i) = 0 THEN
                IF block(i) = ")" THEN i2 = i: EXIT FOR
            END IF
        NEXT
        IF i2 = 0 OR i2 = i1 + 1 THEN Give_Error "Invalid CONST expression.3": EXIT FUNCTION

        m = i2 - i1 - 1
        REDIM segblock(1 TO m) AS STRING
        REDIM segstatus(1 TO m) AS INTEGER
        REDIM segbtype(1 TO m) AS LONG
        FOR i = 1 TO m
            segblock(i) = block(i1 + i): segstatus(i) = status(i1 + i): segbtype(i) = btype(i1 + i)
        NEXT
        r$ = evaluateconstlinear$(segblock(), segstatus(), segbtype(), m, rt)
        IF Error_Happened THEN EXIT FUNCTION

        'the bracket becomes one evaluated block
        block(i1) = r$: status(i1) = 1: btype(i1) = rt
        d = i2 - i1
        FOR i = i2 + 1 TO n
            block(i - d) = block(i): status(i - d) = status(i): btype(i - d) = btype(i)
        NEXT
        n = n - d
    LOOP

    evaluateconst$ = evaluateconstlinear$(block(), status(), btype(), n, t)
END FUNCTION

'Makes the CONST number block$ binary (_FLOAT for a floating-point type, or else _INTEGER64), of the type
'its symbol says
SUB readconstnumber (block$, typ AS LONG)
    p = INSTR(block$, "`")
    IF p THEN
        IF MID$(block$, p - 1, 1) = "~" THEN typ = UBITTYPE: digits = p - 2 ELSE typ = BITTYPE: digits = p - 1
        IF p = LEN(block$) THEN bits = 1 ELSE bits = VAL(MID$(block$, p + 1))
        typ = typ - ISPOINTER - 1 + bits
        block$ = _MK$(_INTEGER64, VAL(LEFT$(block$, digits)))
        EXIT SUB
    END IF

    digits = LEN(block$)
    DO WHILE digits > 0
        IF INSTR("%&~", MID$(block$, digits, 1)) = 0 THEN EXIT DO
        digits = digits - 1
    LOOP
    IF digits < LEN(block$) THEN
        typ = typname2typ(MID$(block$, digits + 1)) - ISPOINTER
        block$ = _MK$(_INTEGER64, VAL(LEFT$(block$, digits)))
        EXIT SUB
    END IF

    IF INSTR(block$, "E") THEN
        typ = SINGLETYPE - ISPOINTER
    ELSEIF INSTR(block$, "D") THEN
        typ = DOUBLETYPE - ISPOINTER
    ELSEIF INSTR(block$, "F") THEN
        typ = FLOATTYPE - ISPOINTER
    ELSE
        Give_Error "Invalid CONST expression.1": EXIT SUB
    END IF
    block$ = _MK$(_FLOAT, VAL(block$))
END SUB

'The binary CONST number v$ of type typ
FUNCTION constvalue## (v$, typ AS LONG)
    IF typ AND ISFLOAT THEN
        constvalue## = _CV(_FLOAT, v$)
    ELSEIF (typ AND ISUNSIGNED) <> 0 AND (typ AND 511) = 64 THEN
        constvalue## = _CV(_UNSIGNED _INTEGER64, v$)
    ELSE
        constvalue## = _CV(_INTEGER64, v$)
    END IF
END FUNCTION

'The two CONST texts l$ and r$ ("characters",length) as one
FUNCTION joinconsttexts$ (l$, r$)
    lend = INSTR(2, l$, CHR$(34)): rend = INSTR(2, r$, CHR$(34))
    joinconsttexts$ = LEFT$(l$, lend - 1) + MID$(r$, 2, rend - 1) + "," + str2$(VAL(MID$(l$, lend + 2)) + VAL(MID$(r$, rend + 2)))
END FUNCTION

'The value of the CONST expression o$ v$; typ is the type of v$ and becomes its type
FUNCTION constunary$ (o$, v$, typ AS LONG)
    IF typ AND ISSTRING THEN Give_Error "Invalid CONST expression.6": EXIT FUNCTION
    IF o$ = CHR$(241) THEN
        IF typ AND ISFLOAT THEN
            constunary$ = _MK$(_FLOAT, -_CV(_FLOAT, v$))
        ELSE
            r&& = -_CV(_INTEGER64, v$)
            constunary$ = _MK$(_INTEGER64, r&&)
        END IF
    ELSEIF UCASE$(o$) = "NOT" THEN
        IF typ AND ISFLOAT THEN r&& = _CV(_FLOAT, v$): typ = LONGTYPE - ISPOINTER ELSE r&& = _CV(_INTEGER64, v$)
        r&& = NOT r&&
        constunary$ = _MK$(_INTEGER64, r&&)
    ELSE
        Give_Error "Invalid CONST expression.7"
    END IF
END FUNCTION

'The type of a CONST calculation with whole numbers: the wider of the two
FUNCTION wholeconsttype& (ltyp AS LONG, rtyp AS LONG)
    IF ltyp = rtyp THEN wholeconsttype& = ltyp: EXIT FUNCTION
    lbits = ltyp AND 511: rbits = rtyp AND 511
    IF lbits > rbits THEN
        t = lbits + (ltyp AND ISOFFSETINBITS)
    ELSEIF rbits > lbits THEN
        t = rbits + (rtyp AND ISOFFSETINBITS)
    ELSE
        t = lbits + (ltyp AND rtyp AND ISOFFSETINBITS)
    END IF
    wholeconsttype& = t + (ltyp AND rtyp AND ISUNSIGNED)
END FUNCTION

'The type of a CONST calculation with a _FLOAT: the one with room for both numbers
FUNCTION floatconsttype& (ltyp AS LONG, rtyp AS LONG)
    bits = powerbits(ltyp, 0)
    IF powerbits(rtyp, 0) > bits THEN bits = powerbits(rtyp, 0)
    floatconsttype& = ISFLOAT + bits
END FUNCTION

'The value of the CONST expression l$ o$ r$, whose operands have the types ltyp and rtyp. ltyp becomes
'its type
FUNCTION constoperation$ (l$, ltyp AS LONG, o$, r$, rtyp AS LONG)
    'problem: type QBASIC assumes and type required to store calc. value may
    '         differ dramatically. in qbasic, this would have caused an overflow,
    '         but in qbnex it MUST work. eg. 32767% * 32767%
    'solution: all interger calc. will be performed using a signed _INTEGER64
    '          all float calc. will be performed using a _FLOAT
    IF (ltyp AND ISSTRING) <> (rtyp AND ISSTRING) THEN Give_Error "Invalid CONST expression.11": EXIT FUNCTION
    IF ltyp AND ISSTRING THEN
        IF o$ <> "+" THEN Give_Error "Invalid CONST expression.12": EXIT FUNCTION
        constoperation$ = joinconsttexts$(l$, r$)
        EXIT FUNCTION
    END IF

    l## = constvalue##(l$, ltyp): r## = constvalue##(r$, rtyp)
    IF o$ = "^" AND l## < 0 AND r## <> INT(r##) THEN Give_Error "Invalid CONST expression.13": EXIT FUNCTION
    IF ((o$ = "\" OR o$ = "MOD") AND Eval_RoundsToZero%(r##)) OR (o$ = "/" AND r## = 0) THEN Give_Error "ERROR - Division By Zero": EXIT FUNCTION
    IF ((ltyp OR rtyp) AND ISFLOAT) = 0 THEN
        l&& = _CV(_INTEGER64, l$): r&& = _CV(_INTEGER64, r$)
        whole = 1
        SELECT CASE o$
            CASE "+": v&& = l&& + r&&
            CASE "-": v&& = l&& - r&&
            CASE "*": v&& = l&& * r&&
            CASE "\", "MOD": v~&& = Eval_IntDivide##(o$, l##, r##): v&& = v~&&
            CASE "IMP": v&& = l&& IMP r&&
            CASE "EQV": v&& = l&& EQV r&&
            CASE "XOR": v&& = l&& XOR r&&
            CASE "OR": v&& = l&& OR r&&
            CASE "AND": v&& = l&& AND r&&
            CASE ELSE: whole = 0
        END SELECT
        IF whole THEN
            ltyp = wholeconsttype&(ltyp, rtyp)
            constoperation$ = _MK$(_INTEGER64, v&&)
            EXIT FUNCTION
        END IF
    END IF

    float = 0
    t& = INTEGERTYPE - ISPOINTER 'of a comparison
    SELECT CASE o$
        CASE "+": v## = l## + r##: float = 1
        CASE "-": v## = l## - r##: float = 1
        CASE "*": v## = l## * r##: float = 1
        CASE "^": v## = l## ^ r##: float = 1
        CASE "/": v## = l## / r##: float = 1
        CASE "=": v&& = l## = r##
        CASE ">": v&& = l## > r##
        CASE "<": v&& = l## < r##
        CASE ">=": v&& = l## >= r##
        CASE "<=": v&& = l## <= r##
        CASE "<>": v&& = l## <> r##
        CASE "_ANDALSO": v&& = (l## <> 0) AND (r## <> 0)
        CASE "_ORELSE": v&& = (l## <> 0) OR (r## <> 0)
        CASE ELSE
            t& = LONGTYPE - ISPOINTER
            SELECT CASE o$
                CASE "\", "MOD": v~&& = Eval_IntDivide##(o$, l##, r##): v&& = v~&&
                CASE "IMP": v&& = l## IMP r##
                CASE "EQV": v&& = l## EQV r##
                CASE "XOR": v&& = l## XOR r##
                CASE "OR": v&& = l## OR r##
                CASE "AND": v&& = l## AND r##
                CASE ELSE: Give_Error "Invalid CONST expression.13": EXIT FUNCTION
            END SELECT
    END SELECT
    IF float THEN
        ltyp = floatconsttype&(ltyp, rtyp)
        constoperation$ = _MK$(_FLOAT, v##)
    ELSE
        ltyp = t&
        constoperation$ = _MK$(_INTEGER64, v&&)
    END IF
END FUNCTION

'Evaluates block(1 TO n), a CONST expression without brackets, left to right. status(): 1 for a block that
'is a value of type btype() already. t becomes the type of the result
FUNCTION evaluateconstlinear$ (block() AS STRING, status() AS INTEGER, btype() AS LONG, n AS LONG, t AS LONG)
    'convert numbers into binary form with QBASIC-like type, and remove empty blocks
    n2 = 0
    FOR i = 1 TO n
        b$ = block(i)
        IF LEN(b$) THEN
            n2 = n2 + 1
            isvalue = status(i): typ& = btype(i)
            IF isvalue = 0 THEN
                a = ASC(b$)
                IF (a = 45 AND LEN(b$) > 1) OR (a >= 48 AND a <= 57) THEN 'number
                    readconstnumber b$, typ&
                    IF Error_Happened THEN EXIT FUNCTION
                    isvalue = 1
                ELSEIF a = 34 THEN 'text, of format "CHARACTERS",size
                    typ& = STRINGTYPE - ISPOINTER
                    isvalue = 1
                END IF
            END IF
            block(n2) = b$: status(n2) = isvalue: btype(n2) = typ&
        END IF
    NEXT
    n = n2

    IF n = 1 THEN
        IF status(1) = 0 THEN Give_Error "Invalid CONST expression.2": EXIT FUNCTION
        t = btype(1)
        evaluateconstlinear$ = block(1)
        EXIT FUNCTION
    END IF

    IF status(1) = 0 THEN '[negation/not][variable]
        IF n <> 2 THEN Give_Error "Invalid CONST expression.4": EXIT FUNCTION
        IF status(2) = 0 THEN Give_Error "Invalid CONST expression.5": EXIT FUNCTION
        t = btype(2)
        evaluateconstlinear$ = constunary$(block(1), block(2), t)
        EXIT FUNCTION
    END IF

    '[variable][bool-operator][variable]...
    typ& = btype(1)
    v$ = block(1)
    i = 2
    DO
        IF i >= n THEN Give_Error "Invalid CONST expression.8": EXIT FUNCTION
        o$ = UCASE$(block(i))
        IF isoperator(o$) = 0 THEN Give_Error "Invalid CONST expression.9": EXIT FUNCTION
        IF status(i + 1) = 0 THEN Give_Error "Invalid CONST expression.8": EXIT FUNCTION 'a name that is no constant
        v$ = constoperation$(v$, typ&, o$, block(i + 1), btype(i + 1))
        IF Error_Happened THEN EXIT FUNCTION
        i = i + 2
    LOOP WHILE i <= n
    t = typ&
    evaluateconstlinear$ = v$
END FUNCTION

'The name after ALIAS, which may be in quotes (e$ is its element).
FUNCTION AliasText$ (e$)
    DIM t$, x AS LONG
    t$ = e$
    IF LEFT$(t$, 1) = CHR$(34) THEN
        x = INSTR(2, t$, CHR$(34))
        IF x = 0 THEN Give_Error "Expected " + CHR$(34): EXIT FUNCTION
        t$ = MID$(t$, 2, x - 2)
    END IF
    'fix046$ stands for the periods of a name without quotes
    x = INSTR(t$, fix046$)
    DO WHILE x
        t$ = LEFT$(t$, x - 1) + "." + MID$(t$, x + LEN(fix046$))
        x = INSTR(t$, fix046$)
    LOOP
    AliasText$ = t$
END FUNCTION

'Takes ALIAS and its name (elements 3 and 4) out of a SUB, FUNCTION or DECLARE line.
SUB DropAliasSection (a$, ca$, n)
    removeelements a$, 3, 4, 0
    removeelements ca$, 3, 4, 0
    n = n - 2
END SUB
