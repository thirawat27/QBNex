$CONSOLE:ONLY
' A UTF-8 byte order mark is no part of the first line, but INPUT$ gives every byte LOF
' counts, and a file with nothing else is at its end
ON ERROR GOTO h
b$ = CHR$(239) + CHR$(187) + CHR$(191)
f$ = "conf_bom.txt"
OPEN f$ FOR OUTPUT AS #1: PRINT #1, b$; "first": PRINT #1, b$; "x": CLOSE
OPEN f$ FOR INPUT AS #1
LINE INPUT #1, l$: PRINT l$; LEN(l$)
LINE INPUT #1, l$: PRINT LEN(l$)
CLOSE
OPEN f$ FOR INPUT AS #1
a$ = INPUT$(LOF(1), #1)
PRINT LEN(a$); LOF(1); LEFT$(a$, 3) = b$; EOF(1)
CLOSE
OPEN f$ FOR OUTPUT AS #1: PRINT #1, b$;: CLOSE
OPEN f$ FOR INPUT AS #1
n = 0
DO UNTIL EOF(1): LINE INPUT #1, l$: n = n + 1: LOOP
PRINT "lines"; n
CLOSE
KILL f$
SYSTEM
h:
PRINT "error"; ERR
RESUME NEXT
