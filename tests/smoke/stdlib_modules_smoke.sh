#!/usr/bin/env sh
# Compiles and runs one program per stdlib module, each importing only that
# module ('$IMPORT:'<key>'), so a module that does not stand on its own fails.
set -eu
export QBNEX_NO_ERROR_DIALOG=1

ROOT="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
REPO_ROOT="$(CDPATH= cd -- "$ROOT/../.." && pwd)"
QB="$REPO_ROOT/qb"
STDLIB="$REPO_ROOT/compiler/stdlib"
[ -x "$QB" ] || { echo "[FAIL] qb not found at $QB"; exit 2; }

TMPDIR_SMOKE="$(mktemp -d "${TMPDIR:-/tmp}/qbnex_stdlib_modules.XXXXXX")"
fail=0
count=0

# every module, 'qbnex' (all of them) and 'oop.class' (oop/class.bas) too
for f in $(cd "$STDLIB" && find . -name '*.bas' | sort); do
  key="$(printf '%s' "${f#./}" | sed 's/\.bas$//; s#/#.#g')"
  count=$((count + 1))
  src="$TMPDIR_SMOKE/m$count.bas"
  printf '%s\n' 'OPTION _EXPLICIT' '$CONSOLE:ONLY' "'\$IMPORT:'$key'" 'PRINT "ok"' 'SYSTEM' > "$src"
  if ! "$QB" "$src" -o "$TMPDIR_SMOKE/m$count" > "$TMPDIR_SMOKE/m$count.log" 2>&1 || [ ! -x "$TMPDIR_SMOKE/m$count" ]; then
    echo "[FAIL] import of $key does not compile (log: $TMPDIR_SMOKE/m$count.log)"
    fail=1
    continue
  fi
  code=0
  "$TMPDIR_SMOKE/m$count" < /dev/null > "$TMPDIR_SMOKE/m$count.out" 2>&1 || code=$?
  if ! grep -qx 'ok' "$TMPDIR_SMOKE/m$count.out"; then
    echo "[FAIL] program importing $key did not print ok"
    fail=1
  elif [ "$code" -ne 0 ]; then
    echo "[FAIL] program importing $key ended with exit code $code"
    fail=1
  fi
done

if [ "$count" = 0 ]; then
  echo "[FAIL] no module found in $STDLIB"
  exit 1
fi

# a module that resizes several arrays of another module
if ! QBNEX_PACKAGES="$REPO_ROOT/tests/fixtures/package_store" "$QB" run "$REPO_ROOT/tests/fixtures/module_redim.bas" -q \
  -o "$TMPDIR_SMOKE/module_redim" < /dev/null 2>&1 | grep -qx 'ok'; then
  echo "[FAIL] a module cannot resize all arrays of another module"
  fail=1
fi

# the classes of a package
if ! QBNEX_PACKAGES="$REPO_ROOT/tests/fixtures/package_store" "$QB" run "$REPO_ROOT/tests/fixtures/module_class.bas" -q \
  -o "$TMPDIR_SMOKE/module_class" < /dev/null > "$TMPDIR_SMOKE/module_class.out" 2>&1 || ! grep -qx 'ok' "$TMPDIR_SMOKE/module_class.out"; then
  echo "[FAIL] the classes of a package do not work as in a program"
  cat "$TMPDIR_SMOKE/module_class.out"
  fail=1
fi

# a package library that cannot be read stops the build (it became an empty file); root reads all
if [ "$(id -u)" != 0 ]; then
  cp -R "$REPO_ROOT/tests/fixtures/package_lib" "$TMPDIR_SMOKE/store"
  lib="$TMPDIR_SMOKE/store/plib/1.0.0/lib/plib.dll"
  mkdir "$(dirname "$lib")"
  echo "a library" > "$lib"
  chmod 000 "$lib"
  if QBNEX_PACKAGES="$TMPDIR_SMOKE/store" "$QB" "$REPO_ROOT/tests/fixtures/package_lib_use.bas" -q \
    -o "$TMPDIR_SMOKE/package_lib" < /dev/null > "$TMPDIR_SMOKE/package_lib.out" 2>&1 || ! grep -q "Cannot read" "$TMPDIR_SMOKE/package_lib.out"; then
    echo "[FAIL] a package library that cannot be read did not stop the build"
    fail=1
  fi
fi

if [ "$fail" = 0 ]; then
  echo "[PASS] $count stdlib modules import on their own"
  rm -rf "$TMPDIR_SMOKE"
  exit 0
fi
exit 1
