'===============================================================================
' QBNex Standard Library - native plumbing ('$IMPORT:'ext')
'===============================================================================
' Used by regex, hash, zip, http, utf8 and datetime. The work is done by the
' Rust library crates/runtime/ext, linked into every native program (the web
' build does not have it). A call leaves its text result in a buffer that
' Ext_Text copies out, and its error message, which becomes LastError.
'===============================================================================

'$IMPORT:'core'

DECLARE LIBRARY
    FUNCTION qb_ext_result_len&& ()
    FUNCTION qb_ext_result_copy&& (BYVAL dst AS _OFFSET, BYVAL cap AS _INTEGER64)
    FUNCTION qb_ext_error_len&& ()
    FUNCTION qb_ext_error_copy&& (BYVAL dst AS _OFFSET, BYVAL cap AS _INTEGER64)
    FUNCTION qb_ext_part_count& ()
    FUNCTION qb_ext_part&& (BYVAL index AS LONG)
END DECLARE

' The text result of the last native call.
FUNCTION Ext_Result$ ()
    DIM libN AS _INTEGER64, libCopied AS _INTEGER64, libBuffer AS STRING
    libN = qb_ext_result_len&&
    IF libN <= 0 THEN EXIT FUNCTION
    libBuffer = SPACE$(libN)
    libCopied = qb_ext_result_copy&&(_OFFSET(libBuffer), libN)
    Ext_Result$ = LEFT$(libBuffer, libCopied)
END FUNCTION

' Copies the error of the last native call into LastError.
SUB Ext_Sync ()
    DIM libN AS _INTEGER64, libCopied AS _INTEGER64, libBuffer AS STRING
    libN = qb_ext_error_len&&
    IF libN > 0 THEN
        libBuffer = SPACE$(libN)
        libCopied = qb_ext_error_copy&&(_OFFSET(libBuffer), libN)
        Core_SetError LEFT$(libBuffer, libCopied)
    ELSE
        Core_SetError ""
    END IF
END SUB

' The text of a native call that returned r (r > 0: a result is there).
FUNCTION Ext_Text$ (libR AS _INTEGER64)
    Ext_Sync
    IF libR > 0 THEN Ext_Text$ = Ext_Result$
END FUNCTION

' Number of list items the last native call left (regex groups, split parts...).
FUNCTION Ext_PartCount& ()
    Ext_PartCount& = qb_ext_part_count&
END FUNCTION

' List item i (0-based) of the last native call.
FUNCTION Ext_Part$ (libIndex AS LONG)
    IF qb_ext_part&&(libIndex) < 0 THEN EXIT FUNCTION
    Ext_Part$ = Ext_Result$
END FUNCTION
