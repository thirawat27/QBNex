$CONSOLE:ONLY
INPUT "", a$
OPEN "rtin.txt" FOR OUTPUT AS #1
PRINT #1, "fromfile"
PRINT #1, "line2"
PRINT #1, "xyz"
CLOSE #1
OPEN "rtin.txt" FOR INPUT AS #1
INPUT #1, b$
LINE INPUT c$
LINE INPUT #1, d$
e$ = INPUT$(1)
f$ = INPUT$(1, #1)
CLOSE #1
PRINT "["; b$; "]["; d$; "]["; f$; "]"
SYSTEM
