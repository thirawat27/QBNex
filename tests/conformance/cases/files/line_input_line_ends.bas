' LINE INPUT # takes every kind of line end, CHR$(26) and the last line as they come
f$ = "line_ends.tmp"
ReadBack "plain", "one" + CHR$(13) + CHR$(10) + "two" + CHR$(10) + "three" + CHR$(13) + "four"
ReadBack "end", "one" + CHR$(13) + CHR$(10) + "two" + CHR$(13) + CHR$(10)
ReadBack "empty lines", CHR$(10) + CHR$(10) + "x" + CHR$(13) + CHR$(13) + "y" + CHR$(10) + CHR$(13) + "z" + CHR$(10)
ReadBack "26", "one" + CHR$(10) + "tw" + CHR$(26) + "o" + CHR$(10) + "three"
ReadBack "26 after", "one" + CHR$(10) + CHR$(26) + "two"
ReadBack "mark", CHR$(239) + CHR$(187) + CHR$(191) + "one" + CHR$(10) + "two" + CHR$(10) + "three"
ReadBack "long", STRING$(9000, "a") + CHR$(13) + CHR$(10) + STRING$(5000, "b") + CHR$(13) + CHR$(10) + "c"
' lines that end at and around the end of a block read ahead
FOR n& = 4090 TO 4100
    OPEN f$ FOR OUTPUT AS #1
    PRINT #1, STRING$(n&, "k")
    PRINT #1, "next"
    PRINT #1, "last";
    CLOSE
    OPEN f$ FOR INPUT AS #1
    LINE INPUT #1, a$
    LINE INPUT #1, b$
    LINE INPUT #1, c$
    IF LEN(a$) <> n& OR b$ <> "next" OR c$ <> "last" OR NOT EOF(1) THEN PRINT "wrong at"; n&
    CLOSE
NEXT
' INPUT #, LINE INPUT # and SEEK on one file
OPEN f$ FOR OUTPUT AS #1
FOR i& = 1 TO 3000: PRINT #1, "row"; i&; ","; i& * 2: NEXT
CLOSE
OPEN f$ FOR INPUT AS #1
DO UNTIL EOF(1)
    LINE INPUT #1, a$
    n2& = n2& + 1: t& = t& + LEN(a$)
    IF n2& = 5 THEN INPUT #1, b$, v&: PRINT b$; v&; SEEK(1)
LOOP
PRINT n2&; t&
SEEK #1, 1
LINE INPUT #1, a$: PRINT a$
CLOSE
KILL f$
SYSTEM

SUB ReadBack (title$, text$)
    OPEN "line_ends.tmp" FOR OUTPUT AS #1
    PRINT #1, text$;
    CLOSE #1
    OPEN "line_ends.tmp" FOR INPUT AS #1
    PRINT title$; ":";
    DO UNTIL EOF(1)
        LINE INPUT #1, s$
        IF LEN(s$) > 20 THEN s$ = LEFT$(s$, 3) + STR$(LEN(s$))
        PRINT " ["; s$; "]";
    LOOP
    PRINT
    CLOSE #1
END SUB
