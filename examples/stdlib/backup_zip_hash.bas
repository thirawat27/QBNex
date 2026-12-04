$CONSOLE:ONLY
' Backup with checksums: zip, hash and path. Packs a few files into an
' archive with a SHA-256 manifest, then extracts it and checks every file.
'$IMPORT:'zip'
'$IMPORT:'hash'
'$IMPORT:'path'
'$IMPORT:'strings'

src$ = "stdlib-backup-src"
IF NOT Path_Exists(src$) THEN MKDIR src$
DIM names(1 TO 3) AS STRING, bodies(1 TO 3) AS STRING
names(1) = "notes.txt": bodies(1) = "Buy rice." + CHR$(10) + "Call Bob."
names(2) = "config.ini": bodies(2) = "[window]" + CHR$(10) + "width=800" + CHR$(10) + "height=600"
names(3) = "data.bin"
FOR i = 0 TO 255: bodies(3) = bodies(3) + CHR$(i): NEXT
FOR i = 1 TO 3
    OPEN Path_Join(src$, names(i)) FOR BINARY AS #1
    PUT #1, , bodies(i)
    CLOSE #1
NEXT

archive$ = "stdlib-backup.zip"
manifest$ = ""
z& = Zip_Create(archive$)
FOR i = 1 TO 3
    Zip_AddFile z&, "files/" + names(i), Path_Join(src$, names(i))
    manifest$ = manifest$ + Hash_Sha256(bodies(i)) + "  " + names(i) + CHR$(10)
NEXT
Zip_Write z&, "SHA256SUMS", manifest$
Zip_Close z&

PRINT "Archive "; archive$; ":"
DIM members AS List
Zip_List archive$, members
FOR i = 0 TO members.Count - 1: PRINT "  "; members.Get(i): NEXT
PRINT
PRINT "Manifest:"
PRINT Zip_Read(archive$, "SHA256SUMS");

' Restore and verify.
Zip_Extract archive$, "stdlib-backup-out"
PRINT "Verify:"
FOR i = 1 TO 3
    f$ = Path_Join("stdlib-backup-out", "files", names(i))
    OPEN f$ FOR BINARY AS #1
    got$ = SPACE$(LOF(1)): GET #1, , got$
    CLOSE #1
    ok$ = "FAILED": IF Str_Has(manifest$, Hash_Sha256(got$) + "  " + names(i)) THEN ok$ = "ok"
    PRINT "  "; Str_PadRight(names(i), 12); LEN(got$); "bytes  crc32 "; LCASE$(HEX$(Hash_Crc32(got$))); "  "; ok$
NEXT

' Other digests and encodings of the same text.
PRINT
t$ = "QBNex"
PRINT "md5    "; Hash_Md5(t$)
PRINT "sha1   "; Hash_Sha1(t$)
PRINT "sha512 "; LEFT$(Hash_Sha512(t$), 32); "..."
PRINT "base64 "; Base64_Encode(bodies(1)); "  url-safe "; Base64_Encode(CHR$(251) + CHR$(255), -1)
PRINT "hex    "; Hex_Encode(t$); " -> "; Hex_Decode(Hex_Encode(t$))

' Clean up.
FOR i = 1 TO 3
    KILL Path_Join(src$, names(i))
    KILL Path_Join("stdlib-backup-out", "files", names(i))
NEXT
KILL Path_Join("stdlib-backup-out", "SHA256SUMS")
RMDIR Path_Join("stdlib-backup-out", "files"): RMDIR "stdlib-backup-out": RMDIR src$
KILL archive$
SYSTEM
