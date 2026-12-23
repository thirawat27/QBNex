'The _SND... audio functions (part of subs_functions.bas)

'QBNex AUDIO

clearid
id.n = qbnexprefix$ + "SndRate"
id.subfunc = 1
id.callname = "func__sndrate"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_SNDRATE"
regid

clearid
id.n = qbnexprefix$ + "SndRaw"
id.subfunc = 2
id.callname = "sub__sndraw"
id.args = 3
id.arg = MKL$(SINGLETYPE - ISPOINTER) + MKL$(SINGLETYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "?[,[?][,?]]"
id.hr_syntax = "_SNDRAW leftSample[, rightSample][, pipeHandle&]"
regid

clearid
id.n = qbnexprefix$ + "SndRawDone"
id.subfunc = 2
id.callname = "sub__sndrawdone"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?]"
id.hr_syntax = "_SNDRAWDONE"
regid

clearid
id.n = qbnexprefix$ + "SndOpenRaw"
id.subfunc = 1
id.callname = "func__sndopenraw"
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_SNDOPENRAW"
regid

clearid
id.n = qbnexprefix$ + "SndRawLen"
id.subfunc = 1
id.callname = "func__sndrawlen"
id.args = 1
id.arg = MKL$(LONGTYPE - ISPOINTER)
id.specialformat = "[?]"
id.ret = DOUBLETYPE - ISPOINTER
id.hr_syntax = "_SNDRAWLEN"
regid

clearid
id.n = qbnexprefix$ + "SndLen"
id.subfunc = 1
id.callname = "func__sndlen"
id.args = 1
id.arg = MKL$(ULONGTYPE - ISPOINTER)
id.ret = SINGLETYPE - ISPOINTER
id.hr_syntax = "_SNDLEN(handle&)"
regid

clearid
id.n = qbnexprefix$ + "SndPaused"
id.subfunc = 1
id.callname = "func__sndpaused"
id.args = 1
id.arg = MKL$(ULONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_SNDPAUSED(handle&)"
regid

clearid
id.n = qbnexprefix$ + "SndPlayFile"
id.subfunc = 2
id.callname = "sub__sndplayfile"
id.args = 3
id.arg = MKL$(STRINGTYPE - ISPOINTER) + MKL$(LONGTYPE - ISPOINTER) + MKL$(FLOATTYPE - ISPOINTER)
id.specialformat = "?[,[?][,?]]"
id.hr_syntax = "_SNDPLAYFILE fileName$[, , volume!]"
regid

clearid
id.n = qbnexprefix$ + "SndPlayCopy"
id.subfunc = 2
id.callname = "sub__sndplaycopy"
id.args = 2
id.arg = MKL$(ULONGTYPE - ISPOINTER) + MKL$(FLOATTYPE - ISPOINTER)
id.specialformat = "?[,?]"
id.hr_syntax = "_SNDPLAYCOPY handle&[, volume!]"
regid

clearid
id.n = qbnexprefix$ + "SndStop"
id.subfunc = 2
id.callname = "sub__sndstop"
id.args = 1
id.arg = MKL$(ULONGTYPE - ISPOINTER)
id.hr_syntax = "_SNDSTOP handle&"
regid

clearid
id.n = qbnexprefix$ + "SndLoop"
id.subfunc = 2
id.callname = "sub__sndloop"
id.args = 1
id.arg = MKL$(ULONGTYPE - ISPOINTER)
id.hr_syntax = "_SNDLOOP handle&"
regid

clearid
id.n = qbnexprefix$ + "SndLimit"
id.subfunc = 2
id.callname = "sub__sndlimit"
id.args = 2
id.arg = MKL$(ULONGTYPE - ISPOINTER) + MKL$(FLOATTYPE - ISPOINTER)
id.hr_syntax = "_SNDLIMIT handle&, numberOfSeconds!"
regid

clearid
id.n = qbnexprefix$ + "SndOpen"
id.subfunc = 1
id.callname = "func__sndopen"
id.args = 2
id.arg = MKL$(STRINGTYPE - ISPOINTER) + MKL$(STRINGTYPE - ISPOINTER)
id.specialformat = "?[,?]"
id.ret = ULONGTYPE - ISPOINTER
id.hr_syntax = "_SNDOPEN(fileName$)"
regid

clearid
id.n = qbnexprefix$ + "SndSetPos"
id.subfunc = 2
id.callname = "sub__sndsetpos"
id.args = 2
id.arg = MKL$(ULONGTYPE - ISPOINTER) + MKL$(DOUBLETYPE - ISPOINTER)
id.hr_syntax = "_SNDSETPOS handle&, position!"
regid

clearid
id.n = qbnexprefix$ + "SndGetPos"
id.subfunc = 1
id.callname = "func__sndgetpos"
id.args = 1
id.arg = MKL$(ULONGTYPE - ISPOINTER)
id.ret = SINGLETYPE - ISPOINTER
id.hr_syntax = "_SNDGETPOS(handle&)"
regid

clearid
id.n = qbnexprefix$ + "SndPlaying"
id.subfunc = 1
id.callname = "func__sndplaying"
id.args = 1
id.arg = MKL$(ULONGTYPE - ISPOINTER)
id.ret = LONGTYPE - ISPOINTER
id.hr_syntax = "_SNDPLAYING(handle&)"
regid

clearid
id.n = qbnexprefix$ + "SndPause"
id.subfunc = 2
id.callname = "sub__sndpause"
id.args = 1
id.arg = MKL$(ULONGTYPE - ISPOINTER)
id.hr_syntax = "_SNDPAUSE handle&"
regid

clearid
id.n = qbnexprefix$ + "SndBal"
id.subfunc = 2
id.callname = "sub__sndbal"
id.args = 5
id.arg = MKL$(ULONGTYPE - ISPOINTER) + MKL$(FLOATTYPE - ISPOINTER) + MKL$(FLOATTYPE - ISPOINTER) + MKL$(FLOATTYPE - ISPOINTER) + MKL$(ULONGTYPE - ISPOINTER)
id.specialformat = "?,[?][,[?][,[?][,[?]]]]"
id.hr_syntax = "_SNDBAL handle&[, x!][, y!][, z!][, channel&]]"
regid


clearid
id.n = qbnexprefix$ + "SndVol"
id.subfunc = 2
id.callname = "sub__sndvol"
id.args = 2
id.arg = MKL$(ULONGTYPE - ISPOINTER) + MKL$(FLOATTYPE - ISPOINTER)
id.hr_syntax = "_SNDVOL handle&, volume!"
regid

clearid
id.n = qbnexprefix$ + "SndPlay"
id.subfunc = 2
id.callname = "sub__sndplay"
id.args = 1
id.arg = MKL$(ULONGTYPE - ISPOINTER)
id.hr_syntax = "_SNDPLAY handle&"
regid

clearid
id.n = qbnexprefix$ + "SndCopy"
id.subfunc = 1
id.callname = "func__sndcopy"
id.args = 1
id.arg = MKL$(ULONGTYPE - ISPOINTER)
id.ret = ULONGTYPE - ISPOINTER
id.hr_syntax = "_SNDCOPY(handle&)"
regid

clearid
id.n = qbnexprefix$ + "SndClose"
id.subfunc = 2
id.callname = "sub__sndclose"
id.args = 1
id.arg = MKL$(ULONGTYPE - ISPOINTER)
id.hr_syntax = "_SNDCLOSE handle&"
regid

