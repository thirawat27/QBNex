$CONSOLE:ONLY
'$IMPORT:'oop.class'
'ME alone is the object, passed by reference
CLASS Counter
    id AS LONG
    METHOD Step2 ()
        Bump ME: Bump me
        PRINT "ME"; Value(ME) 'ME
        READ q$: PRINT q$
        DATA me: PRINT ME.id
    END METHOD
END CLASS
DIM a AS Counter: a.id = 4: a.Step2: PRINT a.id
SUB Bump (n AS Counter)
    n.id = n.id + 1
END SUB
FUNCTION Value (n AS Counter)
    Value = n.id * 10
END FUNCTION
