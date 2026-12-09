' An example of the {{name}} package. In this folder, build the native library,
' put it where package.toml says, install the package and run the example (see
' README.md, "Try it"):
'
'   qbit install .
'   qb run examples/hello.bas

'$IMPORT:'{{module}}'

PRINT "2 + 3 ="; {{prefix}}_Add&(2, 3)
