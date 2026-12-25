$CONSOLE:ONLY
'$IMPORT:'json'
' When there is no room for more values, or a member is set on what cannot hold it, LastError
' says so. Nothing is kept of the value then: a copy is whole or not made at all.
JsonPoolLimit& = 32767 ' the real limit takes gigabytes
a% = Json_Array
FOR i& = 1 TO 40000: Json_PushNum a%, i&: IF LEN(LastError$) THEN EXIT FOR
NEXT
PRINT "full at"; i&; Json_Count&(a%); "["; LastError$; "]"
PRINT Json_Object; "["; LastError$; "]"; Json_Array; "["; LastError$; "]"; Json_Parse&("1"); "["; LastError$; "]"
Json_FreeAll
a% = Json_Array: FOR i& = 1 TO 20000: Json_PushNum a%, i&: NEXT
b% = Json_Array: Json_Push b%, a%: PRINT "moved"; Json_Count&(b%, "0"); "["; LastError$; "]"
Json_Push b%, a%: PRINT "no copy"; Json_Count&(b%); "["; LastError$; "]"
o% = Json_Object: Json_Set o%, "a", a%: PRINT "no copy"; Json_Count&(o%); "["; LastError$; "]"
Json_SetStr o%, "s", "there is room again": PRINT Json_Stringify$(o%); " ["; LastError$; "]"
Json_FreeAll
' the wrong kind of value: nothing is used up
a% = Json_Array: o% = Json_Object
FOR i& = 1 TO 40000: Json_SetStr a%, "k", "v": Json_PushNum o%, 1: NEXT
PRINT "["; LastError$; "]"
Json_SetNum a%, "k", 1: PRINT "["; LastError$; "]"; Json_Count&(a%)
Json_SetBool 0, "k", 1: PRINT "["; LastError$; "]"
Json_PushStr 9999, "x": PRINT "["; LastError$; "]"
Json_Set a%, "k", o%: PRINT "["; LastError$; "]"
Json_Push o%, a%: PRINT "["; LastError$; "]"
Json_SetNull o%, "n": Json_PushBool a%, -1: PRINT Json_Stringify$(o%); Json_Stringify$(a%); "["; LastError$; "]"
' wide indents deep down
FOR i& = 1 TO 400: b% = Json_Array: Json_Push b%, a%: a% = b%: NEXT
PRINT LEN(Json_Stringify$(a%, 100))
SYSTEM
