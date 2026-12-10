' recursion far deeper than native code's own stack of calls, and an error at its bottom
ON ERROR GOTO bad
FOR k& = 1 TO 1500: n& = n& + Depth&(3, 0): NEXT
PRINT n&
PRINT Depth&(20000, 0)
PRINT Fib&(22)
PRINT Depth&(5000, 1)
PRINT "done"
SYSTEM
bad:
PRINT "error"; ERR
RESUME NEXT

FUNCTION Depth& (n AS LONG, fail AS LONG)
    IF n = 0 THEN
        IF fail THEN fail = 5 \ (fail - 1)
        Depth& = 0
    ELSE
        Depth& = 1 + Depth&(n - 1, fail)
    END IF
END FUNCTION

FUNCTION Fib& (n AS LONG)
    IF n < 2 THEN Fib& = n ELSE Fib& = Fib&(n - 1) + Fib&(n - 2)
END FUNCTION
