$CONSOLE:ONLY
' USING after other items, on the screen and in a file.
f$ = "print_using_after_items.tmp"
OPEN f$ FOR OUTPUT AS #1
PRINT #1, "x"; USING "##.##"; 5.25
PRINT #1, "a", 1; USING "[###]"; 7; 8;
PRINT #1, "!"
PRINT #1, USING "#.#"; .5
CLOSE
OPEN f$ FOR INPUT AS #1
DO UNTIL EOF(1): LINE INPUT #1, l$: PRINT l$: LOOP
CLOSE
KILL f$
PRINT "x"; USING "##.##"; 5.25
PRINT "a", 1; USING "[###]"; 7; 8;
PRINT "!"
LPRINT "p"; USING "##"; 7
