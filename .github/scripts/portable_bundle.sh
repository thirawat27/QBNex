#!/usr/bin/env bash
set -euo pipefail

binary_path="${1:-}"
output_dir="${2:-}"

if [[ -z "${binary_path}" || -z "${output_dir}" ]]; then
  echo "usage: $0 <binary-path> <output-dir>" >&2
  exit 1
fi

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# A file of an earlier build in it would ship with this one.
if [[ -d "${output_dir}" && -n "$(ls -A "${output_dir}")" ]]; then
  echo "portable_bundle: ${output_dir} is not empty; delete it first" >&2
  exit 1
fi
mkdir -p "${output_dir}"

# Every file of a bundle is required: one that is missing must not ship a bundle without it.
copy_required() {
  local source_path="$1"
  local destination_path="$2"

  if [[ ! -e "${source_path}" ]]; then
    echo "portable_bundle: ${source_path} is missing" >&2
    exit 1
  fi
  mkdir -p "$(dirname "${destination_path}")"
  cp -R "${source_path}" "${destination_path}"
}

copy_required "${repo_root}/${binary_path}" "${output_dir}/$(basename "${binary_path}")"
copy_required "${repo_root}/qb.cmd" "${output_dir}/qb.cmd"
# Product-name alias created by scripts/setup_*.: ./qbnex (symlink or copy of ./qb).
copy_required "${repo_root}/qbnex" "${output_dir}/qbnex"
copy_required "${repo_root}/qbnex.cmd" "${output_dir}/qbnex.cmd"
# Files the compiler reads at run time next to itself: the $IMPORT standard library and
# the support includes ($COLOR, the SUB _GL table compiler/support/opengl/gl_table.txt).
copy_required "${repo_root}/compiler/stdlib" "${output_dir}/compiler/stdlib"
copy_required "${repo_root}/compiler/support" "${output_dir}/compiler/support"
# QIR runner (every compiled program is a copy of it plus the program's QIR).
copy_required "${repo_root}/crates/engine/exec/bin" "${output_dir}/crates/engine/exec/bin"
# Developer tools behind `qbnex fmt|lsp|dap|web|update`, from a cargo release build.
# qbit, the package manager, is a command of its own next to qb.
for tool in qb-fmt qb-lsp qb-dap qb-web-pack qb-update qbit; do
  copy_required "${repo_root}/target/release/${tool}" "${output_dir}/${tool}"
done
for notice in LICENSE LICENSE-EXCEPTION.txt NOTICE.txt TRADEMARKS.md; do
  copy_required "${repo_root}/${notice}" "${output_dir}/${notice}"
done
copy_required "${repo_root}/licenses" "${output_dir}/licenses"
copy_required "${repo_root}/README.md" "${output_dir}/README.md"
copy_required "${repo_root}/CHANGELOG.md" "${output_dir}/CHANGELOG.md"
# The example programs (sources only: a built one next to them stays behind).
(cd "${repo_root}" && find examples -type f \( -name '*.bas' -o -name '*.md' \) -print0) | while IFS= read -r -d '' f; do
  copy_required "${repo_root}/${f}" "${output_dir}/${f}"
done
# The browser runtime behind `qbnex web`: the scripts from crates/web/www and the wasm VM.
# The wasm is built once on Linux (release.yml, ci.yml); QBNEX_WEB_WASM names it, else a
# cargo build in target/wasm is used. Without a wasm there is no web/ folder, and
# qb-web-pack reports that it is missing (a local bundle; a QBNEX_WEB_WASM that names
# no file is an error).
web_wasm="${QBNEX_WEB_WASM:-}"
if [[ -n "${web_wasm}" && ! -f "${web_wasm}" ]]; then
  echo "portable_bundle: QBNEX_WEB_WASM=${web_wasm} is missing" >&2
  exit 1
fi
if [[ -z "${web_wasm}" ]]; then
  for profile in wasm-release release; do
    candidate="${repo_root}/target/wasm/wasm32-unknown-unknown/${profile}/qb_web.wasm"
    if [[ -f "${candidate}" ]]; then web_wasm="${candidate}"; break; fi
  done
fi
if [[ -n "${web_wasm}" ]]; then
  mkdir -p "${output_dir}/web"
  cp "${web_wasm}" "${output_dir}/web/qb_web.wasm"
  for f in qbnex.js worker.js player.js template.html; do
    if [[ ! -f "${repo_root}/crates/web/www/${f}" ]]; then
      echo "portable_bundle: crates/web/www/${f} is missing" >&2
      exit 1
    fi
    cp "${repo_root}/crates/web/www/${f}" "${output_dir}/web/${f}"
  done
else
  echo "portable_bundle: no qb_web.wasm (set QBNEX_WEB_WASM); the bundle has no web/ folder" >&2
fi
