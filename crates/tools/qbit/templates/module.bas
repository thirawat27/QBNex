'===============================================================================
' {{name}} ('$IMPORT:'{{module}}')
'===============================================================================
' Say here what the package does, in a few lines, with a short example. Every
' FUNCTION and SUB of this file is there for a program that has
' '$IMPORT:'{{module}}'. Start their names with {{prefix}}_ so they do not meet
' the names of other packages.
'
'   PRINT {{prefix}}_Greet$("world")          Hello, world!
'===============================================================================

' A greeting for who. Replace it with the package's own functions, each with a
' comment like this one above it: the editor shows it as the function's help.
FUNCTION {{prefix}}_Greet$ (who AS STRING)
    {{prefix}}_Greet$ = "Hello, " + who + "!"
END FUNCTION
