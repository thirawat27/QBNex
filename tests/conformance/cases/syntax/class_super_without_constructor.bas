$CONSOLE:ONLY
'$IMPORT:'oop.class'
CLASS Animal
    n AS LONG
END CLASS
CLASS Dog EXTENDS Animal
    METHOD T
        super = 4: PRINT super + 1: SUPER(): SUPER
        PRINT "ok"
    END METHOD
    CONSTRUCTOR
        PRINT "ctor"
    END CONSTRUCTOR
END CLASS
DIM d AS Dog, a AS Animal
PRINT QBNEX_ObjectClassName$(d.Header); QBNEX_ObjectIs&(d.Header, "Animal")
a = d: PRINT QBNEX_ObjectClassName$(a.Header)
d.T
SYSTEM
