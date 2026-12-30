@echo off
setlocal EnableExtensions
rem Inputs that crashed the compiler or stopped it with an internal error
rem must give a clean diagnostic (exit 1, the expected message, a line number,
rem no "INTERNAL COMPILER ERROR"); the valid ones must compile. Their
rem executables go to the temp folder (-z no longer stops before the build).
set "QBNEX_NO_ERROR_DIALOG=1"
set "ROOT=%~dp0"
set "REPO_ROOT=%ROOT%..\.."
set "QB=%REPO_ROOT%\qb.exe"
set "FIX=%ROOT%..\fixtures\robustness"
if not exist "%QB%" (
    echo [FAIL] qb.exe not found at "%QB%"
    exit /b 2
)
set "TMPDIR=%TEMP%\qbnex_robust_smoke_%RANDOM%_%RANDOM%"
mkdir "%TMPDIR%" >nul 2>&1
set FAILED=0

call :bad deep_parens "Expression is nested too deeply" "deep_parens.bas(2)"
call :bad deep_blocks "Too many nested blocks" "deep_blocks.bas(1002)"
call :bad deep_for "Too many nested blocks" "deep_for.bas(1002)"
call :bad ifdef_unclosed "$IF without $END IF" "ifdef_unclosed.bas(2)"
call :bad endif_alone "$END IF without $IF" "endif_alone.bas(2)"
call :bad ifdef_empty_condition "Expected $IF condition THEN" "ifdef_empty_condition.bas(2)"
call :bad ifdef_block_unclosed "IF without END IF" "ifdef_block_unclosed.bas(3)"
call :bad end_sub_in_function "END SUB without SUB" "end_sub_in_function.bas(4)"
call :bad exit_sub_in_function "EXIT SUB must be used within a SUB" "exit_sub_in_function.bas(3)"
call :bad const_overflow "Overflow" "const_overflow.bas(2)"
call :bad const_overflow_unsigned "Overflow" "const_overflow_unsigned.bas(3)"
call :bad ifdef_too_deep "Too many nested $IF blocks" "ifdef_too_deep.bas(257)"
call :bad put_number "Expected variable name/array element" "put_number.bas(2)"
call :bad array_dims_mismatch "Cannot change the number of elements an array has" "array_dims_mismatch.bas(6)"
call :bad array_dims_chain "Cannot change the number of elements an array has" "array_dims_chain.bas(8)"
call :bad many_types "Too many TYPEs" "many_types.bas(1531)"
call :bad def_fn_unclosed "DEF without END DEF" "def_fn_unclosed.bas(2)"
call :bad def_fn_unclosed_include "DEF without END DEF" "def_fn_unclosed.bi(2)"
call :bad sub_unclosed "SUB without END SUB" "sub_unclosed.bas(3)"
call :bad sub_unclosed_import "SUB without END SUB" "sub_unclosed_import.bas(4)"
call :bad function_unclosed_try "FUNCTION without END FUNCTION" "function_unclosed_try.bas(6)"
call :bad if_unclosed_import "IF without END IF" "if_unclosed_import.bas(2)"
call :bad else_directive_text "$ELSE" "else_directive_text.bas(3)"
call :bad ifdef_unclosed_include "$IF without $END IF" "ifdef_unclosed_include.bi(2)"
call :bad include_utf16 "UTF-16 LE encoding detected" "include_utf16.bi(1)"
call :bad include_binary "File contains binary data" "include_binary.bi"
call :bad loop_alone "LOOP without DO" "loop_alone.bas(2)"
call :bad loop_condition_alone "LOOP without DO" "loop_condition_alone.bas(2)"
call :bad do_while_loop_until "DO WHILE/UNTIL" "do_while_loop_until.bas(3)"
call :bad error_directive_text "Compilation check failed: Needs the 'Widget' Library" "error_directive_text.bas(1)"
call :bad class_without_import "$IMPORT:'oop.class'" "class_without_import.bas(1)"
call :bad array_assigned "Expected an element of the array" "array_assigned.bas(2)"
call :bad erase_number "Undefined array passed to ERASE" "erase_number.bas(1)"
call :bad fixed_string_const_too_long "STRING * out-of-range constant" "fixed_string_const_too_long.bas(2)"
call :bad fixed_string_too_long "Cannot create a fixed string longer than 2147483647 bytes" "fixed_string_too_long.bas(1)"
call :bad name_symbol_then_dot "Syntax error" "name_symbol_then_dot.bas(1)"
call :bad using_operator_first "Expected variable/value before '/'" "using_operator_first.bas(1)"
call :bad value_after_not "Expected operator in equation" "value_after_not.bas(2)"
call :bad const_log_of_zero "Invalid CONST expression" "const_log_of_zero.bas(2)"
call :bad const_root_of_negative "Invalid CONST expression" "const_root_of_negative.bas(1)"
call :bad sub_argument_count "Incorrect number of arguments passed to SUB" "sub_argument_count.bas(2)"
call :bad call_argument_count "Incorrect number of arguments passed to SUB" "call_argument_count.bas(1)"
call :bad call_unknown_sub "'nofoo' is not a SUB of this program" "call_unknown_sub.bas(1)"
call :bad function_name_number "Identifier contains invalid characters" "function_name_number.bas(1)"
call :bad array_as_value "Expected an element of the array" "array_as_value.bas(2)"
call :bad ubound_without_array "Expected array-name" "ubound_without_array.bas(2)"
call :bad declare_library_open "DECLARE LIBRARY without END DECLARE" "declare_library_open.bas(2)"
call :stops dim_bounds_reversed "Line: 3 (in main module): Subscript out of range"
call :good ifdef_valid
call :good ifdef_block_branches
call :good deep_parens_ok
call :good long_expr
call :good many_of_each

rd /s /q "%TMPDIR%" >nul 2>&1
if "%FAILED%"=="1" exit /b 1
echo [PASS] compiler robustness smoke
exit /b 0

:bad
"%QB%" "%FIX%\%~1.bas" -z -m -o "%TMPDIR%\%~1.exe" < NUL > "%TMPDIR%\%~1.txt" 2>&1
if not "%ERRORLEVEL%"=="1" (
    echo [FAIL] %~1: exit code %ERRORLEVEL%, expected 1
    set FAILED=1
    exit /b 0
)
findstr /L /c:"INTERNAL COMPILER ERROR" "%TMPDIR%\%~1.txt" >nul && (
    echo [FAIL] %~1: internal compiler error
    set FAILED=1
)
findstr /L /c:"%~2" "%TMPDIR%\%~1.txt" >nul || (
    echo [FAIL] %~1: message "%~2" missing
    set FAILED=1
)
findstr /L /c:"%~3" "%TMPDIR%\%~1.txt" >nul || (
    echo [FAIL] %~1: location "%~3" missing
    set FAILED=1
)
exit /b 0

rem compiles, and ends with a run-time error whose text and line are %2
:stops
call :good %~1
"%TMPDIR%\%~1.exe" < NUL > "%TMPDIR%\%~1.txt" 2>&1
if not "%ERRORLEVEL%"=="1" (
    echo [FAIL] %~1: exit code %ERRORLEVEL% of the program, expected 1
    set FAILED=1
)
findstr /L /c:"%~2" "%TMPDIR%\%~1.txt" >nul || (
    echo [FAIL] %~1: message "%~2" missing
    set FAILED=1
)
exit /b 0

:good
"%QB%" "%FIX%\%~1.bas" -z -m -o "%TMPDIR%\%~1.exe" < NUL > "%TMPDIR%\%~1.txt" 2>&1
if not "%ERRORLEVEL%"=="0" (
    echo [FAIL] %~1: exit code %ERRORLEVEL%, expected 0
    type "%TMPDIR%\%~1.txt"
    set FAILED=1
)
exit /b 0
