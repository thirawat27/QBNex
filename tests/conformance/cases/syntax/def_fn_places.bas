$CONSOLE:ONLY
' Two DEF FN on a line, one continued with _, DEF ... END DEF on one line, END DEF behind
' other statements, and a definition in a comment.
DEF FNa (x) = x + 1: DEF FNb (x) = x * 2: PRINT "code"
DEF FNc (x, _
         y) = x * _
         y: PRINT "more"
DEF FNd (x): FNd = x * 3: END DEF
DEF FNe (x): IF x THEN PRINT "e:";
    FNe = x * 4: END DEF: PRINT "after"
REM old: DEF FNa (x) = 0
PRINT FNa(1); FNb(2); FNc(3, 4); FNd(5); FNe(6)
'$INCLUDE:'def_fn_places.bi'
PRINT FNf(1); FNg(2); FNh(3); FNi(4)
SYSTEM
