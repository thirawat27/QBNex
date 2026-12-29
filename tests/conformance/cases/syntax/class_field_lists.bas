$CONSOLE:ONLY
' An inherited method sees every field of the class, however its line declares them, and
' the result of a method can be set without its type symbol.
'$IMPORT:'oop.class'
CLASS Animal
    x AS LONG: y AS LONG
    AS LONG a, b ' two in a line
    AS STRING * 3 code
    nm AS STRING
    METHOD Total&
        Total = ME.x + ME.y + ME.a + ME.b
    END METHOD
    METHOD Label$
        Label = ME.nm + "/" + ME.code
    END METHOD
    METHOD Setup
        ME.x = 1: ME.y = 2: ME.a = 3: ME.b = 4
        ME.nm = "rex": ME.code = "k9!"
    END METHOD
END CLASS
CLASS Dog EXTENDS Animal
    z AS LONG
END CLASS
DIM p AS Animal, d AS Dog
p.Setup: PRINT p.Total; p.Label
d.Setup: PRINT d.x; d.y; d.a; d.b
PRINT d.Total; d.Label
