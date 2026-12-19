'$IMPORT:'url'
$CONSOLE:ONLY
' query parameters that are many, repeated, empty or encoded; text with CR in it
DIM u AS Url
u.Parse "http://h/p?a=1&&b=2&a=3&%61=4&c+d=5&e%2=6&=7&f": PRINT u.queryCount; u.Query("a"); u.Query("c d"); u.Query("e%2"); "|"; u.Query(""); "|"; u.Query("f"); "|"; u.Query("zz")
u.SetQuery "a", "x y&z": PRINT u.search; u.queryCount
u.SetQuery "c d", "": PRINT u.search: u.SetQuery "", "e": PRINT u.search: u.SetQuery "new" + CHR$(13) + "k", "v" + CHR$(10): PRINT u.href
u.Parse "http://h/?": PRINT u.queryCount; "["; u.search; "]": u.SetQuery "q", "1": PRINT u.Format
u.Parse "http://h/?" + "a" + CHR$(13) + "b=1&c=2": u.SetQuery "c", "3": PRINT u.search
u.Parse "http://h/": FOR i& = 1 TO 300: u.SetQuery "k" + LTRIM$(STR$(i&)), STR$(i&): NEXT
PRINT u.queryCount; u.Query("k1"); u.Query("k300"); LEN(u.href): u.SetQuery "k150", "!": PRINT u.Query("k150"); u.queryCount
p$ = "/a/./b/../c/.": PRINT UrlNormalizePath$(p$); " "; UrlNormalizePath$("../x/.."); " "; UrlNormalizePath$("a/../../b/."); " "; UrlNormalizePath$(".."); "|"; UrlNormalizePath$("/..")
p$ = "": FOR i& = 1 TO 5000: p$ = p$ + "/a/..": NEXT: PRINT UrlNormalizePath$(p$ + "/end")
s$ = STRING$(20000, "&") + "a": PRINT LEN(Url_Encode$(s$)); Url_Decode$(Url_Encode$(s$)) = s$
SYSTEM
