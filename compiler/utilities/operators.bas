' Tests for operators, whole numbers and variable names (part of qbnex.bas)

        FUNCTION isoperator (a2$)
            'most elements are names and numbers: reject them before the comparisons
            'below (no operator is longer than _ANDALSO or starts with a digit, a
            'bracket, a quote, a comma, a period or another letter than A E I M N O X)
            ln = LEN(a2$)
            IF ln = 0 OR ln > 8 THEN EXIT FUNCTION
            c = ASC(a2$)
            IF c >= 48 AND c <= 57 THEN EXIT FUNCTION
            IF c = 34 OR c = 40 OR c = 41 OR c = 44 OR c = 46 THEN EXIT FUNCTION
            IF (c >= 65 AND c <= 90) OR (c >= 97 AND c <= 122) THEN
                SELECT CASE c AND 223
                    CASE 65, 69, 73, 77, 78, 79, 88
                    CASE ELSE: EXIT FUNCTION
                END SELECT
            END IF
            a$ = UCASE$(a2$)
            l = 0
            l = l + 1: IF a$ = "IMP" THEN GOTO opfound
            l = l + 1: IF a$ = "EQV" THEN GOTO opfound
            l = l + 1: IF a$ = "XOR" THEN GOTO opfound
            l = l + 1: IF a$ = "OR" OR a$ = "_ORELSE" THEN GOTO opfound
            l = l + 1: IF a$ = "AND" OR a$ = "_ANDALSO" THEN GOTO opfound
            l = l + 1: IF a$ = "NOT" THEN GOTO opfound
            l = l + 1
            IF a$ = "=" THEN GOTO opfound
            IF a$ = ">" THEN GOTO opfound
            IF a$ = "<" THEN GOTO opfound
            IF a$ = "<>" THEN GOTO opfound
            IF a$ = "<=" THEN GOTO opfound
            IF a$ = ">=" THEN GOTO opfound
            l = l + 1
            IF a$ = "+" THEN GOTO opfound
            IF a$ = "-" THEN GOTO opfound '!CAREFUL! could be negation
            l = l + 1: IF a$ = "MOD" THEN GOTO opfound
            l = l + 1: IF a$ = "\" THEN GOTO opfound
            l = l + 1
            IF a$ = "*" THEN GOTO opfound
            IF a$ = "/" THEN GOTO opfound
            'NEGATION LEVEL (MUST BE SET AFTER CALLING ISOPERATOR BY CONTEXT)
            l = l + 1: IF a$ = CHR$(241) THEN GOTO opfound
            l = l + 1: IF a$ = "^" THEN GOTO opfound
            EXIT FUNCTION
            opfound:
            isoperator = l
        END FUNCTION

        FUNCTION isuinteger (i$)
            IF LEN(i$) = 0 THEN EXIT FUNCTION
            IF ASC(i$, 1) = 48 AND LEN(i$) > 1 THEN EXIT FUNCTION
            FOR c = 1 TO LEN(i$)
                v = ASC(i$, c)
                IF v < 48 OR v > 57 THEN EXIT FUNCTION
            NEXT
            isuinteger = -1
        END FUNCTION

        FUNCTION isvalidvariable (a$)
            FOR i = 1 TO LEN(a$)
                c = ASC(a$, i)
                t = 0
                IF c >= 48 AND c <= 57 THEN t = 1 'numeric
                IF c >= 65 AND c <= 90 THEN t = 2 'uppercase
                IF c >= 97 AND c <= 122 THEN t = 2 'lowercase
                IF c = 95 THEN t = 2 '_ underscore
                IF t = 2 OR (t = 1 AND i > 1) THEN
                    'valid (continue)
                ELSE
                    IF i = 1 THEN isvalidvariable = 0: EXIT FUNCTION
                    EXIT FOR
                END IF
            NEXT

            'All characters matched base identifier rules (letters, digits after first, underscore).
            IF i > LEN(a$) THEN
                isvalidvariable = 1
                EXIT FUNCTION
            END IF

            'Typed suffix begins at the first character that failed the loop (e.g. "name$" at "$").
            e$ = MID$(a$, i)
            IF e$ = "%%" OR e$ = "~%%" THEN isvalidvariable = 1: EXIT FUNCTION
            IF e$ = "%" OR e$ = "~%" THEN isvalidvariable = 1: EXIT FUNCTION
            IF e$ = "&" OR e$ = "~&" THEN isvalidvariable = 1: EXIT FUNCTION
            IF e$ = "&&" OR e$ = "~&&" THEN isvalidvariable = 1: EXIT FUNCTION
            IF e$ = "!" OR e$ = "#" OR e$ = "##" THEN isvalidvariable = 1: EXIT FUNCTION
            IF e$ = "$" THEN isvalidvariable = 1: EXIT FUNCTION
            IF e$ = "`" THEN isvalidvariable = 1: EXIT FUNCTION
            IF LEFT$(e$, 1) <> "$" AND LEFT$(e$, 1) <> "`" THEN isvalidvariable = 0: EXIT FUNCTION
            e$ = RIGHT$(e$, LEN(e$) - 1)
            IF isuinteger(e$) THEN isvalidvariable = 1: EXIT FUNCTION
            isvalidvariable = 0
        END FUNCTION

