$CONSOLE:ONLY
DIM n AS _UNSIGNED _INTEGER64, u AS _UNSIGNED _INTEGER64, i AS _INTEGER64, c AS LONG, z AS _INTEGER64
PRINT n - 1; u - n; n - 1 < 0
c = 0: FOR u = 0 TO n - 1: c = c + 1: IF c > 3 THEN EXIT FOR
NEXT: PRINT "0 TO n-1"; c
c = 0: FOR u = 3 TO 0 STEP -1: c = c + 1: IF c > 9 THEN EXIT FOR
NEXT: PRINT "3 TO 0"; c
c = 0: FOR u = 9223372036854775806 TO 9223372036854775809: c = c + 1: IF c > 9 THEN EXIT FOR
NEXT: PRINT "big"; c
z = 9223372036854775807
c = 0: FOR i = z - 1 TO z: c = c + 1: IF c > 9 THEN EXIT FOR
NEXT: PRINT "max"; c; i
c = 0: FOR i = -z TO -z - 1 STEP -1: c = c + 1: IF c > 9 THEN EXIT FOR
NEXT: PRINT "min"; c; i
c = 0: FOR u = n - 1 TO 0 STEP -1: c = c + 1: IF c > 9 THEN EXIT FOR
NEXT: PRINT "n-1 TO 0"; c
c = 0: FOR u = 5 TO -1 STEP -1: c = c + 1: IF c > 9 THEN EXIT FOR
NEXT: PRINT "5 TO -1"; c
c = 0: FOR u = 1 TO 18446744073709551615 STEP 6148914691236517205: c = c + 1: IF c > 9 THEN EXIT FOR
NEXT: PRINT "steps"; c
