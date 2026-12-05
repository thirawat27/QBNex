$CONSOLE:ONLY
ON ERROR GOTO trap
' a file the page put into the file system
OPEN "data\seed.txt" FOR INPUT AS #1
LINE INPUT #1, a$
PRINT "seed: "; a$; LOF(1)
CLOSE #1
' write, append, read back
OPEN "out.txt" FOR OUTPUT AS #1
PRINT #1, "one"
WRITE #1, "two", 3
CLOSE #1
OPEN "out.txt" FOR APPEND AS #1
PRINT #1, "four"
CLOSE #1
OPEN "out.txt" FOR INPUT AS #1
DO WHILE NOT EOF(1)
    LINE INPUT #1, l$
    PRINT "line: "; l$
LOOP
CLOSE #1
OPEN "out.txt" FOR INPUT AS #1
INPUT #1, a$
INPUT #1, b$, n
PRINT "input: "; a$; " "; b$; n
CLOSE #1
' BINARY: PUT, SEEK, GET
OPEN "b.bin" FOR BINARY AS #2
x$ = "ABCDEFGH": PUT #2, 1, x$
SEEK #2, 3: y$ = SPACE$(2): GET #2, , y$
PRINT "binary: "; y$; LOF(2); SEEK(2)
CLOSE #2
' RANDOM records
TYPE rec
    n AS INTEGER
    s AS STRING * 4
END TYPE
DIM r AS rec
OPEN "r.dat" FOR RANDOM AS #3 LEN = LEN(r)
FOR i = 1 TO 3: r.n = i * 10: r.s = "r" + LTRIM$(STR$(i)): PUT #3, i, r: NEXT
GET #3, 2, r
PRINT "random: "; r.n; r.s; LOF(3)
CLOSE #3
' folders
MKDIR "saves"
CHDIR "saves"
OPEN "game.sav" FOR OUTPUT AS #1: PRINT #1, "level 3": CLOSE #1
PRINT "cwd ends: "; RIGHT$(_CWD$, 5)
CHDIR ".."
PRINT "exists: "; _FILEEXISTS("saves\game.sav"); _DIREXISTS("saves"); _FILEEXISTS("nope"); _DIREXISTS("out.txt")
NAME "b.bin" AS "c.bin"
PRINT "renamed: "; _FILEEXISTS("b.bin"); _FILEEXISTS("c.bin")
KILL "c.bin"
PRINT "killed: "; _FILEEXISTS("c.bin")
' errors
e = 0: OPEN "missing.txt" FOR INPUT AS #1: PRINT "open missing"; e
e = 0: OPEN "nodir\x.txt" FOR OUTPUT AS #1: PRINT "open no folder"; e
e = 0: KILL "missing.txt": PRINT "kill missing"; e
e = 0: MKDIR "saves": PRINT "mkdir twice"; e
e = 0: RMDIR "saves": PRINT "rmdir full"; e
e = 0: CHDIR "nowhere": PRINT "chdir missing"; e
e = 0: NAME "out.txt" AS "r.dat": PRINT "name taken"; e
e = 0: NAME "gone.txt" AS "x.txt": PRINT "name missing"; e
e = 0: OPEN "saves" FOR INPUT AS #1: PRINT "open folder"; e
e = 0: PRINT #9, "x": PRINT "bad number"; e
e = 0: OPEN "out.txt" FOR INPUT AS #1: OPEN "r.dat" FOR INPUT AS #1: PRINT "already open"; e: CLOSE #1
OPEN "out.txt" FOR INPUT AS #1
e = 0: FOR i = 1 TO 4: LINE INPUT #1, a$: NEXT: PRINT "past end"; e
CLOSE #1
KILL "saves\*.sav"
RMDIR "saves"
PRINT "cleaned: "; _DIREXISTS("saves")
PRINT "files:"
FILES "*.txt"
PRINT
PRINT "done"
END
trap:
e = ERR
RESUME NEXT
