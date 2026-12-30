'$EXEICON outside Windows: the images of the .ico file as PNG (for a Linux .desktop file)
'and as an Apple .icns (for a macOS .app bundle). Every function takes and returns bytes in
'a STRING; "" means the icon has no image that can be used. Pure BASIC: no other program and
'no library is needed. Sizes and positions are _INTEGER64, so they are passed as they are.

'bytes of one image entry after the 6-byte .ico header
FUNCTION IconEntrySize&&
    IconEntrySize&& = 16
END FUNCTION

'bytes of a BITMAPINFOHEADER
FUNCTION IconBmpHeaderSize&&
    IconBmpHeaderSize&& = 40
END FUNCTION

'little-endian unsigned 16 and 32-bit numbers at byte p (1-based) of s$
FUNCTION IconLE16&& (s$, p AS _INTEGER64)
    IconLE16&& = ASC(s$, p) + ASC(s$, p + 1) * 256&&
END FUNCTION

FUNCTION IconLE32&& (s$, p AS _INTEGER64)
    IconLE32&& = IconLE16&&(s$, p) + IconLE16&&(s$, p + 2) * 65536&&
END FUNCTION

'v (0 to 2^32 - 1) as 4 big-endian bytes
FUNCTION IconBE32$ (v AS _INTEGER64)
    IconBE32$ = CHR$((v \ 16777216) AND 255) + CHR$((v \ 65536) AND 255) + CHR$((v \ 256) AND 255) + CHR$(v AND 255)
END FUNCTION

'CRC-32 of s$ (the one PNG chunks carry)
FUNCTION IconCrc32&& (s$)
    DIM t(0 TO 255) AS _INTEGER64, c AS _INTEGER64, n AS _INTEGER64, k AS _INTEGER64, i AS _INTEGER64
    FOR n = 0 TO 255
        c = n
        FOR k = 1 TO 8
            IF c AND 1 THEN c = &HEDB88320&& XOR (c \ 2) ELSE c = c \ 2
        NEXT
        t(n) = c
    NEXT
    c = &HFFFFFFFF&&
    FOR i = 1 TO LEN(s$)
        c = t((c XOR ASC(s$, i)) AND 255) XOR (c \ 256)
    NEXT
    IconCrc32&& = c XOR &HFFFFFFFF&&
END FUNCTION

FUNCTION IconPngChunk$ (kind$, d$)
    IconPngChunk$ = IconBE32$(LEN(d$)) + kind$ + d$ + IconBE32$(IconCrc32&&(kind$ + d$))
END FUNCTION

'a PNG (8-bit RGBA, no filter) of w x h pixels given as R, G, B, A bytes, top row first
FUNCTION IconPng$ (rgba$, w AS _INTEGER64, h AS _INTEGER64)
    DIM raw$, y AS _INTEGER64, rowLen AS _INTEGER64, ihdr$
    rowLen = w * 4
    raw$ = STRING$(h * (rowLen + 1), 0)
    FOR y = 0 TO h - 1
        'each row: filter type 0, then its pixels
        MID$(raw$, y * (rowLen + 1) + 2, rowLen) = MID$(rgba$, y * rowLen + 1, rowLen)
    NEXT
    ihdr$ = IconBE32$(w) + IconBE32$(h) + CHR$(8) + CHR$(6) + CHR$(0) + CHR$(0) + CHR$(0)
    'PNG keeps its image data as a zlib stream, which is what _DEFLATE$ makes
    IconPng$ = CHR$(137) + "PNG" + CHR$(13) + CHR$(10) + CHR$(26) + CHR$(10) + IconPngChunk$("IHDR", ihdr$) + IconPngChunk$("IDAT", _DEFLATE$(raw$)) + IconPngChunk$("IEND", "")
END FUNCTION

'number of images in the .ico file ico$ (0 when it is not one)
FUNCTION IconCount&& (ico$)
    DIM n AS _INTEGER64
    IF LEN(ico$) < 6 THEN EXIT FUNCTION
    IF IconLE16&&(ico$, 1) <> 0 OR IconLE16&&(ico$, 3) <> 1 THEN EXIT FUNCTION
    n = IconLE16&&(ico$, 5)
    IF LEN(ico$) < 6 + n * IconEntrySize&& THEN EXIT FUNCTION
    IconCount&& = n
END FUNCTION

'width (= height for the square images used here) of image k (1-based) of ico$; 0 when the
'image is not square or its bytes are not all in the file
FUNCTION IconSize&& (ico$, k AS _INTEGER64)
    DIM e AS _INTEGER64, w AS _INTEGER64, h AS _INTEGER64, sz AS _INTEGER64, at AS _INTEGER64
    e = 7 + (k - 1) * IconEntrySize&&
    w = ASC(ico$, e): IF w = 0 THEN w = 256
    h = ASC(ico$, e + 1): IF h = 0 THEN h = 256
    sz = IconLE32&&(ico$, e + 8)
    at = IconLE32&&(ico$, e + 12)
    IF w <> h OR sz <= 0 OR at + sz > LEN(ico$) THEN EXIT FUNCTION
    'a PNG image says its own size (an entry of 0 is 256 or more)
    IF MID$(ico$, at + 1, 4) = CHR$(137) + "PNG" AND sz >= 24 THEN
        w = IconBE32Value&&(ico$, at + 17)
        IF w <> IconBE32Value&&(ico$, at + 21) THEN EXIT FUNCTION
    END IF
    IconSize&& = w
END FUNCTION

FUNCTION IconBE32Value&& (s$, p AS _INTEGER64)
    IconBE32Value&& = ASC(s$, p) * 16777216&& + ASC(s$, p + 1) * 65536&& + ASC(s$, p + 2) * 256&& + ASC(s$, p + 3)
END FUNCTION

'image k (1-based) of ico$ as a PNG: a PNG image as it is, a bitmap converted; "" when the
'bitmap is of a kind .ico files do not use (compressed, 16 bits per pixel) or cut short
FUNCTION IconImagePng$ (ico$, k AS _INTEGER64)
    DIM e AS _INTEGER64, sz AS _INTEGER64, at AS _INTEGER64, d$, w AS _INTEGER64, h AS _INTEGER64
    DIM bpp AS _INTEGER64, comp AS _INTEGER64, colors AS _INTEGER64, pix AS _INTEGER64
    DIM xorStride AS _INTEGER64, andStride AS _INTEGER64, andAt AS _INTEGER64, rgba$
    DIM x AS _INTEGER64, y AS _INTEGER64, src AS _INTEGER64, idx AS _INTEGER64, b AS _INTEGER64
    DIM r AS LONG, g AS LONG, bl AS LONG, a AS LONG, anyAlpha AS LONG, masked AS LONG
    e = 7 + (k - 1) * IconEntrySize&&
    sz = IconLE32&&(ico$, e + 8)
    at = IconLE32&&(ico$, e + 12)
    IF sz <= 0 OR at + sz > LEN(ico$) THEN EXIT FUNCTION
    d$ = MID$(ico$, at + 1, sz)
    IF LEFT$(d$, 4) = CHR$(137) + "PNG" THEN IconImagePng$ = d$: EXIT FUNCTION
    IF sz < IconBmpHeaderSize&& THEN EXIT FUNCTION
    IF IconLE32&&(d$, 1) < IconBmpHeaderSize&& THEN EXIT FUNCTION
    w = IconLE32&&(d$, 5)
    'the height counts the colour rows and the transparency mask rows
    h = IconLE32&&(d$, 9) \ 2
    bpp = IconLE16&&(d$, 15)
    comp = IconLE32&&(d$, 17)
    colors = IconLE32&&(d$, 33)
    IF w <= 0 OR h <= 0 OR w > 1024 OR h > 1024 THEN EXIT FUNCTION
    SELECT CASE bpp
        CASE 1, 4, 8
            IF comp <> 0 THEN EXIT FUNCTION
            IF colors = 0 OR colors > 2 ^ bpp THEN colors = 2 ^ bpp
        CASE 24
            IF comp <> 0 THEN EXIT FUNCTION
            colors = 0
        CASE 32
            'BI_RGB, or BI_BITFIELDS with the usual BGRA masks after the header
            IF comp <> 0 AND comp <> 3 THEN EXIT FUNCTION
            colors = 0
            IF comp = 3 AND IconLE32&&(d$, 1) = IconBmpHeaderSize&& THEN colors = 3
        CASE ELSE
            EXIT FUNCTION
    END SELECT
    pix = IconLE32&&(d$, 1) + colors * 4 + 1
    xorStride = ((w * bpp + 31) \ 32) * 4
    andStride = ((w + 31) \ 32) * 4
    andAt = pix + xorStride * h
    IF andAt - 1 > LEN(d$) THEN EXIT FUNCTION
    'an icon without the mask rows: everything shows
    masked = (andAt - 1 + andStride * h <= LEN(d$))
    rgba$ = STRING$(w * h * 4, 0)
    FOR y = 0 TO h - 1
        'bitmap rows are stored bottom row first
        src = pix + (h - 1 - y) * xorStride
        FOR x = 0 TO w - 1
            a = 255
            SELECT CASE bpp
                CASE 32
                    bl = ASC(d$, src + x * 4): g = ASC(d$, src + x * 4 + 1): r = ASC(d$, src + x * 4 + 2): a = ASC(d$, src + x * 4 + 3)
                    IF a THEN anyAlpha = -1
                CASE 24
                    bl = ASC(d$, src + x * 3): g = ASC(d$, src + x * 3 + 1): r = ASC(d$, src + x * 3 + 2)
                CASE ELSE
                    b = ASC(d$, src + (x * bpp) \ 8)
                    SELECT CASE bpp
                        CASE 8: idx = b
                        CASE 4: IF x MOD 2 = 0 THEN idx = b \ 16 ELSE idx = b AND 15
                        CASE 1: idx = (b \ 2 ^ (7 - x MOD 8)) AND 1
                    END SELECT
                    IF idx >= colors THEN idx = 0
                    bl = ASC(d$, IconLE32&&(d$, 1) + idx * 4 + 1)
                    g = ASC(d$, IconLE32&&(d$, 1) + idx * 4 + 2)
                    r = ASC(d$, IconLE32&&(d$, 1) + idx * 4 + 3)
            END SELECT
            IF bpp <> 32 AND masked THEN
                IF IconMaskBit%(d$, andAt + (h - 1 - y) * andStride, x) THEN a = 0
            END IF
            MID$(rgba$, (y * w + x) * 4 + 1, 4) = CHR$(r) + CHR$(g) + CHR$(bl) + CHR$(a)
        NEXT
    NEXT
    'a 32-bit image with every alpha 0 is an old one that keeps its transparency in the mask
    IF bpp = 32 AND anyAlpha = 0 THEN
        FOR y = 0 TO h - 1
            FOR x = 0 TO w - 1
                a = 255
                IF masked THEN
                    IF IconMaskBit%(d$, andAt + (h - 1 - y) * andStride, x) THEN a = 0
                END IF
                MID$(rgba$, (y * w + x) * 4 + 4, 1) = CHR$(a)
            NEXT
        NEXT
    END IF
    IconImagePng$ = IconPng$(rgba$, w, h)
END FUNCTION

'bit x of the transparency mask row that starts at byte rowAt of d$: -1 for transparent
FUNCTION IconMaskBit% (d$, rowAt AS _INTEGER64, x AS _INTEGER64)
    IconMaskBit% = ((ASC(d$, rowAt + x \ 8) \ 2 ^ (7 - x MOD 8)) AND 1) <> 0
END FUNCTION

'bits per pixel of image k (1-based) of ico$, one that IconSize&& accepts; a PNG image counts as 32
FUNCTION IconDepth&& (ico$, k AS _INTEGER64)
    DIM e AS _INTEGER64, at AS _INTEGER64
    e = 7 + (k - 1) * IconEntrySize&&
    at = IconLE32&&(ico$, e + 12)
    IF MID$(ico$, at + 1, 4) = CHR$(137) + "PNG" THEN IconDepth&& = 32: EXIT FUNCTION
    IF IconLE32&&(ico$, e + 8) >= IconBmpHeaderSize&& THEN IconDepth&& = IconLE16&&(ico$, at + 15)
END FUNCTION

'the largest image of ico$ as a PNG ("" when there is none that can be used)
FUNCTION IconBestPng$ (ico$)
    IconBestPng$ = IconPngOfSize$(ico$, 0)
END FUNCTION

'the image of ico$ of size onlySize (0: of the largest) with the most colours as a PNG, or the next best
'when it cannot be converted; "" when there is none that can be used
FUNCTION IconPngOfSize$ (ico$, onlySize AS _INTEGER64)
    DIM n AS _INTEGER64, k AS _INTEGER64, best AS _INTEGER64, s AS _INTEGER64, png$
    DIM rank AS _INTEGER64, bestRank AS _INTEGER64
    n = IconCount&&(ico$)
    DIM tried(n) AS _BYTE
    DO
        best = 0: bestRank = 0
        FOR k = 1 TO n
            s = IconSize&&(ico$, k)
            IF s > 0 AND tried(k) = 0 AND (onlySize = 0 OR s = onlySize) THEN
                rank = s * 65536 + IconDepth&&(ico$, k)
                IF rank > bestRank THEN best = k: bestRank = rank
            END IF
        NEXT
        IF best = 0 THEN EXIT FUNCTION
        tried(best) = -1
        png$ = IconImagePng$(ico$, best)
    LOOP UNTIL LEN(png$)
    IconPngOfSize$ = png$
END FUNCTION

'ico$ as an Apple .icns: the best image of every size macOS has a PNG slot for; "" when the icon has
'none of those sizes
FUNCTION IconIcns$ (ico$)
    DIM i AS LONG, png$, body$
    FOR i = 0 TO 6 '16, 32, 64, 128, 256, 512, 1024
        png$ = IconPngOfSize$(ico$, 16 * 2 ^ i)
        IF LEN(png$) THEN body$ = body$ + MID$("icp4icp5icp6ic07ic08ic09ic10", i * 4 + 1, 4) + IconBE32$(LEN(png$) + 8) + png$
    NEXT
    IF LEN(body$) THEN IconIcns$ = "icns" + IconBE32$(LEN(body$) + 8) + body$
END FUNCTION
