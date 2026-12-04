$CONSOLE:ONLY
' Inventory: json. Parses a stock list, reports totals and low stock, then
' builds a new JSON document (an order) and prints it indented.
'$IMPORT:'json'
'$IMPORT:'strings'

q$ = CHR$(34)
text$ = "{'shop': 'Corner Store', 'currency': 'THB', 'items': [" + _
        "{'sku': 'A100', 'name': 'Rice 5 kg', 'price': 189.5, 'stock': 12, 'tags': ['food']}," + _
        "{'sku': 'B200', 'name': 'Fish sauce', 'price': 35, 'stock': 3, 'tags': ['food', 'sauce']}," + _
        "{'sku': 'C300', 'name': 'Soap', 'price': 22.75, 'stock': 0, 'tags': []}," + _
        "{'sku': 'D400', 'name': 'Notebook', 'price': 15, 'stock': 40, 'tags': ['office']}]}"
text$ = Str_Replace(text$, "'", q$)

root = Json_Parse(text$)
IF root = 0 THEN PRINT "parse error: "; LastError; " at byte"; Json_ErrorPos: SYSTEM

n = Json_Count(root, "items")
PRINT Json_Str(root, "shop"); ":"; n; "products"
PRINT Str_Repeat("=", 48)
PRINT "SKU   Name          Price   Stock   Value   Tags"
total# = 0
FOR i = 0 TO n - 1
    p$ = "items[" + LTRIM$(STR$(i)) + "]"
    price# = Json_Num(root, p$ + ".price")
    stock = Json_Num(root, p$ + ".stock")
    tags$ = ""
    FOR t = 0 TO Json_Count(root, p$ + ".tags") - 1
        IF t > 0 THEN tags$ = tags$ + ","
        tags$ = tags$ + Json_Str(root, p$ + ".tags." + LTRIM$(STR$(t)))
    NEXT
    PRINT USING "\  \  \          \ ####.## #####  #####.##  &"; Json_Str(root, p$ + ".sku"); Json_Str(root, p$ + ".name"); price#; stock; price# * stock; tags$
    total# = total# + price# * stock
NEXT
PRINT Str_Repeat("=", 48)
PRINT USING "Stock value: #####.## &"; total#; Json_Str(root, "currency")

' Build an order for everything with fewer than 5 in stock.
order = Json_Object
Json_SetStr order, "to", "Supplier Co."
Json_SetBool order, "urgent", -1
lines = Json_Array
FOR i = 0 TO n - 1
    p$ = "items[" + LTRIM$(STR$(i)) + "]"
    IF Json_Num(root, p$ + ".stock") < 5 THEN
        l = Json_Object
        Json_SetStr l, "sku", Json_Str(root, p$ + ".sku")
        Json_SetNum l, "quantity", 20 - Json_Num(root, p$ + ".stock")
        Json_Push lines, l
    END IF
NEXT
Json_Set order, "lines", lines
Json_SetNull order, "note"
PRINT
PRINT "Reorder:"
PRINT Json_Stringify(order, 2)

' Round trip: the text parses back to the same document.
again = Json_Parse(Json_Stringify(order))
PRINT
PRINT "Round trip lines:"; Json_Count(again, "lines"); "  first sku: "; Json_Str(again, "lines[0].sku")
Json_FreeAll
SYSTEM
