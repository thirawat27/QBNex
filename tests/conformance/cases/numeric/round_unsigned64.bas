$CONSOLE:ONLY
' _ROUND of an _UNSIGNED _INTEGER64 is the number itself, also above the largest _INTEGER64.
a~&& = 18446744073709551615~&&: b~&& = 7
PRINT _ROUND(a~&&); _ROUND(b~&&); _ROUND(a~&&) = a~&&; _ROUND(a~&&) \ 2; _ROUND(2.5); _ROUND(-3)
c~&& = _ROUND(a~&&): PRINT c~&&
SYSTEM
