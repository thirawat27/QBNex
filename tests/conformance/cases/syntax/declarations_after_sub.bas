$CONSOLE:ONLY
'what the module declares after its SUBs belongs to the module code there and to every SUB
PRINT "before"; x
SUB First (p AS Pt, s AS STRING)
    CONST twice = size * 2
    PRINT "First"; p.x; p.tag; total; UBOUND(grid); twice; s; c1
    v = 2.6: PRINT v
END SUB

DIM SHARED total AS LONG, names(2) AS STRING
CONST size = 3, greet$ = "hi"
TYPE Pt
    x AS LONG
    tag AS STRING * size
END TYPE
COMMON SHARED c1 AS LONG
total = 4: names(2) = "two": c1 = 9
DIM SHARED grid(size) AS Pt: grid(size).x = 7
DIM a AS Pt
a.x = 1: a.tag = "abcdef"
First a, greet$

'DEFINT is for the lines after it only: v in First stays SINGLE
DEFINT V-W
v = 2.6: PRINT "module"; v

SUB Second
    w = 3.6
    PRINT "Second"; w; grid(size).x; names(2)
END SUB

DEFDBL V: v = 1 / 3: PRINT v
Second
'the DATA stays where it is, and so does what a label means to RESTORE
REDIM SHARED d(1) AS LONG
RESTORE later
READ d(0), d(1)
DATA 1,2
later: DATA 3,4
PRINT d(0); d(1)
Third

FUNCTION Half (n AS LONG) AS DOUBLE
    Half = n / 2
END FUNCTION
SUB Third
    PRINT "Third"; d(1); Half(total + 1)
END SUB
