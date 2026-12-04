'===============================================================================
' QBNex Standard Library - result ('$IMPORT:'result')
'===============================================================================
' A value or an error, returned from your own SUBs instead of raising ERROR.
' Read the fields directly; the SUBs set them.
'
'   SUB LoadConfig (r AS Result)
'       IF _FILEEXISTS("app.ini") = 0 THEN r.Fail "app.ini is missing", 53: EXIT SUB
'       r.Ok "loaded"
'   END SUB
'
'   DIM r AS Result
'   LoadConfig r
'   IF r.Failed THEN r.Context "starting": PRINT r.Message ELSE PRINT r.Value
'===============================================================================

TYPE Result
    Failed AS LONG
    Value AS STRING
    Message AS STRING
    Code AS LONG
END TYPE

' Success with value (clears an earlier error).
SUB Result_Ok (libR AS Result, OPTIONAL libValue AS STRING = "")
    libR.Failed = 0
    libR.Value = libValue
    libR.Message = ""
    libR.Code = 0
END SUB

' An error with message and code (default 1).
SUB Result_Fail (libR AS Result, libMessage AS STRING, OPTIONAL libCode AS LONG = 1)
    libR.Failed = -1
    libR.Value = ""
    libR.Message = libMessage
    libR.Code = libCode
END SUB

' Puts "where: " in front of the message of an error, to say where it happened.
SUB Result_Context (libR AS Result, libWhere AS STRING)
    IF libR.Failed THEN libR.Message = libWhere + ": " + libR.Message
END SUB
