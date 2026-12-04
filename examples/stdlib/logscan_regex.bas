$CONSOLE:ONLY
' Log scanner: regex, collections and datetime. Pulls the time, level, user
' and duration out of web server log lines, then summarises them.
'$IMPORT:'regex'
'$IMPORT:'collections'
'$IMPORT:'datetime'
'$IMPORT:'strings'

DIM logLines(1 TO 8) AS STRING
logLines(1) = "2024-06-01T09:00:12Z INFO  user=ann  GET /home 200 12ms"
logLines(2) = "2024-06-01T09:00:15Z INFO  user=bob  GET /search?q=rice 200 85ms"
logLines(3) = "2024-06-01T09:01:02Z WARN  user=ann  GET /cart 404 3ms"
logLines(4) = "2024-06-01T09:02:40Z ERROR user=carl POST /pay 500 1203ms"
logLines(5) = "2024-06-01T09:03:05Z INFO  user=bob  POST /cart 201 40ms"
logLines(6) = "2024-06-01T09:04:44Z ERROR user=bob  POST /pay 502 2210ms"
logLines(7) = "garbage line that does not match"
logLines(8) = "2024-06-01T09:05:59Z INFO  user=ann  GET /home 200 9ms"

pat$ = "^(?<when>\S+)\s+(?<level>[A-Z]+)\s+user=(?<user>\w+)\s+(?<method>GET|POST)\s+(?<path>\S+)\s+(?<status>\d{3})\s+(?<ms>\d+)ms$"

DIM levels AS Dict, users AS Set, slow AS List
first# = 0: last# = 0: totalMs = 0: good = 0
FOR i = 1 TO 8
    IF Regex_Find(pat$, logLines(i)) = "" THEN
        PRINT "skipped line"; i; ": "; logLines(i)
        _CONTINUE
    END IF
    good = good + 1
    t# = Date_Parse(Regex_Group(1))
    IF first# = 0 THEN first# = t#
    last# = t#
    lv$ = Regex_Group(2)
    levels.Set lv$, STR$(VAL(levels.Get(lv$, "0")) + 1)
    users.Add Regex_Group(3)
    ms = VAL(Regex_Group(7))
    totalMs = totalMs + ms
    IF ms > 1000 THEN slow.Add Date_Format(t#, "%H:%M:%S") + " " + Regex_Group(4) + " " + Regex_Group(5) + " (" + Regex_Group(6) + ", " + LTRIM$(STR$(ms)) + " ms)"
NEXT

PRINT
PRINT good; "requests from"; users.Count; "users ("; users.Join(", "); ")"
PRINT "Time span:"; INT((last# - first#) / 1000); "seconds, from "; Date_Format(first#, "%H:%M:%S"); " to "; Date_Format(last#, "%H:%M:%S")
PRINT "Average time:"; INT(totalMs / good); "ms"
FOR i = 0 TO levels.Count - 1
    PRINT "  "; Str_PadRight(levels.Key(i), 6); levels.Value(i)
NEXT
PRINT "Slow requests:"
FOR i = 0 TO slow.Count - 1: PRINT "  "; slow.Get(i): NEXT

' Replace with named groups: hide the user names.
PRINT
PRINT Regex_Replace("user=(?<name>\w)\w*", logLines(4), "user=${name}***")

' Every number in a line, and a split on spaces.
DIM nums AS List
Regex_FindAll "\d+", logLines(2), nums
PRINT "Numbers: "; nums.Join(" ")
Regex_Split "\s+", logLines(5), nums
PRINT "Fields:"; nums.Count; "-> "; nums.Join(" | ")

' A bad pattern reports why.
ok = Regex_Test("(unclosed", "x")
msg$ = Regex_Replace("\s+", LastError, " ")    ' the message spans several lines
PRINT "Bad pattern:"; ok; "["; msg$; "]"
SYSTEM
