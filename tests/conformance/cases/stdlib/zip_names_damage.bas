$CONSOLE:ONLY
'$IMPORT:'zip'
' Names Zip_Extract would refuse are refused when writing; a damaged member leaves no file.
DIM names AS List
z$ = "zip_names_test.zip"
h& = Zip_Create&(z$)
Zip_Write h&, "ok.txt", "one": PRINT "["; LastError$; "]"
Zip_Write h&, "ok.txt", "two": PRINT LastError$
Zip_Write h&, "", "x": PRINT LastError$
Zip_Write h&, "../up.txt", "x": PRINT LastError$
Zip_AddFile h&, "a\..\..\b", z$: PRINT LastError$
Zip_AddFolder h&, "..": PRINT LastError$
Zip_Write h&, "bad.txt", "a text that is damaged below"
Zip_Close h&: PRINT "["; LastError$; "]"
Zip_List z$, names: PRINT names.Count; names.Join$("|")
' another CRC in both headers of bad.txt
OPEN z$ FOR BINARY AS #1
d$ = SPACE$(LOF(1)): GET #1, 1, d$
p& = INSTR(d$, "bad.txt"): MID$(d$, p& - 16, 1) = CHR$(ASC(d$, p& - 16) XOR 1)
q& = INSTR(p& + 1, d$, "bad.txt"): MID$(d$, q& - 30, 1) = CHR$(ASC(d$, q& - 30) XOR 1)
PUT #1, 1, d$: CLOSE #1
Zip_Extract z$, "zip_names_out"
PRINT (INSTR(LastError$, "bad.txt") > 0); _FILEEXISTS("zip_names_out/ok.txt"); _FILEEXISTS("zip_names_out/bad.txt")
KILL z$: KILL "zip_names_out/ok.txt": RMDIR "zip_names_out"
SYSTEM
