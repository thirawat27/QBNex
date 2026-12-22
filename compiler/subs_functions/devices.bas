'Input devices: STICK, PEN, STRIG, _DEVICE..., KEY (part of subs_functions.bas)

'QBNex DEVICE interface

clearid
id.n = "Stick": id.Dependency=DEPENDENCY_DEVICEINPUT
id.subfunc = 1
id.callname = "func_stick"
id.args = 2
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.specialformat = "?[,?]"
id.hr_syntax = "STICK(direction%) or STICK(direction%, axis_number%)"
regid

'Light pen, serial port and user events: QuickBASIC statements kept so old programs compile.
'No such event ever happens, so PEN(n) is 0 and the ON ... GOSUB handlers are never called.
clearid
id.n = "Pen"
id.subfunc = 1
id.callname = "func_pen"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "PEN(function%)"
regid

clearid
id.n = "Pen"
id.subfunc = 2
id.callname = "sub_pen"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "{On|Off|Stop}"
id.hr_syntax = "PEN {On|Off|Stop}"
regid

clearid
id.n = "Com"
id.subfunc = 2
id.callname = "sub_com"
id.args = 2
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "(?){On|Off|Stop}"
id.hr_syntax = "COM(port%) {On|Off|Stop}"
regid

clearid
id.n = "UEvent"
id.subfunc = 2
id.callname = "sub_uevent"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "{On|Off|Stop}"
id.hr_syntax = "UEVENT {On|Off|Stop}"
regid

clearid
id.n = "Strig": id.Dependency=DEPENDENCY_DEVICEINPUT
id.subfunc = 1
id.callname = "func_strig"
id.args = 2
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.specialformat = "?[,?]"
id.hr_syntax = "STRIG(button_function%) or STRIG(button_function%, device_number%)"
regid

clearid
id.n = "Strig": id.Dependency=DEPENDENCY_DEVICEINPUT
id.subfunc = 2
id.callname = "sub_strig"
id.args = 3
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[(?[,?])]{On|Off|Stop}"
'In previous versions of BASIC, the statement STRIG ON enables testing of the joystick triggers; STRIG OFF disables joystick trigger testing. QuickBASIC ignores STRIG ON and STRIG OFF statements--the statements are provided for compatibility with earlier versions.
id.hr_syntax = "STRIG(button%) {On|Off|Stop}"
regid


clearid
id.n = qbnexprefix$ + "Devices": id.Dependency=DEPENDENCY_DEVICEINPUT
id.subfunc = 1
id.callname = "func__devices"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_DEVICES"
regid

clearid
id.n = qbnexprefix$ + "Device": id.Dependency=DEPENDENCY_DEVICEINPUT
id.musthave = "$"
id.subfunc = 1
id.callname = "func__device"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = STRINGTYPE - ISPOINTER
id.specialformat = "[?]"
id.hr_syntax = "_DEVICE$(device_number)"
regid

clearid
id.n = qbnexprefix$ + "DeviceInput": id.Dependency=DEPENDENCY_DEVICEINPUT
id.subfunc = 1
id.callname = "func__deviceinput"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.specialformat = "[?]"
id.hr_syntax = "_DEVICEINPUT or _DEVICEINPUT(device_number%)"
regid

clearid
id.n = qbnexprefix$ + "LastButton": id.Dependency=DEPENDENCY_DEVICEINPUT
id.subfunc = 1
id.callname = "func__lastbutton"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.specialformat = "[?]"
id.hr_syntax = "_LASTBUTTON(deviceNumber)"
regid

clearid
id.n = qbnexprefix$ + "LastAxis": id.Dependency=DEPENDENCY_DEVICEINPUT
id.subfunc = 1
id.callname = "func__lastaxis"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.specialformat = "[?]"
id.hr_syntax = "_LASTAXIS(deviceNumber)"
regid

clearid
id.n = qbnexprefix$ + "LastWheel": id.Dependency=DEPENDENCY_DEVICEINPUT
id.subfunc = 1
id.callname = "func__lastwheel"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.specialformat = "[?]"
id.hr_syntax = "_LASTWHEEL(deviceNumber)"
regid

clearid
id.n = qbnexprefix$ + "Button": id.Dependency=DEPENDENCY_DEVICEINPUT
id.subfunc = 1
id.callname = "func__button"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.specialformat = "[?]"
id.hr_syntax = "_BUTTON(button_number%)"
regid

clearid
id.n = qbnexprefix$ + "ButtonChange": id.Dependency=DEPENDENCY_DEVICEINPUT
id.subfunc = 1
id.callname = "func__buttonchange"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.specialformat = "[?]"
id.hr_syntax = "_BUTTONCHANGE(button_number%)"
regid

clearid
id.n = qbnexprefix$ + "Axis": id.Dependency=DEPENDENCY_DEVICEINPUT
id.subfunc = 1
id.callname = "func__axis"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = SINGLETYPE - ISPOINTER
id.specialformat = "[?]"
id.hr_syntax = "_AXIS(axis_number%)"
regid


clearid
id.n = qbnexprefix$ + "Wheel": id.Dependency=DEPENDENCY_DEVICEINPUT
id.subfunc = 1
id.callname = "func__wheel"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = SINGLETYPE - ISPOINTER
id.specialformat = "[?]"
id.hr_syntax = "_WHEEL(wheelNumber%)"
regid


clearid
id.n = "Key"
id.subfunc = 2
id.callname = "sub_key"
id.args = 2
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "(?){On|Off|Stop}"
id.hr_syntax = "KEY(number) {On|Off|Stop}"
regid

