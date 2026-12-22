$CONSOLE:ONLY
TRY
 deposit
CATCH e
 PRINT "failed"; e
END TRY
PRINT "balance"; bal
TRY
 ERROR 5: PRINT "not reached"
CATCH e
 PRINT "one line"; e
END TRY
TRY
 x = 7 + f(1)
 PRINT "not reached"
CATCH e
 PRINT "function"; e; x
END TRY
TRY
 GOSUB r
CATCH e
 PRINT "gosub"; e
END TRY
i = 2
TRY
 IF i = 2 THEN ERROR 6: PRINT "not reached" ELSE PRINT "nor this"
CATCH e
 PRINT "if"; e
END TRY
TRY
 y = 2: SELECT CASE y
 CASE 2: PRINT "two": ERROR 7: PRINT "not reached"
 END SELECT
CATCH e
 PRINT "select"; e
END TRY
s$ = "keep": n% = 1
TRY
 outer s$, n%
CATCH e
 PRINT "byref"; e; s$; n%
END TRY
TRY
 inner
 PRINT "after inner"
CATCH e
 PRINT "never"
END TRY
TRY
 own
 PRINT "own handler went on"
CATCH e
 PRINT "never"
END TRY
PRINT "end"
SYSTEM
r:
ERROR 9
PRINT "not reached"
RETURN
h2: PRINT "h2"; ERR: RESUME NEXT
SUB deposit
 SHARED bal
 OPEN "nope.zzz" FOR INPUT AS #1
 bal = bal + 100
END SUB
FUNCTION f (a)
 ERROR 5
 PRINT "not reached"
 f = 1
END FUNCTION
SUB outer (a$, b%)
 middle a$, b%
 PRINT "not reached"
END SUB
SUB middle (a$, b%)
 a$ = a$ + "!": b% = b% + 1
 ERROR 11
 a$ = "wrong"
END SUB
SUB inner
 TRY
  deposit
  PRINT "not reached"
 CATCH e
  PRINT "inner"; e
 END TRY
END SUB
SUB own
 ON ERROR GOTO h2
 ERROR 12
 PRINT "own continues"
END SUB
