@echo off
setlocal EnableExtensions
rem Runtime errors go to stderr (exit code 1) instead of a modal dialog.
set "QBNEX_NO_ERROR_DIALOG=1"

set "ROOT=%~dp0"
set "REPO_ROOT=%ROOT%..\.."
set "QB=%REPO_ROOT%\qb.exe"
set "SRC=%ROOT%..\fixtures\audio_synth_success.bas"

if not exist "%QB%" (
    echo [FAIL] qb.exe not found at "%QB%"
    echo Build QBNex first, then run this smoke test again.
    exit /b 2
)

if not exist "%SRC%" (
    echo [FAIL] Audio fixture source not found at "%SRC%"
    exit /b 2
)

set "TMPDIR=%TEMP%\qbnex_audio_smoke_%RANDOM%_%RANDOM%"
mkdir "%TMPDIR%" >nul 2>&1
if errorlevel 1 (
    echo [FAIL] Could not create temp directory "%TMPDIR%"
    exit /b 2
)

set "OUT_ZMODE=%TMPDIR%\audio_zmode.txt"
set "OUT_LINK=%TMPDIR%\audio_link.txt"
set "AUDIO_EXE=%TMPDIR%\audio_synth.exe"
set "SIMPLE_SRC=%TMPDIR%\simple_beep.bas"
set "SIMPLE_EXE=%TMPDIR%\simple_beep.exe"
set "OUT_SIMPLE=%TMPDIR%\simple_beep.txt"

>"%SIMPLE_SRC%" echo PRINT "simple"
>>"%SIMPLE_SRC%" echo BEEP

"%QB%" "%SRC%" -z -o "%TMPDIR%\audio_zmode.exe" > "%OUT_ZMODE%" 2>&1
set "EC_ZMODE=%ERRORLEVEL%"
"%QB%" "%SRC%" -o "%AUDIO_EXE%" > "%OUT_LINK%" 2>&1
set "EC_LINK=%ERRORLEVEL%"
"%QB%" "%SIMPLE_SRC%" -o "%SIMPLE_EXE%" > "%OUT_SIMPLE%" 2>&1
set "EC_SIMPLE=%ERRORLEVEL%"

if not "%EC_ZMODE%"=="0" (
    echo [FAIL] Audio synth fixture should compile in -z mode.
    echo AUDIO_SMOKE_FAIL
    echo Inspect output: "%OUT_ZMODE%"
    exit /b 1
)

if not "%EC_LINK%"=="0" (
    echo [FAIL] Audio synth fixture should link as an executable.
    echo AUDIO_SMOKE_FAIL
    echo Inspect output: "%OUT_LINK%"
    exit /b 1
)

if not "%EC_SIMPLE%"=="0" (
    echo [FAIL] Simple PRINT+BEEP program should link as an executable.
    echo AUDIO_SMOKE_FAIL
    echo Inspect output: "%OUT_SIMPLE%"
    exit /b 1
)

rem Sound handles on the silent device (it plays against the clock): a streamed
rem file, _SNDLIMIT counted from the sound's start (it was engine time, so a
rem sound played half a second into the program stopped at once).
set "PLAYBACK_SRC=%TMPDIR%\playback.bas"
set "OUT_PLAYBACK=%TMPDIR%\playback.txt"
>"%PLAYBACK_SRC%" echo $CONSOLE:ONLY
>>"%PLAYBACK_SRC%" echo f$ = "qbnex_smoke_tone.wav"
>>"%PLAYBACK_SRC%" echo n^& = 22050
>>"%PLAYBACK_SRC%" echo OPEN f$ FOR BINARY AS #1
>>"%PLAYBACK_SRC%" echo h$ = "RIFF" + MKL$(36 + n^& * 2) + "WAVEfmt " + MKL$(16) + MKI$(1) + MKI$(1) + MKL$(22050) + MKL$(44100) + MKI$(2) + MKI$(16) + "data" + MKL$(n^& * 2)
>>"%PLAYBACK_SRC%" echo PUT #1, , h$
>>"%PLAYBACK_SRC%" echo s$ = SPACE$(n^& * 2)
>>"%PLAYBACK_SRC%" echo FOR i^& = 0 TO n^& - 1
>>"%PLAYBACK_SRC%" echo     MID$(s$, i^& * 2 + 1, 2) = MKI$(INT(SIN(i^& / 10) * 8000))
>>"%PLAYBACK_SRC%" echo NEXT
>>"%PLAYBACK_SRC%" echo PUT #1, , s$
>>"%PLAYBACK_SRC%" echo CLOSE #1
>>"%PLAYBACK_SRC%" echo h^& = _SNDOPEN(f$, "STREAM")
>>"%PLAYBACK_SRC%" echo PRINT "stream"; h^& ^> 0; "len"; INT(_SNDLEN(h^&) * 10 + .5) / 10
>>"%PLAYBACK_SRC%" echo _DELAY .5
>>"%PLAYBACK_SRC%" echo _SNDPLAY h^&
>>"%PLAYBACK_SRC%" echo _SNDLIMIT h^&, .4
>>"%PLAYBACK_SRC%" echo _DELAY .15
>>"%PLAYBACK_SRC%" echo PRINT "limit playing"; _SNDPLAYING(h^&)
>>"%PLAYBACK_SRC%" echo _DELAY .6
>>"%PLAYBACK_SRC%" echo PRINT "limit stopped"; _SNDPLAYING(h^&)
>>"%PLAYBACK_SRC%" echo _SNDCLOSE h^&
>>"%PLAYBACK_SRC%" echo d^& = _SNDOPEN(f$)
>>"%PLAYBACK_SRC%" echo PRINT "decoded len"; INT(_SNDLEN(d^&) * 10 + .5) / 10
>>"%PLAYBACK_SRC%" echo _SNDLOOP d^&
>>"%PLAYBACK_SRC%" echo _SNDCLOSE d^&
>>"%PLAYBACK_SRC%" echo KILL f$
>>"%PLAYBACK_SRC%" echo SYSTEM
"%QB%" "%PLAYBACK_SRC%" -o "%TMPDIR%\playback.exe" > "%OUT_PLAYBACK%" 2>&1
if not "%ERRORLEVEL%"=="0" (
    echo [FAIL] Sound handle program should compile.
    echo AUDIO_SMOKE_FAIL
    type "%OUT_PLAYBACK%"
    exit /b 1
)
set "QB_AUDIO_DEVICE=null"
set "QBNEX_HEADLESS=1"
pushd "%TMPDIR%"
.\playback.exe < nul > "%OUT_PLAYBACK%" 2>&1
set "EC_PLAYBACK=%ERRORLEVEL%"
popd
set "PLAYBACK_OK=1"
if not "%EC_PLAYBACK%"=="0" set "PLAYBACK_OK="
findstr /l /x /c:"stream-1 len 1 " "%OUT_PLAYBACK%" >nul || set "PLAYBACK_OK="
findstr /l /x /c:"limit playing-1 " "%OUT_PLAYBACK%" >nul || set "PLAYBACK_OK="
findstr /l /x /c:"limit stopped 0 " "%OUT_PLAYBACK%" >nul || set "PLAYBACK_OK="
findstr /l /x /c:"decoded len 1 " "%OUT_PLAYBACK%" >nul || set "PLAYBACK_OK="
if not defined PLAYBACK_OK (
    echo [FAIL] Sound handles on the silent device ^(exit code %EC_PLAYBACK%^):
    type "%OUT_PLAYBACK%"
    echo AUDIO_SMOKE_FAIL
    exit /b 1
)

echo AUDIO_SMOKE_OK
rmdir /s /q "%TMPDIR%" >nul 2>&1
exit /b 0
