#!/usr/bin/env bash

ROOT="$(cd -- "$(dirname -- "$0")" >/dev/null 2>&1 && pwd)"
REPO_ROOT="$(cd -- "$ROOT/../.." >/dev/null 2>&1 && pwd)"
QB="$REPO_ROOT/qb"

if [ ! -x "$QB" ]; then
  echo "[FAIL] qb not found at \"$QB\""
  echo "Build QBNex first, then run this smoke test again."
  exit 2
fi

mkdir -p "$REPO_ROOT/temp"
cd "$REPO_ROOT"

SMOKE_TMP="$(mktemp -d "./temp/qbnex_encoding_smoke_XXXXXX")"
if [ ! -d "$SMOKE_TMP" ]; then
  echo "[FAIL] Could not create temp directory"
  exit 2
fi

SRC_UTF16="$SMOKE_TMP/utf16_source.bas"
SRC_INVALID="$SMOKE_TMP/invalid_utf8_source.bas"
SRC_INVALID_MID="$SMOKE_TMP/invalid_utf8_mid_source.bas"
SRC_BOM="$SMOKE_TMP/utf8_bom_source.bas"
SRC_CP437="$SMOKE_TMP/cp437_source.bas"
BIN_CP437="$SMOKE_TMP/cp437_output"
OUT_CP437="$SMOKE_TMP/cp437_output.txt"
SRC_EMPTY="$SMOKE_TMP/empty_source.bas"
SRC_SPACE_DIR="$SMOKE_TMP/source with spaces"
SRC_SPACE="$SRC_SPACE_DIR/hello world.bas"
SRC_QUOTE_DIR="$SMOKE_TMP/source's apostrophe"
SRC_QUOTE="$SRC_QUOTE_DIR/hello's world.bas"
BIN_UTF16="$SMOKE_TMP/utf16_output"
BIN_INVALID="$SMOKE_TMP/invalid_utf8_output"
BIN_INVALID_MID="$SMOKE_TMP/invalid_utf8_mid_output"
BIN_BOM="$SMOKE_TMP/utf8_bom_output"
BIN_EMPTY="$SMOKE_TMP/empty_output"
BIN_SPACE="$SMOKE_TMP/output with spaces/hello world"
BIN_QUOTE="$SMOKE_TMP/output's apostrophe/hello's world"
BIN_STALE="$SMOKE_TMP/stale_output"
OUT_UTF16="$SMOKE_TMP/utf16_output.txt"
OUT_INVALID="$SMOKE_TMP/invalid_utf8_output.txt"
OUT_INVALID_MID="$SMOKE_TMP/invalid_utf8_mid_output.txt"
OUT_BOM="$SMOKE_TMP/utf8_bom_output.txt"
OUT_EMPTY="$SMOKE_TMP/empty_output.txt"
OUT_SPACE="$SMOKE_TMP/space_path_output.txt"
OUT_QUOTE="$SMOKE_TMP/apostrophe_path_output.txt"
OUT_STALE="$SMOKE_TMP/stale_output.txt"

printf '\377\376P\000R\000I\000N\000T\000 \000"\000h\000i\000"\000\r\000\n\000' > "$SRC_UTF16"
printf '\357\273\277PRINT "\377"\r\n' > "$SRC_INVALID"
printf 'PRINT "\342\224\200\342\224\202"\r\nPRINT "\377"\r\n' > "$SRC_INVALID_MID"
printf "' \272 comment\r\nPRINT \"\311\315\273\"\r\n" > "$SRC_CP437"
printf '\357\273\277PRINT "hi"\r\n' > "$SRC_BOM"
: > "$SRC_EMPTY"
mkdir -p "$SRC_SPACE_DIR" "$SMOKE_TMP/output with spaces"
printf 'PRINT "hi"\r\n' > "$SRC_SPACE"
mkdir -p "$SRC_QUOTE_DIR" "$SMOKE_TMP/output's apostrophe"
printf 'PRINT "hi"\r\n' > "$SRC_QUOTE"

set +e
"$QB" "$SRC_UTF16" -o "$BIN_UTF16" > "$OUT_UTF16" 2>&1
EC_UTF16=$?

"$QB" "$SRC_INVALID" -o "$BIN_INVALID" > "$OUT_INVALID" 2>&1
EC_INVALID=$?

"$QB" "$SRC_INVALID_MID" -o "$BIN_INVALID_MID" > "$OUT_INVALID_MID" 2>&1
EC_INVALID_MID=$?

"$QB" "$SRC_BOM" -o "$BIN_BOM" > "$OUT_BOM" 2>&1
EC_BOM=$?

"$QB" "$SRC_CP437" -o "$BIN_CP437" > "$OUT_CP437" 2>&1
EC_CP437=$?

"$QB" "$SRC_EMPTY" -o "$BIN_EMPTY" > "$OUT_EMPTY" 2>&1
EC_EMPTY=$?

"$QB" "$SRC_SPACE" -o "$BIN_SPACE" > "$OUT_SPACE" 2>&1
EC_SPACE=$?

"$QB" "$SRC_QUOTE" -o "$BIN_QUOTE" > "$OUT_QUOTE" 2>&1
EC_QUOTE=$?

"$QB" "$SRC_BOM" -o "$BIN_STALE" >/dev/null 2>&1
"$QB" "$SRC_INVALID" -o "$BIN_STALE" > "$OUT_STALE" 2>&1
EC_STALE=$?
# no `set -e` from here on: the binary-data check below expects a failing compile,
# and every check records its result in FAIL
# Runtime errors go to stderr (exit code 1) instead of a modal dialog.
export QBNEX_NO_ERROR_DIALOG=1

FAIL=0

if [ "$EC_UTF16" -eq 0 ]; then
  echo "[FAIL] UTF-16 source should fail compilation."
  FAIL=1
fi
grep -F "Fatal [E1006]  UTF-16 LE encoding detected" "$OUT_UTF16" >/dev/null 2>&1 || {
  echo "[FAIL] UTF-16 diagnostics are missing the encoding error."
  FAIL=1
}
grep -F "Build complete:" "$OUT_UTF16" >/dev/null 2>&1 && {
  echo "[FAIL] UTF-16 diagnostics should not report a successful build."
  FAIL=1
}
if [ -f "$BIN_UTF16" ]; then
  echo "[FAIL] UTF-16 compilation should not emit an executable."
  FAIL=1
fi

if [ "$EC_INVALID" -eq 0 ]; then
  echo "[FAIL] UTF-8 BOM source with an invalid byte should fail compilation."
  FAIL=1
fi
grep -F "Invalid UTF-8 byte sequence detected in source file" "$OUT_INVALID" >/dev/null 2>&1 || {
  echo "[FAIL] Invalid UTF-8 diagnostics are missing the fatal error."
  FAIL=1
}
grep -F "Build complete:" "$OUT_INVALID" >/dev/null 2>&1 && {
  echo "[FAIL] Invalid UTF-8 diagnostics should not report a successful build."
  FAIL=1
}
if [ -f "$BIN_INVALID" ]; then
  echo "[FAIL] Invalid UTF-8 compilation should not emit an executable."
  FAIL=1
fi

if [ "$EC_INVALID_MID" -eq 0 ]; then
  echo "[FAIL] UTF-8 source with a stray invalid byte should fail compilation."
  FAIL=1
fi
grep -F "Invalid UTF-8 byte sequence detected in source file" "$OUT_INVALID_MID" >/dev/null 2>&1 || {
  echo "[FAIL] Mid-file invalid UTF-8 diagnostics are missing the fatal error."
  FAIL=1
}
grep -F "Build complete:" "$OUT_INVALID_MID" >/dev/null 2>&1 && {
  echo "[FAIL] Mid-file invalid UTF-8 diagnostics should not report a successful build."
  FAIL=1
}
if [ -f "$BIN_INVALID_MID" ]; then
  echo "[FAIL] Mid-file invalid UTF-8 compilation should not emit an executable."
  FAIL=1
fi

# binary data (a few NUL bytes among random bytes, like a compressed file): its own message
SRC_BINARY="$SMOKE_TMP/binary_source.bas"
OUT_BINARY="$SMOKE_TMP/binary_output.txt"
printf '\257\032\261\270\343\037:\\.*\177b\000\226Pw\312\0273\330jr.\n' > "$SRC_BINARY"
"$QB" "$SRC_BINARY" -o "$SMOKE_TMP/binary_output" > "$OUT_BINARY" 2>&1
if [ $? -eq 0 ]; then
  echo "[FAIL] Binary data should fail compilation."
  FAIL=1
fi
grep -F "File contains binary data, not BASIC source text" "$OUT_BINARY" >/dev/null 2>&1 || {
  echo "[FAIL] Binary data diagnostics are missing the binary-data error."
  FAIL=1
}

if [ "$EC_CP437" -ne 0 ] || [ ! -f "$BIN_CP437" ]; then
  echo "[FAIL] CP437 source should compile successfully."
  FAIL=1
fi

if [ "$EC_BOM" -ne 0 ]; then
  echo "[FAIL] UTF-8 BOM source should compile successfully."
  FAIL=1
fi
grep -F "Build complete:" "$OUT_BOM" >/dev/null 2>&1 || {
  echo "[FAIL] UTF-8 BOM fixture is missing successful build output."
  FAIL=1
}
if grep -F "encoding detected" "$OUT_BOM" >/dev/null 2>&1; then
  echo "[FAIL] UTF-8 BOM fixture should not report an encoding failure."
  FAIL=1
fi
if [ ! -f "$BIN_BOM" ]; then
  echo "[FAIL] UTF-8 BOM compilation should emit an executable."
  FAIL=1
fi

if [ "$EC_EMPTY" -ne 0 ]; then
  echo "[FAIL] Empty source should compile successfully."
  FAIL=1
fi
grep -F "Build complete:" "$OUT_EMPTY" >/dev/null 2>&1 || {
  echo "[FAIL] Empty-source fixture is missing successful build output."
  FAIL=1
}
if [ ! -f "$BIN_EMPTY" ]; then
  echo "[FAIL] Empty-source compilation should emit an executable."
  FAIL=1
fi

if [ "$EC_SPACE" -ne 0 ]; then
  echo "[FAIL] Source and output paths with spaces should compile successfully."
  FAIL=1
fi
grep -F "Build complete:" "$OUT_SPACE" >/dev/null 2>&1 || {
  echo "[FAIL] Spaced-path fixture is missing successful build output."
  FAIL=1
}
if [ ! -f "$BIN_SPACE" ]; then
  echo "[FAIL] Spaced-path compilation should emit an executable."
  FAIL=1
fi

if [ "$EC_QUOTE" -ne 0 ]; then
  echo "[FAIL] Source and output paths with apostrophes should compile successfully."
  FAIL=1
fi
grep -F "Build complete:" "$OUT_QUOTE" >/dev/null 2>&1 || {
  echo "[FAIL] Apostrophe-path fixture is missing successful build output."
  FAIL=1
}
if [ ! -f "$BIN_QUOTE" ]; then
  echo "[FAIL] Apostrophe-path compilation should emit an executable."
  FAIL=1
fi

if [ "$EC_STALE" -eq 0 ]; then
  echo "[FAIL] Recompiling invalid UTF-8 over an existing output should fail."
  FAIL=1
fi
grep -F "Warning: Existing output was not updated because compilation failed." "$OUT_STALE" >/dev/null 2>&1 || {
  echo "[FAIL] Stale-output run is missing the stale executable warning."
  FAIL=1
}
if [ ! -f "$BIN_STALE" ]; then
  echo "[FAIL] Stale-output run should keep the existing executable in place."
  FAIL=1
fi

if [ "$FAIL" -eq 0 ]; then
  echo "ENCODING_SMOKE_OK"
  rm -rf "$SMOKE_TMP"
  exit 0
fi

echo "ENCODING_SMOKE_FAIL"
echo "Inspect outputs:"
echo "  UTF-16: \"$OUT_UTF16\""
echo "  Invalid UTF-8: \"$OUT_INVALID\""
echo "  Mid invalid UTF-8: \"$OUT_INVALID_MID\""
echo "  UTF-8 BOM: \"$OUT_BOM\""
echo "  Empty: \"$OUT_EMPTY\""
echo "  Spaced path: \"$OUT_SPACE\""
echo "  Apostrophe path: \"$OUT_QUOTE\""
echo "  Stale output: \"$OUT_STALE\""
exit 1
