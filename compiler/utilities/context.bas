'text$ as it can be shown: a line of the source file as it is; in a line the compiler has split into
'elements (sp is between them, a string literal is "characters",length with escapes, see
'formatquoted$) those marks are taken out again
FUNCTION CleanDiagnosticContext$ (text$)
    DIM result AS STRING
    DIM i AS LONG
    DIM ch AS STRING
    DIM quoted AS LONG

    IF INSTR(text$, sp$) = 0 THEN CleanDiagnosticContext$ = RTRIM$(text$): EXIT FUNCTION
    i = 1
    DO WHILE i <= LEN(text$)
        ch = MID$(text$, i, 1)
        i = i + 1
        IF ch = CHR$(34) THEN
            quoted = NOT quoted
            IF quoted = 0 AND MID$(text$, i, 1) = "," THEN
                DO
                    i = i + 1
                LOOP WHILE IsDigitChar%(MID$(text$, i, 1))
            END IF
        ELSEIF ch = sp$ THEN
            ch = " "
        ELSEIF ch = "\" AND quoted <> 0 THEN
            IF MID$(text$, i, 1) = "\" THEN
                i = i + 1
            ELSE
                ch = CHR$(VAL("&O" + MID$(text$, i, 3)) AND 255)
                i = i + 3
            END IF
        END IF
        result = result + ch
    LOOP

    CleanDiagnosticContext$ = RTRIM$(result)
END FUNCTION
