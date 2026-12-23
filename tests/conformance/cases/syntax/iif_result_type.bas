$CONSOLE:ONLY
' _IIF gives a type that holds both values: _UNSIGNED _INTEGER64 keeps its largest values and
' two SINGLE values stay SINGLE.
a~&& = 18446744073709551615~&&: b~&& = 1: c~% = 3
s! = .1: t! = 2.5: d# = .1
PRINT _IIF(1, a~&&, b~&&); _IIF(0, a~&&, b~&&); _IIF(1, a~&&, c~%); _IIF(1, a~&&, b~&&) > 5
PRINT _IIF(1, s!, t!); _IIF(1, s!, t!) = s!; _IIF(1, d#, s!); _IIF(1, VAL("1.5"), 2); _IIF(0, 1.5, 3)
PRINT _IIF(1, 5, 7) \ 2; _IIF(1, 4000000000, 1); _IIF(1, c~%, -1); LEN(_TOSTR$(_IIF(1, s!, t!)))
SYSTEM
