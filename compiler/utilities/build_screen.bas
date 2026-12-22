' Screen output of a build (part of qbnex.bas)

'The build screen: a banner, a progress bar redrawn in place on its own line (a carriage
'return, no cursor addressing, so it works the same in every terminal and in a log), and
'colors. -m or the NO_COLOR environment variable give the plain ASCII form.
SUB TuiColor (c AS LONG)
    'COLOR for the compiler's own output; -m and NO_COLOR leave the colors alone
    IF MonochromeLoggingMode THEN EXIT SUB
    COLOR c
    IF c > 15 THEN tuiVT = -1 'the console now takes VT sequences
END SUB

SUB TuiTitle (t$)
    'the product name: bold, in a stronger sky blue than the soft colors around it
    TuiColor 75
    IF tuiVT AND MonochromeLoggingMode = 0 THEN PRINT CHR$(27) + "[1m" + t$ + CHR$(27) + "[22m"; ELSE PRINT t$;
END SUB

SUB TuiDefault
    'back to the terminal's own text color (light on a dark background, dark on a
    'light one); a 16-color console without VT gets light gray
    IF MonochromeLoggingMode THEN EXIT SUB
    IF tuiVT THEN PRINT CHR$(27) + "[39m"; ELSE COLOR 7
END SUB

FUNCTION U8$ (cp AS LONG)
    'UTF-8 bytes of the Unicode code point cp
    IF cp < 128 THEN U8$ = CHR$(cp): EXIT FUNCTION
    IF cp < 2048 THEN U8$ = CHR$(192 + cp \ 64) + CHR$(128 + (cp AND 63)): EXIT FUNCTION
    IF cp < 65536 THEN U8$ = CHR$(224 + cp \ 4096) + CHR$(128 + ((cp \ 64) AND 63)) + CHR$(128 + (cp AND 63)): EXIT FUNCTION
    U8$ = CHR$(240 + cp \ 262144) + CHR$(128 + ((cp \ 4096) AND 63)) + CHR$(128 + ((cp \ 64) AND 63)) + CHR$(128 + (cp AND 63))
END FUNCTION

FUNCTION TuiRepeat$ (cp AS LONG, n AS LONG)
    c$ = U8$(cp)
    r$ = ""
    FOR i = 1 TO n
        r$ = r$ + c$
    NEXT
    TuiRepeat$ = r$
END FUNCTION

SUB TuiLogoLine (a$, row AS LONG)
    'One row of the shaded logo. In a$: # full block, _ lower half, ^ upper half (the
    'letter faces) and r l = | j L (the shadow: corners and double lines). The faces
    'shade diagonally through seven soft colors of the 256-color palette, periwinkle
    'to sky blue to mint to light green; the shadow is a muted slate.
    PRINT "  ";
    lastc = -1
    FOR i = 1 TO LEN(a$)
        ch$ = MID$(a$, i, 1)
        IF INSTR("#_^", ch$) THEN
            k = ((i + row - 2) * 7) \ (LEN(a$) + 6)
            c = VAL(MID$("105111117116115114150", k * 3 + 1, 3))
        ELSE
            c = 60
        END IF
        IF ch$ <> " " AND c <> lastc THEN TuiColor c: lastc = c
        SELECT CASE ch$
            CASE "#": PRINT U8$(9608);
            CASE "_": PRINT U8$(9604);
            CASE "^": PRINT U8$(9600);
            CASE "r": PRINT U8$(9559);
            CASE "l": PRINT U8$(9556);
            CASE "=": PRINT U8$(9552);
            CASE "|": PRINT U8$(9553);
            CASE "j": PRINT U8$(9565);
            CASE "L": PRINT U8$(9562);
            CASE ELSE: PRINT ch$;
        END SELECT
    NEXT
    PRINT
    TuiDefault
END SUB

SUB TuiBanner
    '       Q        B        N         E       X
    TuiLogoLine " ######r ######r ###r   ##r#######r##r  ##r", 1
    TuiLogoLine "##l===##r##l==##r####r  ##|##l====jL##r##lj", 2
    TuiLogoLine "##|   ##|######lj##l##r ##|#####r   L###lj ", 3
    TuiLogoLine "##|__ ##|##l==##r##|L##r##|##l==j   ##l##r ", 4
    TuiLogoLine "L######lj######lj##| L####|#######r##lj ##r", 5
    TuiLogoLine " L==^^=j L=====j L=j  L===jL======jL=j  L=j", 6
    PRINT
    PRINT "  " + U8$(9889) + " ";
    TuiTitle "QBNex Compiler "
    TuiColor 114: PRINT "v" + Version$;
    TuiColor 248: PRINT "  " + U8$(183) + "  BASIC " + U8$(8594) + " QIR " + U8$(8594) + " executable"
    PRINT "  " + U8$(128196) + " ";
    TuiDefault: PRINT "Source  ";
    'one kind of separator, the system's own (the path is joined from parts)
    s$ = sourcefile
    IF INSTR(s$, "\") THEN
        FOR i = 1 TO LEN(s$)
            IF MID$(s$, i, 1) = "/" THEN MID$(s$, i, 1) = "\"
        NEXT
    END IF
    TuiColor 152: PRINT s$
    o$ = ActiveOptionsText$("  " + U8$(183) + "  ")
    IF LEN(o$) THEN
        PRINT "  " + U8$(9881) + " ";
        TuiDefault: PRINT "Options ";
        TuiColor 222: PRINT o$
    END IF
    TuiDefault
END SUB

SUB DrawCompilerProgress (percentage AS LONG)
    p = percentage
    IF p < 0 THEN p = 0
    IF p > 100 THEN p = 100
    IF MonochromeLoggingMode THEN
        x = (p * 40) \ 100
        PRINT CHR$(13) + "Preparing build files... [" + STRING$(x, "#") + STRING$(40 - x, ".") + "] " + str2$(p) + "%";
        EXIT SUB
    END IF
    'a solid indigo-blue bar of 32 cells (a color of the logo), filled in eighths
    'of a cell: full blocks, one partial block, then a dark shaded track
    e = (p * 32 * 8) \ 100
    x = e \ 8
    part = e MOD 8
    n$ = str2$(p) + "%"
    PRINT CHR$(13);
    PRINT "  " + U8$(128296) + " ";
    TuiDefault: PRINT "Building  ";
    TuiColor 105: PRINT TuiRepeat$(9608, x);
    rest = 32 - x
    IF part > 0 THEN
        PRINT U8$(9616 - part);
        rest = rest - 1
    END IF
    TuiColor 240: PRINT TuiRepeat$(9617, rest);
    TuiColor 114: PRINT SPACE$(5 - LEN(n$)) + n$;
    TuiDefault
END SUB

FUNCTION TuiElapsed$
    'build time so far, e.g. "0.8 s"
    t# = TIMER(.001) - compilerStartTime
    IF t# < 0 THEN t# = t# + 86400
    t& = INT(t# * 10 + .5)
    TuiElapsed$ = str2$(t& \ 10) + "." + str2$(t& MOD 10) + " s"
END FUNCTION

SUB FinishCompilerProgress
    IF compilerProgressVisible THEN
        IF compilerProgressLastPercentage <> 100 THEN DrawCompilerProgress 100
        IF MonochromeLoggingMode = 0 THEN
            TuiColor 248: PRINT "  " + str2$(totallinenumber) + " lines";
            TuiDefault
        END IF
        PRINT
        compilerProgressLastPercentage = -1
        compilerProgressVisible = 0
    END IF
END SUB

SUB ShowBuildComplete (outPath$)
    PRINT
    IF MonochromeLoggingMode THEN
        PRINT "Build complete: " + outPath$
        ShowRunHint outPath$
    ELSE
        PRINT "  " + U8$(9989) + " ";
        TuiColor 114: PRINT "Build complete: ";
        TuiColor 152: PRINT outPath$;
        TuiColor 248: PRINT "  (" + TuiElapsed$ + ")"
        ShowRunHint outPath$
        TuiDefault
        PRINT
    END IF
    ShowWarningSummary
    ShowUpdateNotice
END SUB

'how to start the program just built: its path from the folder qb was started in
'(--run starts it, so then nothing is shown)
SUB ShowRunHint (outPath$)
    DIM r$, s$
    IF RunAfterBuild THEN EXIT SUB
    r$ = outPath$
    s$ = _STARTDIR$
    IF RIGHT$(s$, 1) <> pathsep$ THEN s$ = s$ + pathsep$
    IF os$ = "WIN" THEN
        IF LCASE$(LEFT$(r$, LEN(s$))) = LCASE$(s$) THEN r$ = "." + pathsep$ + MID$(r$, LEN(s$) + 1)
    ELSE
        IF LEFT$(r$, LEN(s$)) = s$ THEN r$ = "." + pathsep$ + MID$(r$, LEN(s$) + 1)
    END IF
    IF INSTR(r$, " ") THEN r$ = CHR$(34) + r$ + CHR$(34)
    IF MonochromeLoggingMode THEN
        PRINT "Run it: " + r$
    ELSE
        PRINT "  " + U8$(9654) + " ";
        TuiColor 248: PRINT "Run it  ";
        TuiColor 152: PRINT r$
    END IF
END SUB

SUB ShowWarningSummary
    'how many warnings: -w printed them above; without it they are only counted.
    '-q keeps the count (it is about warnings) but drops "No warnings."
    IF IgnoreWarnings = 0 THEN
        IF ShowWarnings THEN
            IF totalWarnings = 0 THEN
                IF QuietMode THEN EXIT SUB
                TuiColor 114: PRINT "No warnings."
            ELSE
                TuiColor 222: PRINT str2$(totalWarnings) + " warning(s) shown above."
            END IF
            TuiDefault
        ELSEIF totalWarnings > 0 THEN
            TuiColor 222: PRINT str2$(totalWarnings) + " warning(s) not shown; add -w to see them."
            TuiDefault
        END IF
    END IF
END SUB

SUB CancelCompilerProgress
    'ends the progress line, so the diagnostics start on a line of their own
    IF compilerProgressVisible THEN
        PRINT
        PRINT
        compilerProgressLastPercentage = -1
        compilerProgressVisible = 0
    END IF
END SUB

'a warning or a -Werror diagnostic is printed: the progress line is cleared and not drawn
'again, so the warnings read as one list (it was drawn again after each one)
SUB HideCompilerProgress
    IF compilerProgressVisible THEN
        PRINT CHR$(13) + SPACE$(79) + CHR$(13);
        compilerProgressVisible = 0
        compilerProgressLastPercentage = -1
    END IF
    compilerProgressHidden = -1
END SUB

'-Werror: every warning was shown as a blocking diagnostic; the build stops here, before
'the program is written
SUB HaltOnPromotedWarnings
    IF WarningsAsErrors = 0 OR IgnoreWarnings OR totalWarnings = 0 THEN EXIT SUB
    _DEST _CONSOLE
    PRINT
    PRINT "[x] QBNex :: Build Halted  " + str2$(totalWarnings) + " blocking diagnostic(s) (" + str2$(totalWarnings) + " warning(s) promoted)"
    WarnIfStaleOutputBinary
    CleanupErrorHandler
    SYSTEM 1
END SUB

SUB ShowCompilerBanner
    IF compilerBannerShown = 0 THEN
        compilerStartTime = TIMER(.001)
        IF MonochromeLoggingMode THEN
            PRINT "  QQQQ    BBBB    N   N   EEEEE   X   X"
            PRINT " Q    Q   B   B   NN  N   E        X X"
            PRINT " Q  QQ    BBBB    N N N   EEEE      X"
            PRINT " Q   Q    B   B   N  NN   E        X X"
            PRINT "  QQQQ    BBBB    N   N   EEEEE   X   X"
            PRINT
            PRINT "QBNex Compiler"
            o$ = ActiveOptionsText$(", ")
            IF LEN(o$) THEN PRINT "Options: " + o$
        ELSE
            PRINT
            TuiBanner
        END IF
        PRINT
        compilerBannerShown = -1
    ELSEIF compilerProgressVisible OR compilerProgressHidden THEN
        EXIT SUB
    END IF

    compilerProgressVisible = -1
    compilerProgressLastPercentage = -1
    UpdateCompilerProgress 0
END SUB

FUNCTION SCase$ (t$)
    SCase$ = t$
END FUNCTION

SUB UpdateCompilerProgress (percentage AS LONG)
    IF compilerProgressVisible = 0 THEN EXIT SUB
    IF percentage <= compilerProgressLastPercentage THEN EXIT SUB
    DrawCompilerProgress percentage
    compilerProgressLastPercentage = percentage
END SUB

FUNCTION SCase2$ (t$)
    separator$ = sp
    newWord = -1
    temp$ = ""
    FOR i = 1 TO LEN(t$)
        s$ = MID$(t$, i, 1)
        IF newWord THEN
            IF s$ = "_" OR s$ = separator$ THEN
                temp$ = temp$ + s$
            ELSE
                temp$ = temp$ + UCASE$(s$)
                newWord = 0
            END IF
        ELSE
            IF s$ = separator$ THEN
                temp$ = temp$ + separator$
                newWord = -1
            ELSE
                temp$ = temp$ + LCASE$(s$)
            END IF
        END IF
    NEXT
    SCase2$ = temp$
END FUNCTION

