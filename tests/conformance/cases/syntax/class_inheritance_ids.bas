$CONSOLE:ONLY
'$IMPORT:'qbnex'
' An object keeps its own class, and knows its base classes, whichever class is used first:
' no object of a base class is made here before the last line. A class without a
' CONSTRUCTOR has the one of its base class.
CLASS Animal IMPLEMENTS IPet
    Name AS STRING
    Age AS INTEGER
    CONSTRUCTOR (n AS STRING, OPTIONAL a AS INTEGER = 1)
        ME.Name = n: ME.Age = a
    END CONSTRUCTOR
    SUB Birthday
        ME.Age = ME.Age + 1
    END SUB
    FUNCTION Class$ ()
        Class$ = QBNEX_ObjectClassName$(ME.Header)
    END FUNCTION
END CLASS
CLASS Dog EXTENDS Animal
    Breed AS STRING
    CONSTRUCTOR (n AS STRING, b AS STRING)
        ME.Name = n: ME.Breed = b
    END CONSTRUCTOR
END CLASS
CLASS Puppy EXTENDS Dog
    Toy AS STRING
END CLASS
CLASS Cat EXTENDS Animal
    Lives AS INTEGER
END CLASS

DIM p AS Puppy, q AS Puppy, d AS Dog, c AS Cat, k AS Cat
p.Birthday 'an inherited method is the first use of the class
Show "p", p.Header
q.Constructor "Bo", "Pug" 'the constructor of Dog
PRINT q.Name; " "; q.Breed; q.Age; " "; q.Class$()
Show "q", q.Header
d.Constructor "Rex", "Collie"
d.Birthday
Show "d", d.Header
c.Constructor "Tom" 'the constructor of Animal, with its default
k.Constructor("Kit", 5)
PRINT c.Name; c.Age; k.Name; k.Age
Show "c", c.Header
DIM a AS Animal
a.Constructor "Any"
Show "a", a.Header
SYSTEM

SUB Show (label AS STRING, h AS QBNex_ObjectHeader)
    PRINT label; " "; QBNEX_ObjectClassName$(h);
    PRINT QBNEX_ObjectIs&(h, "Animal"); QBNEX_ObjectIs&(h, "Dog"); QBNEX_ObjectIs&(h, "Puppy"); QBNEX_ObjectIs&(h, "Cat"); QBNEX_Implements&(h.ClassID, "IPet")
END SUB
