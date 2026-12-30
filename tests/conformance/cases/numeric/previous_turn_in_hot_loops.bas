' x keeps what another variable held a turn before, for every number of turns around the
' sixteen (or eight) that native code does together
DEFLNG A-Z
DIM a(1 TO 40), b(1 TO 40) AS _INTEGER64
FOR i = 1 TO 40: a(i) = i: b(i) = i: NEXT
FOR n = 1 TO 40
    wrong = 0
    FOR k = 1 TO 1500
        s = 0: prev = -1: x = 0
        FOR i = 1 TO n
            s = s + a(i)
            x = prev
            prev = a(i)
        NEXT
        IF n = 1 THEN want = -1 ELSE want = n - 1
        IF x <> want OR prev <> n OR s <> n * (n + 1) \ 2 THEN wrong = wrong + 1
        s2&& = 0: before&& = -1: y&& = 0
        FOR i = 1 TO n
            s2&& = s2&& + b(i)
            y&& = before&& * 2
            before&& = b(i)
        NEXT
        IF y&& <> want * 2 OR before&& <> n OR s2&& <> s THEN wrong = wrong + 1
    NEXT
    IF wrong THEN PRINT n; "turns:"; wrong; "wrong"
NEXT
PRINT "done"
