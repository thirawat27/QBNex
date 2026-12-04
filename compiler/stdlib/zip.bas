'===============================================================================
' QBNex Standard Library - zip ('$IMPORT:'zip')
'===============================================================================
' Zip archives, like Python's zipfile. Member names use "/" between folders.
' Errors leave LastError set.
'
'   DIM names AS List
'   Zip_List "a.zip", names              the member names
'   s$ = Zip_Read("a.zip", "dir/f.txt") one member
'   Zip_Extract "a.zip", "outdir"        every member (refuses "../x" names)
'   z& = Zip_Create("new.zip")
'   Zip_Write z&, "hello.txt", "hello"   a member from a string
'   Zip_AddFile z&, "docs/a.md", "a.md"  a member from a file
'   Zip_Close z&
'===============================================================================

'$IMPORT:'ext'
'$IMPORT:'collections'

DECLARE LIBRARY
    FUNCTION qb_ext_zip_list& (BYVAL path AS _OFFSET, BYVAL pl AS _INTEGER64)
    FUNCTION qb_ext_zip_read&& (BYVAL path AS _OFFSET, BYVAL pl AS _INTEGER64, BYVAL entryName AS _OFFSET, BYVAL nl AS _INTEGER64)
    FUNCTION qb_ext_zip_extract& (BYVAL path AS _OFFSET, BYVAL pl AS _INTEGER64, BYVAL dest AS _OFFSET, BYVAL dl AS _INTEGER64)
    FUNCTION qb_ext_zip_create& (BYVAL path AS _OFFSET, BYVAL pl AS _INTEGER64)
    FUNCTION qb_ext_zip_add& (BYVAL h AS LONG, BYVAL entryName AS _OFFSET, BYVAL nl AS _INTEGER64, BYVAL d AS _OFFSET, BYVAL dl AS _INTEGER64, BYVAL kind AS LONG)
    FUNCTION qb_ext_zip_close& (BYVAL h AS LONG)
END DECLARE

' Replaces the items of names with the member names of the archive.
SUB Zip_List (libArchive AS STRING, libNames AS List)
    DIM libN AS LONG, libI AS LONG
    libN = qb_ext_zip_list&(_OFFSET(libArchive), LEN(libArchive))
    Ext_Sync
    List_Clear libNames
    FOR libI = 0 TO libN - 1
        List_Add libNames, Ext_Part$(libI)
    NEXT
END SUB

' The bytes of one member.
FUNCTION Zip_Read$ (libArchive AS STRING, libMember AS STRING)
    DIM libR AS _INTEGER64
    libR = qb_ext_zip_read&&(_OFFSET(libArchive), LEN(libArchive), _OFFSET(libMember), LEN(libMember))
    Ext_Sync
    IF libR >= 0 THEN Zip_Read$ = Ext_Result$
END FUNCTION

' Writes every member under folder.
SUB Zip_Extract (libArchive AS STRING, libFolder AS STRING)
    DIM libN AS LONG
    libN = qb_ext_zip_extract&(_OFFSET(libArchive), LEN(libArchive), _OFFSET(libFolder), LEN(libFolder))
    Ext_Sync
END SUB

' Starts a new archive; returns its handle (0 on error).
FUNCTION Zip_Create& (libArchive AS STRING)
    DIM libH AS LONG
    libH = qb_ext_zip_create&(_OFFSET(libArchive), LEN(libArchive))
    Ext_Sync
    IF libH > 0 THEN Zip_Create& = libH
END FUNCTION

' Adds a member holding bytes.
SUB Zip_Write (libZ AS LONG, libMember AS STRING, libBytes AS STRING)
    DIM libR AS LONG
    libR = qb_ext_zip_add&(libZ, _OFFSET(libMember), LEN(libMember), _OFFSET(libBytes), LEN(libBytes), 0)
    Ext_Sync
END SUB

' Adds a member with the contents of the file source.
SUB Zip_AddFile (libZ AS LONG, libMember AS STRING, libSource AS STRING)
    DIM libR AS LONG
    libR = qb_ext_zip_add&(libZ, _OFFSET(libMember), LEN(libMember), _OFFSET(libSource), LEN(libSource), 1)
    Ext_Sync
END SUB

' Adds an empty folder member.
SUB Zip_AddFolder (libZ AS LONG, libMember AS STRING)
    DIM libR AS LONG
    libR = qb_ext_zip_add&(libZ, _OFFSET(libMember), LEN(libMember), 0, 0, 2)
    Ext_Sync
END SUB

' Finishes the archive and writes it.
SUB Zip_Close (libZ AS LONG)
    DIM libR AS LONG
    libR = qb_ext_zip_close&(libZ)
    Ext_Sync
END SUB
