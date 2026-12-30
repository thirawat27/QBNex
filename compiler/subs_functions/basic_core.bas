'File positions, screen reading, ports, number conversion, date and time (part of subs_functions.bas)

clearid
id.n = "Input"
id.musthave = "$"
id.subfunc = 1
id.callname = "func_input"
id.args = 2
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "?[,?]"
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "INPUT$(numberOfBytes%[, fileOrPortNumber])"
regid

clearid
id.n = "Seek"
id.subfunc = 2
id.callname = "sub_seek"
id.args = 2
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[#]?,?"
id.hr_syntax = "SEEK filenumber&, position"
regid

clearid
id.n = "Seek"
id.subfunc = 1
id.callname = "func_seek"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = INTEGER64TYPE - ISPOINTER
id.hr_syntax = "SEEK(filenumber&)"
regid

clearid
id.n = "Loc"
id.subfunc = 1
id.callname = "func_loc"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = INTEGER64TYPE - ISPOINTER
id.hr_syntax = "LOC(fileOrPortNumber%)"
regid

clearid
id.n = "EOF"
id.subfunc = 1
id.callname = "func_eof"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "EOF(fileNumber&)"
regid

clearid
id.n = "LOF"
id.subfunc = 1
id.callname = "func_lof"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = INTEGER64TYPE - ISPOINTER
id.hr_syntax = "LOF(fileNumber&)"
regid


clearid
id.n = "Screen"
id.subfunc = 1
id.callname = "func_screen"
id.args = 3
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "?,?[,?]"
id.ret = ULONGTYPE - ISPOINTER
id.hr_syntax = "SCREEN(x, y[, colorflag%])"
regid

clearid
id.n = "PMap"
id.subfunc = 1
id.callname = "func_pmap"
id.args = 2
id.arg = MKL$(SINGLETYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.ret = SINGLETYPE - ISPOINTER
id.hr_syntax = "PMAP(coordinate, function_number%)"
regid


clearid
id.n = "Point"
id.subfunc = 1
id.callname = "func_point"
id.args = 2
id.arg = MKL$(SINGLETYPE - ISPOINTER) + MKL$(SINGLETYPE - ISPOINTER)
id.specialformat = "?[,?]"
id.ret = DOUBLETYPE - ISPOINTER
id.hr_syntax = "POINT(x, y) or POINT({0|1|2|3})"
regid


clearid
id.n = "Tab"
id.subfunc = 1
id.callname = "func_tab"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "TAB(column%)"
regid

clearid
id.n = "Spc"
id.subfunc = 1
id.callname = "func_spc"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "SPC(count%)"
regid


clearid
id.n = "Wait"
id.subfunc = 2
id.callname = "sub_wait"
id.args = 3
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "?,?[,?]"
id.hr_syntax = "WAIT port%, andMask%[, xorMask%]"
regid

clearid
id.n = "Inp"
id.subfunc = 1
id.callname = "func_inp"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "INP(address)"
regid

clearid
id.n = "Pos"
id.subfunc = 1
id.callname = "func_pos"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "POS(0)"
regid

clearid
id.n = "Sgn"
id.subfunc = 1
id.callname = "func_sgn"
id.args = 1
id.arg = MKL$(-1)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "SGN(value)"
regid

clearid
id.n = "LBound"
id.subfunc = 1
id.args = 2
id.arg = MKL$(-1) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "?,[?]"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "LBOUND(arrayName[, dimension%])"
regid

clearid
id.n = "UBound"
id.subfunc = 1
id.args = 2
id.arg = MKL$(-1) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "?,[?]"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "UBOUND(arrayName[, dimension%])"
regid

clearid
id.n = qbnexprefix$ + "Bin"
id.musthave = "$"
id.subfunc = 1
id.args = 1
id.arg = MKL$(-1)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "_BIN$(number)"
regid

clearid
id.n = "Oct"
id.musthave = "$"
id.subfunc = 1
id.args = 1
id.arg = MKL$(-1)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "OCT$(number)"
regid

clearid
id.n = "Hex"
id.musthave = "$"
id.subfunc = 1
id.args = 1
id.arg = MKL$(-1)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "HEX$(decimalNumber)"
regid

clearid
id.n = "Sleep"
id.subfunc = 2
id.callname = "sub_sleep"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?]"
id.hr_syntax = "SLEEP seconds%"
regid

clearid
id.n = "Exp"
id.subfunc = 1
id.args = 1
id.arg = MKL$(-1)
id.ret = -1
id.hr_syntax = "EXP(numericExpression)"
regid

clearid
id.n = "Fix"
id.subfunc = 1
id.args = 1
id.arg = MKL$(-1)
id.ret = -1
id.hr_syntax = "FIX(expression)"
regid

clearid
id.n = "Int"
id.subfunc = 1
id.args = 1
id.arg = MKL$(-1)
id.ret = -1
id.hr_syntax = "INT(expression)"
regid

clearid
id.n = "CDbl"
id.subfunc = 1
id.args = 1
id.arg = MKL$(-1)
id.ret = DOUBLETYPE - ISPOINTER
id.hr_syntax = "CDBL(expression)"
regid

clearid
id.n = "CSng"
id.subfunc = 1
id.args = 1
id.arg = MKL$(-1)
id.ret = SINGLETYPE - ISPOINTER
id.hr_syntax = "CSNG(expression)"
regid

clearid
id.n = qbnexprefix$ + "Round"
id.subfunc = 1
id.args = 1
id.arg = MKL$(-1)
id.ret = INTEGER64TYPE - ISPOINTER
id.hr_syntax = "_ROUND(number)"
regid

clearid
id.n = "CInt"
id.subfunc = 1
id.args = 1
id.arg = MKL$(-1)
id.ret = INTEGERTYPE - ISPOINTER
id.hr_syntax = "CINT(expression)"
regid

clearid
id.n = "CLng"
id.subfunc = 1
id.args = 1
id.arg = MKL$(-1)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "CLNG(expression)"
regid


clearid
id.n = "Time"
id.musthave = "$"
id.subfunc = 2
id.callname = "sub_time"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.specialformat = "=?"
id.hr_syntax = "TIME$ = timeToSet$"
regid

clearid
id.n = "Time"
id.musthave = "$"
id.subfunc = 1
id.callname = "func_time"
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "TIME$"
regid


clearid
id.n = "Date"
id.musthave = "$"
id.subfunc = 2
id.callname = "sub_date"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.specialformat = "=?"
id.hr_syntax = "DATE$ = dateToSet$"
regid

clearid
id.n = "Date"
id.musthave = "$"
id.subfunc = 1
id.callname = "func_date"
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "DATE$"
regid

clearid
id.n = "CsrLin"
id.subfunc = 1
id.callname = "func_csrlin"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "CSRLIN"
regid


