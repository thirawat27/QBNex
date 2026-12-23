'===============================================================================
' QBNex Standard Library - core ('$IMPORT:'core')
'===============================================================================
' LastError is the message of the last library call that failed, for every
' module ("" after a call that can fail and worked; calls that cannot fail leave
' it as it is). Every other module imports this one.
'
' Names in every module: the compiler reads the parameters and local variables
' of a library SUB or FUNCTION as QBNexLib_<name> (StdLib_HideLocals$ in
' compiler/utilities/imports.bas), so they never clash with a SUB, FUNCTION or
' CONST of the program; programs cannot use names that start with QBNexLib_.
' Global names start with the module (Str_, Coll_, Json, ...).
' tests/conformance/cases/stdlib/user_names_beside_library.bas checks it.
'===============================================================================

DIM SHARED Core_ErrorText AS STRING

' Why the last library call failed; "" when it worked.
FUNCTION LastError$ ()
    LastError$ = Core_ErrorText
END FUNCTION

' Sets LastError ("" clears it). For modules that report errors.
SUB Core_SetError (message AS STRING)
    Core_ErrorText = message
END SUB
