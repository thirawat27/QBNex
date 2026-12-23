$CONSOLE:ONLY
' FIELD on an element of a dynamic array: ERASE and REDIM end the link (GET stored the
' record into the freed storage), REDIM _PRESERVE takes it along with the element.
OPEN "field_erased.dat" FOR RANDOM AS #1 LEN = 8
REDIM a(1 TO 5000000) AS STRING
FIELD #1, 8 AS a(4000000)
LSET a(4000000) = "ABCDEFGH": PUT #1, 1
LSET a(4000000) = "abcdefgh": PUT #1, 2
ERASE a
GET #1, 1
REDIM a(1 TO 3) AS STRING
FIELD #1, 8 AS a(2)
REDIM a(1 TO 3) AS STRING
GET #1, 1
PRINT "REDIM: "; a(2); "."
FIELD #1, 4 AS a(1), 4 AS a(3)
FOR i = 4 TO 40
    REDIM _PRESERVE a(1 TO i) AS STRING
    GET #1, 1 + i MOD 2
    IF i MOD 12 = 0 THEN PRINT "_PRESERVE: "; a(1); " "; a(2); " "; a(3)
NEXT
REDIM _PRESERVE a(1 TO 2) AS STRING
GET #1, 2
PRINT "cut: "; a(1); UBOUND(a)
LSET a(1) = "1234": PUT #1, 3: GET #1, 3
PRINT a(1)
localArray
GET #1, 1
PRINT "end: "; a(1)
CLOSE
KILL "field_erased.dat"
SYSTEM

SUB localArray
    REDIM b(1 TO 5000000) AS STRING
    FIELD #1, 8 AS b(4000000)
    GET #1, 2
    PRINT "local: "; b(4000000)
END SUB
