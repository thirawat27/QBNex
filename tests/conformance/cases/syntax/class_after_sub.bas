$CONSOLE:ONLY
'$IMPORT:'oop.class'
'$IMPORT:'collections'
OPTION _EXPLICIT
'a SUB uses the classes and SHARED objects that the module has after it
SUB Meet (who AS Animal)
    DIM d AS NEW Dog("Rex"), copy AS Animal
    copy = who.Clone
    copy.Label = "copy"
    PRINT d.Speak; "|"; who.Speak; "|"; copy.Speak; Animal.Count; who IS Dog
    PRINT $"{pet.Label} {who.Twice.Label}"; seen.Count; pets(1).Speak
END SUB
FUNCTION Make (n AS STRING) AS Dog
    Make = NEW Dog(n)
END FUNCTION

CLASS Animal
    Label AS STRING
    STATIC Count AS LONG
    CONSTRUCTOR (OPTIONAL n AS STRING = "some")
        ME.Label = n
        Animal.Count = Animal.Count + 1
    END CONSTRUCTOR
    METHOD Speak () AS STRING
        Speak = ME.Label + "?"
    END METHOD
    METHOD Twice () AS Animal
        ME.Label = ME.Label + ME.Label
        Twice = ME
    END METHOD
END CLASS
CLASS Dog EXTENDS Animal
    METHOD Speak () AS STRING
        Speak = mark + SUPER.Speak
    END METHOD
END CLASS

CONST mark = "Woof "
DIM SHARED pet AS Animal, pets(1) AS Animal, seen AS Dict
seen.Set "a", "1"
pet = Make("Ann")
pets(1) = NEW Animal
Meet pet
PRINT pet.Twice.Twice.Label
