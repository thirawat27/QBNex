$CONSOLE:ONLY
' A tour of the whole standard library with one import: every module in a
' few lines. Each of the other programs in this folder goes deeper into one
' or two modules.
'$IMPORT:'qbnex'

Title "strings"
PRINT "["; Str_Trim("  padded  "); "] "; Str_PadLeft("42", 6, "0"); " "; Str_Replace("a.b.c", ".", "/"); " "; Str_Repeat("=-", 4)

Title "collections"
DIM l AS List: l.Split "kiwi,apple,fig": l.Sort
DIM d AS Dict: d.Set "apple", "red": d.Set "kiwi", "green"
DIM s AS Set: s.Add "a": s.Add "b": s.Add "a"
PRINT l.Join(" < "); " | kiwi is "; d.Get("kiwi"); " | set of"; s.Count

Title "json"
j = Json_Parse("{" + Quote("lang") + ":" + Quote("BASIC") + "," + Quote("since") + ":1964," + Quote("dialects") + ":[" + Quote("QBasic") + "," + Quote("QB64") + "," + Quote("QBNex") + "]}")
PRINT Json_Str(j, "lang"); " since"; Json_Num(j, "since"); "; latest: "; Json_Str(j, "dialects[2]")
Json_PushStr Json_Get(j, "dialects"), "yours?"
PRINT Json_Stringify(j)

Title "url"
DIM u AS Url: u.Parse "https://example.com:8443/docs/?page=2#intro"
PRINT u.hostname; u.port; " page="; u.Query("page"); " -> "; Url_Resolve(u.href, "../img/a.png")

Title "path"
p$ = Path_Join("games", "space", "ship.png")
PRINT p$; " | dir "; Path_Dir(p$); " | stem "; Path_Stem(p$); " | ext "; Path_Ext(p$)

Title "csv"
DIM row AS List: Csv_Parse row, "id," + Quote("Smith, Ann") + ",42"
PRINT row.Count; "cells, second = "; row.Get(1); " | back: "; Csv_Row(row)

Title "math"
PRINT Math_Clamp(130, 0, 100); Math_Lerp(10, 20, .5); USING " ##.####"; Math_Pi

Title "sys"
PRINT Sys_Platform; " | 64-bit:"; Sys_Is64Bit; " | args:"; Sys_ArgCount

Title "result"
DIM r AS Result: Divide 1, 0, r
IF r.Failed THEN PRINT "failed: "; r.Message
Divide 1, 4, r: PRINT "ok: "; r.Value

Title "regex"
PRINT Regex_Replace("(\w+)@(\w+)\.org", "mail ann@qbnex.org now", "$2 user $1")

Title "hash"
PRINT "sha256(abc) = "; LEFT$(Hash_Sha256("abc"), 16); "... base64 = "; Base64_Encode("QBNex")

Title "zip"
z& = Zip_Create("tour.zip"): Zip_Write z&, "hi.txt", "hello from a zip": Zip_Close z&
PRINT Zip_Read("tour.zip", "hi.txt"): KILL "tour.zip"

Title "utf8"
t$ = "ภาษา BASIC"
PRINT t$; ":"; LEN(t$); "bytes,"; Utf8_Len(t$); "characters, last 5 = "; Utf8_Right(t$, 5)

Title "datetime"
t# = Date_Make(1964, 5, 1, 4)
PRINT "BASIC first ran on "; Date_Format(t#, "%A %d %B %Y"); ","; INT(Date_DiffDays(Date_Make(2025, 5, 1), t#) / 365.25); "years before 2025"

Title "http"
PRINT "see weather_http.bas (needs internet)"
SYSTEM

SUB Title (label AS STRING)
    PRINT: PRINT "== "; label; " "; STRING$(30 - LEN(label), "=")
END SUB

FUNCTION Quote$ (text AS STRING)
    Quote$ = CHR$(34) + text + CHR$(34)
END FUNCTION

SUB Divide (a AS DOUBLE, b AS DOUBLE, r AS Result)
    IF b = 0 THEN r.Fail "division by zero", 11: EXIT SUB
    r.Ok LTRIM$(STR$(a / b))
END SUB
