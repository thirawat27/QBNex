$CONSOLE:ONLY
' CONST, TYPE and DIM after a label on the same line keep their names whole.
mylonglabel: CONST abc = 10, def2 = 20
mylabel: TYPE Foo: x AS LONG: y AS LONG: END TYPE
a: DIM SHARED q$: CONST z$ = "a:b"
lastone: CONST pi2 = 3
DIM f AS Foo
f.x = 4: f.y = 5
q$ = "q"
PRINT abc; def2; f.x; f.y; z$; pi2; q$
show
SYSTEM
SUB show
    PRINT q$; abc
END SUB
