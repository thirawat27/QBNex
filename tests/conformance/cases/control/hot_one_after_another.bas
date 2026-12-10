' functions that get hot at different times, and call those that were hot before them
DIM SHARED calls AS LONG
ON ERROR GOTO bad
FOR i& = 1 TO 3000: a& = a& + Low&(i&): NEXT
PRINT a&
FOR i& = 1 TO 3000: a& = a& + Middle&(i&): NEXT
PRINT a&; calls
FOR i& = 1 TO 3000: a& = a& + Top&(i&): NEXT
PRINT a&; calls
t$ = ""
FOR i& = 1 TO 1200: Add t$, Top&(i&): NEXT
PRINT LEN(t$); calls
' an error in the deepest one, entered from each of the others
PRINT Low&(-1)
PRINT Middle&(-2)
PRINT Top&(-4)
PRINT a&; calls
SYSTEM
bad:
PRINT "error"; ERR
RESUME NEXT

FUNCTION Low& (n AS LONG)
    DIM z AS LONG
    calls = calls + 1
    z = 1
    IF n < 0 THEN z = 0: z = 7 \ z: z = 2
    Low& = (n MOD 13) * z
END FUNCTION

FUNCTION Middle& (n AS LONG)
    DIM i AS LONG, s AS LONG
    FOR i = 1 TO 3: s = s + Low&(n + i - 1): NEXT
    Middle& = s
END FUNCTION

FUNCTION Top& (n AS LONG)
    Top& = Middle&(n) + Middle&(n + 1) - Low&(n)
END FUNCTION

SUB Add (s AS STRING, v AS LONG)
    s = s + CHR$(65 + ABS(v) MOD 26)
END SUB
