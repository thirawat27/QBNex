'===============================================================================
' QBNex Standard Library - core ('$IMPORT:'core')
'===============================================================================
' LastError is the message of the last library call that failed, for every
' module ("" after a call that worked). Every other module imports this one.
'
' Naming rule for every module: a variable inside a SUB or FUNCTION may not
' share its name with any SUB, FUNCTION or CONST of the program, so every
' parameter and local variable of the library starts with "lib" (libText,
' libI). Global names start with the module (Str_, Coll_, Json, ...).
' tests/conformance/cases/stdlib/user_names_beside_library.bas checks it.
'===============================================================================

DIM SHARED Core_ErrorText AS STRING

' Why the last library call failed; "" when it worked.
FUNCTION LastError$ ()
    LastError$ = Core_ErrorText
END FUNCTION

' Sets LastError ("" clears it). For modules that report errors.
SUB Core_SetError (libMessage AS STRING)
    Core_ErrorText = libMessage
END SUB
