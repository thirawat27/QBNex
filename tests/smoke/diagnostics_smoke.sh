#!/usr/bin/env bash

ROOT="$(cd -- "$(dirname -- "$0")" >/dev/null 2>&1 && pwd)"
REPO_ROOT="$(cd -- "$ROOT/../.." >/dev/null 2>&1 && pwd)"
QB="$REPO_ROOT/qb"
SRC_REL="tests/fixtures/diagnostics_compile_error.bas"
SRC_INCLUDE_REL="tests/fixtures/diagnostics_include_chain_main.bas"
SRC_METHOD_REL="tests/fixtures/diagnostics_method_source.bas"

if [ ! -x "$QB" ]; then
  echo "[FAIL] qb not found at \"$QB\""
  echo "Build QBNex first, then run this smoke test again."
  exit 2
fi

if [ ! -f "$REPO_ROOT/$SRC_REL" ]; then
  echo "[FAIL] Fixture source not found at \"$REPO_ROOT/$SRC_REL\""
  exit 2
fi

if [ ! -f "$REPO_ROOT/$SRC_INCLUDE_REL" ]; then
  echo "[FAIL] Include-chain fixture source not found at \"$REPO_ROOT/$SRC_INCLUDE_REL\""
  exit 2
fi

mkdir -p "$REPO_ROOT/temp"
pushd "$REPO_ROOT" >/dev/null

SMOKE_TMP="$(mktemp -d "./temp/qbnex_diag_smoke_XXXXXX")"
if [ ! -d "$SMOKE_TMP" ]; then
  echo "[FAIL] Could not create temp directory"
  popd >/dev/null
  exit 2
fi

OUT_DEFAULT="$SMOKE_TMP/default_diagnostics.txt"
OUT_COMPACT="$SMOKE_TMP/compact_diagnostics.txt"
OUT_INCLUDE="$SMOKE_TMP/include_chain_diagnostics.txt"
OUT_METHOD="$SMOKE_TMP/method_source_diagnostics.txt"

set +e
"$QB" "$SRC_REL" > "$OUT_DEFAULT" 2>&1
EC_DEFAULT=$?

"$QB" "$SRC_REL" --compact-errors > "$OUT_COMPACT" 2>&1
EC_COMPACT=$?

"$QB" "$SRC_INCLUDE_REL" > "$OUT_INCLUDE" 2>&1
EC_INCLUDE=$?

"$QB" "$SRC_METHOD_REL" > "$OUT_METHOD" 2>&1
set -e
# Runtime errors go to stderr (exit code 1) instead of a modal dialog.
export QBNEX_NO_ERROR_DIALOG=1

FAIL=0

if [ "$EC_DEFAULT" -eq 0 ]; then
  echo "[FAIL] Default diagnostics run should fail for invalid source."
  FAIL=1
fi

grep -F "[!] cause" "$OUT_DEFAULT" >/dev/null 2>&1 || {
  echo "[FAIL] Default diagnostics output is missing [!] cause."
  FAIL=1
}
grep -F "[+] example" "$OUT_DEFAULT" >/dev/null 2>&1 || {
  echo "[FAIL] Default diagnostics output is missing [+] example."
  FAIL=1
}
grep -F "[::] flow" "$OUT_DEFAULT" >/dev/null 2>&1 || {
  echo "[FAIL] Default diagnostics output is missing [::] flow."
  FAIL=1
}

if [ "$EC_COMPACT" -eq 0 ]; then
  echo "[FAIL] Compact diagnostics run should fail for invalid source."
  FAIL=1
fi

grep -F "[!] cause" "$OUT_COMPACT" >/dev/null 2>&1 && {
  echo "[FAIL] Compact diagnostics output should not include [!] cause."
  FAIL=1
}
grep -F "[+] example" "$OUT_COMPACT" >/dev/null 2>&1 && {
  echo "[FAIL] Compact diagnostics output should not include [+] example."
  FAIL=1
}

if [ "$EC_INCLUDE" -eq 0 ]; then
  echo "[FAIL] Include-chain diagnostics run should fail for missing nested include."
  FAIL=1
fi
grep -F "diagnostics_include_chain_missing.bas" "$OUT_INCLUDE" >/dev/null 2>&1 || {
  echo "[FAIL] Include-chain diagnostics are missing the nested include filename."
  FAIL=1
}
grep -F "diagnostics_include_chain_mid.bas" "$OUT_INCLUDE" >/dev/null 2>&1 || {
  echo "[FAIL] Include-chain diagnostics are missing the parent include filename."
  FAIL=1
}
grep -F "Triggered while compiling an included module." "$OUT_INCLUDE" >/dev/null 2>&1 || {
  echo "[FAIL] Include-chain diagnostics are missing the location note."
  FAIL=1
}
COUNT_INCLUDE="$(grep -F "File diagnostics_include_chain_missing.bas not found" "$OUT_INCLUDE" | wc -l | tr -d ' ')"
if [ "$COUNT_INCLUDE" -ne 1 ]; then
  echo "[FAIL] Include-chain diagnostics should render the blocking error once."
  FAIL=1
fi

# An error on a line that method syntax rewrote shows the line as written.
grep -F "| x = l.Get(0)" "$OUT_METHOD" >/dev/null 2>&1 || {
  echo "[FAIL] Method-syntax diagnostics do not show the source line as written."
  FAIL=1
}

# says FIXTURE TEXT: compiling the fixture fails with TEXT and no misleading hint.
says() {
  if "$QB" "tests/fixtures/$1.bas" -o "$SMOKE_TMP/$1" > "$SMOKE_TMP/$1.txt" 2>&1; then
    echo "[FAIL] $1.bas should not compile."
    FAIL=1
  fi
  grep -F "$2" "$SMOKE_TMP/$1.txt" >/dev/null 2>&1 || {
    echo "[FAIL] The error of $1.bas does not say: $2"
    FAIL=1
  }
  if grep -F -e "Metacommands must start" -e "earlier declaration" "$SMOKE_TMP/$1.txt" >/dev/null 2>&1; then
    echo "[FAIL] The error of $1.bas has a hint about another mistake."
    FAIL=1
  fi
}
# Package and keyword errors say what is wrong. The relative QBNEX_PACKAGES is from here.
export QBNEX_PACKAGES=tests/fixtures/package_store
says diagnostics_package_clash "is in the packages alpha and beta"
says diagnostics_package_version "is not in mlkit 0.0.9"
says diagnostics_keyword_name "is a QBasic keyword"
# Blocks and arguments that do not fit are errors of the compiler.
says diagnostics_end_try "END TRY without TRY"
says diagnostics_second_catch "TRY already contains a CATCH"
says diagnostics_catch_after_finally "CATCH after FINALLY"
says diagnostics_else_in_for "ELSE without IF"
says diagnostics_array_for_value "takes a single value here"
says diagnostics_enum_text "The value of an ENUM member is a number"
says diagnostics_optional_no_default "Expected a default value after ="
says diagnostics_array_dimensions "An array has at most 64 dimensions"
says diagnostics_backslash_digits 'C:\data\500\log.txt'
says diagnostics_next_comma "Error [E1005]  Expected a variable after NEXT"
says diagnostics_option_base_extra "Expected OPTION BASE 0 or 1"
says diagnostics_option_explicit_extra "Expected nothing after OPTION _EXPLICIT"
says diagnostics_negation_operand "Expected variable/value after '-'"
says diagnostics_unknown_parameter_type "diagnostics_unknown_parameter_type.bas(1"
says diagnostics_unknown_library_type "diagnostics_unknown_library_type.bas(2"
says diagnostics_open_type_after_sub "TYPE without END TYPE"
says diagnostics_const_unknown_after_sub "diagnostics_const_unknown_after_sub.bas(5"

if [ "$FAIL" -eq 0 ]; then
  echo "DIAGNOSTICS_SMOKE_OK"
  echo "Source fixture: \"$SRC_REL\""
  echo "Output samples:"
  echo "  Default: \"$OUT_DEFAULT\""
  echo "  Compact: \"$OUT_COMPACT\""
  echo "  Include: \"$OUT_INCLUDE\""
  rm -rf "$SMOKE_TMP"
  popd >/dev/null
  exit 0
fi

echo "DIAGNOSTICS_SMOKE_FAIL"
echo "Source fixture: \"$SRC_REL\""
echo "Inspect outputs:"
echo "  Default: \"$OUT_DEFAULT\""
echo "  Compact: \"$OUT_COMPACT\""
echo "  Include: \"$OUT_INCLUDE\""
popd >/dev/null
exit 1
