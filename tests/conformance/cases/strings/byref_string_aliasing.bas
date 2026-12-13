' A BYREF string is moved into a procedure while it runs: the procedure still sees
' the text through another name for the same variable, and the variable keeps it.
$CONSOLE:ONLY
DIM SHARED g$
g$ = "hello"
show g$
PRINT "after "; g$
x$ = "hi"
pair x$, x$
PRINT "len"; LEN(x$); x$
y$ = "ab"
grow y$, y$
PRINT "grow "; y$
END

SUB show (s$)
    PRINT "shared "; s$; " "; g$
END SUB

SUB pair (a$, b$)
    PRINT "pair "; a$; b$
END SUB

SUB grow (a$, b$)
    a$ = a$ + "c"
    PRINT "both "; a$; " "; b$
END SUB
