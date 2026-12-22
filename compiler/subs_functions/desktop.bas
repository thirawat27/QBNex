'Desktop, keyboard state, full screen, clipboard, TCP/IP, environment, program timing (part of subs_functions.bas)

clearid
id.n = qbnexprefix$ + "ScreenX"
id.subfunc = 1
id.callname = "func__screenx"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_SCREENX"
regid

clearid
id.n = qbnexprefix$ + "ScreenY"
id.subfunc = 1
id.callname = "func__screeny"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_SCREENY"
regid

clearid
id.n = qbnexprefix$ + "ScreenMove"
id.subfunc = 2
id.callname = "sub__screenmove"
id.args = 2
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[{_Middle}][?,?]"
id.hr_syntax = "_SCREENMOVE x, y or _SCREENMOVE _Middle"
regid

clearid
id.n = qbnexprefix$ + "MouseMove"
id.subfunc = 2
id.callname = "sub__mousemove"
id.args = 2
id.arg = MKL$(SINGLETYPE - ISPOINTER) + MKL$(SINGLETYPE - ISPOINTER)
id.hr_syntax = "_MOUSEMOVE x, y"
regid

clearid
id.n = qbnexprefix$ + "OS"
id.musthave = "$"
id.subfunc = 1
id.callname = "func__os"
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "_OS$"
regid

clearid
id.n = qbnexprefix$ + "Title"
id.musthave = "$"
id.subfunc = 1
id.callname = "func__title"
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "_TITLE$"
regid

clearid
id.n = qbnexprefix$ + "MapUnicode"
id.subfunc = 2
id.callname = "sub__mapunicode"
id.args = 2
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "?{To}?"
id.hr_syntax = "_MAPUNICODE unicode& TO asciiCode%"
regid

clearid
id.n = qbnexprefix$ + "MapUnicode"
id.subfunc = 1
id.callname = "func__mapunicode"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_MAPUNICODE(asciiCode%)"
regid

clearid
id.n = qbnexprefix$ + "KeyDown"
id.subfunc = 1
id.callname = "func__keydown"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_KEYDOWN(code&)"
regid

clearid
id.n = qbnexprefix$ + "KeyHit"
id.subfunc = 1
id.callname = "func__keyhit"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_KEYHIT"
regid

clearid
id.n = qbnexprefix$ + "WindowHandle"
id.subfunc = 1
id.callname = "func__handle"
id.ret = INTEGER64TYPE - ISPOINTER
id.hr_syntax = "_WINDOWHANDLE"
regid

clearid
id.n = "Files"
id.subfunc = 2
id.callname = "sub_files"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.specialformat = "[?]"
id.hr_syntax = "FILES fileSpec$"
regid

clearid
id.n = qbnexprefix$ + "PrintImage": id.Dependency = DEPENDENCY_PRINTER
id.subfunc = 2
id.callname = "sub__printimage"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
''proposed version:
''id.specialformat = "[_SQUAREPIXELS][?][,(?,?)-(?,?)]"
id.hr_syntax = "_PRINTIMAGE imageHandle&"
regid

'remote desktop

clearid
id.n = qbnexprefix$ + "ScreenClick"
id.subfunc = 2
id.callname = "sub__screenclick"
id.args = 3
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "?,?[,?]"
id.hr_syntax = "_SCREENCLICK x, y[, button%]"
regid

clearid
id.n = qbnexprefix$ + "ScreenPrint"
id.subfunc = 2
id.callname = "sub__screenprint"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.hr_syntax = "_SCREENPRINT text$"
regid

clearid
id.n = qbnexprefix$ + "ScreenImage": id.Dependency = DEPENDENCY_SCREENIMAGE
id.subfunc = 1
id.callname = "func__screenimage"
id.args = 4
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?,?,?,?]"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_SCREENIMAGE(column1, row1, column2, row2)"
regid


clearid
id.n = "Lock"
id.subfunc = 2
id.callname = "sub_lock"
id.args = 3
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(INTEGER64TYPE - ISPOINTER) + MKL$(INTEGER64TYPE - ISPOINTER)
id.specialformat = "[#]?[,[?][{To}?]]"
id.hr_syntax = "LOCK #fileNumber%, record& or LOCK #fileNumber% firstRecord& TO lastRecord&"
regid

clearid
id.n = "Unlock"
id.subfunc = 2
id.callname = "sub_unlock"
id.args = 3
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(INTEGER64TYPE - ISPOINTER) + MKL$(INTEGER64TYPE - ISPOINTER)
id.specialformat = "[#]?[,[?][{To}?]]"
id.hr_syntax = "UNLOCK #fileNumber%, record& or UNLOCK #fileNumber% firstRecord& TO lastRecord&"
regid

clearid
id.n = qbnexprefix$ + "FreeTimer"
id.subfunc = 1
id.callname = "func__freetimer"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_FREETIMER"
regid

clearid
id.n = "Timer"
id.subfunc = 2
id.callname = "sub_timer"
id.args = 2
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[(?)]{On|Off|Stop|Free}"
id.hr_syntax = "TIMER[(number%)] {On|Off|Stop|Free}"
regid

clearid
id.n = qbnexprefix$ + "FullScreen"
id.subfunc = 2
id.callname = "sub__fullscreen"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[{_Off|_Stretch|_SquarePixels|Off}][,{_Smooth}]"
id.hr_syntax = "_FULLSCREEN [{_Off|_Stretch|_SquarePixels|Off}][,{_Smooth}]"
regid

clearid
id.n = qbnexprefix$ + "AllowFullScreen"
id.subfunc = 2
id.callname = "sub__allowfullscreen"
id.args = 2
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[{_Stretch|_SquarePixels|_Off|_All|Off}][,{_Smooth|_Off|_All|Off}]"
id.hr_syntax = "_ALLOWFULLSCREEN [{_Stretch|_SquarePixels|_Off|_All|Off}][,{_Smooth|_Off|_All|Off}]"
regid

clearid
id.n = qbnexprefix$ + "FullScreen"
id.subfunc = 1
id.callname = "func__fullscreen"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_FULLSCREEN"
regid

clearid
id.n = qbnexprefix$ + "Smooth"
id.subfunc = 1
id.callname = "func__fullscreensmooth"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_SMOOTH"
regid

clearid
id.n = qbnexprefix$ + "WindowHasFocus"
id.subfunc = 1
id.callname = "func__hasfocus"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_WINDOWHASFOCUS"
regid

clearid
id.n = qbnexprefix$ + "Clipboard"
id.musthave = "$"
id.subfunc = 2
id.callname = "sub__clipboard"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.specialformat = "=?"
id.hr_syntax = "_CLIPBOARD$ = text$"
regid

clearid
id.n = qbnexprefix$ + "Clipboard"
id.musthave = "$"
id.subfunc = 1
id.callname = "func__clipboard"
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "_CLIPBOARD$"
regid

clearid
id.n = qbnexprefix$ + "ClipboardImage": id.Dependency = DEPENDENCY_SCREENIMAGE
id.subfunc = 1
id.callname = "func__clipboardimage"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_CLIPBOARDIMAGE"
regid

clearid
id.n = qbnexprefix$ + "ClipboardImage": id.Dependency = DEPENDENCY_SCREENIMAGE
id.subfunc = 2
id.callname = "sub__clipboardimage"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "=?"
id.hr_syntax = "_CLIPBOARDIMAGE = existingImageHandle&"
regid

clearid
id.n = qbnexprefix$ + "Exit"
id.subfunc = 1
id.callname = "func__exit"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_EXIT"
regid

clearid
id.n = qbnexprefix$ + "OpenHost": id.Dependency = DEPENDENCY_SOCKETS
id.subfunc = 1
id.callname = "func__openhost"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_OPENHOST(" + CHR$(34) + "TCP/IP:portNumber" + CHR$(34) + ")"
regid

clearid
id.n = qbnexprefix$ + "Connected"
id.subfunc = 1
id.callname = "func__connected"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_CONNECTED(connectionHandle&)"
regid

clearid
id.n = qbnexprefix$ + "ConnectionAddress"
id.mayhave = "$"
id.subfunc = 1
id.callname = "func__connectionaddress"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "_CONNECTIONADDRESS(connectionHandle&)"
regid

clearid
id.n = qbnexprefix$ + "OpenConnection"
id.subfunc = 1
id.callname = "func__openconnection"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_OPENCONNECTION(hostHandle)"
regid

clearid
id.n = qbnexprefix$ + "OpenClient": id.Dependency = DEPENDENCY_SOCKETS
id.subfunc = 1
id.callname = "func__openclient"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_OPENCLIENT(" + CHR$(34) + "TCP/IP:port:address" + CHR$(34) + ")"
regid


clearid
id.n = qbnexprefix$ + "EnvironCount"
id.subfunc = 1
id.callname = "func__environcount"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_ENVIRONCOUNT"
regid

clearid
id.n = "Environ"
id.musthave = "$"
id.subfunc = 1
id.callname = "func_environ"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "ENVIRON$(listIndex%) or ENVIRON$(systemID$)"
regid

clearid
id.n = "Environ"
id.subfunc = 2
id.callname = "sub_environ"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.hr_syntax = "ENVIRON stringExpression$"
regid

clearid
id.n = qbnexprefix$ + "ErrorLine"
id.subfunc = 1
id.callname = "func__errorline"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_ERRORLINE"
regid

clearid
id.n = qbnexprefix$ + "InclErrorLine"
id.subfunc = 1
id.callname = "func__inclerrorline"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_INCLERRORLINE"
regid

clearid
id.n = qbnexprefix$ + "ErrorMessage"
id.musthave = "$"
id.subfunc = 1
id.callname = "func__errormessage"
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.args = 1
id.specialformat = "[?]"
id.ret = STRINGTYPE - ISPOINTER
id.hr_syntax = "_ERRORMESSAGE$ or _ERRORMESSAGE$(errorCode%)"
regid

clearid
id.n = qbnexprefix$ + "Assert"
id.subfunc = 2
id.callname = "sub__assert"
id.args = 2
id.specialformat = "?[,?]"
id.arg = MKL$(INTEGERTYPE - ISPOINTER) + MKL$(STRINGTYPE - ISPOINTER)
id.hr_syntax = "_ASSERT condition[, errorMessage$]"
regid

clearid
id.n = qbnexprefix$ + "Display"
id.subfunc = 2
id.callname = "sub__display"
id.hr_syntax = "_DISPLAY"
regid

clearid
id.n = qbnexprefix$ + "AutoDisplay"
id.subfunc = 2
id.callname = "sub__autodisplay"
id.hr_syntax = "_AUTODISPLAY"
regid

clearid
id.n = qbnexprefix$ + "Limit"
id.subfunc = 2
id.callname = "sub__limit"
id.args = 1
id.arg = MKL$(DOUBLETYPE - ISPOINTER)
id.hr_syntax = "_LIMIT framesPerSecond!"
regid

clearid
id.n = qbnexprefix$ + "FPS"
id.subfunc = 2
id.callname = "sub__fps"
id.args = 1
id.arg = MKL$(DOUBLETYPE - ISPOINTER)
id.specialformat = "[{_Auto}][?]"
id.hr_syntax = "_FPS fps! or _FPS _Auto"
regid

clearid
id.n = qbnexprefix$ + "Delay"
id.subfunc = 2
id.callname = "sub__delay"
id.args = 1
id.arg = MKL$(DOUBLETYPE - ISPOINTER)
id.hr_syntax = "_DELAY seconds!"
regid

clearid
id.n = qbnexprefix$ + "Icon": id.Dependency = DEPENDENCY_ICON
id.subfunc = 2
id.callname = "sub__icon"
id.args = 2
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?[,?]]"
id.hr_syntax = "_ICON [mainImageHandle&[, smallImageHandle&]]"
regid

clearid
id.n = qbnexprefix$ + "Title"
id.subfunc = 2
id.callname = "sub__title"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.hr_syntax = "_TITLE text$"
regid

clearid
id.n = qbnexprefix$ + "Echo"
id.subfunc = 2
id.callname = "sub__echo"
id.args = 1
id.arg = MKL$(STRINGTYPE - ISPOINTER)
id.hr_syntax = "_ECHO text$"
regid

clearid
id.n = qbnexprefix$ + "AcceptFileDrop"
id.subfunc = 2
id.callname = "sub__filedrop"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[{On|Off}]"
id.hr_syntax = "_ACCEPTFILEDROP [{On|Off}]"
regid

clearid
id.n = qbnexprefix$ + "AcceptFileDrop"
id.subfunc = 1
id.callname = "func__filedrop"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_ACCEPTFILEDROP"
regid

clearid
id.n = qbnexprefix$ + "FinishDrop"
id.subfunc = 2
id.callname = "sub__finishdrop"
id.hr_syntax = "_FINISHDROP"
regid

clearid
id.n = qbnexprefix$ + "TotalDroppedFiles"
id.subfunc = 1
id.callname = "func__totaldroppedfiles"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_TOTALDROPPEDFILES"
regid

clearid
id.n = qbnexprefix$ + "DroppedFile"
id.mayhave = "$"
id.subfunc = 1
id.callname = "func__droppedfile"
id.ret = STRINGTYPE - ISPOINTER
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?]"
id.hr_syntax = "_DROPPEDFILE$ or _DROPPEDFILE$(index&)"
regid

clearid
id.n = "Clear"
id.subfunc = 2
id.callname = "sub_clear"
id.args = 3
id.arg = MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?][,[?][,?]]"
id.hr_syntax = "CLEAR"
regid

