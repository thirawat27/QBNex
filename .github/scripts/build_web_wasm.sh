#!/usr/bin/env bash
# Builds qb_web.wasm (the QBNex VM for browsers) once: release.yml and ci.yml call this on
# Linux, and the file goes into the web/ folder of every bundle (portable_bundle.*).
# usage: build_web_wasm.sh <output.wasm>
# Needs the wasm32-unknown-unknown target (rustup target add wasm32-unknown-unknown).
# wasm-opt (binaryen) makes the module smaller and faster when it is installed.
set -euo pipefail

out="${1:-}"
if [[ -z "${out}" ]]; then
  echo "usage: $0 <output.wasm>" >&2
  exit 1
fi
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "${repo_root}"
mkdir -p "$(dirname "${out}")"
out="$(cd "$(dirname "${out}")" && pwd)/$(basename "${out}")"

# The wasm-release profile (fat LTO, panic = abort) is in Cargo.toml; a tree without it
# builds with the plain release profile.
if grep -q '^\[profile\.wasm-release\]' Cargo.toml; then
  profile=wasm-release
else
  profile=release
  echo "::warning::Cargo.toml has no wasm-release profile; building qb_web.wasm with the release profile"
fi

cargo build --locked -p qb-web --profile "${profile}" --target wasm32-unknown-unknown --target-dir target/wasm
built="target/wasm/wasm32-unknown-unknown/${profile}/qb_web.wasm"
[[ -f "${built}" ]] || { echo "::error::${built} was not built" >&2; exit 1; }

if command -v wasm-opt >/dev/null 2>&1; then
  if wasm-opt -O3 --enable-bulk-memory --enable-simd --enable-sign-ext --enable-nontrapping-float-to-int \
      --enable-mutable-globals "${built}" -o "${out}.opt"; then
    mv "${out}.opt" "${out}"
  else
    echo "::warning::wasm-opt failed; using the module as cargo built it"
    rm -f "${out}.opt"
    cp "${built}" "${out}"
  fi
else
  echo "wasm-opt is not installed; using the module as cargo built it"
  cp "${built}" "${out}"
fi
ls -l "${built}" "${out}"