@echo off
setlocal EnableExtensions
rem Runtime errors go to stderr (exit code 1) instead of a modal dialog.
set "QBNEX_NO_ERROR_DIALOG=1"

set "ROOT=%~dp0"
set "REPO_ROOT=%ROOT%..\.."
set "QB=%REPO_ROOT%\qb.exe"
set "SRC=%ROOT%..\fixtures\diagnostics_compile_error.bas"
set "SRC_INCLUDE=%ROOT%..\fixtures\diagnostics_include_chain_main.bas"
set "SRC_METHOD=%ROOT%..\fixtures\diagnostics_method_source.bas"

if not exist "%QB%" (
    echo [FAIL] qb.exe not found at "%QB%"
    echo Build QBNex first, then run this smoke test again.
    exit /b 2
)

if not exist "%SRC%" (
    echo [FAIL] Fixture source not found at "%SRC%"
    exit /b 2
)

if not exist "%SRC_INCLUDE%" (
    echo [FAIL] Include-chain fixture source not found at "%SRC_INCLUDE%"
    exit /b 2
)

set "TMPDIR=%TEMP%\qbnex_diag_smoke_%RANDOM%_%RANDOM%"
mkdir "%TMPDIR%" >nul 2>&1
if errorlevel 1 (
    echo [FAIL] Could not create temp directory "%TMPDIR%"
    exit /b 2
)

set "OUT_DEFAULT=%TMPDIR%\default_diagnostics.txt"
set "OUT_COMPACT=%TMPDIR%\compact_diagnostics.txt"
set "OUT_INCLUDE=%TMPDIR%\include_chain_diagnostics.txt"
set "OUT_METHOD=%TMPDIR%\method_source_diagnostics.txt"

"%QB%" "%SRC%" > "%OUT_DEFAULT%" 2>&1
set "EC_DEFAULT=%ERRORLEVEL%"

"%QB%" "%SRC%" --compact-errors > "%OUT_COMPACT%" 2>&1
set "EC_COMPACT=%ERRORLEVEL%"

"%QB%" "%SRC_INCLUDE%" > "%OUT_INCLUDE%" 2>&1
set "EC_INCLUDE=%ERRORLEVEL%"

"%QB%" "%SRC_METHOD%" > "%OUT_METHOD%" 2>&1

set "FAIL=0"

if "%EC_DEFAULT%"=="0" (
    echo [FAIL] Default diagnostics run should fail for invalid source.
    set "FAIL=1"
)

findstr /L /C:"[!] cause" "%OUT_DEFAULT%" >nul || (
    echo [FAIL] Default diagnostics output is missing [!] cause.
    set "FAIL=1"
)
findstr /L /C:"[+] example" "%OUT_DEFAULT%" >nul || (
    echo [FAIL] Default diagnostics output is missing [+] example.
    set "FAIL=1"
)
findstr /L /C:"[::] flow" "%OUT_DEFAULT%" >nul || (
    echo [FAIL] Default diagnostics output is missing [::] flow.
    set "FAIL=1"
)

if "%EC_COMPACT%"=="0" (
    echo [FAIL] Compact diagnostics run should fail for invalid source.
    set "FAIL=1"
)

findstr /L /C:"[!] cause" "%OUT_COMPACT%" >nul && (
    echo [FAIL] Compact diagnostics output should not include [!] cause.
    set "FAIL=1"
)
findstr /L /C:"[+] example" "%OUT_COMPACT%" >nul && (
    echo [FAIL] Compact diagnostics output should not include [+] example.
    set "FAIL=1"
)

if "%EC_INCLUDE%"=="0" (
    echo [FAIL] Include-chain diagnostics run should fail for missing nested include.
    set "FAIL=1"
)
findstr /L /C:"diagnostics_include_chain_missing.bas" "%OUT_INCLUDE%" >nul || (
    echo [FAIL] Include-chain diagnostics are missing the nested include filename.
    set "FAIL=1"
)
findstr /L /C:"diagnostics_include_chain_mid.bas" "%OUT_INCLUDE%" >nul || (
    echo [FAIL] Include-chain diagnostics are missing the parent include filename.
    set "FAIL=1"
)
findstr /L /C:"Triggered while compiling an included module." "%OUT_INCLUDE%" >nul || (
    echo [FAIL] Include-chain diagnostics are missing the location note.
    set "FAIL=1"
)
for /f %%C in ('findstr /L /C:"File diagnostics_include_chain_missing.bas not found" "%OUT_INCLUDE%" ^| "%SystemRoot%\System32\find.exe" /c /v ""') do set "COUNT_INCLUDE=%%C"
if not "%COUNT_INCLUDE%"=="1" (
    echo [FAIL] Include-chain diagnostics should render the blocking error once.
    set "FAIL=1"
)

rem An error on a line that method syntax rewrote shows the line as written.
findstr /L /C:"| x = l.Get(0)" "%OUT_METHOD%" >nul || (
    echo [FAIL] Method-syntax diagnostics do not show the source line as written.
    set "FAIL=1"
)

rem Package and keyword errors say what is wrong, without hints about other mistakes.
set "QBNEX_PACKAGES=%ROOT%..\fixtures\package_store"
call :says diagnostics_package_clash "is in the packages alpha and beta"
call :says diagnostics_package_version "is not in mlkit 0.0.9"
call :says diagnostics_keyword_name "is a QBasic keyword"
rem Blocks and arguments that do not fit are errors of the compiler.
call :says diagnostics_end_try "END TRY without TRY"
call :says diagnostics_second_catch "TRY already contains a CATCH"
call :says diagnostics_catch_after_finally "CATCH after FINALLY"
call :says diagnostics_else_in_for "ELSE without IF"
call :says diagnostics_array_for_value "takes a single value here"
call :says diagnostics_enum_text "The value of an ENUM member is a number"
call :says diagnostics_optional_no_default "Expected a default value after ="
call :says diagnostics_array_dimensions "An array has at most 64 dimensions"
call :says diagnostics_backslash_digits "C:\data\500\log.txt"
call :says diagnostics_next_comma "Error [E1005]  Expected a variable after NEXT"
call :says diagnostics_option_base_extra "Expected OPTION BASE 0 or 1"
call :says diagnostics_option_explicit_extra "Expected nothing after OPTION _EXPLICIT"
call :says diagnostics_negation_operand "Expected variable/value after '-'"
call :says diagnostics_unknown_parameter_type "diagnostics_unknown_parameter_type.bas(1"
call :says diagnostics_unknown_library_type "diagnostics_unknown_library_type.bas(2"
call :says diagnostics_open_type_after_sub "TYPE without END TYPE"
call :says diagnostics_const_unknown_after_sub "diagnostics_const_unknown_after_sub.bas(5"

if "%FAIL%"=="0" (
    echo DIAGNOSTICS_SMOKE_OK
    echo Source fixture: "%SRC%"
    echo Output samples:
    echo   Default: "%OUT_DEFAULT%"
    echo   Compact: "%OUT_COMPACT%"
    echo   Include: "%OUT_INCLUDE%"
    rmdir /s /q "%TMPDIR%" >nul 2>&1
    exit /b 0
)

echo DIAGNOSTICS_SMOKE_FAIL
echo Source fixture: "%SRC%"
echo Inspect outputs:
echo   Default: "%OUT_DEFAULT%"
echo   Compact: "%OUT_COMPACT%"
echo   Include: "%OUT_INCLUDE%"
exit /b 1

rem :says FIXTURE TEXT - compiling the fixture fails with TEXT and no misleading hint
:says
"%QB%" "%ROOT%..\fixtures\%~1.bas" -o "%TMPDIR%\%~1.exe" > "%TMPDIR%\%~1.txt" 2>&1
if not errorlevel 1 (
    echo [FAIL] %~1.bas should not compile.
    set "FAIL=1"
)
findstr /L /C:"%~2" "%TMPDIR%\%~1.txt" >nul || (
    echo [FAIL] The error of %~1.bas does not say: %~2
    set "FAIL=1"
)
findstr /L /C:"Metacommands must start" /C:"earlier declaration" "%TMPDIR%\%~1.txt" >nul && (
    echo [FAIL] The error of %~1.bas has a hint about another mistake.
    set "FAIL=1"
)
exit /b 0
