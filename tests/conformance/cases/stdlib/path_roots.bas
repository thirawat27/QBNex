$CONSOLE:ONLY
'$IMPORT:'path'
' The folder of a file in the root of a drive is the root, and a name joined to a bare
' network share becomes a file of that share (Windows).
IF Path_Sep$ = "\" THEN
    ok% = (Path_Dir$("C:\a.txt") = "C:\") AND (Path_Dir$("C:/a.txt") = "C:\") AND (Path_Dir$("C:\\a.txt") = "C:\")
    PRINT ok%; (Path_Join$(Path_Dir$("C:\a.txt"), "b.txt") = "C:\b.txt"); (Path_Dir$("C:\d\a.txt") = "C:\d")
    ok% = (Path_Join$("\\srv\pub", "x") = "\\srv\pub\x") AND (Path_Join$("\\srv\pub\", "x") = "\\srv\pub\x")
    PRINT ok%; (Path_Join$(Path_Dir$("//srv/pub/a.txt"), "b.txt") = "\\srv\pub\b.txt"); (Path_Join$("C:", "x") = "C:x")
ELSE
    PRINT (Path_Dir$("/a.txt") = "/"); (Path_Join$(Path_Dir$("/a.txt"), "b.txt") = "/b.txt"); (Path_Dir$("/d/a.txt") = "/d")
    PRINT (Path_Join$("/srv/pub", "x") = "/srv/pub/x"); (Path_Dir$("C:/a.txt") = "C:"); (Path_Join$("C:", "x") = "C:/x")
END IF
' doubled separators count as one
PRINT (Path_Dir$("a//b") = "a"); (Path_Dir$("a///b") = "a"); (Path_Base$(Path_Dir$("x/a//b")) = "a"); (Path_Dir$("//b") = Path_Sep$ OR Path_Sep$ = "\")
SYSTEM
