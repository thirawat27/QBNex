'FREEFILE, folders, CHAIN, SHELL and COMMAND$ (part of subs_functions.bas)

clearid
id.n = "FreeFile"
id.subfunc = 1
id.callname = "func_freefile"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_FREEFILE"
regid

clearid
id.n = "Name"
id.subfunc = 2
id.callname = "sub_name"
id.args = 2
id.arg = MKL$(STRINGTYPE - ISPOINTER) + MKL$(STRINGTYPE - ISPOINTER)
id.specialformat = "?{As}?"
id.hr_syntax = "NAME oldFileOrFolderName$ AS newFileOrFolderName$"
regid

clearid
id.n = "Kill"
id.subfunc = 2
id.callname = "sub_kill"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.hr_syntax = "KILL fileSpec$"
regid

clearid
id.n = "ChDir"
id.subfunc = 2
id.callname = "sub_chdir"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.hr_syntax = "CHDIR path$"
regid

clearid
id.n = "MkDir"
id.subfunc = 2
id.callname = "sub_mkdir"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.hr_syntax = "MKDIR pathSpec$"
regid

clearid
id.n = "RmDir"
id.subfunc = 2
id.callname = "sub_rmdir"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.hr_syntax = "RMDIR path$"
regid

clearid
id.n = "Chain"
id.subfunc = 2
id.callname = "sub_chain"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.hr_syntax = "CHAIN moduleName$"
regid


clearid
id.n = "Shell"
id.subfunc = 2
id.callname = "sub_shell2"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.specialformat = "{_Hide}[{_DontWait}][?]"
id.secondargmustbe = "_Hide"
id.hr_syntax = "SHELL [_DONTWAIT] [_HIDE] commandToRun$"
regid

clearid
id.n = "Shell"
id.subfunc = 2
id.callname = "sub_shell3"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.specialformat = "{_DontWait}[{_Hide}][?]"
id.secondargmustbe = "_DontWait"
id.hr_syntax = "SHELL [_DONTWAIT] [_HIDE] commandToRun$"
regid

clearid
id.n = "Shell"
id.subfunc = 2
id.callname = "sub_shell"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.specialformat = "[?]"
'id.secondargcantbe = "_HIDE"
id.hr_syntax = "SHELL [_DONTWAIT] [_HIDE] commandToRun$"
regid

clearid
id.n = "Shell"
id.subfunc = 1
id.callname = "func_shell"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.ret = INTEGER64TYPE - ISPOINTER
id.hr_syntax = "SHELL(commandToRun$)"
regid

clearid
id.n = qbnexprefix$ + "ShellHide"
id.subfunc = 1
id.callname = "func__shellhide"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.ret = INTEGER64TYPE - ISPOINTER
id.hr_syntax = "_SHELLHIDE(commandToRun$)"
regid

clearid
id.n = "Command"
id.musthave = "$"
id.subfunc = 1
id.callname = "func_command"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = STRINGTYPE - ISPOINTER
id.specialformat = "[?]"
id.hr_syntax = "COMMAND$[(index%)]"
regid

clearid
id.n = qbnexprefix$ + "CommandCount"
id.subfunc = 1
id.callname = "func__commandcount"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_COMMANDCOUNT"
regid


