$CONSOLE:ONLY
'$IMPORT:'collections'
' Dict keys and Set items are found through a hash index (20000 keys build quickly);
' a copy of a List made before Free does not see a later list that reuses its memory.
DIM d AS Dict, s AS Set, a AS List, b AS List
FOR i = 1 TO 20000
    Dict_Set d, "k" + LTRIM$(STR$(i)), LTRIM$(STR$(i))
NEXT
PRINT Dict_Count&(d); Dict_Get$(d, "k12345"); Dict_Has&(d, "k0"); Dict_Get$(d, "none", "-")
Dict_Set d, "k5", "five"
PRINT Dict_Get$(d, "k5"); Dict_Count&(d)
Dict_Remove d, "k1"
PRINT Dict_Has&(d, "k1"); Dict_Key$(d, 0); Dict_Get$(d, "k20000"); Dict_Count&(d)
FOR i = 1 TO 3000
    Set_Add s, LTRIM$(STR$(i MOD 1000))
NEXT
PRINT Set_Count&(s); Set_Has&(s, "999"); Set_Has&(s, "1000")
Set_Remove s, "5"
PRINT Set_Count&(s); Set_Has&(s, "5"); Set_Has&(s, "6")
List_Add a, "x"
b = a
List_Free a
PRINT List_Count&(b);
List_Add a, "y"
PRINT List_Count&(b); List_Count&(a); "["; List_Join$(b); "]"
FOR i = 1 TO 5000: List_Add a, "v": NEXT
List_Insert a, 0, "first"
PRINT List_Count&(a); List_Get$(a, 0); List_Get$(a, 1); List_Pop$(a, 0); List_Get$(a, -1)
SYSTEM