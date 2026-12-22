' After the last line: open blocks, another pass, the executable, error traps (part of qbnex.bas)

'check for open controls (copy #1)
IF controllevel THEN
    a$ = "Unidentified open control block"
    SELECT CASE controltype(controllevel)
    CASE 1: a$ = "IF without END IF"
    CASE 2: a$ = "FOR without NEXT"
    CASE 3, 4: a$ = "DO without LOOP"
    CASE 5: a$ = "WHILE without WEND"
    CASE 10 TO 19: a$ = "SELECT CASE without END SELECT"
    CASE 32: a$ = "SUB/FUNCTION without END SUB/FUNCTION"
    END SELECT
    ControlBlock_ReportAt
    GOTO errmes
END IF
IF ExecCounter > 0 THEN linenumber = ExecRef(ExecCounter): a$ = "$IF without $END IF": GOTO errmes

IF ideindentsubs = 0 THEN
    IF LEN(subfunc) THEN a$ = "SUB/FUNCTION without END SUB/FUNCTION": GOTO errmes
END IF


'close the error handler (cannot be put in 'closemain' because subs/functions can also add error jumps to this file)



'Set cmem flags for subs/functions requiring data passed in cmem
FOR i = 1 TO idn
    IF cmemlist(i) THEN 'must be in cmem

    getid i
    IF Error_Happened THEN GOTO errmes


    IF id.sfid THEN 'it is an argument of a sub/function


    i2 = id.sfid
    x = id.sfarg


    'check if cmem flag is set, if not then set it & force recompile
    IF MID$(sfcmemargs(i2), x, 1) <> CHR$(1) THEN
        MID$(sfcmemargs(i2), x, 1) = CHR$(1)




        recompile = 1
    END IF
END IF
END IF
NEXT i

unresolved = 0
FOR i = 1 TO idn
    getid i
    IF Error_Happened THEN GOTO errmes


    IF id.subfunc THEN
        FOR i2 = 1 TO id.args
            t = CVL(MID$(id.arg, i2 * 4 - 3, 4))
            IF t > 0 THEN
                IF (t AND ISPOINTER) THEN
                    IF (t AND ISARRAY) THEN


                        nele = ASC(MID$(id.nele, i2, 1))
                        nelereq = ASC(MID$(id.nelereq, i2, 1))


                        IF nele <> nelereq THEN


                            unresolved = unresolved + 1
                            sflistn = sflistn + 1
                            IF sflistn > UBOUND(sfidlist) THEN
                                REDIM _PRESERVE sfidlist(sflistn * 2) AS LONG
                                REDIM _PRESERVE sfarglist(sflistn * 2) AS INTEGER
                                REDIM _PRESERVE sfelelist(sflistn * 2) AS INTEGER
                            END IF
                            sfidlist(sflistn) = i
                            sfarglist(sflistn) = i2
                            sfelelist(sflistn) = nelereq '0 means still unknown
                        END IF
                    END IF
                END IF
            END IF
        NEXT
    END IF
NEXT

'is recompilation required to resolve this?
'The program's code is the same whether or not the number of dimensions of an array
'parameter is known: another pass only finds a procedure that uses its parameter with
'another number of dimensions than it is given, to report it at its line. So it is worth
'one only when a call told a number the procedure did not find out itself. Every
'procedure with an array parameter that the program does not call (most of a package)
'used to cost a whole second pass.
learned = 0
IF unresolved > 0 THEN
    FOR i = 1 TO idn
        IF ids(i).sfid > 0 AND ids(i).sfarg > 0 AND ids(i).arraytype <> 0 THEN
            nelereq = ASC(ids(ids(i).sfid).nelereq, ids(i).sfarg)
            IF nelereq <> 0 AND nelereq <> arrayelementslist(i) AND nelereq <> ASC(ids(ids(i).sfid).nele, ids(i).sfarg) THEN learned = -1: EXIT FOR
        END IF
    NEXT
END IF
IF learned THEN
    IF lastunresolved = -1 THEN
        'first pass
        recompile = 1
    ELSE
        'not first pass
        IF unresolved < lastunresolved THEN
            recompile = 1
        END IF
    END IF
END IF 'unresolved
lastunresolved = unresolved

'IDEA!
'have a flag to record if anything gets resolved in a pass
'if not then it's time to stop
'the problem is the same amount of new problems may be created by a
'resolve as those that get fixed
'also/or.. could it be that previous fixes are overridden in a recompile
'          by a new fix? if so, it would give these effects



xi = 1
FOR x = 1 TO commonarraylistn
    varname$ = getelement$(commonarraylist, xi): xi = xi + 1
    typ$ = getelement$(commonarraylist, xi): xi = xi + 1
    dimmethod2 = VAL(getelement$(commonarraylist, xi)): xi = xi + 1
    dimshared2 = VAL(getelement$(commonarraylist, xi)): xi = xi + 1
    'find the array ID (try method)
    t = typname2typ(typ$)
    IF Error_Happened THEN GOTO errmes
    IF (t AND ISUDT) = 0 THEN varname$ = varname$ + type2symbol$(typ$)
    IF Error_Happened THEN GOTO errmes


    try = findid(varname$)
    IF Error_Happened THEN GOTO errmes
    DO WHILE try
        IF id.arraytype THEN GOTO foundcommonarray2
        IF try = 2 THEN findanotherid = 1: try = findid(varname$) ELSE try = 0
        IF Error_Happened THEN GOTO errmes
    LOOP
    foundcommonarray2:


    IF id.arrayelements = -1 THEN
        IF arrayelementslist(currentid) <> 0 THEN recompile = 1
    END IF
NEXT

IF vWatchDesiredState <> vWatchOn THEN
    vWatchRecompileAttempts = vWatchRecompileAttempts + 1
    recompile = 1
END IF

IF recompile THEN
    do_recompile:
    recompile = 0
    FOR closeall = 1 TO 255
        IF closeall <> 26 THEN CLOSE closeall 'keep the temp folder lock (#26): closing it lets a parallel qb take the folder
    NEXT
        'temp folder lock #26 stays held (no close/relock window)
        GOTO recompile
    END IF

    labelValidationResult = ValidatePendingLabels%
    IF labelValidationResult = 1 THEN GOTO do_recompile
    IF labelValidationResult = 2 THEN a$ = ModuleError$: GOTO errmes

    IF AutoConsoleOnlyEligible THEN
        IF DEPENDENCY(DEPENDENCY_CONSOLE_ONLY) = 0 THEN
            DEPENDENCY(DEPENDENCY_CONSOLE_ONLY) = 1
            AutoConsoleOnlyActive = -1
            Console = 1
        END IF
    END IF






    'return to 'main'
    subfunc$ = ""


    IF vWatchOn = 1 THEN
        vWatchVariable "", 1
    END IF




    FOR closeall = 1 TO 255
        IF closeall <> 26 THEN CLOSE closeall 'keep the temp folder lock (#26): closing it lets a parallel qb take the folder
    NEXT
        'temp folder lock #26 stays held (no close/relock window)

        ReportUnusedVariableWarnings
        HaltOnPromotedWarnings

        FinishCompilerProgress

        'the program is written after every check (labels, DATA, warnings) that can end the build;
        'IrFinish packs the QIR with the runner and ends the compiler
        IF HasErrors% THEN ExitCompilerProcess
        IrFinish outputfile_cmd$

        qberror_test:
        E = 1
        RESUME NEXT

        qberror:
        '_CONSOLE ON
        '_ECHO "A QB error has occurred (and you have compiled in debugging support)."
        '_ECHO "Some key information (qbnex.bas):"
        '_ECHO "Error" + STR$(ERR)
        '_ECHO "Description: " + _ERRORMESSAGE$
        '_ECHO "Line" + STR$(_ERRORLINE)
        'IF _INCLERRORLINE THEN
        '    _ECHO "Included line" + STR$(_INCLERRORLINE)
        '    _ECHO "Included file " + _INCLERRORFILE$
        'END IF
        '_ECHO ""
        '_ECHO "Loaded source file details:"
        '_ECHO "qberrorhappened =" + STR$(qberrorhappened) + "; qberrorhappenedvalue =" + STR$(qberrorhappenedvalue) + "; linenumber =" + STR$(linenumber)
        '_ECHO "ca$ = {" + ca$ + "}"
        '_ECHO "linefragment = {" + linefragment+ "}"

        IF Debug THEN ShowQbErrorDebugDisplay
        'not for the source file or an $INCLUDE file that cannot be opened (qberrorhappened
        '-1 is the probe that opens the source, -2 and -3 open an include; 53 file not found,
        '76 path not found, 75 access denied): "Cannot locate source file" or "File ... cannot
        'be read" follows
        IF NOT ((ERR = 53 OR ERR = 75 OR ERR = 76) AND qberrorhappened < 0) THEN PRINT "QIR: internal error"; ERR; "at line"; _ERRORLINE; _INCLERRORLINE; _INCLERRORFILE$

        qberrorhappenedvalue = qberrorhappened
        qberrorhappened = 1

        LogQbErrorDetails

        IF qberrorhappenedvalue >= 0 THEN
            a$ = "UNEXPECTED INTERNAL COMPILER ERROR! (error" + STR$(ERR) + " at compiler line" + STR$(_ERRORLINE) + ")": GOTO errmes 'internal comiler error
        END IF


        IF qberrorhappenedvalue = -1 THEN RESUME qberrorhappened1
        IF qberrorhappenedvalue = -2 THEN RESUME qberrorhappened2
        IF qberrorhappenedvalue = -3 THEN RESUME qberrorhappened3
        END

