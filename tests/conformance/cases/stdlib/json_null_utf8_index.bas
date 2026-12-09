$CONSOLE:ONLY
'$IMPORT:'json'
' Infinities and NaN are written as null; a byte that is not valid UTF-8 is written as
' \ufffd (valid sequences are kept); members and elements are found without walking
' the ones before them.
o% = Json_Object
Json_SetNum o%, "a", CVD(MKL$(0) + MKL$(&H7FF00000))
Json_SetNum o%, "b", CVD(MKL$(0) + MKL$(&HFFF00000))
Json_SetNum o%, "c", 1.5
Json_SetStr o%, "s", CHR$(200) + "x" + CHR$(195) + CHR$(169) + CHR$(237) + CHR$(160) + CHR$(128)
t$ = Json_Stringify$(o%)
PRINT LEFT$(t$, 33)
PRINT INSTR(t$, "\ufffdx" + CHR$(195) + CHR$(169) + "\ufffd\ufffd\ufffd") > 0
big% = Json_Object
arr% = Json_Array
FOR i = 1 TO 3000
    Json_SetNum big%, "m" + LTRIM$(STR$(i)), i
    Json_PushNum arr%, i * 2
NEXT
sum# = 0
FOR i = 1 TO 3000
    sum# = sum# + Json_Num#(big%, "m" + LTRIM$(STR$(i)))
NEXT
PRINT sum#;
sum# = 0
FOR i = 0 TO 2999
    sum# = sum# + Json_Num#(arr%, LTRIM$(STR$(i)))
NEXT
PRINT sum#; Json_Num#(arr%, "10"); Json_Num#(arr%, "2"); Json_Count%(big%)
Json_SetNum big%, "m2", -1
Json_Remove big%, "m1"
PRINT Json_Num#(big%, "m2"); Json_Has%(big%, "m1"); Json_Count%(big%); Json_Key$(big%, 0)
SYSTEM