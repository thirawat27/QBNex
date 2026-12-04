' ============================================================================
' QBNex Standard Library - OOP Foundation: Interfaces
' ============================================================================

'$IMPORT:'oop.class'

TYPE QBNex_InterfaceInfo
    InterfaceName AS STRING * 64
END TYPE

DIM SHARED QBNEX_InterfaceCount AS LONG
DIM SHARED QBNEX_InterfaceRegistry(1 TO 256) AS QBNex_InterfaceInfo
DIM SHARED QBNEX_ClassInterfaceCount(1 TO 256) AS LONG
DIM SHARED QBNEX_ClassInterfaces(1 TO 256, 1 TO 32) AS LONG

FUNCTION QBNEX_FindInterface& (libInterfaceName AS STRING)
    DIM libI AS LONG
    DIM libLookupName AS STRING

    libLookupName = UCASE$(RTRIM$(libInterfaceName))
    FOR libI = 1 TO QBNEX_InterfaceCount
        IF UCASE$(RTRIM$(QBNEX_InterfaceRegistry(libI).InterfaceName)) = libLookupName THEN
            QBNEX_FindInterface = libI
            EXIT FUNCTION
        END IF
    NEXT
    QBNEX_FindInterface = 0
END FUNCTION

FUNCTION QBNEX_RegisterInterfaceName& (libInterfaceName AS STRING)
    DIM libInterfaceID AS LONG

    libInterfaceID = QBNEX_FindInterface(libInterfaceName)
    IF libInterfaceID <> 0 THEN
        QBNEX_RegisterInterfaceName = libInterfaceID
        EXIT FUNCTION
    END IF

    IF QBNEX_InterfaceCount >= 256 THEN
        PRINT "ERROR: Maximum interface limit exceeded"
        QBNEX_RegisterInterfaceName = 0
        EXIT FUNCTION
    END IF
    QBNEX_InterfaceCount = QBNEX_InterfaceCount + 1

    QBNEX_InterfaceRegistry(QBNEX_InterfaceCount).InterfaceName = RTRIM$(libInterfaceName)
    QBNEX_RegisterInterfaceName = QBNEX_InterfaceCount
END FUNCTION

FUNCTION QBNEX_EnsureInterfaceName& (libInterfaceName AS STRING)
    DIM libInterfaceID AS LONG

    libInterfaceID = QBNEX_FindInterface(libInterfaceName)
    IF libInterfaceID = 0 THEN libInterfaceID = QBNEX_RegisterInterfaceName(libInterfaceName)
    QBNEX_EnsureInterfaceName = libInterfaceID
END FUNCTION

SUB QBNEX_RegisterInterface (libClassID AS LONG, libInterfaceName AS STRING)
    DIM libInterfaceID AS LONG
    DIM libIndex AS LONG
    DIM libCount AS LONG

    IF libClassID < 1 OR libClassID > QBNEX_ClassCount THEN EXIT SUB

    libInterfaceID = QBNEX_RegisterInterfaceName(libInterfaceName)
    libCount = QBNEX_ClassInterfaceCount(libClassID)

    FOR libIndex = 1 TO libCount
        IF QBNEX_ClassInterfaces(libClassID, libIndex) = libInterfaceID THEN EXIT SUB
    NEXT

    libCount = libCount + 1
    IF libCount > 32 THEN
        PRINT "ERROR: Maximum interface limit exceeded"
        EXIT SUB
    END IF

    QBNEX_ClassInterfaces(libClassID, libCount) = libInterfaceID
    QBNEX_ClassInterfaceCount(libClassID) = libCount
END SUB

FUNCTION QBNEX_Implements& (libClassID AS LONG, libInterfaceName AS STRING)
    DIM libInterfaceID AS LONG
    DIM libCurrentID AS LONG
    DIM libIndex AS LONG

    libInterfaceID = QBNEX_FindInterface(libInterfaceName)
    IF libInterfaceID = 0 THEN
        QBNEX_Implements = 0
        EXIT FUNCTION
    END IF

    libCurrentID = libClassID
    DO WHILE libCurrentID > 0 AND libCurrentID <= QBNEX_ClassCount
        FOR libIndex = 1 TO QBNEX_ClassInterfaceCount(libCurrentID)
            IF QBNEX_ClassInterfaces(libCurrentID, libIndex) = libInterfaceID THEN
                QBNEX_Implements = -1
                EXIT FUNCTION
            END IF
        NEXT
        libCurrentID = QBNEX_ClassRegistry(libCurrentID).BaseClassID
    LOOP
    QBNEX_Implements = 0
END FUNCTION
