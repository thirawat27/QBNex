' A WAV file the program writes itself (half a second of 440 Hz, 8 bits, mono) is opened,
' decoded and played: the browser build has files of its own.
RATE = 22050
n& = RATE / 2
d$ = STRING$(n&, 128)
FOR i& = 0 TO n& - 1
    ASC(d$, i& + 1) = 128 + INT(100 * SIN(i& * 440 * 6.283185 / RATE))
NEXT
h$ = "RIFF" + MKL$(36 + n&) + "WAVEfmt " + MKL$(16) + MKI$(1) + MKI$(1) + MKL$(RATE) + MKL$(RATE) + MKI$(1) + MKI$(8) + "data" + MKL$(n&)
OPEN "beep.wav" FOR OUTPUT AS #1
PRINT #1, h$ + d$;
CLOSE #1
a& = _SNDOPEN("beep.wav")
b& = _SNDOPEN("beep.wav", "STREAM")
PRINT "open"; a& > 0; b& > 0; _SNDLEN(a&); _SNDLEN(b&)
m& = _SNDOPEN("none.wav")
PRINT "missing"; m&
_SNDPLAY a&
_DELAY .3
