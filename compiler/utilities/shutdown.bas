SUB ExitCompilerProcess
    DIM exitCode AS LONG
    IF HasErrors% THEN PrintAllErrors: exitCode = 1
    IF compfailed <> 0 THEN exitCode = 1
    CleanupErrorHandler
    CloseCompilerFiles - 1
    SYSTEM exitCode
END SUB

'Closes the files of the compiler. The lock of the temp folder (#26) is closed only with
'lockToo: without it a parallel qb takes the folder, and there must be no moment between a
'close and a new lock.
SUB CloseCompilerFiles (lockToo AS LONG)
    DIM k AS LONG
    FOR k = 1 TO 255
        IF k <> 26 OR lockToo <> 0 THEN CLOSE k
    NEXT
END SUB
