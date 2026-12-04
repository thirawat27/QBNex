$CONSOLE:ONLY
' TCP: PUT / GET of a whole array of variable-length strings. PUT sends every
' element's characters; GET fills each element with as many characters as it
' holds, once that many have arrived for all of them.
ON ERROR GOTO eh
port$ = "47394"
host = _OPENHOST("TCP/IP:" + port$)
c = _OPENCLIENT("TCP/IP:" + port$ + ":localhost")
t! = TIMER
DO: s = _OPENCONNECTION(host): LOOP UNTIL s <> 0 OR ABS(TIMER - t!) > 5
DIM a$(2), b$(2)
a$(0) = "ab": a$(1) = "": a$(2) = "cdef"
PUT #c, , a$()
b$(0) = "xyz": b$(1) = "x": b$(2) = "xx"
t! = TIMER
DO
    GET #s, , b$()
LOOP UNTIL EOF(s) = 0 OR ABS(TIMER - t!) > 5
PRINT "["; b$(0); "]["; b$(1); "]["; b$(2); "]"; EOF(s)
GET #s, , b$()
PRINT "nothing more"; EOF(s)
CLOSE c: CLOSE s: CLOSE host
SYSTEM
eh:
PRINT "error"; ERR
RESUME NEXT