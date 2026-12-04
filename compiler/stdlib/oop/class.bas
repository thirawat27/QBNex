' ============================================================================
' QBNex Standard Library - OOP Foundation: Class Registry
' ============================================================================
' The first field of any "class" UDT should be a QBNex_ObjectHeader.
' This keeps the model explicit and compatible with classic BASIC TYPEs.
' Native CLASS ... END CLASS syntax in the compiler lowers into these runtime
' primitives and a generated TYPE-compatible object layout.
' ============================================================================

TYPE QBNex_ObjectHeader
    ClassID AS LONG
    Flags AS LONG
END TYPE

TYPE QBNex_ClassInfo
    ClassName AS STRING * 64
    BaseClassID AS LONG
    MethodCount AS LONG
END TYPE

TYPE QBNex_MethodSlot
    MethodName AS STRING * 64
    MethodSlot AS LONG
END TYPE

DIM SHARED QBNEX_ClassCount AS LONG
DIM SHARED QBNEX_ClassRegistry(1 TO 256) AS QBNex_ClassInfo
DIM SHARED QBNEX_MethodRegistry(1 TO 256, 1 TO 64) AS QBNex_MethodSlot

FUNCTION QBNEX_FindClass& (libClassName AS STRING)
    DIM libI AS LONG
    DIM libLookupName AS STRING

    libLookupName = UCASE$(RTRIM$(libClassName))
    FOR libI = 1 TO QBNEX_ClassCount
        IF UCASE$(RTRIM$(QBNEX_ClassRegistry(libI).ClassName)) = libLookupName THEN
            QBNEX_FindClass = libI
            EXIT FUNCTION
        END IF
    NEXT
    QBNEX_FindClass = 0
END FUNCTION

' The class named className, registered first when it is not yet (CLASS ... END CLASS
' lowers to a call of this).
FUNCTION QBNEX_EnsureClass& (libClassName AS STRING, libBaseClassID AS LONG)
    DIM libClassID AS LONG

    libClassID = QBNEX_FindClass(libClassName)
    IF libClassID = 0 THEN libClassID = QBNEX_RegisterClass(libClassName, libBaseClassID)
    QBNEX_EnsureClass = libClassID
END FUNCTION

FUNCTION QBNEX_RegisterClass& (libClassName AS STRING, libBaseClassID AS LONG)
    DIM libClassID AS LONG

    libClassID = QBNEX_FindClass(libClassName)
    IF libClassID <> 0 THEN
        QBNEX_RegisterClass = libClassID
        EXIT FUNCTION
    END IF

    IF QBNEX_ClassCount >= 256 THEN
        PRINT "ERROR: Maximum class limit exceeded"
        QBNEX_RegisterClass = 0
        EXIT FUNCTION
    END IF
    QBNEX_ClassCount = QBNEX_ClassCount + 1

    QBNEX_ClassRegistry(QBNEX_ClassCount).ClassName = RTRIM$(libClassName)
    QBNEX_ClassRegistry(QBNEX_ClassCount).BaseClassID = libBaseClassID
    QBNEX_ClassRegistry(QBNEX_ClassCount).MethodCount = 0
    QBNEX_RegisterClass = QBNEX_ClassCount
END FUNCTION

SUB QBNEX_RegisterMethod (libClassID AS LONG, libMethodName AS STRING, libMethodSlot AS LONG)
    DIM libIndex AS LONG
    DIM libCount AS LONG
    DIM libLookupName AS STRING

    IF libClassID < 1 OR libClassID > QBNEX_ClassCount THEN EXIT SUB

    libLookupName = UCASE$(RTRIM$(libMethodName))
    libCount = QBNEX_ClassRegistry(libClassID).MethodCount

    FOR libIndex = 1 TO libCount
        IF UCASE$(RTRIM$(QBNEX_MethodRegistry(libClassID, libIndex).MethodName)) = libLookupName THEN
            QBNEX_MethodRegistry(libClassID, libIndex).MethodSlot = libMethodSlot
            EXIT SUB
        END IF
    NEXT

    libCount = libCount + 1
    IF libCount > 64 THEN
        PRINT "ERROR: Maximum method limit exceeded for class "; RTRIM$(QBNEX_ClassRegistry(libClassID).ClassName)
        EXIT SUB
    END IF

    QBNEX_MethodRegistry(libClassID, libCount).MethodName = RTRIM$(libMethodName)
    QBNEX_MethodRegistry(libClassID, libCount).MethodSlot = libMethodSlot
    QBNEX_ClassRegistry(libClassID).MethodCount = libCount
END SUB

FUNCTION QBNEX_FindMethodSlot& (libClassID AS LONG, libMethodName AS STRING)
    DIM libCurrentID AS LONG
    DIM libIndex AS LONG
    DIM libLookupName AS STRING

    libCurrentID = libClassID
    libLookupName = UCASE$(RTRIM$(libMethodName))

    DO WHILE libCurrentID > 0 AND libCurrentID <= QBNEX_ClassCount
        FOR libIndex = 1 TO QBNEX_ClassRegistry(libCurrentID).MethodCount
            IF UCASE$(RTRIM$(QBNEX_MethodRegistry(libCurrentID, libIndex).MethodName)) = libLookupName THEN
                QBNEX_FindMethodSlot = QBNEX_MethodRegistry(libCurrentID, libIndex).MethodSlot
                EXIT FUNCTION
            END IF
        NEXT
        libCurrentID = QBNEX_ClassRegistry(libCurrentID).BaseClassID
    LOOP
    QBNEX_FindMethodSlot = 0
END FUNCTION

FUNCTION QBNEX_ClassName$ (libClassID AS LONG)
    IF libClassID > 0 AND libClassID <= QBNEX_ClassCount THEN
        QBNEX_ClassName = RTRIM$(QBNEX_ClassRegistry(libClassID).ClassName)
    ELSE
        QBNEX_ClassName = ""
    END IF
END FUNCTION

FUNCTION QBNEX_IsInstance& (libClassID AS LONG, libClassName AS STRING)
    DIM libLookupID AS LONG
    DIM libCurrentID AS LONG

    libLookupID = QBNEX_FindClass(libClassName)
    IF libLookupID = 0 THEN
        QBNEX_IsInstance = 0
        EXIT FUNCTION
    END IF

    libCurrentID = libClassID
    DO WHILE libCurrentID > 0 AND libCurrentID <= QBNEX_ClassCount
        IF libCurrentID = libLookupID THEN
            QBNEX_IsInstance = -1
            EXIT FUNCTION
        END IF
        libCurrentID = QBNEX_ClassRegistry(libCurrentID).BaseClassID
    LOOP
    QBNEX_IsInstance = 0
END FUNCTION

SUB QBNEX_ObjectInit (libHeader AS QBNex_ObjectHeader, libClassID AS LONG)
    libHeader.ClassID = libClassID
    libHeader.Flags = 0
END SUB

FUNCTION QBNEX_ObjectClassName$ (libHeader AS QBNex_ObjectHeader)
    QBNEX_ObjectClassName = QBNEX_ClassName$(libHeader.ClassID)
END FUNCTION

FUNCTION QBNEX_ObjectIs& (libHeader AS QBNex_ObjectHeader, libClassName AS STRING)
    QBNEX_ObjectIs = QBNEX_IsInstance(libHeader.ClassID, libClassName)
END FUNCTION
