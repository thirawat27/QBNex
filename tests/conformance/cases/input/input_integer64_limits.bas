$CONSOLE:ONLY
' Console INPUT takes every value of _INTEGER64 and _UNSIGNED _INTEGER64, and asks again
' for the first one past each end
DIM a AS _INTEGER64, b AS _INTEGER64, u AS _UNSIGNED _INTEGER64
INPUT "a, b"; a, b
PRINT a; b
INPUT "u"; u
PRINT u
INPUT "past a"; a
PRINT a
INPUT "past -a"; a
PRINT a
INPUT "past u"; u
PRINT u
INPUT "below 0"; u
PRINT u
SYSTEM
