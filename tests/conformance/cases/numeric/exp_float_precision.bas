$CONSOLE:ONLY
' EXP of a _FLOAT keeps its 80 bits (QB64's func_exp_float uses expl): e is not the
' DOUBLE nearest to e. A DOUBLE argument still gives a DOUBLE result.
x## = 1
d# = 1
' (a comparison narrows to the smaller float type, as QB64 does, so both sides are held in _FLOATs)
y## = EXP(x##): z## = EXP(d#)
PRINT y## <> z##; ABS(y## - z##) < 1E-15; EXP(d#) = EXP(1#)
SYSTEM
