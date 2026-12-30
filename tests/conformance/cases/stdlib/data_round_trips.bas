$CONSOLE:ONLY
'$IMPORT:'csv'
'$IMPORT:'json'
'$IMPORT:'url'
'csv: a cell that ends like the separator begins
DIM row AS List, i AS LONG
row.Add "a;"
row.Add "b"
t$ = Csv_Row$(row, ";;")
PRINT t$
Csv_Parse row, t$, ";;"
FOR i = 0 TO row.Count - 1: PRINT "["; row.Get$(i); "]";: NEXT
PRINT
'json: every digit of a number comes back, and no more than it has
d# = .1# + .2#
v% = Json_Array&
Json_PushNum v%, d#
Json_PushNum v%, .1#
Json_PushNum v%, 1D+300 / 3
Json_PushNum v%, -2.5#
t$ = Json_Stringify$(v%)
PRINT t$
w% = Json_Parse&(t$)
IF Json_Num#(w%, "[0]") = d# AND Json_Num#(w%, "[2]") = 1D+300 / 3 THEN PRINT "same" ELSE PRINT "lost"
PRINT Url_ToPath$("file://localhost/C:/a%20b.txt")
PRINT Url_ToPath$("file://localhost/usr/x")
PRINT Url_ToPath$("file://server/share/x")
' STR$ of this number is that of its neighbour
d# = 4857711038.9893265#
v% = Json_Array&
Json_PushNum v%, d#
t$ = Json_Stringify$(v%): PRINT t$; Json_Num#(Json_Parse&(t$), "[0]") = d#
SYSTEM
