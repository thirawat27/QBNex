$CONSOLE:ONLY
' MKDIR, RMDIR and NAME say what is wrong: 76 for a missing folder, 75 for one that is
' there or has files in it, 53 for a missing file, 58 for a name that is taken
ON ERROR GOTO h
MKDIR "conf_path"
PRINT "mkdir, taken": MKDIR "conf_path"
PRINT "mkdir, no parent": MKDIR "conf_path_no/sub"
PRINT "rmdir, missing": RMDIR "conf_path_no"
OPEN "conf_path/a.txt" FOR OUTPUT AS #1: CLOSE
PRINT "rmdir, not empty": RMDIR "conf_path"
PRINT "name, missing": NAME "conf_path/no.txt" AS "conf_path/b.txt"
PRINT "name, no folder": NAME "conf_path/a.txt" AS "conf_path_no/a.txt"
OPEN "conf_path/b.txt" FOR OUTPUT AS #1: CLOSE
PRINT "name, taken": NAME "conf_path/a.txt" AS "conf_path/b.txt"
KILL "conf_path/*.txt"
PRINT "kill, missing": KILL "conf_path/a.txt"
PRINT "chdir, missing": CHDIR "conf_path_no"
RMDIR "conf_path"
PRINT _DIREXISTS("conf_path")
SYSTEM
h:
PRINT "error"; ERR
RESUME NEXT
