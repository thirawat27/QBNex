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

FUNCTION QBNEX_FindInterface& (interfaceName AS STRING)
    DIM i AS LONG
    DIM lookupName AS STRING

    lookupName = UCASE$(RTRIM$(interfaceName))
    'no registered name is longer (and a cut one would match another interface)
    IF LEN(lookupName) > 64 THEN QBNEX_FindInterface = 0: EXIT FUNCTION
    FOR i = 1 TO QBNEX_InterfaceCount
        IF UCASE$(RTRIM$(QBNEX_InterfaceRegistry(i).InterfaceName)) = lookupName THEN
            QBNEX_FindInterface = i
            EXIT FUNCTION
        END IF
    NEXT
    QBNEX_FindInterface = 0
END FUNCTION

FUNCTION QBNEX_RegisterInterfaceName& (interfaceName AS STRING)
    DIM interfaceID AS LONG

    interfaceID = QBNEX_FindInterface(interfaceName)
    IF interfaceID <> 0 THEN
        QBNEX_RegisterInterfaceName = interfaceID
        EXIT FUNCTION
    END IF

    IF LEN(RTRIM$(interfaceName)) > 64 THEN
        Core_SetError "Interface name longer than 64 characters: " + RTRIM$(interfaceName)
        QBNEX_RegisterInterfaceName = 0
        EXIT FUNCTION
    END IF
    IF QBNEX_InterfaceCount >= 256 THEN
        Core_SetError "Maximum interface limit exceeded (256 interfaces): " + RTRIM$(interfaceName)
        QBNEX_RegisterInterfaceName = 0
        EXIT FUNCTION
    END IF
    QBNEX_InterfaceCount = QBNEX_InterfaceCount + 1

    QBNEX_InterfaceRegistry(QBNEX_InterfaceCount).InterfaceName = RTRIM$(interfaceName)
    QBNEX_RegisterInterfaceName = QBNEX_InterfaceCount
END FUNCTION

FUNCTION QBNEX_EnsureInterfaceName& (interfaceName AS STRING)
    DIM interfaceID AS LONG

    interfaceID = QBNEX_FindInterface(interfaceName)
    IF interfaceID = 0 THEN interfaceID = QBNEX_RegisterInterfaceName(interfaceName)
    QBNEX_EnsureInterfaceName = interfaceID
END FUNCTION

SUB QBNEX_RegisterInterface (classID AS LONG, interfaceName AS STRING)
    DIM interfaceID AS LONG
    DIM index AS LONG
    DIM count AS LONG

    IF classID < 1 OR classID > QBNEX_ClassCount THEN EXIT SUB

    interfaceID = QBNEX_RegisterInterfaceName(interfaceName)
    IF interfaceID = 0 THEN EXIT SUB
    count = QBNEX_ClassInterfaceCount(classID)

    FOR index = 1 TO count
        IF QBNEX_ClassInterfaces(classID, index) = interfaceID THEN EXIT SUB
    NEXT

    count = count + 1
    IF count > 32 THEN
        Core_SetError "Maximum interface limit exceeded (32 interfaces) for class " + QBNEX_ClassName$(classID)
        EXIT SUB
    END IF

    QBNEX_ClassInterfaces(classID, count) = interfaceID
    QBNEX_ClassInterfaceCount(classID) = count
END SUB

FUNCTION QBNEX_Implements& (classID AS LONG, interfaceName AS STRING)
    DIM interfaceID AS LONG
    DIM currentID AS LONG
    DIM index AS LONG

    interfaceID = QBNEX_FindInterface(interfaceName)
    IF interfaceID = 0 THEN
        QBNEX_Implements = 0
        EXIT FUNCTION
    END IF

    currentID = classID
    DO WHILE currentID > 0 AND currentID <= QBNEX_ClassCount
        FOR index = 1 TO QBNEX_ClassInterfaceCount(currentID)
            IF QBNEX_ClassInterfaces(currentID, index) = interfaceID THEN
                QBNEX_Implements = -1
                EXIT FUNCTION
            END IF
        NEXT
        currentID = QBNEX_ClassRegistry(currentID).BaseClassID
    LOOP
    QBNEX_Implements = 0
END FUNCTION
