FUNCTION HandleSimpleDirective% (upperLine AS STRING)
    DIM tempPos AS LONG
    DIM l$
    DIM r$

    HandleSimpleDirective% = 0

    IF LEFT$(upperLine, 5) = "$LET " THEN
        temp$ = LTRIM$(MID$(upperLine, 5))
        tempPos = INSTR(temp$, "=")
        IF tempPos = 0 THEN
            ModuleError$ = "Invalid Syntax.  $LET <flag> = <value>"
            HandleSimpleDirective% = 2
            EXIT FUNCTION
        END IF

        l$ = RTRIM$(LEFT$(temp$, tempPos - 1))
        r$ = LTRIM$(MID$(temp$, tempPos + 1))
        layout$ = SCase$("$Let ") + l$ + " = " + r$

        SetUserDefine l$, r$
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$COLOR:0" THEN
        layout$ = SCase$("$Color:0")
        addmetainclude$ = ResolveColorSupportInclude$(0)
        layoutdone = 1
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$COLOR:32" THEN
        layout$ = SCase$("$Color:32")
        addmetainclude$ = ResolveColorSupportInclude$(32)
        layoutdone = 1
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$NOPREFIX" THEN
        layout$ = SCase$("$NoPrefix")
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$VIRTUALKEYBOARD:ON" THEN
        layout$ = SCase$("$VirtualKeyboard:On")
        addWarning linenumber, inclevel, inclinenumber(inclevel), incname$(inclevel), "Deprecated feature", "$VirtualKeyboard"
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$VIRTUALKEYBOARD:OFF" THEN
        layout$ = SCase$("$VirtualKeyboard:Off")
        addWarning linenumber, inclevel, inclinenumber(inclevel), incname$(inclevel), "Deprecated feature", "$VirtualKeyboard"
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$DEBUG" THEN
        layout$ = SCase$("$Debug")
        addWarning linenumber, inclevel, inclinenumber(inclevel), incname$(inclevel), "$Debug", "$Debug is not supported in the CLI compiler"
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$CHECKING:OFF" THEN
        layout$ = SCase$("$Checking:Off") 'accepted; it no longer changes the generated code
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$CHECKING:ON" THEN
        layout$ = SCase$("$Checking:On")
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$CONSOLE" THEN
        layout$ = SCase$("$Console")
        Console = 1
        AutoConsoleOnlyEligible = 0
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$CONSOLE:ONLY" THEN
        layout$ = SCase$("$Console:Only")
        DEPENDENCY(DEPENDENCY_CONSOLE_ONLY) = DEPENDENCY(DEPENDENCY_CONSOLE_ONLY) OR 1
        Console = 1
        AutoConsoleOnlyEligible = 0
        IF prepass = 0 THEN
            HandleSimpleDirective% = 3
        ELSE
            HandleSimpleDirective% = 1
        END IF
        EXIT FUNCTION
    END IF

    IF upperLine = "$ASSERTS" THEN
        layout$ = SCase$("$Asserts")
        Asserts = 1
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$ASSERTS:CONSOLE" THEN
        layout$ = SCase$("$Asserts:Console")
        Asserts = 1
        Console = 1
        AutoConsoleOnlyEligible = 0
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    'the runner stays in its interpreter: for short or string-heavy programs (qb itself)
    'compiling to machine code costs more time and memory than it saves
    IF upperLine = "$JIT:OFF" THEN
        layout$ = SCase$("$Jit:Off")
        JitOff = 1
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$JIT:ON" THEN
        layout$ = SCase$("$Jit:On")
        JitOff = 0
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$SCREENHIDE" THEN
        layout$ = SCase$("$ScreenHide")
        ScreenHide = 1
        AutoConsoleOnlyEligible = 0
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$SCREENSHOW" THEN
        layout$ = SCase$("$ScreenShow")
        ScreenHide = 0
        AutoConsoleOnlyEligible = 0
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$RESIZE:OFF" THEN
        layout$ = SCase$("$Resize:Off")
        Resize = 0
        Resize_Scale = 0
        AutoConsoleOnlyEligible = 0
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$RESIZE:ON" THEN
        layout$ = SCase$("$Resize:On")
        Resize = 1
        Resize_Scale = 0
        AutoConsoleOnlyEligible = 0
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$RESIZE:STRETCH" THEN
        layout$ = SCase$("$Resize:Stretch")
        Resize = 1
        Resize_Scale = 1
        AutoConsoleOnlyEligible = 0
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$RESIZE:SMOOTH" THEN
        layout$ = SCase$("$Resize:Smooth")
        Resize = 1
        Resize_Scale = 2
        AutoConsoleOnlyEligible = 0
        HandleSimpleDirective% = 1
        EXIT FUNCTION
    END IF
END FUNCTION

FUNCTION HandlePrepassConditionalDirective% (upperLine AS STRING)
    DIM conditionText AS STRING
    DIM conditionResult AS INTEGER

    HandlePrepassConditionalDirective% = 0

    IF upperLine = "$END IF" OR upperLine = "$ENDIF" THEN
        IF DefineElse(ExecCounter) = 0 THEN
            ModuleError$ = "$END IF without $IF"
            HandlePrepassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        DefineElse(ExecCounter) = 0
        ExecCounter = ExecCounter - 1
        HandlePrepassConditionalDirective% = 1
        EXIT FUNCTION
    END IF

    IF LEFT$(upperLine, 4) = "$IF " THEN
        IF RIGHT$(upperLine, 5) <> " THEN" THEN
            ModuleError$ = "$IF without THEN"
            HandlePrepassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        conditionText = LTRIM$(MID$(upperLine, 4))
        conditionText = RTRIM$(LEFT$(conditionText, LEN(conditionText) - 4))

        IF ExecCounter >= 255 THEN
            ModuleError$ = "Too many nested $IF blocks (the limit is 255)"
            HandlePrepassConditionalDirective% = 2
            EXIT FUNCTION
        END IF
        ExecCounter = ExecCounter + 1
        ExecLevel(ExecCounter) = -1
        DefineElse(ExecCounter) = 1

        ModuleError$ = "": conditionResult = EvalPreIF(conditionText, ModuleError$)
        IF ModuleError$ <> "" THEN
            HandlePrepassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        IF conditionResult <> 0 THEN
            ExecLevel(ExecCounter) = ExecLevel(ExecCounter - 1)
            IF ExecLevel(ExecCounter) = 0 THEN DefineElse(ExecCounter) = DefineElse(ExecCounter) OR 4
        END IF

        HandlePrepassConditionalDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$ELSE" THEN
        IF DefineElse(ExecCounter) = 0 THEN
            ModuleError$ = "$ELSE without $IF"
            HandlePrepassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        IF DefineElse(ExecCounter) AND 2 THEN
            ModuleError$ = "$IF block already has $ELSE statement in it"
            HandlePrepassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        DefineElse(ExecCounter) = DefineElse(ExecCounter) OR 2
        IF DefineElse(ExecCounter) AND 4 THEN
            ExecLevel(ExecCounter) = -1
        ELSE
            ExecLevel(ExecCounter) = ExecLevel(ExecCounter - 1)
        END IF

        HandlePrepassConditionalDirective% = 1
        EXIT FUNCTION
    END IF

    IF LEFT$(upperLine, 5) = "$ELSE" THEN
        conditionText = LTRIM$(MID$(upperLine, 6))
        IF LEFT$(conditionText, 3) <> "IF " THEN EXIT FUNCTION

        IF DefineElse(ExecCounter) = 0 THEN
            ModuleError$ = "$ELSE IF without $IF"
            HandlePrepassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        IF DefineElse(ExecCounter) AND 2 THEN
            ModuleError$ = "$ELSE IF cannot follow $ELSE"
            HandlePrepassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        IF RIGHT$(conditionText, 5) <> " THEN" THEN
            ModuleError$ = "$ELSE IF without THEN"
            HandlePrepassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        conditionText = LTRIM$(MID$(conditionText, 3))
        conditionText = RTRIM$(LEFT$(conditionText, LEN(conditionText) - 4))

        IF DefineElse(ExecCounter) AND 4 THEN
            ExecLevel(ExecCounter) = -1
            HandlePrepassConditionalDirective% = 1
            EXIT FUNCTION
        END IF

        ModuleError$ = "": conditionResult = EvalPreIF(conditionText, ModuleError$)
        IF ModuleError$ <> "" THEN
            HandlePrepassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        IF conditionResult <> 0 THEN
            ExecLevel(ExecCounter) = ExecLevel(ExecCounter - 1)
            IF ExecLevel(ExecCounter) = 0 THEN DefineElse(ExecCounter) = DefineElse(ExecCounter) OR 4
        END IF

        HandlePrepassConditionalDirective% = 1
        EXIT FUNCTION
    END IF
END FUNCTION

FUNCTION HandlePrepassMetaDirective% (upperLine AS STRING)
    DIM equalPos AS LONG
    DIM defineName AS STRING
    DIM defineValue AS STRING
    DIM normalizedValue AS STRING
    DIM charCode AS INTEGER

    HandlePrepassMetaDirective% = 0

    IF LEFT$(upperLine, 7) = "$ERROR " THEN
        ModuleError$ = "Compilation check failed: " + LTRIM$(MID$(upperLine, 7))
        HandlePrepassMetaDirective% = 2
        EXIT FUNCTION
    END IF

    IF LEFT$(upperLine, 5) <> "$LET " THEN EXIT FUNCTION

    defineValue = LTRIM$(MID$(upperLine, 5))
    equalPos = INSTR(defineValue, "=")
    IF equalPos = 0 THEN
        ModuleError$ = "Invalid Syntax.  $LET <flag> = <value>"
        HandlePrepassMetaDirective% = 2
        EXIT FUNCTION
    END IF

    defineName = RTRIM$(LEFT$(defineValue, equalPos - 1))
    defineValue = LTRIM$(MID$(defineValue, equalPos + 1))
    IF validname(defineName) = 0 THEN
        ModuleError$ = "Invalid flag name"
        HandlePrepassMetaDirective% = 2
        EXIT FUNCTION
    END IF

    IF LEFT$(defineValue, 1) = CHR$(34) THEN defineValue = LTRIM$(MID$(defineValue, 2))
    IF RIGHT$(defineValue, 1) = CHR$(34) THEN defineValue = RTRIM$(LEFT$(defineValue, LEN(defineValue) - 1))
    IF LEFT$(defineValue, 1) = "-" THEN
        normalizedValue = "-"
        defineValue = LTRIM$(MID$(defineValue, 2))
    ELSE
        normalizedValue = ""
    END IF

    FOR i = 1 TO LEN(defineValue)
        charCode = ASC(defineValue, i)
        SELECT CASE charCode
        CASE 32
        CASE 46
            normalizedValue = normalizedValue + "."
        CASE IS < 48, IS > 90
            ModuleError$ = "Invalid value"
            HandlePrepassMetaDirective% = 2
            EXIT FUNCTION
        CASE ELSE
            normalizedValue = normalizedValue + CHR$(charCode)
        END SELECT
    NEXT
    defineValue = normalizedValue

    SetUserDefine defineName, defineValue
    HandlePrepassMetaDirective% = 1
END FUNCTION

'$LET name = value, the same in the prepass and the main pass: the flags from 8 on are the
'program's (1 to 7 are built in, VERSION among them, and are not changed), and the list
'grows past its first 1000 names instead of stopping the compiler
SUB SetUserDefine (defineName AS STRING, defineValue AS STRING)
    DIM i AS LONG
    FOR i = 8 TO UserDefineCount
        IF UserDefineName$(i) = defineName THEN
            UserDefineValue$(i) = defineValue
            EXIT SUB
        END IF
    NEXT
    IF UserDefineCount >= UBOUND(UserDefineName) THEN
        REDIM _PRESERVE UserDefineName(0 TO UBOUND(UserDefineName) * 2) AS STRING
        REDIM _PRESERVE UserDefineValue(0 TO UBOUND(UserDefineValue) * 2) AS STRING
    END IF
    UserDefineCount = UserDefineCount + 1
    UserDefineName$(UserDefineCount) = defineName
    UserDefineValue$(UserDefineCount) = defineValue
END SUB

FUNCTION HandleMainPassConditionalDirective% (upperLine AS STRING)
    DIM conditionText AS STRING
    DIM conditionResult AS INTEGER
    DIM comparePos AS LONG
    DIM compareOp AS STRING
    DIM l$
    DIM r$

    HandleMainPassConditionalDirective% = 0

    IF upperLine = "$END IF" OR upperLine = "$ENDIF" THEN
        IF DefineElse(ExecCounter) = 0 THEN
            ModuleError$ = "$END IF without $IF"
            HandleMainPassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        DefineElse(ExecCounter) = 0
        ExecCounter = ExecCounter - 1
        layout$ = SCase$("$End If")
        HandleMainPassConditionalDirective% = 1
        EXIT FUNCTION
    END IF

    IF LEFT$(upperLine, 4) = "$IF " THEN
        'a $IF right after SELECT CASE is not code before the first CASE: it may hold the
        'CASE blocks (each line it compiles is checked as usual)
        conditionText = LTRIM$(MID$(upperLine, 4))
        conditionText = RTRIM$(LEFT$(conditionText, LEN(conditionText) - 4))

        comparePos = 0
        IF comparePos = 0 THEN compareOp = "<=": comparePos = INSTR(conditionText, compareOp)
        IF comparePos = 0 THEN compareOp = "=<": comparePos = INSTR(conditionText, compareOp): compareOp = "<="
        IF comparePos = 0 THEN compareOp = ">=": comparePos = INSTR(conditionText, compareOp)
        IF comparePos = 0 THEN compareOp = "=>": comparePos = INSTR(conditionText, compareOp): compareOp = ">="
        IF comparePos = 0 THEN compareOp = "<>": comparePos = INSTR(conditionText, compareOp)
        IF comparePos = 0 THEN compareOp = "><": comparePos = INSTR(conditionText, compareOp): compareOp = "<>"
        IF comparePos = 0 THEN compareOp = "=": comparePos = INSTR(conditionText, compareOp)
        IF comparePos = 0 THEN compareOp = ">": comparePos = INSTR(conditionText, compareOp)
        IF comparePos = 0 THEN compareOp = "<": comparePos = INSTR(conditionText, compareOp)

        IF ExecCounter >= 255 THEN
            ModuleError$ = "Too many nested $IF blocks (the limit is 255)"
            HandleMainPassConditionalDirective% = 2
            EXIT FUNCTION
        END IF
        ExecCounter = ExecCounter + 1
        ExecLevel(ExecCounter) = -1
        DefineElse(ExecCounter) = 1
        ExecRef(ExecCounter) = linenumber

        ModuleError$ = "": conditionResult = EvalPreIF(conditionText, ModuleError$)
        IF ModuleError$ <> "" THEN
            HandleMainPassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        IF conditionResult <> 0 THEN
            ExecLevel(ExecCounter) = ExecLevel(ExecCounter - 1)
            IF ExecLevel(ExecCounter) = 0 THEN DefineElse(ExecCounter) = DefineElse(ExecCounter) OR 4
        END IF

        'the $IF is not pushed on the block stack (controltype): it only selects lines, so the
        'blocks of the code it encloses may open inside it and close after it, or the reverse
        IF comparePos = 0 THEN
            layout$ = SCase$("$If ") + conditionText + SCase$(" Then")
        ELSE
            l$ = RTRIM$(LEFT$(conditionText, comparePos - 1))
            r$ = LTRIM$(MID$(conditionText, comparePos + LEN(compareOp)))
            layout$ = SCase$("$If ") + l$ + " " + compareOp + " " + r$ + SCase$(" Then")
        END IF

        HandleMainPassConditionalDirective% = 1
        EXIT FUNCTION
    END IF

    IF upperLine = "$ELSE" THEN
        IF DefineElse(ExecCounter) = 0 THEN
            ModuleError$ = "$ELSE without $IF"
            HandleMainPassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        IF DefineElse(ExecCounter) AND 2 THEN
            ModuleError$ = "$IF block already has $ELSE statement in it"
            HandleMainPassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        DefineElse(ExecCounter) = DefineElse(ExecCounter) OR 2
        IF DefineElse(ExecCounter) AND 4 THEN
            ExecLevel(ExecCounter) = -1
        ELSE
            ExecLevel(ExecCounter) = ExecLevel(ExecCounter - 1)
        END IF

        layout$ = SCase$("$Else")
        HandleMainPassConditionalDirective% = 1
        EXIT FUNCTION
    END IF

    IF LEFT$(upperLine, 5) = "$ELSE" THEN
        conditionText = LTRIM$(MID$(upperLine, 6))
        IF LEFT$(conditionText, 3) <> "IF " THEN EXIT FUNCTION

        IF DefineElse(ExecCounter) = 0 THEN
            ModuleError$ = "$ELSE IF without $IF"
            HandleMainPassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        IF DefineElse(ExecCounter) AND 2 THEN
            ModuleError$ = "$ELSE IF cannot follow $ELSE"
            HandleMainPassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        IF RIGHT$(conditionText, 5) <> " THEN" THEN
            ModuleError$ = "$ELSE IF without THEN"
            HandleMainPassConditionalDirective% = 2
            EXIT FUNCTION
        END IF

        conditionText = LTRIM$(MID$(conditionText, 3))
        conditionText = RTRIM$(LEFT$(conditionText, LEN(conditionText) - 4))

        IF DefineElse(ExecCounter) AND 4 THEN
            ExecLevel(ExecCounter) = -1
        ELSE
            ModuleError$ = "": conditionResult = EvalPreIF(conditionText, ModuleError$)
            IF ModuleError$ <> "" THEN
                HandleMainPassConditionalDirective% = 2
                EXIT FUNCTION
            END IF

            IF conditionResult <> 0 THEN
                ExecLevel(ExecCounter) = ExecLevel(ExecCounter - 1)
                IF ExecLevel(ExecCounter) = 0 THEN DefineElse(ExecCounter) = DefineElse(ExecCounter) OR 4
            END IF
        END IF

        comparePos = INSTR(conditionText, "=")
        IF comparePos = 0 THEN
            layout$ = SCase$("$ElseIf ") + conditionText + SCase$(" Then")
        ELSE
            l$ = RTRIM$(LEFT$(conditionText, comparePos - 1))
            r$ = LTRIM$(MID$(conditionText, comparePos + 1))
            layout$ = SCase$("$ElseIf ") + l$ + " = " + r$ + SCase$(" Then")
        END IF

        HandleMainPassConditionalDirective% = 1
        EXIT FUNCTION
    END IF
END FUNCTION

FUNCTION ValidateVersionInfoValue% (versionInfoKey AS STRING, versionInfoValue AS STRING)
    DIM viCommas AS LONG
    DIM viStart AS LONG, viEnd AS LONG

    ValidateVersionInfoValue% = 0
    IF LEN(versionInfoValue) = 0 THEN
        ModuleError$ = "Expected $VERSIONINFO:" + versionInfoKey + "=#,#,#,# (4 comma-separated numeric values: major, minor, revision and build)"
        ValidateVersionInfoValue% = -1
        EXIT FUNCTION
    END IF

    viCommas = 0
    FOR i = 1 TO LEN(versionInfoValue)
        IF ASC(versionInfoValue, i) = 44 THEN viCommas = viCommas + 1
        IF INSTR("0123456789,", MID$(versionInfoValue, i, 1)) = 0 OR (i = LEN(versionInfoValue) AND viCommas <> 3) OR RIGHT$(versionInfoValue, 1) = "," THEN
            ModuleError$ = "Expected $VERSIONINFO:" + versionInfoKey + "=#,#,#,# (4 comma-separated numeric values: major, minor, revision and build)"
            ValidateVersionInfoValue% = -1
            EXIT FUNCTION
        END IF
    NEXT

    'each number is 16 bits in the executable's version resource
    viStart = 1
    DO
        viEnd = INSTR(viStart, versionInfoValue, ",")
        IF viEnd = 0 THEN viEnd = LEN(versionInfoValue) + 1
        IF viEnd = viStart OR VAL(MID$(versionInfoValue, viStart, viEnd - viStart)) > 65535 THEN
            ModuleError$ = "Expected $VERSIONINFO:" + versionInfoKey + "=#,#,#,# (4 comma-separated numbers from 0 to 65535: major, minor, revision and build)"
            ValidateVersionInfoValue% = -1
            EXIT FUNCTION
        END IF
        viStart = viEnd + 1
    LOOP WHILE viStart <= LEN(versionInfoValue)
END FUNCTION

FUNCTION HandleVersionInfoDirective% (upperLine AS STRING, rawLine AS STRING)
    DIM firstDelimiter AS LONG
    DIM secondDelimiter AS LONG
    DIM versionInfoKey AS STRING
    DIM versionInfoValue AS STRING

    HandleVersionInfoDirective% = 0
    IF LEFT$(upperLine, 12) <> "$VERSIONINFO" THEN EXIT FUNCTION

    firstDelimiter = INSTR(upperLine, ":")
    secondDelimiter = INSTR(firstDelimiter + 1, upperLine, "=")
    IF firstDelimiter = 0 OR secondDelimiter = 0 OR secondDelimiter = firstDelimiter + 1 THEN
        ModuleError$ = "Expected $VERSIONINFO:key=value"
        HandleVersionInfoDirective% = 2
        EXIT FUNCTION
    END IF

    versionInfoKey = LTRIM$(RTRIM$(MID$(upperLine, firstDelimiter + 1, secondDelimiter - firstDelimiter - 1)))
    versionInfoValue = StrReplace$(LTRIM$(RTRIM$(MID$(rawLine, secondDelimiter + 1))), CHR$(34), "'")

    SELECT CASE versionInfoKey
    CASE "FILEVERSION#"
        IF ValidateVersionInfoValue%(versionInfoKey, versionInfoValue) THEN
            HandleVersionInfoDirective% = 2
            EXIT FUNCTION
        END IF
        viFileVersionNum$ = versionInfoValue
        layout$ = SCase$("$VersionInfo:FILEVERSION#=") + versionInfoValue
    CASE "PRODUCTVERSION#"
        IF ValidateVersionInfoValue%(versionInfoKey, versionInfoValue) THEN
            HandleVersionInfoDirective% = 2
            EXIT FUNCTION
        END IF
        viProductVersionNum$ = versionInfoValue
        layout$ = SCase$("$VersionInfo:PRODUCTVERSION#=") + versionInfoValue
    CASE "COMPANYNAME"
        viCompanyName$ = versionInfoValue
        layout$ = SCase$("$VersionInfo:") + "CompanyName=" + versionInfoValue
    CASE "FILEDESCRIPTION"
        viFileDescription$ = versionInfoValue
        layout$ = SCase$("$VersionInfo:") + "FileDescription=" + versionInfoValue
    CASE "FILEVERSION"
        viFileVersion$ = versionInfoValue
        layout$ = SCase$("$VersionInfo:") + "FileVersion=" + versionInfoValue
    CASE "INTERNALNAME"
        viInternalName$ = versionInfoValue
        layout$ = SCase$("$VersionInfo:") + "InternalName=" + versionInfoValue
    CASE "LEGALCOPYRIGHT"
        viLegalCopyright$ = versionInfoValue
        layout$ = SCase$("$VersionInfo:") + "LegalCopyright=" + versionInfoValue
    CASE "LEGALTRADEMARKS"
        viLegalTrademarks$ = versionInfoValue
        layout$ = SCase$("$VersionInfo:") + "LegalTrademarks=" + versionInfoValue
    CASE "ORIGINALFILENAME"
        viOriginalFilename$ = versionInfoValue
        layout$ = SCase$("$VersionInfo:") + "OriginalFilename=" + versionInfoValue
    CASE "PRODUCTNAME"
        viProductName$ = versionInfoValue
        layout$ = SCase$("$VersionInfo:") + "ProductName=" + versionInfoValue
    CASE "PRODUCTVERSION"
        viProductVersion$ = versionInfoValue
        layout$ = SCase$("$VersionInfo:") + "ProductVersion=" + versionInfoValue
    CASE "COMMENTS"
        viComments$ = versionInfoValue
        layout$ = SCase$("$VersionInfo:") + "Comments=" + versionInfoValue
    CASE "WEB"
        viWeb$ = versionInfoValue
        layout$ = SCase$("$VersionInfo:") + "Web=" + versionInfoValue
    CASE ELSE
        ModuleError$ = "Invalid key. (Use FILEVERSION#, PRODUCTVERSION#, CompanyName, FileDescription, FileVersion, InternalName, LegalCopyright, LegalTrademarks, OriginalFilename, ProductName, ProductVersion, Comments or Web)"
        HandleVersionInfoDirective% = 2
        EXIT FUNCTION
    END SELECT

    VersionInfoSet = -1
    HandleVersionInfoDirective% = 1
END FUNCTION

FUNCTION HandleExeIconDirective% (upperLine AS STRING, rawLine AS STRING)
    DIM firstDelimiter AS LONG
    DIM secondDelimiter AS LONG
    DIM exeIconFile AS STRING
    DIM iconPath AS STRING
    DIM iconHandle AS LONG, iconHead AS STRING
    HandleExeIconDirective% = 0
    IF LEFT$(upperLine, 8) <> "$EXEICON" THEN EXIT FUNCTION

    IF ExeIconSet THEN
        ModuleError$ = "$EXEICON already defined"
        HandleExeIconDirective% = 2
        EXIT FUNCTION
    END IF

    firstDelimiter = INSTR(upperLine, "'")
    IF firstDelimiter = 0 THEN
        ModuleError$ = "Expected $EXEICON:'filename'"
        HandleExeIconDirective% = 2
        EXIT FUNCTION
    END IF

    secondDelimiter = INSTR(firstDelimiter + 1, upperLine, "'")
    IF secondDelimiter = 0 THEN
        ModuleError$ = "Expected $EXEICON:'filename'"
        HandleExeIconDirective% = 2
        EXIT FUNCTION
    END IF

    exeIconFile = RTRIM$(LTRIM$(MID$(rawLine, firstDelimiter + 1, secondDelimiter - firstDelimiter - 1)))
    IF LEN(exeIconFile) = 0 THEN
        ModuleError$ = "Expected $EXEICON:'filename'"
        HandleExeIconDirective% = 2
        EXIT FUNCTION
    END IF

    layout$ = SCase$("$ExeIcon:'") + exeIconFile + "'" + MID$(rawLine, secondDelimiter + 1)

    IF INSTR(_OS$, "WIN") THEN
        'a relative name (app.ico, icons\app.ico, .\app.ico) is next to the source file,
        'not in the QBNex folder the compiler works in
        IF IsAbsolutePath%(exeIconFile) = 0 THEN
            iconPath = exeIconFile
            DO WHILE LEFT$(iconPath, 2) = "./" OR LEFT$(iconPath, 2) = ".\"
                iconPath = MID$(iconPath, 3)
            LOOP
            IF LEN(path.source$) THEN iconPath = JoinPath$(path.source$, iconPath) ELSE iconPath = JoinPath$(_STARTDIR$, iconPath)
            exeIconFile = iconPath
        END IF

        IF _FILEEXISTS(exeIconFile) = 0 THEN
            ModuleError$ = "File '" + exeIconFile + "' not found"
            HandleExeIconDirective% = 2
            EXIT FUNCTION
        END IF

        'the icon goes into the executable: an .ico starts with 0, 1 (an icon) and its image count
        iconHead = STRING$(6, 0)
        iconHandle = FREEFILE
        OPEN exeIconFile FOR BINARY AS #iconHandle
        IF LOF(iconHandle) >= 6 THEN GET #iconHandle, 1, iconHead
        CLOSE #iconHandle
        IF LEFT$(iconHead, 4) <> CHR$(0) + CHR$(0) + CHR$(1) + CHR$(0) OR CVI(MID$(iconHead, 5, 2)) = 0 THEN
            ModuleError$ = "File '" + exeIconFile + "' is not an icon (.ico) file"
            HandleExeIconDirective% = 2
            EXIT FUNCTION
        END IF

    END IF

    ExeIconPath$ = exeIconFile
    ExeIconSet = linenumber
    SetDependency DEPENDENCY_ICON
    HandleExeIconDirective% = 3
END FUNCTION
