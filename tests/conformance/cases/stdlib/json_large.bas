$CONSOLE:ONLY
'$IMPORT:'json'
' More values than an INTEGER counts: handles, counts and indexes are LONG.
FOR i& = 1 TO 100000: t$ = t$ + "," + LTRIM$(STR$(i&)): NEXT
t$ = "[" + MID$(t$, 2) + "]"
r& = Json_Parse&(t$)
PRINT Json_Count&(r&); Json_Num#(r&, "99999"); Json_Num#(r&, "40000"); Json_Get&(r&, "99999") > 32767; Json_Stringify$(r&) = t$
' members past the first size of the member table
o& = Json_Object
FOR i& = 1 TO 50000: Json_SetNum o&, "k" + LTRIM$(STR$(i&)), i&: NEXT
Json_SetNum o&, "k1", -1: Json_SetNum o&, "k25000", -2: Json_SetNum o&, "k50000", -3
Json_Remove o&, "k2": Json_Remove o&, "k49999"
s# = 0: FOR i& = 1 TO 50000: s# = s# + Json_Num#(o&, "k" + LTRIM$(STR$(i&))): NEXT
PRINT Json_Count&(o&); s#; Json_Has%(o&, "k2"); Json_Key$(o&, 0); " "; Json_Key$(o&, 1); " "; Json_Key$(o&, 24998); " "; Json_Key$(o&, 49997)
' two arrays in turn, and one from its end
s# = 0: a& = Json_Parse&(t$)
FOR i& = 0 TO 99999: s# = s# + Json_Num#(r&, LTRIM$(STR$(i&))) + Json_Num#(a&, LTRIM$(STR$(i&))): NEXT
PRINT s#;
s# = 0: FOR i& = 99999 TO 0 STEP -1: s# = s# + Json_Num#(a&, LTRIM$(STR$(i&))): NEXT
PRINT s#
' values taken out of the middle and the ends
FOR i& = 1 TO 30000: Json_Free Json_Get&(a&, "50000"): NEXT
Json_Free Json_Get&(a&, "0"): Json_Free Json_Get&(a&, "69998")
PRINT Json_Count&(a&); Json_Num#(a&, "0"); Json_Num#(a&, "49998"); Json_Num#(a&, "49999"); Json_Num#(a&, "69997"); Json_Type$(a&, "69998")
Json_PushStr a&, "end": PRINT Json_Str$(a&, "69998"); LEN(Json_Stringify$(a&))
Json_FreeAll
o& = Json_Object: Json_SetStr o&, "k1", "new": PRINT o&; Json_Stringify$(o&)
SYSTEM
