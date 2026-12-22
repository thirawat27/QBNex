'LEN, INKEY$, STR$, case and trimming, LPRINT (part of subs_functions.bas)

clearid
id.n = "Asc"
id.subfunc = 1
id.callname = "qbs_asc"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "ASC(text$[, position%])"
regid

clearid
id.n = qbnexprefix$ + "IIf" 'special case in evaluatefunc (only the chosen value is evaluated)
id.subfunc = 1
id.callname = "func__iif"
id.args = 3
id.arg = MKL$(-1) + MKL$(-1) + MKL$(-1)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_IIF(condition, valueIfTrue, valueIfFalse)"
regid

clearid
id.n = qbnexprefix$ + "ToStr" 'special case in evaluatefunc (string interpolation)
id.musthave = "$"
id.subfunc = 1
id.callname = "func__tostr"
id.args = 1
id.arg = MKL$(-1)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "_TOSTR$(value)"
regid
clearid
id.n = "Len"
id.subfunc = 1
id.callname = "" 'callname is not used
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER) 'note: LEN is a special case, any input is actually accepted
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "LEN(literalTextOrVariable$)"
regid

clearid
id.n = "InKey"
id.musthave = "$"
id.subfunc = 1
id.callname = "qbs_inkey"
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "INKEY$"
regid

clearid
id.n = "Str"
id.musthave = "$"
id.subfunc = 1
id.callname = "qbs_str"
id.args = 1
id.arg = MKL$(-1)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "STR$(number)"
regid

clearid
id.n = "UCase"
id.musthave = "$"
id.subfunc = 1
id.callname = "qbs_ucase"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "UCASE$(text$)"
regid

clearid
id.n = "LCase"
id.musthave = "$"
id.subfunc = 1
id.callname = "qbs_lcase"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "LCASE$(text$)"
regid

clearid
id.n = "Left"
id.musthave = "$"
id.subfunc = 1
id.callname = "qbs_left"
id.args = 2
id.arg = MKL$(STRINGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "LEFT$(stringValue$, numberOfCharacters%)"
regid

clearid
id.n = "Right"
id.musthave = "$"
id.subfunc = 1
id.callname = "qbs_right"
id.args = 2
id.arg = MKL$(STRINGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "RIGHT$(stringValue$, numberOfCharacters%)"
regid

clearid
id.n = "LTrim"
id.musthave = "$"
id.subfunc = 1
id.callname = "qbs_ltrim"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "LTRIM$(text$)"
regid

clearid
id.n = "RTrim"
id.musthave = "$"
id.subfunc = 1
id.callname = "qbs_rtrim"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "RTRIM$(text$)"
regid

clearid
id.n = qbnexprefix$ + "Trim"
id.musthave = "$"
id.subfunc = 1
id.callname = "qbs__trim"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "_TRIM$(text$)"
regid

clearid
id.n = "Print"
id.subfunc = 2
id.callname = "qbs_print" 'not called directly
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.hr_syntax = "PRINT [expression] [{;|,] [expression...]"
regid

clearid
id.n = "LPrint": id.Dependency = DEPENDENCY_PRINTER
id.subfunc = 2
id.callname = "qbs_lprint" 'not called directly
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.hr_syntax = "LPRINT [expression] [{;|,}]"
regid

clearid
id.n = "LPos": id.Dependency = DEPENDENCY_PRINTER
id.subfunc = 1
id.callname = "func_lpos"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "LPOS(index%)"
regid

