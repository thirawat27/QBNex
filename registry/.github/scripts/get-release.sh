#!/usr/bin/env bash
# Downloads assets of the newest QBNex release and uses them only when they are what the
# release says: its SHA256SUMS.txt must be signed by the QBNex release key (as qb update
# and qbit self update check it), and each asset must have the SHA-256 that list gives.
#
#   get-release.sh <owner/repo> <folder> <pattern>...
#
# Exit 0: every asset matching the patterns is in <folder> and checked.
# Exit 3: the release has no asset matching the first pattern (nothing was checked).
# Anything else: a failure, said with ::error::.
#
# A release from before 2.3.0 carries no signature: it is checked by its SHA-256 only.
#
# Needs bash, gh (with GH_TOKEN), awk, sha256sum or shasum, and OpenSSL 3 (on macOS the
# Homebrew one the runners carry).
set -euo pipefail

# The QBNex release key (Ed25519), the same as crates/tools/net/release-signing.pub of the
# QBNex repository; its tests fail when the two differ.
RELEASE_PUBLIC_KEY=467879e8d9d55080af3c6bc0319446c6c1b23c0b6b3867ba1325fd6ca4a59a9d
SIGNED_PREFIX='QBNex release checksums v1'
FIRST_SIGNED=2.3.0

repo=$1
dest=$2
shift 2
[ "$#" -gt 0 ] || { echo "::error::get-release.sh: name at least one asset pattern"; exit 2; }

fail() { echo "::error::$1"; exit 1; }

tag=$(gh release view --repo "$repo" --json tagName --jq .tagName) || fail "cannot read the newest release of $repo"
printf '%s' "$tag" | grep -Eqx 'v?[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?' || fail "the newest release of $repo has the tag $tag, which is no version"
mkdir -p "$dest"
args=()
for p in "$@"; do args+=(--pattern "$p"); done
# by its tag, so every file comes from the same release
gh release download "$tag" --repo "$repo" --dir "$dest" --clobber "${args[@]}" --pattern 'SHA256SUMS.txt' --pattern 'SHA256SUMS.txt.sig' || true
cd "$dest"
[ -f SHA256SUMS.txt ] || fail "release $tag of $repo has no SHA256SUMS.txt; its files cannot be checked"
compgen -G "$1" > /dev/null || exit 3

hex_to_bin() { printf '%b' "$(printf '%s' "$1" | sed 's/../\\x&/g')"; }

openssl_bin() {
  if openssl version 2>/dev/null | grep -q '^OpenSSL [3-9]'; then echo openssl; return; fi
  for c in /opt/homebrew/opt/openssl@3/bin/openssl /usr/local/opt/openssl@3/bin/openssl; do
    if [ -x "$c" ]; then echo "$c"; return; fi
  done
  fail "OpenSSL 3 is needed to check the release signature"
}

version=${tag#v}
base=${version%%-*}
must_sign=0
if [ "$(printf '%s\n%s\n' "$FIRST_SIGNED" "$base" | sort -V | head -n1)" = "$FIRST_SIGNED" ]; then
  # 2.3.0's own pre-releases came before signing began
  if [ "$base" != "$FIRST_SIGNED" ] || [ "$version" = "$base" ]; then must_sign=1; fi
fi

if [ -f SHA256SUMS.txt.sig ]; then
  sig=$(tr -d '[:space:]' < SHA256SUMS.txt.sig)
  printf '%s' "$sig" | grep -Eqx '[0-9a-fA-F]{128}' || fail "SHA256SUMS.txt.sig of $tag is not a signature"
  work=$(mktemp -d)
  hex_to_bin "302a300506032b6570032100$RELEASE_PUBLIC_KEY" > "$work/key.der"
  hex_to_bin "$sig" > "$work/sig.bin"
  { printf '%s\n%s\n' "$SIGNED_PREFIX" "$tag"; cat SHA256SUMS.txt; } > "$work/msg"
  if ! "$(openssl_bin)" pkeyutl -verify -pubin -keyform DER -inkey "$work/key.der" -rawin -in "$work/msg" -sigfile "$work/sig.bin" > /dev/null; then
    rm -rf "$work"
    fail "SHA256SUMS.txt of $tag is not signed by the QBNex release key; nothing is used"
  fi
  rm -rf "$work"
  echo "SHA256SUMS.txt of $tag is signed by the QBNex release key"
elif [ "$must_sign" = "1" ]; then
  fail "release $tag has no SHA256SUMS.txt.sig: releases from $FIRST_SIGNED on are signed, so this one is not used"
else
  echo "::notice::release $tag is from before $FIRST_SIGNED and carries no signature: checked by its SHA-256 only"
fi

for p in "$@"; do
  for f in $p; do
    [ -f "$f" ] || continue
    want=$(awk -v f="$f" '$2 == f || $2 == "*" f { print tolower($1) }' SHA256SUMS.txt | sort -u)
    if command -v sha256sum > /dev/null; then got=$(sha256sum "$f" | cut -d' ' -f1); else got=$(shasum -a 256 "$f" | cut -d' ' -f1); fi
    if [ -z "$want" ] || [ "$want" != "$got" ]; then
      rm -f -- "$f"
      fail "$f does not match the checksum list of $tag; it is not used"
    fi
  done
done
echo "$tag" > .release-tag
