$CONSOLE:ONLY
' Leaves an archive open: at the end of the program, or after an error with "error"
DECLARE LIBRARY
    FUNCTION qb_ext_zip_create& (BYVAL path AS _OFFSET, BYVAL pl AS _INTEGER64)
    FUNCTION qb_ext_zip_add& (BYVAL h AS LONG, BYVAL entryName AS _OFFSET, BYVAL nl AS _INTEGER64, BYVAL d AS _OFFSET, BYVAL dl AS _INTEGER64, BYVAL kind AS LONG)
END DECLARE
f$ = "open.zip": n$ = "note.txt": d$ = "left open"
h& = qb_ext_zip_create&(_OFFSET(f$), LEN(f$))
PRINT h&; qb_ext_zip_add&(h&, _OFFSET(n$), LEN(n$), _OFFSET(d$), LEN(d$), 0)
IF COMMAND$ = "error" THEN ERROR 5
