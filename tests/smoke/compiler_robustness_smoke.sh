#!/bin/sh
# Inputs that crashed the compiler or stopped it with an internal error
# must give a clean diagnostic (exit 1, the expected message, a line number,
# no "INTERNAL COMPILER ERROR"); the valid ones must compile. Their
# executables go to the temp folder (-z no longer stops before the build).
set -u
root=$(cd "$(dirname "$0")/../.." && pwd)
qb="$root/qbnex"
[ -x "$qb" ] || qb="$root/qb"
fix="$root/tests/fixtures/robustness"
if [ ! -x "$qb" ]; then
  echo "[FAIL] compiler not found at $root/qbnex"
  exit 2
fi
tmp=$(mktemp -d)
failed=0
bad() {
  "$qb" "$fix/$1.bas" -z -m -o "$tmp/$1" < /dev/null > "$tmp/$1.txt" 2>&1
  ec=$?
  if [ "$ec" -ne 1 ]; then
    echo "[FAIL] $1: exit code $ec, expected 1"; failed=1; return
  fi
  grep -q "INTERNAL COMPILER ERROR" "$tmp/$1.txt" && { echo "[FAIL] $1: internal compiler error"; failed=1; }
  grep -qF "$2" "$tmp/$1.txt" || { echo "[FAIL] $1: message \"$2\" missing"; failed=1; }
  grep -qF "$3" "$tmp/$1.txt" || { echo "[FAIL] $1: location \"$3\" missing"; failed=1; }
}
good() {
  "$qb" "$fix/$1.bas" -z -m -o "$tmp/$1" < /dev/null > "$tmp/$1.txt" 2>&1
  ec=$?
  if [ "$ec" -ne 0 ]; then
    echo "[FAIL] $1: exit code $ec, expected 0"; cat "$tmp/$1.txt"; failed=1
  fi
}
# compiles, and ends with a run-time error whose text and line are $2
stops() {
  good "$1"
  QBNEX_NO_ERROR_DIALOG=1 "$tmp/$1" < /dev/null > "$tmp/$1.txt" 2>&1
  ec=$?
  [ "$ec" -eq 1 ] || { echo "[FAIL] $1: exit code $ec of the program, expected 1"; failed=1; }
  grep -qF "$2" "$tmp/$1.txt" || { echo "[FAIL] $1: message \"$2\" missing"; failed=1; }
}
bad deep_parens 'Expression is nested too deeply' 'deep_parens.bas(2)'
bad deep_blocks 'Too many nested blocks' 'deep_blocks.bas(1002)'
bad deep_for 'Too many nested blocks' 'deep_for.bas(1002)'
bad ifdef_unclosed '$IF without $END IF' 'ifdef_unclosed.bas(2)'
bad endif_alone '$END IF without $IF' 'endif_alone.bas(2)'
bad ifdef_empty_condition 'Expected $IF condition THEN' 'ifdef_empty_condition.bas(2)'
bad ifdef_block_unclosed 'IF without END IF' 'ifdef_block_unclosed.bas(3)'
bad end_sub_in_function 'END SUB without SUB' 'end_sub_in_function.bas(4)'
bad exit_sub_in_function 'EXIT SUB must be used within a SUB' 'exit_sub_in_function.bas(3)'
bad const_overflow 'Overflow' 'const_overflow.bas(2)'
bad const_overflow_unsigned 'Overflow' 'const_overflow_unsigned.bas(3)'
bad ifdef_too_deep 'Too many nested $IF blocks' 'ifdef_too_deep.bas(257)'
bad put_number 'Expected variable name/array element' 'put_number.bas(2)'
bad array_dims_mismatch 'Cannot change the number of elements an array has' 'array_dims_mismatch.bas(6)'
bad array_dims_chain 'Cannot change the number of elements an array has' 'array_dims_chain.bas(8)'
bad many_types 'Too many TYPEs' 'many_types.bas(1531)'
bad def_fn_unclosed 'DEF without END DEF' 'def_fn_unclosed.bas(2)'
bad def_fn_unclosed_include 'DEF without END DEF' 'def_fn_unclosed.bi(2)'
bad sub_unclosed 'SUB without END SUB' 'sub_unclosed.bas(3)'
bad sub_unclosed_import 'SUB without END SUB' 'sub_unclosed_import.bas(4)'
bad function_unclosed_try 'FUNCTION without END FUNCTION' 'function_unclosed_try.bas(6)'
bad if_unclosed_import 'IF without END IF' 'if_unclosed_import.bas(2)'
bad else_directive_text '$ELSE' 'else_directive_text.bas(3)'
bad ifdef_unclosed_include '$IF without $END IF' 'ifdef_unclosed_include.bi(2)'
bad include_utf16 'UTF-16 LE encoding detected' 'include_utf16.bi(1)'
bad include_binary 'File contains binary data' 'include_binary.bi'
bad loop_alone 'LOOP without DO' 'loop_alone.bas(2)'
bad loop_condition_alone 'LOOP without DO' 'loop_condition_alone.bas(2)'
bad do_while_loop_until 'DO WHILE/UNTIL' 'do_while_loop_until.bas(3)'
bad error_directive_text 'Compilation check failed: Needs the '\''Widget'\'' Library' 'error_directive_text.bas(1)'
bad class_without_import '$IMPORT:'\''oop.class'\''' 'class_without_import.bas(1)'
bad array_assigned 'Expected an element of the array' 'array_assigned.bas(2)'
bad erase_number 'Undefined array passed to ERASE' 'erase_number.bas(1)'
bad fixed_string_const_too_long 'STRING * out-of-range constant' 'fixed_string_const_too_long.bas(2)'
bad fixed_string_too_long 'Cannot create a fixed string longer than 2147483647 bytes' 'fixed_string_too_long.bas(1)'
bad name_symbol_then_dot 'Syntax error' 'name_symbol_then_dot.bas(1)'
bad using_operator_first 'Expected variable/value before '\''/'\''' 'using_operator_first.bas(1)'
bad value_after_not 'Expected operator in equation' 'value_after_not.bas(2)'
bad const_log_of_zero 'Invalid CONST expression' 'const_log_of_zero.bas(2)'
bad const_root_of_negative 'Invalid CONST expression' 'const_root_of_negative.bas(1)'
bad sub_argument_count 'Incorrect number of arguments passed to SUB' 'sub_argument_count.bas(2)'
bad call_argument_count 'Incorrect number of arguments passed to SUB' 'call_argument_count.bas(1)'
bad call_unknown_sub ''\''nofoo'\'' is not a SUB of this program' 'call_unknown_sub.bas(1)'
bad function_name_number 'Identifier contains invalid characters' 'function_name_number.bas(1)'
bad array_as_value 'Expected an element of the array' 'array_as_value.bas(2)'
bad ubound_without_array 'Expected array-name' 'ubound_without_array.bas(2)'
bad declare_library_open 'DECLARE LIBRARY without END DECLARE' 'declare_library_open.bas(2)'
stops dim_bounds_reversed 'Line: 3 (in main module): Subscript out of range'
good ifdef_valid
good ifdef_block_branches
good deep_parens_ok
good long_expr
good many_of_each
rm -rf "$tmp"
[ "$failed" -eq 0 ] || exit 1
echo "[PASS] compiler robustness smoke"
