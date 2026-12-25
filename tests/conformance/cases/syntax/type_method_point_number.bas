$CONSOLE:ONLY
'A method call without brackets whose first argument starts with a point
TYPE Inner
    n AS DOUBLE
END TYPE
TYPE Tst
    v AS DOUBLE
    i AS Inner
END TYPE
DIM a AS Tst
a.Put .5: PRINT a.v
a.Put .25, 2: PRINT a.v
a.Put -.5: PRINT a.v
IF a.v < 0 THEN a.Put .75 ELSE a.Put .1
PRINT a.v
a.i.Set1 .125: PRINT a.i.n
a.i.n = .5: PRINT a.i.n; a.i.Get1; a.Twice
SUB Tst_Put (s AS Tst, x AS DOUBLE, OPTIONAL f AS DOUBLE = 1)
    s.v = x * f
END SUB
SUB Inner_Set1 (s AS Inner, x AS DOUBLE)
    s.n = x
END SUB
FUNCTION Inner_Get1# (s AS Inner)
    Inner_Get1# = s.n
END FUNCTION
FUNCTION Tst_Twice# (s AS Tst)
    Tst_Twice# = s.v * 2
END FUNCTION
