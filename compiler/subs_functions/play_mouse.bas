'DRAW, PLAY and the mouse (part of subs_functions.bas)

clearid
id.n = "Draw"
id.subfunc = 2
id.callname = "sub_draw"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.hr_syntax = "DRAW drawString$"
regid

clearid
id.n = "Play": id.Dependency = DEPENDENCY_AUDIO_OUT
id.subfunc = 2
id.callname = "sub_play"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.hr_syntax = "PLAY commandString$"
regid

clearid
id.n = "Play": id.Dependency = DEPENDENCY_AUDIO_OUT
id.subfunc = 1
id.callname = "func_play"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "PLAY"
regid

clearid
id.n = qbnexprefix$ + "Voice": id.Dependency = DEPENDENCY_AUDIO_OUT
id.subfunc = 2
id.callname = "sub__voice"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.hr_syntax = "_VOICE voice% (0=auto, 1-4=fixed voice)"
regid

clearid
id.n = qbnexprefix$ + "Adsr": id.Dependency = DEPENDENCY_AUDIO_OUT
id.subfunc = 2
id.callname = "sub__adsr"
id.args = 5
id.arg = MKL$(DOUBLETYPE - ISPOINTER) + MKL$(DOUBLETYPE - ISPOINTER) + MKL$(DOUBLETYPE - ISPOINTER) + MKL$(DOUBLETYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "?,?,?,?[,?]"
id.hr_syntax = "_ADSR attack!, decay!, sustain!, release![, voice%]"
regid

clearid
id.n = qbnexprefix$ + "Wave": id.Dependency = DEPENDENCY_AUDIO_OUT
id.subfunc = 2
id.callname = "sub__wave"
id.args = 2
id.arg = MKL$(STRINGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "?[,?]"
id.hr_syntax = "_WAVE spec$[, voice%]"
regid

'QBNex MOUSE
clearid
id.n = qbnexprefix$ + "MouseShow"
id.subfunc = 2
id.callname = "sub__mouseshow"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.specialformat = "[?]"
id.hr_syntax = "_MOUSESHOW [cursorShape$]"
regid

clearid
id.n = qbnexprefix$ + "MouseHide"
id.subfunc = 2
id.callname = "sub__mousehide"
id.hr_syntax = "_MOUSEHIDE"
regid

clearid
id.n = qbnexprefix$ + "MouseInput"
id.subfunc = 1
id.callname = "func__mouseinput"
id.ret = LONGTYPE - ISPOINTER
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?]"
id.hr_syntax = "_MOUSEINPUT"
regid

clearid
id.n = qbnexprefix$ + "MouseX"
id.subfunc = 1
id.callname = "func__mousex"
id.ret = SINGLETYPE - ISPOINTER
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?]"
id.hr_syntax = "_MOUSEX"
regid

clearid
id.n = qbnexprefix$ + "MouseY"
id.subfunc = 1
id.callname = "func__mousey"
id.ret = SINGLETYPE - ISPOINTER
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?]"
id.hr_syntax = "_MOUSEY"
regid

clearid
id.n = qbnexprefix$ + "MouseMovementX"
id.subfunc = 1
id.callname = "func__mousemovementx"
id.ret = SINGLETYPE - ISPOINTER
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?]"
id.hr_syntax = "_MOUSEMOVEMENTX"
regid

clearid
id.n = qbnexprefix$ + "MouseMovementY"
id.subfunc = 1
id.callname = "func__mousemovementy"
id.ret = SINGLETYPE - ISPOINTER
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?]"
id.hr_syntax = "_MOUSEMOVEMENTY"
regid

clearid
id.n = qbnexprefix$ + "MouseButton"
id.subfunc = 1
id.callname = "func__mousebutton"
id.args = 2
id.arg = MKL$(LONGTYPE - ISPOINTER)+MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.specialformat = "?[,?]"
id.hr_syntax = "_MOUSEBUTTON(buttonNumber)"
regid

clearid
id.n = qbnexprefix$ + "MouseWheel"
id.subfunc = 1
id.callname = "func__mousewheel"
id.ret = LONGTYPE - ISPOINTER
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?]"
id.hr_syntax = "_MOUSEWHEEL"
regid


clearid
id.n = qbnexprefix$ + "MousePipeOpen"
id.subfunc = 1
id.callname = "func__mousepipeopen"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_MOUSEPIPEOPEN"
regid

clearid
id.n = qbnexprefix$ + "MouseInputPipe"
id.subfunc = 2
id.callname = "sub__mouseinputpipe"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.hr_syntax = "_MOUSEINPUTPIPE(context)"
regid

clearid
id.n = qbnexprefix$ + "MousePipeClose"
id.subfunc = 2
id.callname = "sub__mousepipeclose"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.hr_syntax = "_MOUSEPIPECLOSE(context)"
regid

