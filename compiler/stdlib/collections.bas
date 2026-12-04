'===============================================================================
' QBNex Standard Library - collections ('$IMPORT:'collections')
'===============================================================================
' List, Dict and Set of strings. A new variable is ready to use (no Init); a
' copy of it (b = a) is the same collection, as in Python. Free gives the
' memory back early; otherwise it lasts until the program ends.
'
'   DIM names AS List
'   names.Add "Ann": names.Add "Bob"
'   PRINT names.Count, names.Get(-1), names.Join(", ")
'   DIM ages AS Dict
'   ages.Set "Ann", "42": PRINT ages.Get("Ann")
'
' Indexes start at 0; a negative index counts from the end (-1 = last).
' Numbers are stored as text: names.Add STR$(n), VAL(names.Get(0)).
'===============================================================================

TYPE List
    Handle AS LONG
END TYPE

TYPE Dict
    KeyList AS List
    ValueList AS List
END TYPE

TYPE Set
    Items AS List
END TYPE

' Every item of every list is one element of the item pool; a list keeps the
' element numbers of its items, in order, as 4-byte MKL$ values. Pools grow as
' needed; freed elements and handles are used again.
DIM SHARED Coll_Slots() AS STRING
DIM SHARED Coll_Used() AS LONG
DIM SHARED Coll_Count() AS LONG
DIM SHARED Coll_HandleCap AS LONG
DIM SHARED Coll_HandleTop AS LONG
DIM SHARED Coll_FreeHandle AS LONG
DIM SHARED Coll_Item() AS STRING
DIM SHARED Coll_NextFree() AS LONG
DIM SHARED Coll_ItemCap AS LONG
DIM SHARED Coll_ItemTop AS LONG
DIM SHARED Coll_FreeItem AS LONG

'------------------------------------------------------------------- internals

FUNCTION Coll_NewHandle& ()
    DIM libH AS LONG
    IF Coll_FreeHandle THEN
        libH = Coll_FreeHandle
        Coll_FreeHandle = Coll_Count(libH)
    ELSE
        Coll_HandleTop = Coll_HandleTop + 1
        libH = Coll_HandleTop
        IF libH > Coll_HandleCap THEN
            Coll_HandleCap = Coll_HandleCap * 2
            IF Coll_HandleCap < 16 THEN Coll_HandleCap = 16
            REDIM _PRESERVE Coll_Slots(1 TO Coll_HandleCap) AS STRING
            REDIM _PRESERVE Coll_Used(1 TO Coll_HandleCap) AS LONG
            REDIM _PRESERVE Coll_Count(1 TO Coll_HandleCap) AS LONG
        END IF
    END IF
    Coll_Used(libH) = -1
    Coll_Slots(libH) = ""
    Coll_Count(libH) = 0
    Coll_NewHandle& = libH
END FUNCTION

' The handle of a list; a list never used gets one when create is set.
FUNCTION Coll_Of& (libL AS List, libCreate AS LONG)
    DIM libH AS LONG
    libH = libL.Handle
    IF libH >= 1 AND libH <= Coll_HandleTop THEN
        IF Coll_Used(libH) THEN Coll_Of& = libH: EXIT FUNCTION
    END IF
    IF libCreate THEN
        libL.Handle = Coll_NewHandle&
        Coll_Of& = libL.Handle
    END IF
END FUNCTION

FUNCTION Coll_NewItem& (libItem AS STRING)
    DIM libSlot AS LONG
    IF Coll_FreeItem THEN
        libSlot = Coll_FreeItem
        Coll_FreeItem = Coll_NextFree(libSlot)
    ELSE
        Coll_ItemTop = Coll_ItemTop + 1
        libSlot = Coll_ItemTop
        IF libSlot > Coll_ItemCap THEN
            Coll_ItemCap = Coll_ItemCap * 2
            IF Coll_ItemCap < 64 THEN Coll_ItemCap = 64
            REDIM _PRESERVE Coll_Item(1 TO Coll_ItemCap) AS STRING
            REDIM _PRESERVE Coll_NextFree(1 TO Coll_ItemCap) AS LONG
        END IF
    END IF
    Coll_Item(libSlot) = libItem
    Coll_NewItem& = libSlot
END FUNCTION

SUB Coll_DropItem (libSlot AS LONG)
    Coll_Item(libSlot) = ""
    Coll_NextFree(libSlot) = Coll_FreeItem
    Coll_FreeItem = libSlot
END SUB

' Pool element of item index (already checked) of list h.
FUNCTION Coll_SlotAt& (libH AS LONG, libIndex AS LONG)
    Coll_SlotAt& = CVL(MID$(Coll_Slots(libH), libIndex * 4 + 1, 4))
END FUNCTION

' 0-based position for index (negative counts from the end); -1 if outside.
FUNCTION Coll_Pos& (libH AS LONG, libIndex AS LONG)
    DIM libP AS LONG
    libP = libIndex
    IF libP < 0 THEN libP = Coll_Count(libH) + libP
    IF libP < 0 OR libP >= Coll_Count(libH) THEN libP = -1
    Coll_Pos& = libP
END FUNCTION

'------------------------------------------------------------------------ List

' Adds item at the end (Python append, JS push).
SUB List_Add (libL AS List, libItem AS STRING)
    DIM libH AS LONG
    libH = Coll_Of&(libL, -1)
    Coll_Slots(libH) = Coll_Slots(libH) + MKL$(Coll_NewItem&(libItem))
    Coll_Count(libH) = Coll_Count(libH) + 1
END SUB

' Puts item before position index (0 = first; Count or more = at the end).
SUB List_Insert (libL AS List, libIndex AS LONG, libItem AS STRING)
    DIM libH AS LONG, libP AS LONG
    libH = Coll_Of&(libL, -1)
    libP = libIndex
    IF libP < 0 THEN libP = Coll_Count(libH) + libP
    IF libP < 0 THEN libP = 0
    IF libP > Coll_Count(libH) THEN libP = Coll_Count(libH)
    Coll_Slots(libH) = LEFT$(Coll_Slots(libH), libP * 4) + MKL$(Coll_NewItem&(libItem)) + MID$(Coll_Slots(libH), libP * 4 + 1)
    Coll_Count(libH) = Coll_Count(libH) + 1
END SUB

' Number of items (Python len).
FUNCTION List_Count& (libL AS List)
    DIM libH AS LONG
    libH = Coll_Of&(libL, 0)
    IF libH THEN List_Count& = Coll_Count(libH)
END FUNCTION

' Item at index; "" when there is none.
FUNCTION List_Get$ (libL AS List, libIndex AS LONG)
    DIM libH AS LONG, libP AS LONG
    libH = Coll_Of&(libL, 0)
    IF libH = 0 THEN EXIT FUNCTION
    libP = Coll_Pos&(libH, libIndex)
    IF libP >= 0 THEN List_Get$ = Coll_Item(Coll_SlotAt&(libH, libP))
END FUNCTION

' Replaces the item at index (nothing happens outside the list).
SUB List_Set (libL AS List, libIndex AS LONG, libItem AS STRING)
    DIM libH AS LONG, libP AS LONG
    libH = Coll_Of&(libL, 0)
    IF libH = 0 THEN EXIT SUB
    libP = Coll_Pos&(libH, libIndex)
    IF libP >= 0 THEN Coll_Item(Coll_SlotAt&(libH, libP)) = libItem
END SUB

' Removes the item at index and returns it (default: the last one).
FUNCTION List_Pop$ (libL AS List, OPTIONAL libIndex AS LONG = -1)
    DIM libH AS LONG, libP AS LONG, libSlot AS LONG
    libH = Coll_Of&(libL, 0)
    IF libH = 0 THEN EXIT FUNCTION
    libP = Coll_Pos&(libH, libIndex)
    IF libP < 0 THEN EXIT FUNCTION
    libSlot = Coll_SlotAt&(libH, libP)
    List_Pop$ = Coll_Item(libSlot)
    Coll_DropItem libSlot
    Coll_Slots(libH) = LEFT$(Coll_Slots(libH), libP * 4) + MID$(Coll_Slots(libH), libP * 4 + 5)
    Coll_Count(libH) = Coll_Count(libH) - 1
END FUNCTION

' Removes the item at index.
SUB List_RemoveAt (libL AS List, libIndex AS LONG)
    DIM libGone AS STRING
    libGone = List_Pop$(libL, libIndex)
END SUB

' Removes the first item equal to item (Python remove).
SUB List_Remove (libL AS List, libItem AS STRING)
    DIM libP AS LONG
    libP = List_IndexOf&(libL, libItem)
    IF libP >= 0 THEN List_RemoveAt libL, libP
END SUB

' Position of the first item equal to item; -1 when there is none.
FUNCTION List_IndexOf& (libL AS List, libItem AS STRING)
    DIM libH AS LONG, libI AS LONG
    List_IndexOf& = -1
    libH = Coll_Of&(libL, 0)
    IF libH = 0 THEN EXIT FUNCTION
    FOR libI = 0 TO Coll_Count(libH) - 1
        IF Coll_Item(Coll_SlotAt&(libH, libI)) = libItem THEN List_IndexOf& = libI: EXIT FUNCTION
    NEXT
END FUNCTION

' -1 when an item equals item (Python "in").
FUNCTION List_Has& (libL AS List, libItem AS STRING)
    List_Has& = (List_IndexOf&(libL, libItem) >= 0)
END FUNCTION

' The items with sep between them (Python sep.join, JS join).
FUNCTION List_Join$ (libL AS List, OPTIONAL libSep AS STRING = ", ")
    DIM libH AS LONG, libI AS LONG, libR AS STRING
    libH = Coll_Of&(libL, 0)
    IF libH = 0 THEN EXIT FUNCTION
    FOR libI = 0 TO Coll_Count(libH) - 1
        IF libI THEN libR = libR + libSep
        libR = libR + Coll_Item(Coll_SlotAt&(libH, libI))
    NEXT
    List_Join$ = libR
END FUNCTION

' Replaces the items with the parts of text between seps (Python split).
SUB List_Split (libL AS List, libText AS STRING, OPTIONAL libSep AS STRING = ",")
    DIM libP AS LONG, libQ AS LONG
    List_Clear libL
    IF LEN(libSep) = 0 THEN
        FOR libP = 1 TO LEN(libText): List_Add libL, MID$(libText, libP, 1): NEXT
        EXIT SUB
    END IF
    libP = 1
    DO
        libQ = INSTR(libP, libText, libSep)
        IF libQ = 0 THEN List_Add libL, MID$(libText, libP): EXIT DO
        List_Add libL, MID$(libText, libP, libQ - libP)
        libP = libQ + LEN(libSep)
    LOOP
END SUB

' Sorts the items by their bytes (descending when descending is set).
SUB List_Sort (libL AS List, OPTIONAL libDescending AS LONG = 0)
    DIM libH AS LONG, libN AS LONG, libGap AS LONG, libI AS LONG, libJ AS LONG, libT AS LONG, libS AS STRING
    libH = Coll_Of&(libL, 0)
    IF libH = 0 THEN EXIT SUB
    libN = Coll_Count(libH)
    IF libN < 2 THEN EXIT SUB
    REDIM libOrder(0 TO libN - 1) AS LONG
    FOR libI = 0 TO libN - 1: libOrder(libI) = Coll_SlotAt&(libH, libI): NEXT
    libGap = libN \ 2
    DO WHILE libGap > 0
        FOR libI = libGap TO libN - 1
            libT = libOrder(libI)
            libJ = libI
            DO WHILE libJ >= libGap
                IF libDescending THEN
                    IF Coll_Item(libOrder(libJ - libGap)) >= Coll_Item(libT) THEN EXIT DO
                ELSE
                    IF Coll_Item(libOrder(libJ - libGap)) <= Coll_Item(libT) THEN EXIT DO
                END IF
                libOrder(libJ) = libOrder(libJ - libGap)
                libJ = libJ - libGap
            LOOP
            libOrder(libJ) = libT
        NEXT
        libGap = libGap \ 2
    LOOP
    FOR libI = 0 TO libN - 1: libS = libS + MKL$(libOrder(libI)): NEXT
    Coll_Slots(libH) = libS
END SUB

' Reverses the order of the items.
SUB List_Reverse (libL AS List)
    DIM libH AS LONG, libI AS LONG, libS AS STRING
    libH = Coll_Of&(libL, 0)
    IF libH = 0 THEN EXIT SUB
    FOR libI = Coll_Count(libH) - 1 TO 0 STEP -1
        libS = libS + MID$(Coll_Slots(libH), libI * 4 + 1, 4)
    NEXT
    Coll_Slots(libH) = libS
END SUB

' Removes every item.
SUB List_Clear (libL AS List)
    DIM libH AS LONG, libI AS LONG
    libH = Coll_Of&(libL, 0)
    IF libH = 0 THEN EXIT SUB
    FOR libI = 0 TO Coll_Count(libH) - 1
        Coll_DropItem Coll_SlotAt&(libH, libI)
    NEXT
    Coll_Slots(libH) = ""
    Coll_Count(libH) = 0
END SUB

' Gives the memory back; the variable is then an empty, new list.
SUB List_Free (libL AS List)
    DIM libH AS LONG
    libH = Coll_Of&(libL, 0)
    IF libH = 0 THEN EXIT SUB
    List_Clear libL
    Coll_Used(libH) = 0
    Coll_Count(libH) = Coll_FreeHandle
    Coll_FreeHandle = libH
    libL.Handle = 0
END SUB

'------------------------------------------------------------------------ Dict

' Sets the value of key (a new key goes at the end; keys keep their order).
SUB Dict_Set (libD AS Dict, libKeyName AS STRING, libValue AS STRING)
    DIM libP AS LONG
    libP = List_IndexOf&(libD.KeyList, libKeyName)
    IF libP >= 0 THEN
        List_Set libD.ValueList, libP, libValue
    ELSE
        List_Add libD.KeyList, libKeyName
        List_Add libD.ValueList, libValue
    END IF
END SUB

' Value of key, or fallback when the key is not there (Python get).
FUNCTION Dict_Get$ (libD AS Dict, libKeyName AS STRING, OPTIONAL libFallback AS STRING = "")
    DIM libP AS LONG
    libP = List_IndexOf&(libD.KeyList, libKeyName)
    IF libP >= 0 THEN Dict_Get$ = List_Get$(libD.ValueList, libP) ELSE Dict_Get$ = libFallback
END FUNCTION

' -1 when key is there (Python "in").
FUNCTION Dict_Has& (libD AS Dict, libKeyName AS STRING)
    Dict_Has& = List_Has&(libD.KeyList, libKeyName)
END FUNCTION

' Removes key and its value.
SUB Dict_Remove (libD AS Dict, libKeyName AS STRING)
    DIM libP AS LONG
    libP = List_IndexOf&(libD.KeyList, libKeyName)
    IF libP < 0 THEN EXIT SUB
    List_RemoveAt libD.KeyList, libP
    List_RemoveAt libD.ValueList, libP
END SUB

' Number of keys.
FUNCTION Dict_Count& (libD AS Dict)
    Dict_Count& = List_Count&(libD.KeyList)
END FUNCTION

' Key number index (0-based, in the order they were added).
FUNCTION Dict_Key$ (libD AS Dict, libIndex AS LONG)
    Dict_Key$ = List_Get$(libD.KeyList, libIndex)
END FUNCTION

' Value number index (0-based, in the order the keys were added).
FUNCTION Dict_Value$ (libD AS Dict, libIndex AS LONG)
    Dict_Value$ = List_Get$(libD.ValueList, libIndex)
END FUNCTION

' Removes every key.
SUB Dict_Clear (libD AS Dict)
    List_Clear libD.KeyList
    List_Clear libD.ValueList
END SUB

' Gives the memory back.
SUB Dict_Free (libD AS Dict)
    List_Free libD.KeyList
    List_Free libD.ValueList
END SUB

'------------------------------------------------------------------------- Set

' Adds item when it is not there yet.
SUB Set_Add (libS AS Set, libItem AS STRING)
    IF List_Has&(libS.Items, libItem) = 0 THEN List_Add libS.Items, libItem
END SUB

' -1 when item is there.
FUNCTION Set_Has& (libS AS Set, libItem AS STRING)
    Set_Has& = List_Has&(libS.Items, libItem)
END FUNCTION

' Removes item.
SUB Set_Remove (libS AS Set, libItem AS STRING)
    List_Remove libS.Items, libItem
END SUB

' Number of items.
FUNCTION Set_Count& (libS AS Set)
    Set_Count& = List_Count&(libS.Items)
END FUNCTION

' The items, in the order they were added, with sep between them.
FUNCTION Set_Join$ (libS AS Set, OPTIONAL libSep AS STRING = ", ")
    Set_Join$ = List_Join$(libS.Items, libSep)
END FUNCTION

' Removes every item.
SUB Set_Clear (libS AS Set)
    List_Clear libS.Items
END SUB

' Gives the memory back.
SUB Set_Free (libS AS Set)
    List_Free libS.Items
END SUB
