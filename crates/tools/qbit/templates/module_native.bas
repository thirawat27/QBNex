'===============================================================================
' {{name}} ('$IMPORT:'{{module}}')
'===============================================================================
' Say here what the package does, in a few lines, with a short example. Every
' FUNCTION and SUB of this file is there for a program that has
' '$IMPORT:'{{module}}'. Start their names with {{prefix}}_ so they do not meet
' the names of other packages.
'
'   PRINT {{prefix}}_Add&(2, 3)               5
'
' The work is done by the package's native library, qb_{{lib}} (src/lib.rs),
' which qbit installs next to this file for the computer it runs on.
'===============================================================================

DECLARE DYNAMIC LIBRARY "qb_{{lib}}"
    FUNCTION qb_{{lib}}_abi& ()
    FUNCTION qb_{{lib}}_add& (BYVAL a AS LONG, BYVAL b AS LONG)
END DECLARE

' a + b, added by the native library. Replace it with the package's own
' functions, each with a comment like this one above it: the editor shows it as
' the function's help.
FUNCTION {{prefix}}_Add& (a AS LONG, b AS LONG)
    {{prefix}}_Add& = qb_{{lib}}_add&(a, b)
END FUNCTION
