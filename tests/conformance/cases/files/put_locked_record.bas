$CONSOLE:ONLY
' PUT to a record another file number holds with LOCK: error 70 at that PUT (it came at
' the next one, whose record was lost), and SEEK stays where the file is
ON ERROR GOTO h
DIM r AS STRING * 10
OPEN "conf_putlock.dat" FOR RANDOM SHARED AS #1 LEN = 10
r = "..........": FOR i = 1 TO 5: PUT #1, i, r: NEXT
OPEN "conf_putlock.dat" FOR RANDOM SHARED AS #2 LEN = 10
LOCK #2, 3
r = "AAAAAAAAAA": PUT #1, 3, r
PRINT "seek"; SEEK(1)
r = "BBBBBBBBBB": PUT #1, 5, r
PRINT "seek"; SEEK(1)
UNLOCK #2, 3
FOR i = 1 TO 5: GET #1, i, r: PRINT r: NEXT
CLOSE
' text waits until it is written out: the PRINT after a refused one gets the error, and
' SEEK is back where the file is
OPEN "conf_putlock.dat" FOR APPEND SHARED AS #1
OPEN "conf_putlock.dat" FOR BINARY SHARED AS #2
LOCK #2, 51 TO 60
PRINT #1, "XX";
c$ = " ": GET #2, 1, c$
PRINT #1, "YY";
PRINT "seek"; SEEK(1)
UNLOCK #2, 51 TO 60
PRINT #1, "ZZ";
PRINT "seek"; SEEK(1)
CLOSE
OPEN "conf_putlock.dat" FOR BINARY AS #1
SEEK #1, 49
PRINT LOF(1); INPUT$(4, #1)
CLOSE
KILL "conf_putlock.dat"
SYSTEM
h:
PRINT "error"; ERR
RESUME NEXT
