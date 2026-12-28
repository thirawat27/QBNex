#!/usr/bin/env bash
set -euo pipefail

changelog_path="${1:-CHANGELOG.md}"
release_tag="${2:-}"
output_path="${3:-release-notes.md}"

release_version="${release_tag#v}"
latest_section=""
matching_section=""
current_version=""
current_section=""

flush_section() {
  if [[ -z "${current_version}" ]]; then
    return
  fi

  if [[ -z "${latest_section}" ]]; then
    latest_section="${current_section}"
  fi

  # "2.0.0-preview" is released from the section "[2.0.0]"
  if [[ "${current_version}" == "${release_version}" || "${current_version}" == "${release_version%%-*}" ]]; then
    matching_section="${current_section}"
  fi
}

trim_section() {
  awk '
    { lines[++count] = $0 }
    END {
      while (count > 0 && lines[count] ~ /^[[:space:]]*$/) {
        count--
      }

      if (count > 0 && lines[count] ~ /^---[[:space:]]*$/) {
        count--
        while (count > 0 && lines[count] ~ /^[[:space:]]*$/) {
          count--
        }
      }

      for (i = 1; i <= count; i++) {
        print lines[i]
      }
    }
  '
}

if [[ ! -f "${changelog_path}" ]]; then
  {
    echo "Release ${release_tag}"
    echo
    echo "CHANGELOG.md was not found."
  } > "${output_path}"
  exit 0
fi

while IFS= read -r line || [[ -n "${line}" ]]; do
  if [[ "${line}" =~ ^##[[:space:]]\[(.+)\] ]]; then
    flush_section
    current_version="${BASH_REMATCH[1]}"
    current_section="${line}"$'\n'
    continue
  fi

  if [[ "${line}" =~ ^##[[:space:]] && -n "${current_version}" ]]; then
    flush_section
    current_version=""
    current_section=""
    continue
  fi

  if [[ -n "${current_version}" ]]; then
    current_section+="${line}"$'\n'
  fi
done < "${changelog_path}"

flush_section

if [[ -z "${latest_section}" ]]; then
  {
    echo "Release ${release_tag}"
    echo
    echo "No version sections were found in ${changelog_path}."
  } > "${output_path}"
  exit 0
fi

# Never publish another version's notes under this tag.
if [[ -z "${matching_section}" ]]; then
  echo "error: ${changelog_path} has no '## [${release_version}]' section for ${release_tag}" >&2
  exit 1
fi
selected_section="${matching_section}"

changes="$(printf '%s' "${selected_section}" | trim_section)"

# The guide to the assets release.yml publishes: which file for which computer, with
# links into this release. The names must follow release.yml's asset names.
repo="${GITHUB_REPOSITORY:-thirawat27/QBNex}"
base="https://github.com/${repo}/releases/download/${release_tag}"
link() { printf '[`%s`](%s/%s)' "$1" "${base}" "$1"; }
q="qbnex_${release_tag}"
appimage="QBNex-${release_version}-x86_64.AppImage"

{
  echo "## Which file do I download?"
  echo
  echo "| Your computer | Download |"
  echo "|---|---|"
  echo "| Windows 10/11 (64-bit) | $(link "${q}_win-x64-setup.exe") |"
  echo "| Windows, portable (no install, runs from any folder or USB drive) | $(link "${q}_win-x64.zip") |"
  echo "| Mac with Apple Silicon (M1 or newer) | $(link "${q}_osx-setup") |"
  echo "| Mac with Apple Silicon, portable | $(link "${q}_osx.tar.gz") |"
  echo "| Mac with an Intel processor | $(link "${q}_osx-x64-setup") |"
  echo "| Mac with an Intel processor, portable | $(link "${q}_osx-x64.tar.gz") |"
  echo "| Any Mac (universal: Apple Silicon and Intel in one; programs it builds run on both) | $(link "${q}_osx-universal-setup") |"
  echo "| Any Mac, universal, portable | $(link "${q}_osx-universal.tar.gz") |"
  echo "| Linux (x86_64), installer | $(link "${q}_lnx-setup") |"
  echo "| Linux (x86_64), one file that runs anywhere | $(link "${appimage}") |"
  echo "| Linux (x86_64), portable | $(link "${q}_lnx.tar.gz") |"
  echo "| Linux on ARM 64-bit (Raspberry Pi OS 64-bit, ARM servers), installer | $(link "${q}_lnx-arm64-setup") |"
  echo "| Linux on ARM 64-bit, portable | $(link "${q}_lnx-arm64.tar.gz") |"
  echo
  echo "With a package manager or Docker instead:"
  echo
  echo '- Windows (Scoop): `scoop bucket add thirawat27 https://github.com/thirawat27/scoop-bucket`, then `scoop install thirawat27/qbnex`'
  echo '- macOS and Linux x86_64 (Homebrew): `brew install thirawat27/tap/qbnex` (if the tap is not trusted: `brew tap thirawat27/tap`, `brew trust --formula thirawat27/tap/qbnex`, then install again)'
  echo "- Docker (x86_64 and ARM 64-bit): \`docker run --rm -v \"\$(pwd)\":/project ghcr.io/${repo,,}:${release_version} qb yourfile.bas -o yourfile\`"
  echo
  echo 'Already installed? `qb update` updates QBNex the way it was installed.'
  echo
  echo "<details><summary>Installing on macOS and Linux</summary>"
  echo
  echo 'Make the downloaded file executable and run it: `chmod +x <file>`, then `./<file>`.'
  echo 'macOS blocks a file downloaded with a browser until you allow it, with'
  echo "\`xattr -d com.apple.quarantine ${q}_osx-setup\` (or the name of the file you downloaded)."
  echo
  echo 'The AppImage needs no install: `chmod +x '"${appimage}"'`, then `./'"${appimage}"' myprogram.bas`.'
  echo
  echo "</details>"
  echo
  echo "<details><summary>Checking a download</summary>"
  echo
  echo '`SHA256SUMS.txt` lists the SHA-256 of every file. In the folder with the downloads:'
  echo '`sha256sum -c SHA256SUMS.txt --ignore-missing` (Windows PowerShell:'
  echo '`Get-FileHash <file>` and compare).'
  echo
  echo "</details>"
  echo
  echo "---"
  echo
  printf '%s\n' "${changes}"
} > "${output_path}"
