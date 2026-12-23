$CONSOLE:ONLY
'$IMPORT:'regex'
'$IMPORT:'utf8'
' An empty match never falls inside a character, so text stays valid UTF-8.
DIM l AS List
r$ = Regex_Replace$("x*", "กขx", "-")
PRINT r$; " "; Utf8_IsValid&(r$); " "; Regex_Replace$("x*", "กข", "-", -1); " "; Regex_Replace$("\s*", "ก ข", "")
Regex_Split "", "กข", l: PRINT l.Count; l.Join$("|")
Regex_FindAll "", "กข", l: PRINT l.Count;
Regex_FindAll "\d*", "ก12ข", l: PRINT l.Count; l.Join$("|")
m$ = Regex_Find$("\d*", "ก1", 2): PRINT Regex_Pos&; m$
' other bytes: one match before each, as in text of one byte per character
Regex_FindAll "", CHR$(161) + CHR$(162), l: PRINT l.Count
SYSTEM
