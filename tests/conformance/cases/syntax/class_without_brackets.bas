$CONSOLE:ONLY
' Methods of a CLASS called without brackets, as those of a TYPE are, and CONSTRUCTOR(
' without a space.
'$IMPORT:'oop.class'
CLASS Animal
    age AS LONG
    CONSTRUCTOR(n AS LONG)
        ME.age = n
        ME.Show
    END CONSTRUCTOR
    METHOD Show()
        PRINT "age"; ME.age
    END METHOD
    METHOD GetAge& ()
        GetAge& = ME.age
    END METHOD
    METHOD Grow (n AS LONG)
        ME.age = ME.age + n
    END METHOD
END CLASS
DIM a AS Animal
__QBNEX_Animal_CTOR a, 3
a.Show
a.Grow 2
PRINT a.GetAge&; a.GetAge& + 1
IF a.GetAge& = 5 THEN a.Show ELSE a.Grow 1
SYSTEM
