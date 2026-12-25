$CONSOLE:ONLY
'$IMPORT:'oop.class'
'code on the line that begins or ends a procedure, a TYPE or a method
TYPE P
    v AS LONG: END TYPE: PRINT "after END TYPE"
CLASS C
    v AS LONG
    CONSTRUCTOR (n AS LONG): ME.v = n
    END CONSTRUCTOR
    METHOD A (): PRINT "A"; ME.v
        IF ME.v = 0 THEN
            PRINT "never"
        END IF: END METHOD
    SUB B (): PRINT "B: first"
        PRINT "B: second": END SUB
    METHOD D: PRINT "D": END METHOD
    SUB Mark (OPTIONAL a$ = "d, ()", OPTIONAL b$ = "!"): PRINT a$; ME.v; b$: END SUB
    FUNCTION Twice& (): Twice& = ME.v * 2: END FUNCTION
END CLASS
DIM i AS INTEGER: DIM a AS P: a.v = 1
DIM k AS C: k.CONSTRUCTOR 5
k.A: k.B: k.D: PRINT k.Twice&; k.Twice; k.Twice + 1
W a: PRINT a.v
Shows
Last
SUB P_Add (x AS P, n AS LONG): x.v = x.v + n: END SUB
SUB P_Show (x AS P): PRINT "P"; x.v: END SUB
SUB W (z AS P): z.Add 1: z.Show: END SUB
SUB Shows
    DIM a AS C: a.v = 3
    a.A: END SUB: PRINT "module code after END SUB"
SUB Last: IF 1 THEN PRINT "x": PRINT "y"
END SUB: a.Show
'the brackets are only the start of the argument
a.Add (1 + 2) * 3: a.Show
IF 1 THEN a.Add (1) + 1 ELSE a.Add (5)
a.Add (4): a.Show
'interpolated strings in interpolated strings
s$ = "z": PRINT $"{$"in{s$}" + "}"}|{UCASE$($"<{s$ + $"{i + 1}"}>")}"
FOR j = 1 TO 2: DIM late AS P: late.Add j: NEXT: late.Show
'an inherited method keeps its optional parameters
CLASS E EXTENDS C
    w AS LONG
END CLASS
DIM k2 AS E: k2.v = 4: k2.Mark: k2.Mark "a, b": k2.Mark "x", "y"
