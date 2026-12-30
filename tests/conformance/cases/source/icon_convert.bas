$CONSOLE:ONLY
' $EXEICON on Linux and macOS: the compiler turns the images of the .ico file into PNG
' (for a .desktop file) and into an Apple .icns (for an app bundle). Bitmap images are
' converted (32-bit with alpha, 1-bit with a palette and the transparency mask).
DIM ico$, bmp$, png$, f$, img&, icns$

' 2x2, 32 bits: rows bottom first, B G R A
bmp$ = Le32$(40) + Le32$(2) + Le32$(4) + Le16$(1) + Le16$(32) + STRING$(24, 0)
bmp$ = bmp$ + CHR$(0) + CHR$(0) + CHR$(255) + CHR$(255) + CHR$(0) + CHR$(255) + CHR$(0) + CHR$(255)
bmp$ = bmp$ + CHR$(255) + CHR$(0) + CHR$(0) + CHR$(255) + STRING$(4, 0)
bmp$ = bmp$ + STRING$(8, 0)
ShowPng IconBestPng$(OneImageIco$(2, bmp$))

' 2x2, 1 bit: palette black, white; the top left pixel is transparent in the mask
bmp$ = Le32$(40) + Le32$(2) + Le32$(4) + Le16$(1) + Le16$(1) + STRING$(24, 0)
bmp$ = bmp$ + Le32$(0) + CHR$(255) + CHR$(255) + CHR$(255) + CHR$(0)
bmp$ = bmp$ + CHR$(&H80) + STRING$(3, 0) + CHR$(&H40) + STRING$(3, 0)
bmp$ = bmp$ + STRING$(4, 0) + CHR$(&H80) + STRING$(3, 0)
ShowPng IconBestPng$(OneImageIco$(2, bmp$))

' no size macOS has a slot for: no .icns; a 16x16 PNG image: one icp4 entry holding it
PRINT LEN(IconIcns$(OneImageIco$(2, bmp$)))
png$ = IconPng$(STRING$(16 * 16 * 4, 200), 16, 16)
icns$ = IconIcns$(OneImageIco$(16, png$))
PRINT LEFT$(icns$, 4); " "; MID$(icns$, 9, 4); " "; MID$(icns$, 17) = png$; LEN(icns$) = LEN(png$) + 16

' of two images of one size the one with more colors; a larger one that cannot be converted
' (16 bits per pixel) leaves the smaller
bmp$ = Le32$(40) + Le32$(16) + Le32$(32) + Le16$(1) + Le16$(1) + STRING$(24 + 8 + 128, 0)
PRINT IconBestPng$(TwoImageIco$(16, bmp$, 16, png$)) = png$; MID$(IconIcns$(TwoImageIco$(16, bmp$, 16, png$)), 17) = png$
bmp$ = Le32$(40) + Le32$(32) + Le32$(64) + Le16$(1) + Le16$(16) + STRING$(24 + 2048 + 128, 0)
PRINT IconBestPng$(TwoImageIco$(32, bmp$, 16, png$)) = png$
SYSTEM

SUB ShowPng (p$)
    DIM f$, i&, fh
    f$ = "icon_convert_test.png"
    fh = FREEFILE: OPEN f$ FOR OUTPUT AS #fh: CLOSE #fh
    fh = FREEFILE: OPEN f$ FOR BINARY AS #fh: PUT #fh, , p$: CLOSE #fh
    i& = _LOADIMAGE(f$, 32)
    KILL f$
    PRINT _WIDTH(i&); _HEIGHT(i&);
    _SOURCE i&
    PRINT HEX$(POINT(0, 0)); " "; HEX$(POINT(1, 0)); " "; HEX$(POINT(0, 1)); " "; HEX$(POINT(1, 1))
    _SOURCE 0
    _FREEIMAGE i&
END SUB

FUNCTION Le16$ (v AS LONG)
    Le16$ = CHR$(v AND 255) + CHR$((v \ 256) AND 255)
END FUNCTION

FUNCTION Le32$ (v AS LONG)
    Le32$ = Le16$(v AND 65535) + Le16$((v \ 65536) AND 65535)
END FUNCTION

' an .ico file with one image of size x size pixels
FUNCTION OneImageIco$ (size AS LONG, d$)
    OneImageIco$ = Le16$(0) + Le16$(1) + Le16$(1) + CHR$(size) + CHR$(size) + CHR$(0) + CHR$(0) + Le16$(1) + Le16$(32) + Le32$(LEN(d$)) + Le32$(22) + d$
END FUNCTION

FUNCTION TwoImageIco$ (size1 AS LONG, d1$, size2 AS LONG, d2$)
    h$ = Le16$(0) + Le16$(1) + Le16$(2)
    h$ = h$ + CHR$(size1) + CHR$(size1) + CHR$(0) + CHR$(0) + Le16$(1) + Le16$(0) + Le32$(LEN(d1$)) + Le32$(38)
    h$ = h$ + CHR$(size2) + CHR$(size2) + CHR$(0) + CHR$(0) + Le16$(1) + Le16$(0) + Le32$(LEN(d2$)) + Le32$(38 + LEN(d1$))
    TwoImageIco$ = h$ + d1$ + d2$
END FUNCTION

'$INCLUDE:'../../../../compiler/utilities/icon.bas'