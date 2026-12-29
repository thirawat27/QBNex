$CONSOLE:ONLY
' A URL can be parsed from one of its own fields.
'$IMPORT:'url'
DIM u AS Url
u.Parse "http://h/a/b?x=1"
u.Parse u.pathname
PRINT "["; u.pathname; "]["; u.href; "]["; u.host; "]"
