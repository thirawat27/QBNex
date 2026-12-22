'Bit operations, _DEFLATE$, lock keys and the console (part of subs_functions.bas)

clearid
id.n = qbnexprefix$ + "ScreenIcon"
id.subfunc =  1
id.callname = "func_screenicon"
id.args = 0
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_SCREENICON"
regid

clearid
id.n = qbnexprefix$ + "AutoDisplay"
id.subfunc = 1
id.callname = "func__autodisplay"
id.args = 0
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_AUTODISPLAY"
regid

clearid
id.n = qbnexprefix$ + "SHR"
id.subfunc = 1
id.callname = "func__shr"
id.args = 2
id.arg = MKL$(UINTEGER64TYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.ret = UINTEGER64TYPE - ISPOINTER
id.hr_syntax = "_SHR(numericalVariable, numericalValue)"
regid

clearid
id.n = qbnexprefix$ + "SHL"
id.subfunc = 1
id.callname = "func__shl"
id.args = 2
id.arg = MKL$(UINTEGER64TYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.ret = UINTEGER64TYPE - ISPOINTER
id.hr_syntax = "_SHL(numericalVariable, numericalValue)"
regid

clearid
id.n = qbnexprefix$ + "Deflate"
id.Dependency=DEPENDENCY_ZLIB
id.musthave = "$"
id.subfunc = 1
id.callname = "func__deflate"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "_DEFLATE$(stringToCompress$)"
regid

clearid
id.n = qbnexprefix$ + "Inflate"
id.Dependency=DEPENDENCY_ZLIB
id.musthave = "$"
id.subfunc = 1
id.callname = "func__inflate"
id.args = 2
id.arg = MKL$(STRINGTYPE - ISPOINTER) + MKL$(INTEGER64TYPE - ISPOINTER)
id.specialformat = "?[,?]"
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "_INFLATE$(stringToDecompress$[, originalSize&])"
regid

clearid
id.n = qbnexprefix$ + "CInp"
id.subfunc =  1
id.callname = "func__cinp"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?]"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_CINP"
regid

clearid
id.n = qbnexprefix$ + "CapsLock"
id.subfunc =  1
id.callname = "func__capslock"
id.args = 0
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_CAPSLOCK"
regid

clearid
id.n = qbnexprefix$ + "ScrollLock"
id.subfunc =  1
id.callname = "func__scrolllock"
id.args = 0
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_SCROLLLOCK"
regid

clearid
id.n = qbnexprefix$ + "NumLock"
id.subfunc =  1
id.callname = "func__numlock"
id.args = 0
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_NUMLOCK"
regid

clearid
id.n = qbnexprefix$ + "CapsLock"
id.subfunc = 2
id.callname = "sub__capslock"
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.args = 1
id.specialformat = "{On|Off|_Toggle}"
id.hr_syntax = "_CAPSLOCK {On|Off|_Toggle}"
regid

clearid
id.n = qbnexprefix$ + "Scrolllock"
id.subfunc = 2
id.callname = "sub__scrolllock"
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.args = 1
id.specialformat = "{On|Off|_Toggle}"
id.hr_syntax = "_SCROLLLOCK {On|Off|_Toggle}"
regid

clearid
id.n = qbnexprefix$ + "Numlock"
id.subfunc = 2
id.callname = "sub__numlock"
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.args = 1
id.specialformat = "{On|Off|_Toggle}"
id.hr_syntax = "_NUMLOCK {On|Off|_Toggle}"
regid

clearid
id.n = qbnexprefix$ + "ConsoleFont"
id.subfunc = 2
id.callname = "sub__consolefont"
id.args = 2
id.arg = MKL$(STRINGTYPE - ISPOINTER) + MKL$(INTEGERTYPE - ISPOINTER)
id.hr_syntax = "_CONSOLEFONT fontFile$"
regid

clearid
id.n = qbnexprefix$ + "ConsoleCursor"
id.subfunc = 2
id.callname = "sub__console_cursor"
id.args = 2
id.arg = MKL$(LONGTYPE - ISPOINTER)  + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[{_Show|_Hide}][,?]"
id.hr_syntax = "_CONSOLECURSOR {_Show|_Hide}[, size%]"
regid

clearid
id.n = qbnexprefix$ + "ConsoleInput"
id.subfunc =  1
id.callname = "func__getconsoleinput"
id.args = 0
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_CONSOLEINPUT"
regid

clearid
id.n = qbnexprefix$ + "ReadBit"
id.subfunc = 1
id.callname = "func__readbit"
id.args = 2
id.arg = MKL$(UINTEGER64TYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.ret = INTEGER64TYPE - ISPOINTER
id.hr_syntax = "_READBIT(numericalVariable, numericalValue)"
regid

clearid
id.n = qbnexprefix$ + "SetBit"
id.subfunc = 1
id.callname = "func__setbit"
id.args = 2
id.arg = MKL$(UINTEGER64TYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.ret = UINTEGER64TYPE - ISPOINTER
id.hr_syntax = "_SETBIT(numericalVariable, numericalValue)"
regid

clearid
id.n = qbnexprefix$ + "ResetBit"
id.subfunc = 1
id.callname = "func__resetbit"
id.args = 2
id.arg = MKL$(UINTEGER64TYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.ret = UINTEGER64TYPE - ISPOINTER
id.hr_syntax = "_RESETBIT(numericalVariable, numericalValue)"
regid

clearid
id.n = qbnexprefix$ + "ToggleBit"
id.subfunc = 1
id.callname = "func__togglebit"
id.args = 2
id.arg = MKL$(UINTEGER64TYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.ret = UINTEGER64TYPE - ISPOINTER
id.hr_syntax = "_TOGGLEBIT(numericalVariable, numericalValue)"
regid
