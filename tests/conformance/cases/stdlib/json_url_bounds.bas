$CONSOLE:ONLY
'$IMPORT:'json'
'$IMPORT:'url'
' An array index past the array finds nothing (it used to wrap to a small index), and
' text past 32767 characters is still split at the right place.
q$ = CHR$(34)
r% = Json_Parse&("{" + q$ + "a" + q$ + ":[10,20,30,40,50]}")
PRINT Json_Num#(r%, "a[4]"); Json_Get&(r%, "a.65540"); Json_Get&(r%, "a[99999]"); Json_Get&(r%, "a[4294967297]")
DIM u AS Url
u.Parse "http://" + STRING$(40000, "u") + "@h.com/x"
PRINT LEN(u.username); u.hostname; "["; LastError$; "]"
res$ = Url_Resolve$("http://h/" + STRING$(40000, "p") + "/b/x", "../c")
PRINT LEN(res$); RIGHT$(res$, 4)
SYSTEM
