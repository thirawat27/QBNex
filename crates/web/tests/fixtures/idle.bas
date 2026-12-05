PRINT "waiting for a key"
DO
    _LIMIT 100
LOOP WHILE INKEY$ = ""
PRINT "done"
