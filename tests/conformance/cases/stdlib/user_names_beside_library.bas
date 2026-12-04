$CONSOLE:ONLY
'$IMPORT:'qbnex'
' A program may name its own SUBs, FUNCTIONs and CONSTs like the parameters
' and local variables inside the library (count, text, index, p, q, ...):
' the library's own names never collide with them.
CONST sep = "|"
CONST port = 8080
DIM words AS List
words.Split "pear,fig,apple"
words.Sort
PRINT words.Join(sep); count(words); " "; text$("a-b")
PRINT Str_Replace("a-b-c", "-", "+"); " "; Str_PadLeft("7", 3, "0"); " "; Str_Repeat("ab", 2)
DIM u AS Url
u.Parse "http://example.com:81/p?q=1"
PRINT u.port; port; " "; u.Query("q"); " "; index(3)
j = Json_Parse("{" + CHR$(34) + "n" + CHR$(34) + ":[1,2,3]}")
PRINT Json_Count(j, "n"); Json_Num(j, "n[2]")
PRINT Regex_Replace("\d", "a1b2", "#"); " "; Path_Ext("x/y.txt"); " "; Date_Iso(0)
p: q
SYSTEM

FUNCTION count (l AS List)
    count = l.Count
END FUNCTION

FUNCTION text$ (s AS STRING)
    text$ = UCASE$(s)
END FUNCTION

FUNCTION index (n)
    index = n * 2
END FUNCTION

SUB p
    PRINT "sub p";
END SUB

SUB q
    PRINT " sub q"
END SUB
