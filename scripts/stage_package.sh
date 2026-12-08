#!/usr/bin/env sh
# Makes an installable folder of the package packages/<name>: its package.toml, its
# BASIC modules and notices, and the native library cargo built for this computer,
# placed where package.toml's [libs] says (lib/<os>-<arch>/...). qbit installs that
# folder (qbit install <out>/<name>) or packs it into the release zip (qbit pack).
#   sh scripts/stage_package.sh ai target/release target/packages [platform]
set -eu
name="$1"
cargo_dir="$2"
out="$3"
platform="${4:-}"
repo="$(cd "$(dirname "$0")/.." && pwd)"
src="$repo/packages/$name"
[ -f "$src/package.toml" ] || { echo "packages/$name/package.toml is missing" >&2; exit 1; }
if [ -z "$platform" ]; then
  case "$(uname -s)" in
    Darwin) os=macos ;;
    *) os=linux ;;
  esac
  case "$(uname -m)" in
    arm64|aarch64) arch=arm64 ;;
    *) arch=x64 ;;
  esac
  platform="$os-$arch"
fi
dst="$out/$name"
rm -rf "$dst"
mkdir -p "$dst"
cp "$src/package.toml" "$dst/"
cp -R "$src/bas" "$dst/"
for f in "$src"/README* "$src"/LICENSE* "$src"/CHANGELOG* "$src"/NOTICE* "$src"/COPYING*; do
  [ -f "$f" ] && cp "$f" "$dst/"
done
# the [libs] line of this platform: key = ["lib/<platform>/file", ...]
libs="$(awk -v key="$platform" '
  /^[[:space:]]*\[/ { inlibs = ($0 ~ /^[[:space:]]*\[libs\]/); next }
  inlibs {
    line = $0
    sub(/^[[:space:]]*"?/, "", line)
    if (index(line, key) == 1) {
      rest = substr(line, length(key) + 1)
      if (rest ~ /^"?[[:space:]]*=/) {
        rest = substr(rest, index(rest, "[") + 1)
        while (match(rest, /"[^"]+"/)) {
          v = substr(rest, RSTART + 1, RLENGTH - 2)
          if (v ~ /\//) print v
          rest = substr(rest, RSTART + RLENGTH)
        }
      }
    }
  }' "$src/package.toml")"
for rel in $libs; do
  file="$cargo_dir/$(basename "$rel")"
  [ -f "$file" ] || { echo "$file is missing: build it with cargo build --release -p <the package's crate>" >&2; exit 1; }
  mkdir -p "$dst/$(dirname "$rel")"
  cp "$file" "$dst/$rel"
done
echo "staged $name for $platform in $dst"
