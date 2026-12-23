$CONSOLE:ONLY
' Lines in a $IF branch that is not compiled take no part in TRY, CLASS, ENUM, FOR EACH,
' OPTIONAL, DEF FN and imports.
$LET MODE = 2
'$IMPORT:'oop.class'
$IF MODE = 1 THEN
    '$IMPORT:'no.such.module'
    DEF FNsep$ = "wrong"
    SUB twice (OPTIONAL a AS LONG = 6)
    END SUB
    CLASS Dog
        x AS LONG
        METHOD Say ()
            PRINT "wrong"
        END METHOD
    END CLASS
    DIM m(1 TO 2, 1 TO 2) AS LONG
$ELSE
    DEF FNsep$ = "right"
    CLASS Dog
        y AS LONG
        METHOD Say ()
            PRINT "woof"
        END METHOD
    END CLASS
    DIM m(1 TO 2) AS LONG
$END IF
$IF MODE = 1 THEN
    DEF FNlong (x)
        FNlong = 1
$ELSE
    DEF FNlong (x)
        FNlong = 2
$END IF
    END DEF
$IF MODE = UNSET THEN
    CLASS Cat
        x AS LONG
    END CLASS
$END IF
PRINT FNsep$; FNlong(1)
DIM d AS Dog
d.Say
m(1) = 3: m(2) = 4
FOR EACH v IN m()
    PRINT v;
NEXT
PRINT
$IF MODE = 1 THEN
TRY
    ERROR 5
$ELSE
TRY
    ERROR 6
$END IF
$IF MODE = 1 THEN
CATCH wrong
    PRINT "wrong"
$ELSE
CATCH e
    PRINT "caught"; e
$END IF
END TRY
ENUM
    first
$IF MODE = 1 THEN
    skipped
$END IF
    second
$IF MODE = 2 THEN
    third = 9
$END IF
END ENUM
PRINT first; second; third
twice
SYSTEM
SUB twice (OPTIONAL a AS LONG = 5)
    PRINT a
END SUB
