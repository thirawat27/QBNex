'Folders of the program, angle conversion and more math (part of subs_functions.bas)

'Get Current Working Directory
clearid
id.n = qbnexprefix$ + "CWD"
id.musthave = "$"
id.subfunc = 1
id.callname = "func__cwd"
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "_CWD$"
regid

'Get the directory the program was started from (before the currenct directory is automatically changed to the executables directory)
clearid
id.n = qbnexprefix$ + "StartDir"
id.musthave = "$"
id.subfunc = 1
id.callname = "func__startdir"
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "_STARTDIR$"
regid

'Return a path that best represents the context provided e.g. _DIR$("DESKTOP")
clearid
id.n = qbnexprefix$ + "Dir"
id.musthave = "$"
id.subfunc = 1
id.callname = "func__dir"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "_DIR$(" + CHR$(34) + "folderspecification" + CHR$(34) + ")"
regid

'Return the name of the included file in which the last error occurred
clearid
id.n = qbnexprefix$ + "InclErrorFile"
id.musthave = "$"
id.subfunc = 1
id.callname = "func__inclerrorfile"
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "_INCLERRORFILE$"
regid

clearid
id.n = qbnexprefix$ + "KeyClear"
id.subfunc = 2
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?]"
id.callname = "sub__keyclear"
id.hr_syntax = "_KEYCLEAR buffer&"
regid

clearid
id.n = qbnexprefix$ + "D2R"
id.subfunc =  1
id.callname = "func_deg2rad"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_D2R(angleInDegrees!)"
regid

clearid
id.n = qbnexprefix$ + "D2G"
id.subfunc =  1
id.callname = "func_deg2grad"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_D2G(angleInDegrees!)"
regid

clearid
id.n = qbnexprefix$ + "R2D"
id.subfunc =  1
id.callname = "func_rad2deg"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_R2D(angleInRadians!)"
regid

clearid
id.n = qbnexprefix$ + "R2G"
id.subfunc =  1
id.callname = "func_rad2grad"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_R2G(angleInRadians!)"
regid

clearid
id.n = qbnexprefix$ + "G2D"
id.subfunc =  1
id.callname = "func_grad2deg"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_G2D(gradient!)"
regid

clearid
id.n = qbnexprefix$ + "G2R"
id.subfunc =  1
id.callname = "func_grad2rad"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_G2R(gradient!)"
regid

clearid   'Clear the old id info so we set the slate for a new one
id.n = qbnexprefix$ + "Atan2" 'The name of our new one
id.subfunc = 1 'And this is a function
id.callname = "atan2" 'the runtime name of the function
id.args = 2 'It takes 2 parameters to work
id.arg = MKL$(FLOATTYPE - ISPOINTER) + MKL$(FLOATTYPE - ISPOINTER) 'These simply add up to represent the 2 patameters from what I can tell
id.ret = FLOATTYPE - ISPOINTER 'we want it to return to us a nice _FLOAT value
id.hr_syntax = "_ATAN2(y, x)"
regid 'and we're finished with ID registration

clearid   'Clear the old id info so we set the slate for a new one
id.n = qbnexprefix$ + "Hypot" 'The name of our new one
id.subfunc = 1 'And this is a function
id.callname = "hypot" 'the runtime name of the function
id.args = 2 'It takes 2 parameters to work
id.arg = MKL$(FLOATTYPE - ISPOINTER) + MKL$(FLOATTYPE - ISPOINTER) 'These simply add up to represent the 2 patameters from what I can tell
id.ret = FLOATTYPE - ISPOINTER 'we want it to return to us a nice _FLOAT value
id.hr_syntax = "_HYPOT(x, y)"
regid 'and we're finished with ID registration

clearid
id.n = qbnexprefix$ + "Asin"
id.subfunc =  1
id.callname = "asin"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_ASIN(sine_value!)"
regid

clearid
id.n = qbnexprefix$ + "Acos"
id.subfunc =  1
id.callname = "acos"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_ACOS(cosine_value!)"
regid

clearid
id.n = qbnexprefix$ + "Sinh"
id.subfunc =  1
id.callname = "sinh"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_SINH(value)"
regid

clearid
id.n = qbnexprefix$ + "Cosh"
id.subfunc =  1
id.callname = "cosh"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_COSH(value)"
regid

clearid
id.n = qbnexprefix$ + "Tanh"
id.subfunc =  1
id.callname = "tanh"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_TANH(value)"
regid

clearid
id.n = qbnexprefix$ + "Asinh"
id.subfunc =  1
id.callname = "asinh"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_ASINH(value)"
regid

clearid
id.n = qbnexprefix$ + "Acosh"
id.subfunc =  1
id.callname = "acosh"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_ACOSH(value)"
regid

clearid
id.n = qbnexprefix$ + "Atanh"
id.subfunc =  1
id.callname = "atanh"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_ATANH(value)"
regid

clearid
id.n = qbnexprefix$ + "Ceil"
id.subfunc =  1
id.callname = "ceil"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_CEIL(expression)"
regid

clearid
id.n = qbnexprefix$ + "Pi"
id.subfunc = 1
id.callname = "func_pi"
id.args = 1
id.arg = MKL$(DOUBLETYPE - ISPOINTER)
id.ret = DOUBLETYPE - ISPOINTER
id.specialformat = "[?]"
id.hr_syntax = "_PI[(multiplier)]"
regid

clearid
id.n = qbnexprefix$ + "DesktopHeight"
id.subfunc = 1
id.callname = "func_screenheight"
id.args = 0
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_DESKTOPHEIGHT"
regid

clearid
id.n = qbnexprefix$ + "DesktopWidth"
id.subfunc = 1
id.callname = "func_screenwidth"
id.args = 0
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_DESKTOPWIDTH"
regid

clearid
id.n = qbnexprefix$ + "ScreenIcon"     'name change to from _ICONIFYWINDOW to _SCREENICON to match the screenshow and screenhide
id.subfunc = 2
id.callname = "sub_screenicon"
id.hr_syntax = "_SCREENICON"
regid

clearid
id.n = qbnexprefix$ + "ScreenExists"
id.subfunc = 1
id.callname = "func_windowexists"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_SCREENEXISTS"
regid

clearid
id.n = qbnexprefix$ + "ControlChr"
id.subfunc = 1
id.callname = "func__controlchr"
id.args = 0
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_CONTROLCHR"
regid

clearid
id.n = qbnexprefix$ + "StriCmp"
id.subfunc = 1
id.callname = "func__str_nc_compare"
id.args = 2
id.arg = MKL$(STRINGTYPE - ISPOINTER) + MKL$(STRINGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_STRICMP(string1$, string2$)"
regid

clearid
id.n = qbnexprefix$ + "StrCmp"
id.subfunc = 1
id.callname = "func__str_compare"
id.args = 2
id.arg = MKL$(STRINGTYPE - ISPOINTER) + MKL$(STRINGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_STRCMP(string1$, string2$)"
regid

clearid
id.n = qbnexprefix$ + "Arcsec"
id.subfunc =  1
id.callname = "func_arcsec"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_ARCSEC(value)"
regid

clearid
id.n = qbnexprefix$ + "Arccsc"
id.subfunc =  1
id.callname = "func_arccsc"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_ARCCSC(value)"
regid

clearid
id.n = qbnexprefix$ + "Arccot"
id.subfunc =  1
id.callname = "func_arccot"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_ARCCOT(value)"
regid

clearid
id.n = qbnexprefix$ + "Sech"
id.subfunc =  1
id.callname = "func_sech"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_SECH(value)"
regid

clearid
id.n = qbnexprefix$ + "Csch"
id.subfunc =  1
id.callname = "func_csch"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_CSCH(value)"
regid

clearid
id.n = qbnexprefix$ + "Coth"
id.subfunc =  1
id.callname = "func_coth"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_COTH(value)"
regid

clearid
id.n = qbnexprefix$ + "Sec"
id.subfunc =  1
id.callname = "func_sec"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_SEC(value)"
regid

clearid
id.n = qbnexprefix$ + "Csc"
id.subfunc =  1
id.callname = "func_csc"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_CSC(value)"
regid

clearid
id.n = qbnexprefix$ + "Cot"
id.subfunc =  1
id.callname = "func_cot"
id.args = 1
id.arg = MKL$(FLOATTYPE - ISPOINTER)
id.ret = FLOATTYPE - ISPOINTER
id.hr_syntax = "_COT(value)"
regid

