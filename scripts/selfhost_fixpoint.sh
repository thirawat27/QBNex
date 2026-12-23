#!/usr/bin/env sh
# Self-host fixpoint check, QIR pipeline.
# qb (gen1) builds qb-gen2 from compiler/qbnex.bas, qb-gen2 builds qb-gen3.
# The QIR that gen2 and gen3 emit for compiler/qbnex.bas must be byte-identical, and
# identical to bootstrap/qbnex.qir. Pass --conformance to run the corpus with gen3 too.
set -eu

ROOT="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
REPO_ROOT="$(CDPATH= cd -- "$ROOT/.." && pwd)"
cd "$REPO_ROOT"
WORK="target/fixpoint"
QIR="target/qb-temp/program.qir"

if [ ! -x ./qb ]; then
  echo "[FAIL] qb not found. Run scripts/setup_lnx.sh first."
  exit 2
fi
rm -rf "$WORK"
mkdir -p "$WORK"
# Remove the intermediate compilers on every exit, failure included (as the .cmd does).
trap 'rm -f qb-gen2 qb-gen3' EXIT

echo "[fixpoint] gen1 -> qb-gen2"
./qb compiler/qbnex.bas -q -o qb-gen2 > "$WORK/gen2.log" 2>&1 || { cat "$WORK/gen2.log"; echo "[FAIL] gen1 could not build gen2"; exit 1; }
echo "[fixpoint] gen2 -> qb-gen3"
# Gone before each compile whose QIR is read: next to a second running compiler, qb uses
# target/qb-temp2, and an older file here would be taken for this build's.
rm -f "$QIR"
./qb-gen2 compiler/qbnex.bas -q -o qb-gen3 > "$WORK/gen3.log" 2>&1 || { cat "$WORK/gen3.log"; echo "[FAIL] gen2 could not build gen3"; exit 1; }
cp "$QIR" "$WORK/gen2.qir" || { echo "[FAIL] gen2 wrote no $QIR (is another compiler running?)"; exit 1; }
rm -f "$QIR"
./qb-gen3 compiler/qbnex.bas -q -o "$WORK/qb-gen4" > "$WORK/gen4.log" 2>&1 || { cat "$WORK/gen4.log"; echo "[FAIL] gen3 could not build gen4"; exit 1; }
cp "$QIR" "$WORK/gen3.qir" || { echo "[FAIL] gen3 wrote no $QIR (is another compiler running?)"; exit 1; }

cmp -s "$WORK/gen2.qir" "$WORK/gen3.qir" || { echo "[FAIL] gen2 and gen3 emit different QIR for compiler/qbnex.bas"; exit 1; }
echo "[ok] gen2 and gen3 emit identical QIR"
# bootstrap/qbnex.qir is the Windows build of the compiler (its QIR differs per OS where
# the compiler's own code does), so only a Windows run compares against it
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) compare=1 ;; *) compare=0 ;; esac
if [ "${QBNEX_FIXPOINT_BOOTSTRAP:-$compare}" = "1" ]; then
  cmp -s "$WORK/gen3.qir" bootstrap/qbnex.qir || { echo "[FAIL] the compiler's QIR differs from bootstrap/qbnex.qir (refresh it)"; exit 1; }
  echo "[ok] bootstrap/qbnex.qir is up to date"
fi

if [ "${1:-}" = "--conformance" ]; then
  echo "[fixpoint] conformance with qb-gen3"
  cargo run --release -q -p qbnex-conformance -- --qb ./qb-gen3 --work "$WORK/conf" --timeout 60
fi
echo "[PASS] self-host fixpoint"
