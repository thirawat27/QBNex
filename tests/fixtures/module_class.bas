' The classes of a package work as in the program itself: made with NEW only in the package,
' with SUB and FUNCTION members and methods named Sub and Function, and with parameters and
' variables that the program has SUBs of the same name for (k, t).
$CONSOLE:ONLY
'$IMPORT:'class_num'
DIM SHARED good AS LONG
DIM a AS Num, b AS Num, c AS Num
a = MakeNum(numStart): b = MakeNum(4)
c = a.Sub(b)
Check c.v = 5
Check a.Function(b) = 36
c.Grow 2
Check c.Text(3) = "7 and 3"
c = MakeBig
c.Grow 2
Check c.v = 20
Check TotalOf(3) = 4
Check SayNum(6) = "n is 6"
k
t
IF good = 8 THEN PRINT "ok" ELSE PRINT "good:"; good
SYSTEM

SUB Check (passed AS LONG)
    IF passed THEN good = good + 1 ELSE PRINT "failed after"; good
END SUB

SUB k
    good = good + 1
END SUB

SUB t
    good = good + 1
END SUB
