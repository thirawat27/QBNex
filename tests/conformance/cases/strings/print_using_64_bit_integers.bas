$CONSOLE:ONLY
' every digit of _INTEGER64 and _UNSIGNED _INTEGER64 (a DOUBLE has room for 53 bits)
f$ = STRING$(20, "#")
u~&& = 18446744073709551615~&&
i&& = 9223372036854775807
PRINT USING f$; u~&&
PRINT USING f$; i&&; -i&&; -i&& - 1
PRINT USING "+" + f$ + ".##"; 9007199254740993&&
PRINT USING "###,###,###,###,###,###,###"; u~&&
PRINT USING "[###] [**##] [$$###] [###-]"; -5&&; 7&&; 12~&&; -3&&
PRINT USING "##.##^^^^"; u~&&; i&&
SYSTEM
