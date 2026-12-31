@echo off
rem Compiles and runs one program per stdlib module, each importing only that
rem module ('$IMPORT:'<key>', 'oop.class' for oop\class.bas), so a module that
rem does not stand on its own (for example a broken metacommand in it, or a
rem variable without DIM under OPTION _EXPLICIT) fails here.
setlocal EnableExtensions EnableDelayedExpansion
set "QBNEX_NO_ERROR_DIALOG=1"

set "ROOT=%~dp0"
set "REPO_ROOT=%ROOT%..\.."
for %%i in ("%REPO_ROOT%") do set "REPO_ROOT=%%~fi"
set "QB=%REPO_ROOT%\qb.exe"
set "STDLIB=%REPO_ROOT%\compiler\stdlib"
if not exist "%QB%" (
    echo [FAIL] qb.exe not found at "%QB%"
    exit /b 2
)

set "TMPDIR=%TEMP%\qbnex_stdlib_modules_%RANDOM%_%RANDOM%"
mkdir "%TMPDIR%" >nul 2>&1
set "FAIL=0"
set "COUNT=0"

for /r "%STDLIB%" %%f in (*.bas) do (
    set "rel=%%f"
    set "rel=!rel:%STDLIB%\=!"
    set "key=!rel:~0,-4!"
    set "key=!key:\=.!"
    set /a COUNT+=1
    set "SRC=%TMPDIR%\m!COUNT!.bas"
    > "!SRC!" echo OPTION _EXPLICIT
    >> "!SRC!" echo $CONSOLE:ONLY
    >> "!SRC!" echo '$IMPORT:'!key!'
    >> "!SRC!" echo PRINT "ok"
    >> "!SRC!" echo SYSTEM
    "%QB%" "!SRC!" -o "%TMPDIR%\m!COUNT!.exe" > "%TMPDIR%\m!COUNT!.log" 2>&1
    set "EC=!ERRORLEVEL!"
    if not exist "%TMPDIR%\m!COUNT!.exe" set "EC=1"
    if not "!EC!"=="0" (
        echo [FAIL] import of !key! does not compile ^(log: %TMPDIR%\m!COUNT!.log^)
        set "FAIL=1"
    ) else (
        "%TMPDIR%\m!COUNT!.exe" < NUL > "%TMPDIR%\m!COUNT!.out" 2>&1
        set "EC=!ERRORLEVEL!"
        findstr /x /c:"ok" "%TMPDIR%\m!COUNT!.out" >nul || (
            echo [FAIL] program importing !key! did not print ok
            set "FAIL=1"
            set "EC=0"
        )
        if not "!EC!"=="0" (
            echo [FAIL] program importing !key! ended with exit code !EC!
            set "FAIL=1"
        )
    )
)

if "%COUNT%"=="0" (
    echo [FAIL] no module found in "%STDLIB%"
    exit /b 1
)
rem a module that resizes several arrays of another module
set "QBNEX_PACKAGES=%REPO_ROOT%\tests\fixtures\package_store"
"%QB%" run "%REPO_ROOT%\tests\fixtures\module_redim.bas" -q -o "%TMPDIR%\module_redim.exe" < NUL > "%TMPDIR%\module_redim.out" 2>&1
findstr /x /c:"ok" "%TMPDIR%\module_redim.out" >nul || (
    echo [FAIL] a module cannot resize all arrays of another module
    set "FAIL=1"
)
rem the classes of a package
"%QB%" run "%REPO_ROOT%\tests\fixtures\module_class.bas" -q -o "%TMPDIR%\module_class.exe" < NUL > "%TMPDIR%\module_class.out" 2>&1
findstr /x /c:"ok" "%TMPDIR%\module_class.out" >nul || (
    echo [FAIL] the classes of a package do not work as in a program
    type "%TMPDIR%\module_class.out"
    set "FAIL=1"
)
rem a package library that cannot be read stops the build (it became an empty file)
xcopy /e /i /q "%REPO_ROOT%\tests\fixtures\package_lib" "%TMPDIR%\store" >nul
mkdir "%TMPDIR%\store\plib\1.0.0\lib"
> "%TMPDIR%\store\plib\1.0.0\lib\plib.dll" echo a library
set "QBNEX_PACKAGES=%TMPDIR%\store"
powershell -NoProfile -Command "$f = [IO.File]::Open($env:TMPDIR + '\store\plib\1.0.0\lib\plib.dll', 'Open', 'Read', 'None'); & $env:QB ($env:REPO_ROOT + '\tests\fixtures\package_lib_use.bas') -q -o ($env:TMPDIR + '\package_lib.exe'); $c = $LASTEXITCODE; $f.Close(); exit $c" > "%TMPDIR%\package_lib.out" 2>&1
if not errorlevel 1 (
    echo [FAIL] a package library that cannot be read did not stop the build
    set "FAIL=1"
)
findstr /c:"Cannot read" "%TMPDIR%\package_lib.out" >nul || (
    echo [FAIL] no message about the package library that cannot be read
    set "FAIL=1"
)
if "%FAIL%"=="0" (
    echo [PASS] !COUNT! stdlib modules import on their own
    rd /s /q "%TMPDIR%" >nul 2>&1
    exit /b 0
)
exit /b 1
