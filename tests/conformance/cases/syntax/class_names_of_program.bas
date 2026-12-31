' SUBs named like the parameters of the procedures that are made for a CLASS (t, o, p),
' and a parameter named new
$CONSOLE:ONLY
'$IMPORT:'oop.class'
CLASS Num
    v AS LONG
    METHOD Raise (old AS LONG, new AS LONG)
        ME.v = old + new
    END METHOD
    METHOD Name2 AS STRING
        Name2 = "num" + STR$(ME.v)
    END METHOD
END CLASS
DIM a AS NEW Num, b AS Num
a.v = 1
b = a.Clone
a.Name2
a.Raise 0, 1
PRINT b IS a; b IS Num; b.Name2
t
o
p
SYSTEM

SUB t
    PRINT "t"
END SUB

SUB o
    PRINT "o"
END SUB

SUB p
    PRINT "p"
END SUB
