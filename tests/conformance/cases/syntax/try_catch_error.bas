$CONSOLE:ONLY
' An error in CATCH or FINALLY of a TRY that is in the body of another TRY leaves the
' inner one at once: its FINALLY runs, then the outer CATCH.
TRY
    TRY
        ERROR 5
    CATCH e
        PRINT "inner"; e
        ERROR 7
        PRINT "wrong"
    FINALLY
        PRINT "f1"
        PRINT "f2"
    END TRY
    PRINT "wrong"
CATCH e
    PRINT "outer"; e
END TRY
TRY
    TRY
        ERROR 5
    CATCH e
        ERROR 8: PRINT "wrong"
    END TRY
    PRINT "wrong"
CATCH e
    PRINT "outer"; e
END TRY
TRY
    TRY
        PRINT "body"
    FINALLY
        ERROR 9
        PRINT "wrong"
    END TRY
    PRINT "wrong"
CATCH e
    PRINT "outer"; e
END TRY
TRY
    TRY
        ERROR 5
    CATCH e
        TRY
            ERROR 6
        CATCH d
            PRINT "deep"; d
            ERROR 10
            PRINT "wrong"
        FINALLY
            PRINT "deep f"
        END TRY
        PRINT "wrong"
    FINALLY
        PRINT "f"
    END TRY
    PRINT "wrong"
CATCH e
    PRINT "outer"; e
END TRY
TRY
    TRY
        ERROR 5
    CATCH e
        PRINT "ok"; e
    FINALLY
        PRINT "f"
    END TRY
    PRINT "goes on"
CATCH e
    PRINT "wrong"
END TRY
PRINT "end"
SYSTEM
