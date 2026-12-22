'Window size, _MEM blocks, console window, _FILEEXISTS and _DIREXISTS (part of subs_functions.bas)

clearid
id.n = qbnexprefix$ + "Resize"
id.subfunc = 2
id.callname = "sub__resize"
id.args = 2
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[{On|Off}][,{_Stretch|_Smooth}]"
id.hr_syntax = "_RESIZE [{ON|OFF}][, {_STRETCH|_SMOOTH}]"
regid

clearid
id.n = qbnexprefix$ + "Resize"
id.subfunc = 1
id.callname = "func__resize"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_RESIZE"
regid

clearid
id.n = qbnexprefix$ + "ResizeWidth"
id.subfunc = 1
id.callname = "func__resizewidth"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_RESIZEWIDTH"
regid

clearid
id.n = qbnexprefix$ + "ResizeHeight"
id.subfunc = 1
id.callname = "func__resizeheight"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_RESIZEHEIGHT"
regid

clearid
id.n = qbnexprefix$ + "ScaledWidth"
id.subfunc = 1
id.callname = "func__scaledwidth"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_SCALEDWIDTH"
regid

clearid
id.n = qbnexprefix$ + "ScaledHeight"
id.subfunc = 1
id.callname = "func__scaledheight"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_SCALEDHEIGHT"
regid


clearid
id.n = qbnexprefix$ + "GLRender"
id.subfunc = 2
id.callname = "sub__glrender"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "{_Behind|_OnTop|_Only}"
id.hr_syntax = "_GLRENDER {_Behind|_OnTop|_Only}"
regid

clearid
id.n = qbnexprefix$ + "DisplayOrder"
id.subfunc = 2
id.callname = "sub__displayorder"
id.args = 4
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[{_Software|_Hardware|_Hardware1|_GLRender}[,{_Software|_Hardware|_Hardware1|_GLRender}[,{_Software|_Hardware|_Hardware1|_GLRender}[,{_Software|_Hardware|_Hardware1|_GLRender}]]]]"
id.hr_syntax = "_DISPLAYORDER {_Software|_Hardware|_Hardware1|_GLRender} (any combination/order)"
regid

clearid
id.n = qbnexprefix$ + "MemGet"
id.subfunc = 1
id.callname = "func__memget"
id.args = 3
id.arg = MKL$(UDTTYPE + (1)) + MKL$(OFFSETTYPE - ISPOINTER) + MKL$(-1) 'x = _MEMGET(block, offset, type)
id.ret = -1
id.hr_syntax = "_MEMGET(block, offset, type)"
regid

clearid
id.n = qbnexprefix$ + "Mem"
id.subfunc = 1
id.callname = "func__mem"
'id.args = 1
'id.arg = MKL$(-7)
id.args = 2
id.arg = MKL$(OFFSETTYPE - ISPOINTER) + MKL$(OFFSETTYPE - ISPOINTER)
id.specialformat = "?[,?]"
id.ret = ISUDT + (1) 'the _MEM type is the first TYPE defined
id.hr_syntax = "_MEM(referenceVariable) or _MEM(offset, byteSize)"
regid
'---special case---

clearid
id.n = qbnexprefix$ + "MemElement"
id.subfunc = 1
id.callname = "func__mem"
id.args = 1
id.arg = MKL$(-8)
id.ret = ISUDT + (1) 'the _MEM type is the first TYPE defined
id.hr_syntax = "_MEMELEMENT(referenceVariable)"
regid
'---special case---


clearid
id.n = qbnexprefix$ + "MemFree"
id.subfunc = 2
id.callname = "sub__memfree"
id.args = 1
id.arg = MKL$(UDTTYPE + (1))
id.hr_syntax = "_MEMFREE memoryVariable"
regid

clearid
id.n = qbnexprefix$ + "MemExists"
id.subfunc = 1
id.callname = "func__memexists"
id.args = 1
id.arg = MKL$(UDTTYPE + (1))
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_MEMEXISTS(memBlock)"
regid

clearid
id.n = qbnexprefix$ + "MemNew"
id.subfunc = 1
id.callname = "func__memnew"
id.args = 1
id.arg = MKL$(OFFSETTYPE - ISPOINTER)
id.ret = ISUDT + (1) 'the _MEM type is the first TYPE defined
id.hr_syntax = "_MEMNEW(byteSize)"
regid

clearid
id.n = qbnexprefix$ + "MemImage"
id.subfunc = 1
id.callname = "func__memimage"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?]" 'dest is default
id.ret = ISUDT + (1) 'the _MEM type is the first TYPE defined
id.hr_syntax = "_MEMIMAGE or _MEMIMAGE(imageHandle)"
regid

clearid
id.n = qbnexprefix$ + "MemSound": id.Dependency = DEPENDENCY_AUDIO_DECODE
id.subfunc = 1
id.callname = "func__memsound"
id.args = 2
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.ret = ISUDT + (1) 'the _MEM type is the first TYPE defined
id.hr_syntax = "_MEMSOUND(soundHandle)"
regid

clearid '_MEMCOPY a, aoffset, bytes TO b, boffset
id.n = qbnexprefix$ + "MemCopy"
id.subfunc = 2
id.callname = "sub__memcopy"
id.args = 5
id.arg = MKL$(UDTTYPE + (1)) + MKL$(OFFSETTYPE - ISPOINTER) + MKL$(OFFSETTYPE - ISPOINTER) + MKL$(UDTTYPE + (1)) + MKL$(OFFSETTYPE - ISPOINTER)
id.specialformat = "?,?,?{To}?,?" 'dest is default
id.hr_syntax = "_MEMCOPY sourceBlock, sourceBlock.OFFSET, sourceBlock.SIZE TO destBlock, destBlock.OFFSET"
regid

clearid
id.n = qbnexprefix$ + "ConsoleTitle"
id.subfunc = 2
id.callname = "sub__consoletitle"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.hr_syntax = "_CONSOLETITLE title$"
regid

clearid
id.n = qbnexprefix$ + "ScreenShow"
id.subfunc = 2
id.callname = "sub__screenshow"
id.hr_syntax = "_SCREENSHOW"
regid

clearid
id.n = qbnexprefix$ + "ScreenHide"
id.subfunc = 2
id.callname = "sub__screenhide"
id.hr_syntax = "_SCREENHIDE"
regid

clearid
id.n = qbnexprefix$ + "ScreenHide"
id.subfunc = 1
id.callname = "func__screenhide"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_SCREENHIDE"
regid


clearid
id.n = qbnexprefix$ + "Console"
id.subfunc = 1
id.callname = "func__console"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_CONSOLE"
regid

clearid
id.n = qbnexprefix$ + "Console"
id.subfunc = 2
id.callname = "sub__console"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "{On|Off}"
id.hr_syntax = "_CONSOLE {On|Off}"
regid

clearid
id.n = qbnexprefix$ + "ControlChr"
id.subfunc = 2
id.callname = "sub__controlchr"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "{On|Off}"
id.hr_syntax = "_CONTROLCHR {On|Off}"
regid

clearid
id.n = qbnexprefix$ + "StdErr"
id.subfunc = 2
id.callname = "sub__stderr"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "{On|Off}"
id.hr_syntax = "_STDERR {On|Off}"
regid

clearid
id.n = qbnexprefix$ + "Blink"
id.subfunc = 2
id.callname = "sub__blink"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "{On|Off}"
id.hr_syntax = "_BLINK {On|Off}"
regid

clearid
id.n = qbnexprefix$ + "Blink"
id.subfunc = 1
id.callname = "func__blink"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_BLINK"
regid

clearid
id.n = qbnexprefix$ + "FileExists"
id.subfunc = 1
id.callname = "func__fileexists"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_FILEEXISTS(fileName$)"
regid

clearid
id.n = qbnexprefix$ + "DirExists"
id.subfunc = 1
id.callname = "func__direxists"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_DIREXISTS(path$)"
regid

