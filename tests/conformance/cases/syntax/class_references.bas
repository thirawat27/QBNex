$CONSOLE:ONLY
'$IMPORT:'oop.class'
CLASS Animal
    Name AS STRING
    Age AS INTEGER
    CONSTRUCTOR (n AS STRING)
        ME.Name = n
    END CONSTRUCTOR
    METHOD Speak () AS STRING
        Speak = "..."
    END METHOD
    METHOD Describe
        PRINT ME.Name; " says "; ME.Speak
    END METHOD
END CLASS
CLASS Dog EXTENDS Animal
    Tricks AS INTEGER
    CONSTRUCTOR (n AS STRING, t AS INTEGER)
        SUPER(n)
        ME.Tricks = t
    END CONSTRUCTOR
    METHOD Speak () AS STRING
        Speak = "Woof, not " + SUPER.Speak
    END METHOD
END CLASS
CLASS Node
    v AS LONG
    nxt AS Node
END CLASS
DIM a AS Animal, d AS Dog
d = NEW Dog("Rex", 3)
a = d
a.Describe
a.Age = 7
PRINT d.Age; a IS d; a IS Dog; a IS NOTHING; d.Tricks
a = NEW Animal("Generic")
a.Describe
PRINT a IS Dog, a IS NOT Dog, d IS NOT NOTHING
DIM pets(1 TO 3) AS Animal, i AS INTEGER
pets(1) = d: pets(2) = a: pets(3) = NEW Dog("Bo", 1)
FOR i = 1 TO 3: pets(i).Describe: NEXT
DIM head AS Node, n AS Node
head = NOTHING
FOR i = 1 TO 4
    n = NEW Node
    n.v = i: n.nxt = head: head = n
NEXT
n = head
WHILE n IS NOT NOTHING
    PRINT n.v;
    n = n.nxt
WEND
PRINT
PRINT Make("Zed").Name; Make("Zed").Speak
DIM c AS Dog
c = d.Clone
c.Name = "Copy"
PRINT d.Name; c.Name; c IS d
d = Own("own"): PRINT d.Name; d.Tricks
IF a = pets(2) AND a <> d THEN PRINT "compared"
a = d: c = a: PRINT c IS d; (NEW Dog("x", 2)).Tricks
ON ERROR GOTO bad
a = NEW Animal("no dog"): d = a
a = NOTHING
PRINT a.Name
PRINT "after"
SYSTEM
bad: PRINT ERR; _ERRORLINE; _ERRORMESSAGE$: RESUME NEXT
FUNCTION Own (n AS STRING) AS Dog
    Own = NEW Dog(n, 1)
    Own.Tricks = Own.Tricks + 4
END FUNCTION
FUNCTION Make (n AS STRING) AS Dog
    Make = NEW Dog(n, 9)
END FUNCTION
