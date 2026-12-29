$CONSOLE:ONLY
' Zeros at the start of a JSON exponent say nothing about its size.
'$IMPORT:'json'
r = Json_Parse("[1e0000000001, 1E+0000000002, 12.50E-00000000001, 1e-0000000400, 0e0000000009, 1e0000000999]")
FOR i = 0 TO 5
    PRINT Json_Num(r, "[" + LTRIM$(STR$(i)) + "]");
NEXT
PRINT
