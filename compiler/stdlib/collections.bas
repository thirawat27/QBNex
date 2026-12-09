'===============================================================================
' QBNex Standard Library - collections ('$IMPORT:'collections')
'===============================================================================
' List, Dict and Set of strings. A new variable is ready to use (no Init); a
' copy of it (b = a) is the same collection, as in Python. Free gives the
' memory back early; otherwise it lasts until the program ends. A copy made
' before Free is then an empty list too: it never sees a later list that
' happens to get the same memory.
'
'   DIM names AS List
'   names.Add "Ann": names.Add "Bob"
'   PRINT names.Count, names.Get(-1), names.Join(", ")
'   DIM ages AS Dict
'   ages.Set "Ann", "42": PRINT ages.Get("Ann")
'
' Indexes start at 0; a negative index counts from the end (-1 = last).
' Numbers are stored as text: names.Add STR$(n), VAL(names.Get(0)).
' Adding at the end takes the same time however long the list is; a Dict key
' and a Set item are found through a hash index, not by comparing every item.
'===============================================================================

TYPE List
    Handle AS LONG
    Generation AS LONG
END TYPE

TYPE Dict
    KeyList AS List
    ValueList AS List
END TYPE

TYPE Set
    Items AS List
END TYPE

' Every item of every list is one element of the item pool. A list keeps the
' element numbers of its items, in order, in its own block of Coll_Ord (Base,
' Cap); a full block is replaced by one twice as large, so adding is amortised
' constant time. Freed blocks, elements and handles are used again. Freeing a
' handle bumps its generation, so a stale copy of the List no longer matches.
' The keys of a Dict and the items of a Set are also in a hash table (all
' indexed lists share it): Coll_Bucket heads chains through Coll_HashNext.
DIM SHARED Coll_Used() AS LONG
DIM SHARED Coll_Gen() AS LONG
DIM SHARED Coll_Count() AS LONG
DIM SHARED Coll_Base() AS LONG
DIM SHARED Coll_Cap() AS LONG
DIM SHARED Coll_Indexed() AS LONG
DIM SHARED Coll_HandleCap AS LONG
DIM SHARED Coll_HandleTop AS LONG
DIM SHARED Coll_FreeHandle AS LONG
DIM SHARED Coll_Item() AS STRING
DIM SHARED Coll_NextFree() AS LONG
DIM SHARED Coll_ItemPos() AS LONG
DIM SHARED Coll_ItemOwner() AS LONG
DIM SHARED Coll_HashNext() AS LONG
DIM SHARED Coll_ItemCap AS LONG
DIM SHARED Coll_ItemTop AS LONG
DIM SHARED Coll_FreeItem AS LONG
DIM SHARED Coll_Ord() AS LONG
DIM SHARED Coll_OrdCap AS LONG
DIM SHARED Coll_OrdTop AS LONG
DIM SHARED Coll_FreeBlock(0 TO 31) AS LONG
DIM SHARED Coll_Bucket() AS LONG
DIM SHARED Coll_BucketMask AS LONG
DIM SHARED Coll_IndexedItems AS LONG

'------------------------------------------------------------------- internals

FUNCTION Coll_NewHandle& ()
    DIM h AS LONG
    IF Coll_FreeHandle THEN
        h = Coll_FreeHandle
        Coll_FreeHandle = Coll_Count(h)
    ELSE
        Coll_HandleTop = Coll_HandleTop + 1
        h = Coll_HandleTop
        IF h > Coll_HandleCap THEN
            Coll_HandleCap = Coll_HandleCap * 2
            IF Coll_HandleCap < 16 THEN Coll_HandleCap = 16
            REDIM _PRESERVE Coll_Used(1 TO Coll_HandleCap) AS LONG
            REDIM _PRESERVE Coll_Gen(1 TO Coll_HandleCap) AS LONG
            REDIM _PRESERVE Coll_Count(1 TO Coll_HandleCap) AS LONG
            REDIM _PRESERVE Coll_Base(1 TO Coll_HandleCap) AS LONG
            REDIM _PRESERVE Coll_Cap(1 TO Coll_HandleCap) AS LONG
            REDIM _PRESERVE Coll_Indexed(1 TO Coll_HandleCap) AS LONG
        END IF
    END IF
    Coll_Used(h) = -1
    Coll_Count(h) = 0
    Coll_Base(h) = 0
    Coll_Cap(h) = 0
    Coll_Indexed(h) = 0
    Coll_NewHandle& = h
END FUNCTION

' The handle of a list; a list never used (or freed) gets one when create is set.
FUNCTION Coll_Of& (l AS List, create AS LONG)
    DIM h AS LONG
    h = l.Handle
    IF h >= 1 AND h <= Coll_HandleTop THEN
        IF Coll_Used(h) THEN
            IF l.Generation = Coll_Gen(h) THEN Coll_Of& = h: EXIT FUNCTION
        END IF
    END IF
    IF create THEN
        h = Coll_NewHandle&
        l.Handle = h
        l.Generation = Coll_Gen(h)
        Coll_Of& = h
    END IF
END FUNCTION

FUNCTION Coll_NewItem& (item AS STRING)
    DIM slot AS LONG
    IF Coll_FreeItem THEN
        slot = Coll_FreeItem
        Coll_FreeItem = Coll_NextFree(slot)
    ELSE
        Coll_ItemTop = Coll_ItemTop + 1
        slot = Coll_ItemTop
        IF slot > Coll_ItemCap THEN
            Coll_ItemCap = Coll_ItemCap * 2
            IF Coll_ItemCap < 64 THEN Coll_ItemCap = 64
            REDIM _PRESERVE Coll_Item(1 TO Coll_ItemCap) AS STRING
            REDIM _PRESERVE Coll_NextFree(1 TO Coll_ItemCap) AS LONG
            REDIM _PRESERVE Coll_ItemPos(1 TO Coll_ItemCap) AS LONG
            REDIM _PRESERVE Coll_ItemOwner(1 TO Coll_ItemCap) AS LONG
            REDIM _PRESERVE Coll_HashNext(1 TO Coll_ItemCap) AS LONG
        END IF
    END IF
    Coll_Item(slot) = item
    Coll_HashNext(slot) = 0
    Coll_ItemOwner(slot) = 0
    Coll_NewItem& = slot
END FUNCTION

SUB Coll_DropItem (slot AS LONG)
    Coll_Item(slot) = ""
    Coll_NextFree(slot) = Coll_FreeItem
    Coll_FreeItem = slot
END SUB

' Number of the free-block chain for a block of cap elements (cap = 4 * 2^k).
FUNCTION Coll_BlockKind& (cap AS LONG)
    DIM k AS LONG, c AS LONG
    c = 4
    DO WHILE c < cap
        c = c * 2
        k = k + 1
    LOOP
    Coll_BlockKind& = k
END FUNCTION

' First element of a new block of cap elements of Coll_Ord.
FUNCTION Coll_NewBlock& (cap AS LONG)
    DIM k AS LONG, b AS LONG
    k = Coll_BlockKind&(cap)
    IF Coll_FreeBlock(k) THEN
        b = Coll_FreeBlock(k)
        Coll_FreeBlock(k) = Coll_Ord(b)
        Coll_NewBlock& = b
        EXIT FUNCTION
    END IF
    b = Coll_OrdTop + 1
    Coll_OrdTop = Coll_OrdTop + cap
    IF Coll_OrdTop > Coll_OrdCap THEN
        IF Coll_OrdCap < 256 THEN Coll_OrdCap = 256
        DO WHILE Coll_OrdCap < Coll_OrdTop
            Coll_OrdCap = Coll_OrdCap * 2
        LOOP
        REDIM _PRESERVE Coll_Ord(1 TO Coll_OrdCap) AS LONG
    END IF
    Coll_NewBlock& = b
END FUNCTION

SUB Coll_DropBlock (b AS LONG, cap AS LONG)
    DIM k AS LONG
    IF cap = 0 THEN EXIT SUB
    k = Coll_BlockKind&(cap)
    Coll_Ord(b) = Coll_FreeBlock(k)
    Coll_FreeBlock(k) = b
END SUB

' Makes room for need items in list h (the block doubles when full).
SUB Coll_Reserve (h AS LONG, need AS LONG)
    DIM c AS LONG, b AS LONG, i AS LONG
    IF need <= Coll_Cap(h) THEN EXIT SUB
    c = Coll_Cap(h) * 2
    IF c < 4 THEN c = 4
    DO WHILE c < need
        c = c * 2
    LOOP
    b = Coll_NewBlock&(c)
    FOR i = 0 TO Coll_Count(h) - 1
        Coll_Ord(b + i) = Coll_Ord(Coll_Base(h) + i)
    NEXT
    Coll_DropBlock Coll_Base(h), Coll_Cap(h)
    Coll_Base(h) = b
    Coll_Cap(h) = c
END SUB

' Pool element of item index (already checked) of list h.
FUNCTION Coll_SlotAt& (h AS LONG, index AS LONG)
    Coll_SlotAt& = Coll_Ord(Coll_Base(h) + index)
END FUNCTION

' Puts pool element slot at position index of list h.
SUB Coll_PutAt (h AS LONG, index AS LONG, slot AS LONG)
    Coll_Ord(Coll_Base(h) + index) = slot
    Coll_ItemPos(slot) = index
END SUB

' 0-based position for index (negative counts from the end); -1 if outside.
FUNCTION Coll_Pos& (h AS LONG, index AS LONG)
    DIM p AS LONG
    p = index
    IF p < 0 THEN p = Coll_Count(h) + p
    IF p < 0 OR p >= Coll_Count(h) THEN p = -1
    Coll_Pos& = p
END FUNCTION

' Hash chain of item text in list h.
FUNCTION Coll_Chain& (h AS LONG, item AS STRING)
    DIM v AS LONG, i AS LONG
    v = h AND &HFFFFFF
    FOR i = 1 TO LEN(item)
        v = (v * 31 + ASC(item, i)) AND &HFFFFFF
    NEXT
    Coll_Chain& = v AND Coll_BucketMask
END FUNCTION

SUB Coll_Link (h AS LONG, slot AS LONG)
    DIM b AS LONG
    b = Coll_Chain&(h, Coll_Item(slot))
    Coll_ItemOwner(slot) = h
    Coll_HashNext(slot) = Coll_Bucket(b)
    Coll_Bucket(b) = slot
END SUB

' Rebuilds the hash table with mask + 1 chains.
SUB Coll_Rehash (mask AS LONG)
    DIM h AS LONG, i AS LONG
    Coll_BucketMask = mask
    REDIM Coll_Bucket(0 TO mask) AS LONG
    FOR h = 1 TO Coll_HandleTop
        IF Coll_Used(h) AND Coll_Indexed(h) THEN
            FOR i = 0 TO Coll_Count(h) - 1
                Coll_Link h, Coll_SlotAt&(h, i)
            NEXT
        END IF
    NEXT
END SUB

' Enters item slot of indexed list h in the hash table.
SUB Coll_IndexAdd (h AS LONG, slot AS LONG)
    Coll_IndexedItems = Coll_IndexedItems + 1
    IF Coll_IndexedItems > Coll_BucketMask + 1 THEN
        'every caller has already put slot in list h, so the rebuild links it
        Coll_Rehash Coll_BucketMask * 2 + 1
        EXIT SUB
    END IF
    Coll_Link h, slot
END SUB

' Takes item slot of indexed list h out of the hash table.
SUB Coll_IndexDrop (h AS LONG, slot AS LONG)
    DIM b AS LONG, s AS LONG, prev AS LONG
    b = Coll_Chain&(h, Coll_Item(slot))
    s = Coll_Bucket(b)
    DO WHILE s
        IF s = slot THEN
            IF prev THEN Coll_HashNext(prev) = Coll_HashNext(s) ELSE Coll_Bucket(b) = Coll_HashNext(s)
            Coll_ItemOwner(slot) = 0
            Coll_IndexedItems = Coll_IndexedItems - 1
            EXIT SUB
        END IF
        prev = s
        s = Coll_HashNext(s)
    LOOP
END SUB

' Indexes list h (a Dict's keys or a Set's items) from now on.
SUB Coll_MakeIndexed (h AS LONG)
    DIM i AS LONG, mask AS LONG
    IF Coll_Indexed(h) THEN EXIT SUB
    Coll_Indexed(h) = -1
    Coll_IndexedItems = Coll_IndexedItems + Coll_Count(h)
    mask = Coll_BucketMask
    IF mask = 0 THEN mask = 63
    DO WHILE Coll_IndexedItems > mask + 1
        mask = mask * 2 + 1
    LOOP
    IF mask <> Coll_BucketMask THEN
        'the rebuild links every indexed list, h included
        Coll_Rehash mask
        EXIT SUB
    END IF
    FOR i = 0 TO Coll_Count(h) - 1
        Coll_Link h, Coll_SlotAt&(h, i)
    NEXT
END SUB

' Position of the first item equal to item in indexed list h; -1 when none.
FUNCTION Coll_Find& (h AS LONG, item AS STRING)
    DIM s AS LONG, best AS LONG
    best = -1
    s = Coll_Bucket(Coll_Chain&(h, item))
    DO WHILE s
        IF Coll_ItemOwner(s) = h THEN
            IF Coll_Item(s) = item THEN
                IF best < 0 OR Coll_ItemPos(s) < best THEN best = Coll_ItemPos(s)
            END IF
        END IF
        s = Coll_HashNext(s)
    LOOP
    Coll_Find& = best
END FUNCTION

' The indexed handle of a Dict's keys or a Set's items (0 when unused and not create).
FUNCTION Coll_IndexedOf& (l AS List, create AS LONG)
    DIM h AS LONG
    h = Coll_Of&(l, create)
    IF h THEN Coll_MakeIndexed h
    Coll_IndexedOf& = h
END FUNCTION

'------------------------------------------------------------------------ List

' Adds item at the end (Python append, JS push).
SUB List_Add (l AS List, item AS STRING)
    DIM h AS LONG, slot AS LONG
    h = Coll_Of&(l, -1)
    Coll_Reserve h, Coll_Count(h) + 1
    slot = Coll_NewItem&(item)
    Coll_PutAt h, Coll_Count(h), slot
    Coll_Count(h) = Coll_Count(h) + 1
    IF Coll_Indexed(h) THEN Coll_IndexAdd h, slot
END SUB

' Puts item before position index (0 = first; Count or more = at the end).
SUB List_Insert (l AS List, index AS LONG, item AS STRING)
    DIM h AS LONG, p AS LONG, i AS LONG, slot AS LONG
    h = Coll_Of&(l, -1)
    p = index
    IF p < 0 THEN p = Coll_Count(h) + p
    IF p < 0 THEN p = 0
    IF p > Coll_Count(h) THEN p = Coll_Count(h)
    Coll_Reserve h, Coll_Count(h) + 1
    FOR i = Coll_Count(h) - 1 TO p STEP -1
        Coll_PutAt h, i + 1, Coll_SlotAt&(h, i)
    NEXT
    slot = Coll_NewItem&(item)
    Coll_PutAt h, p, slot
    Coll_Count(h) = Coll_Count(h) + 1
    IF Coll_Indexed(h) THEN Coll_IndexAdd h, slot
END SUB

' Number of items (Python len).
FUNCTION List_Count& (l AS List)
    DIM h AS LONG
    h = Coll_Of&(l, 0)
    IF h THEN List_Count& = Coll_Count(h)
END FUNCTION

' Item at index; "" when there is none.
FUNCTION List_Get$ (l AS List, index AS LONG)
    DIM h AS LONG, p AS LONG
    h = Coll_Of&(l, 0)
    IF h = 0 THEN EXIT FUNCTION
    p = Coll_Pos&(h, index)
    IF p >= 0 THEN List_Get$ = Coll_Item(Coll_SlotAt&(h, p))
END FUNCTION

' Replaces the item at index (nothing happens outside the list).
SUB List_Set (l AS List, index AS LONG, item AS STRING)
    DIM h AS LONG, p AS LONG, slot AS LONG
    h = Coll_Of&(l, 0)
    IF h = 0 THEN EXIT SUB
    p = Coll_Pos&(h, index)
    IF p < 0 THEN EXIT SUB
    slot = Coll_SlotAt&(h, p)
    IF Coll_Indexed(h) THEN
        Coll_IndexDrop h, slot
        Coll_Item(slot) = item
        Coll_IndexAdd h, slot
    ELSE
        Coll_Item(slot) = item
    END IF
END SUB

' Removes the item at index and returns it (default: the last one).
FUNCTION List_Pop$ (l AS List, OPTIONAL index AS LONG = -1)
    DIM h AS LONG, p AS LONG, slot AS LONG, i AS LONG
    h = Coll_Of&(l, 0)
    IF h = 0 THEN EXIT FUNCTION
    p = Coll_Pos&(h, index)
    IF p < 0 THEN EXIT FUNCTION
    slot = Coll_SlotAt&(h, p)
    List_Pop$ = Coll_Item(slot)
    IF Coll_Indexed(h) THEN Coll_IndexDrop h, slot
    Coll_DropItem slot
    FOR i = p + 1 TO Coll_Count(h) - 1
        Coll_PutAt h, i - 1, Coll_SlotAt&(h, i)
    NEXT
    Coll_Count(h) = Coll_Count(h) - 1
END FUNCTION

' Removes the item at index.
SUB List_RemoveAt (l AS List, index AS LONG)
    DIM gone AS STRING
    gone = List_Pop$(l, index)
END SUB

' Removes the first item equal to item (Python remove).
SUB List_Remove (l AS List, item AS STRING)
    DIM p AS LONG
    p = List_IndexOf&(l, item)
    IF p >= 0 THEN List_RemoveAt l, p
END SUB

' Position of the first item equal to item; -1 when there is none.
FUNCTION List_IndexOf& (l AS List, item AS STRING)
    DIM h AS LONG, i AS LONG
    List_IndexOf& = -1
    h = Coll_Of&(l, 0)
    IF h = 0 THEN EXIT FUNCTION
    IF Coll_Indexed(h) THEN List_IndexOf& = Coll_Find&(h, item): EXIT FUNCTION
    FOR i = 0 TO Coll_Count(h) - 1
        IF Coll_Item(Coll_SlotAt&(h, i)) = item THEN List_IndexOf& = i: EXIT FUNCTION
    NEXT
END FUNCTION

' -1 when an item equals item (Python "in").
FUNCTION List_Has& (l AS List, item AS STRING)
    List_Has& = (List_IndexOf&(l, item) >= 0)
END FUNCTION

' The items with sep between them (Python sep.join, JS join).
FUNCTION List_Join$ (l AS List, OPTIONAL sep AS STRING = ", ")
    DIM h AS LONG, i AS LONG, r AS STRING
    h = Coll_Of&(l, 0)
    IF h = 0 THEN EXIT FUNCTION
    FOR i = 0 TO Coll_Count(h) - 1
        IF i THEN r = r + sep
        r = r + Coll_Item(Coll_SlotAt&(h, i))
    NEXT
    List_Join$ = r
END FUNCTION

' Replaces the items with the parts of text between seps (Python split).
SUB List_Split (l AS List, text AS STRING, OPTIONAL sep AS STRING = ",")
    DIM p AS LONG, q AS LONG
    List_Clear l
    IF LEN(sep) = 0 THEN
        FOR p = 1 TO LEN(text): List_Add l, MID$(text, p, 1): NEXT
        EXIT SUB
    END IF
    p = 1
    DO
        q = INSTR(p, text, sep)
        IF q = 0 THEN List_Add l, MID$(text, p): EXIT DO
        List_Add l, MID$(text, p, q - p)
        p = q + LEN(sep)
    LOOP
END SUB

' Sorts the items by their bytes (descending when descending is set).
SUB List_Sort (l AS List, OPTIONAL descending AS LONG = 0)
    DIM h AS LONG, n AS LONG, gap AS LONG, i AS LONG, j AS LONG, t AS LONG
    h = Coll_Of&(l, 0)
    IF h = 0 THEN EXIT SUB
    n = Coll_Count(h)
    IF n < 2 THEN EXIT SUB
    REDIM order(0 TO n - 1) AS LONG
    FOR i = 0 TO n - 1: order(i) = Coll_SlotAt&(h, i): NEXT
    gap = n \ 2
    DO WHILE gap > 0
        FOR i = gap TO n - 1
            t = order(i)
            j = i
            DO WHILE j >= gap
                IF descending THEN
                    IF Coll_Item(order(j - gap)) >= Coll_Item(t) THEN EXIT DO
                ELSE
                    IF Coll_Item(order(j - gap)) <= Coll_Item(t) THEN EXIT DO
                END IF
                order(j) = order(j - gap)
                j = j - gap
            LOOP
            order(j) = t
        NEXT
        gap = gap \ 2
    LOOP
    FOR i = 0 TO n - 1: Coll_PutAt h, i, order(i): NEXT
END SUB

' Reverses the order of the items.
SUB List_Reverse (l AS List)
    DIM h AS LONG, i AS LONG, j AS LONG, t AS LONG
    h = Coll_Of&(l, 0)
    IF h = 0 THEN EXIT SUB
    i = 0
    j = Coll_Count(h) - 1
    DO WHILE i < j
        t = Coll_SlotAt&(h, i)
        Coll_PutAt h, i, Coll_SlotAt&(h, j)
        Coll_PutAt h, j, t
        i = i + 1
        j = j - 1
    LOOP
END SUB

' Removes every item.
SUB List_Clear (l AS List)
    DIM h AS LONG, i AS LONG, slot AS LONG
    h = Coll_Of&(l, 0)
    IF h = 0 THEN EXIT SUB
    FOR i = 0 TO Coll_Count(h) - 1
        slot = Coll_SlotAt&(h, i)
        IF Coll_Indexed(h) THEN Coll_IndexDrop h, slot
        Coll_DropItem slot
    NEXT
    Coll_Count(h) = 0
END SUB

' Gives the memory back; the variable, and every copy of it, is then an empty,
' new list.
SUB List_Free (l AS List)
    DIM h AS LONG
    h = Coll_Of&(l, 0)
    IF h = 0 THEN EXIT SUB
    List_Clear l
    Coll_DropBlock Coll_Base(h), Coll_Cap(h)
    Coll_Base(h) = 0
    Coll_Cap(h) = 0
    Coll_Indexed(h) = 0
    Coll_Used(h) = 0
    Coll_Gen(h) = Coll_Gen(h) + 1
    Coll_Count(h) = Coll_FreeHandle
    Coll_FreeHandle = h
    l.Handle = 0
    l.Generation = 0
END SUB

'------------------------------------------------------------------------ Dict

' Sets the value of key (a new key goes at the end; keys keep their order).
SUB Dict_Set (d AS Dict, keyName AS STRING, value AS STRING)
    DIM p AS LONG
    p = Coll_Find&(Coll_IndexedOf&(d.KeyList, -1), keyName)
    IF p >= 0 THEN
        List_Set d.ValueList, p, value
    ELSE
        List_Add d.KeyList, keyName
        List_Add d.ValueList, value
    END IF
END SUB

' Value of key, or fallback when the key is not there (Python get).
FUNCTION Dict_Get$ (d AS Dict, keyName AS STRING, OPTIONAL fallback AS STRING = "")
    DIM h AS LONG, p AS LONG
    Dict_Get$ = fallback
    h = Coll_IndexedOf&(d.KeyList, 0)
    IF h = 0 THEN EXIT FUNCTION
    p = Coll_Find&(h, keyName)
    IF p >= 0 THEN Dict_Get$ = List_Get$(d.ValueList, p)
END FUNCTION

' -1 when key is there (Python "in").
FUNCTION Dict_Has& (d AS Dict, keyName AS STRING)
    DIM h AS LONG
    h = Coll_IndexedOf&(d.KeyList, 0)
    IF h THEN Dict_Has& = (Coll_Find&(h, keyName) >= 0)
END FUNCTION

' Removes key and its value.
SUB Dict_Remove (d AS Dict, keyName AS STRING)
    DIM h AS LONG, p AS LONG
    h = Coll_IndexedOf&(d.KeyList, 0)
    IF h = 0 THEN EXIT SUB
    p = Coll_Find&(h, keyName)
    IF p < 0 THEN EXIT SUB
    List_RemoveAt d.KeyList, p
    List_RemoveAt d.ValueList, p
END SUB

' Number of keys.
FUNCTION Dict_Count& (d AS Dict)
    Dict_Count& = List_Count&(d.KeyList)
END FUNCTION

' Key number index (0-based, in the order they were added).
FUNCTION Dict_Key$ (d AS Dict, index AS LONG)
    Dict_Key$ = List_Get$(d.KeyList, index)
END FUNCTION

' Value number index (0-based, in the order the keys were added).
FUNCTION Dict_Value$ (d AS Dict, index AS LONG)
    Dict_Value$ = List_Get$(d.ValueList, index)
END FUNCTION

' Removes every key.
SUB Dict_Clear (d AS Dict)
    List_Clear d.KeyList
    List_Clear d.ValueList
END SUB

' Gives the memory back.
SUB Dict_Free (d AS Dict)
    List_Free d.KeyList
    List_Free d.ValueList
END SUB

'------------------------------------------------------------------------- Set

' Adds item when it is not there yet.
SUB Set_Add (s AS Set, item AS STRING)
    IF Coll_Find&(Coll_IndexedOf&(s.Items, -1), item) < 0 THEN List_Add s.Items, item
END SUB

' -1 when item is there.
FUNCTION Set_Has& (s AS Set, item AS STRING)
    DIM h AS LONG
    h = Coll_IndexedOf&(s.Items, 0)
    IF h THEN Set_Has& = (Coll_Find&(h, item) >= 0)
END FUNCTION

' Removes item.
SUB Set_Remove (s AS Set, item AS STRING)
    IF Coll_IndexedOf&(s.Items, 0) THEN List_Remove s.Items, item
END SUB

' Number of items.
FUNCTION Set_Count& (s AS Set)
    Set_Count& = List_Count&(s.Items)
END FUNCTION

' The items, in the order they were added, with sep between them.
FUNCTION Set_Join$ (s AS Set, OPTIONAL sep AS STRING = ", ")
    Set_Join$ = List_Join$(s.Items, sep)
END FUNCTION

' Removes every item.
SUB Set_Clear (s AS Set)
    List_Clear s.Items
END SUB

' Gives the memory back.
SUB Set_Free (s AS Set)
    List_Free s.Items
END SUB
