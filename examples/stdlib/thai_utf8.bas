$CONSOLE:ONLY
' Thai and other UTF-8 text: utf8. Counts characters (not bytes), cuts text
' by character, changes case, normalizes accents and draws a DOS box.
'$IMPORT:'utf8'
'$IMPORT:'strings'

DIM words(1 TO 4) AS STRING
words(1) = "สวัสดีครับ"
words(2) = "ภาษาเบสิก"
words(3) = "Größe"
words(4) = "naïve café"
PRINT "Text           bytes chars  first 3   last 2   upper"
FOR i = 1 TO 4
    w$ = words(i)
    PRINT w$; SPACE$(14 - Utf8_Len(w$)); Str_PadLeft(LTRIM$(STR$(LEN(w$))), 5); Str_PadLeft(LTRIM$(STR$(Utf8_Len(w$))), 6); "  ";
    PRINT Utf8_Left(w$, 3); SPACE$(10 - Utf8_Len(Utf8_Left(w$, 3))); Utf8_Right(w$, 2); SPACE$(9 - Utf8_Len(Utf8_Right(w$, 2))); Utf8_Upper(w$)
NEXT

' Code points.
PRINT
s$ = words(1)
PRINT "Code points of "; s$; ":"
FOR i = 1 TO Utf8_Len(s$)
    PRINT USING " U+&"; HEX$(Utf8_Asc(s$, i));
NEXT
PRINT
PRINT "Baht sign "; Utf8_Chr(&HE3F); ", Thai digit seven "; Utf8_Chr(&HE57); ", smile "; Utf8_Chr(&H263A)

' The same letter in two forms: precomposed é, and e + combining accent.
a$ = Utf8_Chr(233): b$ = "e" + Utf8_Chr(769)
PRINT
PRINT "Equal as bytes:"; a$ = b$; " after NFC:"; Utf8_Normalize(a$) = Utf8_Normalize(b$)
PRINT "NFD length:"; LEN(Utf8_Normalize(a$, "NFD")); " NFC length:"; LEN(Utf8_Normalize(b$))
PRINT "Lower: "; Utf8_Lower("ÀÉÎÕÜ ΣΟΦΊΑ")

' Bad bytes are kept and counted one each.
bad$ = "ok" + CHR$(255) + "ok"
PRINT "Valid:"; Utf8_IsValid(words(1)); Utf8_IsValid(bad$); "  chars in bad text:"; Utf8_Len(bad$)

' CP437 (DOS) box drawing to UTF-8.
title$ = " QBNex "
top$ = CHR$(201) + STRING$(12, 205) + CHR$(187)
side$ = CHR$(186) + "   " + title$ + "  " + CHR$(186)
bot$ = CHR$(200) + STRING$(12, 205) + CHR$(188)
PRINT
PRINT Utf8_FromCp437(top$)
PRINT Utf8_FromCp437(side$)
PRINT Utf8_FromCp437(bot$)
PRINT "Back to CP437 the same:"; Utf8_ToCp437(Utf8_FromCp437(top$)) = top$
SYSTEM
