$CONSOLE:ONLY
' Module code after the first SUB may leave out OPTIONAL arguments of a function that is
' declared later, as those of an imported module are.
'$IMPORT:'json'
SUB T
END SUB
o% = Json_Object
PRINT Json_Stringify(o%)
SYSTEM
