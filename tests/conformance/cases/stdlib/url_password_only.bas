$CONSOLE:ONLY
'$IMPORT:'url'
' A URL may hold a password without a user name (redis://:secret@host): it stays there.
DIM u AS Url
u.Parse "redis://:pw@h:6379/0"
PRINT "["; u.username; "] ["; u.password; "] "; u.Format$
u.SetQuery "a", "1"
PRINT u.href
PRINT Url_Resolve$("redis://:pw@h:6379/0", "1"); " "; Url_Resolve$("http://u@h/a", "b"); " "; Url_Resolve$("http://u:p@h/a", "/b")
u.Parse "http://h/x"
PRINT u.Format$
SYSTEM
