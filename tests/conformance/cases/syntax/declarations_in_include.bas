$CONSOLE:ONLY
'$INCLUDE:'declarations_in_include_helper.bm'
DIM SHARED r AS Rec
r.n = top + 1
Inner r
Outer
SUB Outer
    PRINT "Outer"; r.n; level; top
END SUB
