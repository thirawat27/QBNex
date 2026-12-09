$CONSOLE:ONLY
'$IMPORT:'path'
'$IMPORT:'url'
' Path_Join as os.path.join: a part from the root replaces what came before (keeping a
' Windows drive), and on Windows a part with another drive replaces it too.
' Url_FromPath: relative paths start at the current folder, and every byte outside the
' characters a URL path may hold is percent-encoded.
s$ = Path_Sep$
PRINT Path_Join$("a", s$ + "b") = s$ + "b"; Path_Join$("a", "b", s$ + "c", "d") = s$ + "c" + s$ + "d"
IF s$ = "\" THEN
    ok% = (Path_Join$("C:\x", "D:y") = "D:y") AND (Path_Join$("C:\x", "\y") = "C:\y") AND (Path_Join$("C:", "y") = "C:y")
    ok% = ok% AND (Path_Join$("c:\x", "C:y") = "c:\x\y") AND (Path_Join$("\\srv\share\a", "\b") = "\\srv\share\b")
ELSE
    ok% = (Path_Join$("C:x", "y") = "C:x/y")
END IF
PRINT ok%
PRINT Url_FromPath$("/a b/" + CHR$(195) + CHR$(169) + "#?%[]'.txt")
PRINT Url_FromPath$("rel/x.txt") = Url_FromPath$(_CWD$ + "/rel/x.txt"); Url_FromPath$("./x/../y") = Url_FromPath$(_CWD$ + "/y")
PRINT Url_FromPath$("\\srv\share\x y"); " "; Url_ToPath$("file://srv/share/x%20y")
PRINT Url_FromPath$("C:\dir\f.txt"); " "; Url_ToPath$(Url_FromPath$("/usr/a b"))
SYSTEM