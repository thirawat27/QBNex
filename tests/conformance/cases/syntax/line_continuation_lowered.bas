$CONSOLE:ONLY
'$IMPORT:'oop.class'
CLASS Box
    v AS LONG
    METHOD Fill (a AS LONG, _
                 b AS LONG)
        ME.v = a + _
               b
    END METHOD
END CLASS
DIM x AS Box
x.Fill(3, _
       4)
PRINT x.v
greet "Ann", _
      "hi"
greet _
      "Bob"
SYSTEM
SUB greet (n$, _
           OPTIONAL w$ = "hello")
    PRINT w$; " "; n$ 'a comment that ends with _
END SUB
DATA a, b _
READ a$, _
     b$
PRINT a$; "/"; b$
