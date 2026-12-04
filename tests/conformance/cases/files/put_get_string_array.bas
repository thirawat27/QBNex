$CONSOLE:ONLY
' PUT # and GET # of a whole array of variable-length strings: every element in
' turn, as PUT/GET of that one string would (BINARY: its characters; GET reads as
' many characters as the element holds; RANDOM: one record per element).
f$ = "conf_strarr_tmp.dat"
DIM a$(1 TO 3), b$(1 TO 3)
a$(1) = "one": a$(2) = "": a$(3) = "three"
OPEN f$ FOR BINARY AS #1
PUT #1, 1, a$()
PRINT LOF(1); LOC(1)
b$(1) = SPACE$(3): b$(2) = SPACE$(2): b$(3) = SPACE$(3)
GET #1, 1, b$()
PRINT "["; b$(1); "]["; b$(2); "]["; b$(3); "]"; LOC(1)
CLOSE #1
KILL f$
OPEN f$ FOR RANDOM AS #2 LEN = 10
PUT #2, 2, a$()
PRINT LOF(2)
REDIM c$(0 TO 2)
GET #2, 2, c$()
PRINT "["; c$(0); "]["; c$(1); "]["; c$(2); "]"
CLOSE #2
KILL f$
SYSTEM
