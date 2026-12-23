$CONSOLE:ONLY
' All type symbols after the name of a TYPE's field and of a method, also those of two
' characters (r.b%% was taken for a call of a method b%%).
TYPE rec
    a AS LONG
    s AS STRING
    u AS _UNSIGNED _INTEGER64
    b AS _BYTE
END TYPE
DIM r AS rec
r.a& = 4: r.s$ = "x": r.u~&& = 5: r.b%% = 6
r.a& = r.a& + 1: PRINT r.a&; r.s$; r.u~&&; r.b%%
PRINT r.total%&(3); r.big~&&
SYSTEM
FUNCTION rec_total%& (self AS rec, n)
    rec_total%& = self.a& * n
END FUNCTION
FUNCTION rec_big~&& (self AS rec)
    rec_big~&& = self.u~&&
END FUNCTION
