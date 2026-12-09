$CONSOLE:ONLY
' A $IMPORT indented with a tab, after the program's SUBs, is hoisted like any
' other: the module's DIM SHARED and CONST still belong to the main module.
Hello
o% = Json_Object
Json_SetNum o%, "n", 1
PRINT Json_Stringify$(o%)
SYSTEM

SUB Hello
    PRINT "hello"
END SUB

	'$IMPORT:'json'
