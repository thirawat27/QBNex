
'special codes:

'-1 Any numeric variable (converted to the type the runtime builtin takes)
'   Typically, these are used when the builtin has several numeric forms

'-2 Offset+Size(in bytes)
'   Size is the largest safe memory block available from the offset
'   used for: CALL INTERRUPT[X]

'-3 Offset+Size(in bytes)
'   Size is the largest safe memory block available from the offset
'   *Like -2, but restrictions apply
'   used for: GET/PUT(graphics)

'-4 Offset+Size(in bytes)
'   Size is the size of the element referenced
'   used for: GET/PUT(file)
' -5 Offset only
' -6 Size only

'-7 '_MEM' structure referring to the passed variable

'special return codes:
'none

'stubs for internally handled commands:
clearid
id.n = "Asc": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = "Asc": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = "End": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = "LSet": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = "RSet": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = "Mid": id.subfunc = 2: id.callname = "sub_stub": id.musthave = "$": regid
clearid
id.n = "Print": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = "Option": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = "Swap": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = "System": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = "Write": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = "Read": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = "Close": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = "Reset": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = "Input": id.subfunc = 2: id.callname = "sub_stub": regid
'stubs for unimplemented commands:
clearid
id.n = "TrOn": id.subfunc = 2: id.callname = "sub_tron": id.hr_syntax = "TRON": regid
clearid
id.n = "TrOff": id.subfunc = 2: id.callname = "sub_troff": id.hr_syntax = "TROFF": regid
clearid
id.n = "Def": id.subfunc = 2: id.callname = "sub_stub": id.secondargcantbe = "SEG": regid
clearid
id.n = "IoCtl": id.subfunc = 2: id.callname = "sub_ioctl": id.args = 2: id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(STRINGTYPE - ISPOINTER): id.specialformat = "[#]?,?": id.hr_syntax = "IOCTL #fileNumber%, controlString$": regid
clearid
id.n = "IoCtl": id.subfunc = 1: id.callname = "func_ioctl": id.musthave = "$": id.args = 1: id.arg = MKL$(LONGTYPE - ISPOINTER): id.ret = STRINGTYPE - ISPOINTER: regid
clearid
id.n = "Fre": id.subfunc = 1: id.callname = "func_fre": id.args = 1: id.arg = MKL$(LONGTYPE - ISPOINTER): id.ret = LONGTYPE - ISPOINTER: regid
clearid
id.n = "SetMem": id.subfunc = 1: id.callname = "func_setmem": id.args = 1: id.arg = MKL$(LONGTYPE - ISPOINTER): id.ret = LONGTYPE - ISPOINTER: regid
clearid
id.n = "FileAttr": id.subfunc = 1: id.callname = "func_fileattr": id.args = 2: id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER): id.ret = LONGTYPE - ISPOINTER: regid
clearid
id.n = qbnexprefix$ + "MemGet": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = qbnexprefix$ + "MemPut": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = qbnexprefix$ + "MemFill": id.subfunc = 2: id.callname = "sub_stub": regid
clearid
id.n = qbnexprefix$ + "Continue": id.subfunc = 2: id.callname = "sub_stub": regid


'The entries go on in these files. Their order is part of the table: a name that has several
'forms is tried in the order it is registered here.
'$INCLUDE:'window_memory.bas'
'$INCLUDE:'devices.bas'
'$INCLUDE:'desktop.bas'
'$INCLUDE:'images.bas'
'$INCLUDE:'scene3d.bas'
'$INCLUDE:'image_info.bas'
'$INCLUDE:'play_mouse.bas'
'$INCLUDE:'files_shell.bas'
'$INCLUDE:'audio.bas'
'$INCLUDE:'basic_core.bas'
'$INCLUDE:'graphics_io.bas'
'$INCLUDE:'strings_memory.bas'
'$INCLUDE:'math_screen.bas'
'$INCLUDE:'text.bas'
'$INCLUDE:'paths_math.bas'
'$INCLUDE:'bits_console.bas'
