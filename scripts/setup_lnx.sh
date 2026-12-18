#!/bin/sh
# QBNex setup (QIR pipeline). Linux and macOS.
#
#   1. builds the QIR runner qb-exec with the Rust toolchain only, and packs it with
#      brotli behind the launcher qb-stub (qb-exec.pack, and qb-exec-lite.pack: the
#      runner without the GPU feature, for console programs without 3D); qb puts the
#      packed runner in front of every program it builds
#   2. turns the bootstrap compiler bootstrap/qbnex.qir into ./qb-stage0
#      (runner + QIR payload; QBNEX_QIR_PACK=native adds a native image
#       with `qb-exec build`)
#   3. stage0 compiles compiler/qbnex.bas into ./qb through QIR
#
# Variables: QBNEX_QB_EXEC (prebuilt runner), QBNEX_RUST_TARGET, QBNEX_BOOTSTRAP, QBNEX_QIR_PACK (ir|native),
# QBNEX_STAGE1_ARGS, QBNEX_SKIP_SELFHOST=1, QBNEX_KEEP_STAGE0=1, QBNEX_GPU=0 (runner without the GPU feature),
# QBNEX_PACK=0 (no packed runners: every program carries a copy of qb-exec),
# QBNEX_SKIP_PACKAGES=1 (do not install the packages mlkit and dataframe; qbit is built either way).
# On macOS, QBNEX_RUST_TARGET=x86_64-apple-darwin builds for Intel Macs and
# QBNEX_RUST_TARGET=universal2-apple-darwin builds one executable for both Apple Silicon and
# Intel (each part built with cargo, then joined with lipo). Programs that qb builds then
# carry the same runner, so they run on either kind of Mac.

set -eu

ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
cd "$ROOT"

echo "QBNex Setup (QIR pipeline)"

case "$(uname -s)" in
  Darwin) OSDIR=macos ;;
  *) OSDIR=linux ;;
esac

UNIVERSAL=universal2-apple-darwin
TARGET=""
TARGETS=""
if command -v cargo >/dev/null 2>&1; then
  TARGET="${QBNEX_RUST_TARGET:-$(rustc -vV | sed -n 's/^host: //p')}"
  if [ "$TARGET" = "$UNIVERSAL" ]; then
    [ "$OSDIR" = macos ] || { echo "Error: $UNIVERSAL builds on macOS only (it needs lipo)."; exit 1; }
    TARGETS="aarch64-apple-darwin x86_64-apple-darwin"
  else
    TARGETS="$TARGET"
  fi
  if command -v rustup >/dev/null 2>&1; then
    for _t in $TARGETS; do rustup target add "$_t" >/dev/null 2>&1 || true; done
  fi
fi

# cargo_build <cargo arguments>: builds them for every target of $TARGETS.
cargo_build() {
  for _t in $TARGETS; do
    cargo build --release --locked "$@" --target "$_t" --target-dir target
  done
}

# joined <binary>: the path of a binary cargo_build made, for $TARGET. For the universal
# target the parts of each processor are joined into one file first.
joined() {
  _b=$1
  if [ "$TARGET" = "$UNIVERSAL" ]; then
    mkdir -p "target/$UNIVERSAL/release"
    set --
    for _t in $TARGETS; do set -- "$@" "target/$_t/release/$_b"; done
    lipo -create "$@" -output "target/$UNIVERSAL/release/$_b" >&2 || exit 1
  fi
  echo "target/$TARGET/release/$_b"
}

BOOTSTRAP="${QBNEX_BOOTSTRAP:-bootstrap/qbnex.qir}"
PACK="${QBNEX_QIR_PACK:-ir}"

RUNNER="crates/engine/exec/bin/$OSDIR/qb-exec"
mkdir -p "crates/engine/exec/bin/$OSDIR"
# packed runners of an earlier build would not match the runner built now
rm -f "crates/engine/exec/bin/$OSDIR/qb-exec.pack" "crates/engine/exec/bin/$OSDIR/qb-exec-lite.pack"
if [ -n "${QBNEX_QB_EXEC:-}" ]; then
  cp "$QBNEX_QB_EXEC" "$RUNNER"
else
  if ! command -v cargo >/dev/null 2>&1; then
    echo "Error: cargo was not found. Install Rust from https://rustup.rs and run this script again."
    exit 1
  fi
  echo "Building the QIR runner 'qb-exec' for $TARGET"
  # The runner draws 3D on the GPU (wgpu: Vulkan or Metal, loaded at run time); without a
  # usable adapter it falls back to software. QBNEX_GPU=0 builds it without.
  if [ "${QBNEX_GPU:-1}" = "0" ]; then
    cargo_build -p qb-exec
  else
    cargo_build -p qb-exec --features gpu
  fi
  cp "$(joined qb-exec)" "$RUNNER"
  if [ "${QBNEX_PACK:-1}" != "0" ]; then
    echo "Packing the runner behind the launcher 'qb-stub'"
    cargo_build -p qb-stub
    # (joined for the universal target too: it then runs on the Mac that builds)
    PACKER="$(joined qb-pack)"
    STUB="$(joined qb-stub)"
    "$PACKER" "$RUNNER" --stub "$STUB" -o "crates/engine/exec/bin/$OSDIR/qb-exec.pack"
    # with QBNEX_GPU=0 the runner already has no GPU feature
    if [ "${QBNEX_GPU:-1}" != "0" ]; then
      echo "Building the runner without the GPU feature for console programs"
      cargo_build -p qb-exec
      "$PACKER" "$(joined qb-exec)" --stub "$STUB" -o "crates/engine/exec/bin/$OSDIR/qb-exec-lite.pack"
    fi
  fi
fi

if [ ! -f "$BOOTSTRAP" ]; then
  echo "Error: $BOOTSTRAP is missing."
  echo "It is produced from compiler/qbnex.bas by a QIR-capable compiler (qb --ir); see CONTRIBUTING.md (bootstrap)."
  exit 1
fi

# runner + QIR + u64 LE length + "QBNEXIR0"
pack_ir() {
  cat "$1" "$2" > "$3"
  n=$(wc -c < "$2" | tr -d ' ')
  i=0
  while [ $i -lt 8 ]; do
    b=$(( (n >> (8 * i)) & 255 ))
    printf "\\$(printf '%03o' "$b")" >> "$3"
    i=$((i + 1))
  done
  printf 'QBNEXIR0' >> "$3"
  chmod +x "$3"
}

echo "Building './qb-stage0' from $BOOTSTRAP ($PACK)"
rm -f qb-stage0
if [ "$PACK" = "ir" ]; then
  pack_ir "$RUNNER" "$BOOTSTRAP" qb-stage0
else
  "./$RUNNER" build "$BOOTSTRAP" -o qb-stage0
fi
[ -x qb-stage0 ] || { echo "Error: could not build qb-stage0."; exit 1; }

if [ "${QBNEX_SKIP_SELFHOST:-}" = "1" ]; then
  echo "qb-stage0 is ready (self-host skipped)."
  exit 0
fi

echo "Self-hosting 'QBNex' through QIR"
rm -f qb
# shellcheck disable=SC2086
./qb-stage0 compiler/qbnex.bas -o qb ${QBNEX_STAGE1_ARGS:-}
[ -x qb ] || { echo "Final compiler build failed."; exit 1; }

# The compiler is kept as bytecode: it starts without parsing and lowering its own QIR
# each time. Without this step qb works the same, only its start takes longer.
"./$RUNNER" bytecode qb || echo "Note: qb keeps its QIR text; it starts a little slower."

echo "Smoke test"
SMOKE="$(mktemp -d)"
echo 'PRINT "QBNex QIR OK"' > "$SMOKE/smoke.bas"
./qb "$SMOKE/smoke.bas" -o "$SMOKE/smoke"
"$SMOKE/smoke" | grep -q "QBNex QIR OK" || { echo "Error: the smoke test failed."; exit 1; }
rm -rf "$SMOKE"

# The package manager qbit goes next to qb. The packages mlkit and dataframe live in
# their own repositories; qbit installs them from the registry when it can (a machine
# without internet gets a note). QBNEX_SKIP_PACKAGES=1 or QBNEX_CI=1 skips the install.
if command -v cargo >/dev/null 2>&1; then
  echo "Building the package manager 'qbit'"
  cargo_build -p qb-qbit
  rm -f ./qbit
  cp "$(joined qbit)" ./qbit
  if [ "${QBNEX_SKIP_PACKAGES:-}" != "1" ] && [ "${QBNEX_CI:-}" != "1" ]; then
    if ! ./qbit install mlkit dataframe --quiet; then
      echo "Note: the packages mlkit and dataframe were not installed; run 'qbit install mlkit dataframe' later."
    fi
  fi
else
  echo "Note: cargo was not found, so qbit was not built."
fi

[ "${QBNEX_KEEP_STAGE0:-}" = "1" ] || rm -f qb-stage0
# Product-name front end: ./qbnex runs the compiler like ./qb, plus the
# developer tools (qbnex fmt / lsp / dap; see scripts/qbnex-launcher.sh).
rm -f ./qbnex
if cp scripts/qbnex-launcher.sh ./qbnex 2>/dev/null; then chmod +x ./qbnex; else ln -s qb ./qbnex 2>/dev/null || cp ./qb ./qbnex; fi
echo "QBNex CLI compiler is ready"
echo "  ./qb yourfile.bas"
echo "  ./qbnex yourfile.bas"
if [ -x ./qbit ]; then echo "  ./qbit install <package>"; fi
