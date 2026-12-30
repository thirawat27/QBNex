$CONSOLE:ONLY
'$IMPORT:'json'
' Members whose names hold the marks of a path.
h& = Json_Parse&("{" + CHR$(34) + "example.com" + CHR$(34) + ":{" + CHR$(34) + "a[0]" + CHR$(34) + ":[5,6]}," + CHR$(34) + ".hidden" + CHR$(34) + ":7}")
PRINT Json_Count&(h&, "example.com"); Json_Num#(h&, "example.com.a[0].1"); Json_Num#(h&, "example.com.a[0][0]"); Json_Num#(h&, ".hidden"); Json_Has%(h&, "example"); Json_Has%(h&, "example.com.b")
' the steps come first, then the whole name; [ ] and . count as marks however many there are
o& = Json_Object&
Json_SetNum o&, "a.b", 1
PRINT Json_Num#(o&, "a.b");
Json_Set o&, "a", Json_Parse&("{" + CHR$(34) + "c" + CHR$(34) + ":2}")
PRINT Json_Num#(o&, "a.b"); Json_Num#(o&, "a.c"); Json_Num#(o&, "a[c]"); Json_Num#(o&, "..a..c.");
Json_SetNum Json_Get&(o&, "a"), "b", 3
PRINT Json_Num#(o&, "a.b")
SYSTEM
