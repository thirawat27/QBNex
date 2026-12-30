$CONSOLE:ONLY
TRY
    READ a$, b$: PRINT a$; "/"; b$
    DATA a THEN b, x ( y
    ERROR 5
CATCH e: PRINT "caught"; ERR
END TRY
TRY: READ c$: DATA if else: PRINT c$: FINALLY: PRINT "end": END TRY
SYSTEM
