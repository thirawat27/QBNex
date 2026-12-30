#!/usr/bin/env bash
# Builds QBNex-<version>-x86_64.AppImage from the portable bundle (portable_bundle.sh).
#
#   appimage.sh <bundle-dir> <version> <output-file>
#
# QBNex writes its build files next to itself (target/qb-temp, target/qb-config.ini), and
# an AppImage is mounted read-only, so AppRun runs a copy in ~/.cache/qbnex/appimage-<version>,
# made the first time this version starts. The copy holds .qbnex-appimage, which tells
# qb update to point at a new AppImage instead of replacing files.
#
# appimagetool and the AppImage runtime are pinned releases, checked by SHA-256.
set -euo pipefail

bundle="${1:?bundle dir}"
version="${2:?version}"
out="${3:?output file}"

APPIMAGETOOL_URL="https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage"
APPIMAGETOOL_SHA256="ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0"
RUNTIME_URL="https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64"
RUNTIME_SHA256="2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d"

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

fetch() { # url sha256 file
  curl -fsSL --retry 5 -o "$3" "$1"
  echo "$2  $3" | sha256sum -c --quiet -
}
fetch "$APPIMAGETOOL_URL" "$APPIMAGETOOL_SHA256" "$work/appimagetool"
fetch "$RUNTIME_URL" "$RUNTIME_SHA256" "$work/runtime"
chmod +x "$work/appimagetool"

id="io.github.thirawat27.QBNex"
app="$work/QBNex.AppDir"
mkdir -p "$app/usr/lib" "$app/usr/share/applications" "$app/usr/share/metainfo" "$app/usr/share/icons/hicolor/512x512/apps"
cp -R "$bundle" "$app/usr/lib/qbnex"

cat > "$app/AppRun" <<EOF
#!/bin/sh
# QBNex writes build files next to itself and this image is read-only: run a copy in the
# user's cache folder, made once for each version.
set -eu
here="\$(dirname "\$(readlink -f "\$0")")"
cache="\${XDG_CACHE_HOME:-\$HOME/.cache}/qbnex"
dest="\$cache/appimage-$version"
if [ ! -f "\$dest/.qbnex-appimage" ]; then
  mkdir -p "\$cache"
  # one start at a time: a second one waits here and then finds the finished copy
  exec 9> "\$cache/.lock"
  # with the lock, a temporary copy is one that was cut short
  if flock 9 2>/dev/null; then rm -rf "\$cache"/.appimage-*; fi
fi
if [ ! -f "\$dest/.qbnex-appimage" ]; then
  # a copy without the mark was cut short
  [ -d "\$dest" ] && rm -rf "\$dest"
  tmp="\$(mktemp -d "\$cache/.appimage-XXXXXX")"
  cp -R "\$here/usr/lib/qbnex/." "\$tmp/"
  chmod -R u+w "\$tmp"
  # the settings saved with the version used last
  ini="\$(ls -t "\$cache"/appimage-*/target/qb-config.ini 2>/dev/null | head -n 1)"
  if [ -n "\$ini" ]; then
    mkdir -p "\$tmp/target"
    cp "\$ini" "\$tmp/target/qb-config.ini"
  fi
  : > "\$tmp/.qbnex-appimage"
  # another start of this version may have finished first: keep that one
  mv -T "\$tmp" "\$dest" 2>/dev/null || rm -rf "\$tmp"
  # copies of other versions
  for old in "\$cache"/appimage-*; do
    [ "\$old" = "\$dest" ] || rm -rf "\$old"
  done
fi
exec 9>&-
# qb and the package manager qbit are both on PATH of what runs from here
export PATH="\$dest:\$PATH"
# qbit: \`QBNex.AppImage qbit ...\`, or a link to the AppImage named qbit
case "\$(basename "\${ARGV0:-qb}")" in
  qbit) exec "\$dest/qbit" "\$@" ;;
esac
if [ "\${1:-}" = qbit ]; then
  shift
  exec "\$dest/qbit" "\$@"
fi
exec "\$dest/qb" "\$@"
EOF
chmod +x "$app/AppRun"

cat > "$app/$id.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=QBNex
GenericName=BASIC Compiler
Comment=Compile QBasic and QuickBASIC programs into standalone executables
Exec=qb %f
Icon=qbnex
Terminal=true
Categories=Development;
Keywords=QBasic;QuickBASIC;BASIC;QB64;compiler;
MimeType=text/x-basic;
EOF
cp "$app/$id.desktop" "$app/usr/share/applications/$id.desktop"

cp "$repo_root/assets/icons/linux/QBNex.png" "$app/usr/share/icons/hicolor/512x512/apps/qbnex.png"
cp "$repo_root/assets/icons/linux/QBNex.png" "$app/qbnex.png"
ln -s qbnex.png "$app/.DirIcon"

# Screenshots from assets/showcase at this release's tag, so they match the release.
shots="https://raw.githubusercontent.com/thirawat27/QBNex/v$version/assets/showcase"
cat > "$app/usr/share/metainfo/$id.appdata.xml" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>$id</id>
  <name>QBNex</name>
  <summary>QBasic compiler that builds standalone executables</summary>
  <developer id="io.github.thirawat27">
    <name>thirawat27</name>
  </developer>
  <metadata_license>CC0-1.0</metadata_license>
  <project_license>GPL-3.0-or-later</project_license>
  <description>
    <p>
      QBNex is a modern QBasic compiler built to keep the QuickBASIC and QBasic spirit alive.
      Classic BASIC programs compile as they are, and a standard library, editor tools and
      a browser build come with it.
    </p>
    <p>
      QBNex is a command line tool: run qb with a .bas file to build a standalone
      executable, or qb --help to see what it can do.
    </p>
  </description>
  <launchable type="desktop-id">$id.desktop</launchable>
  <url type="homepage">https://github.com/thirawat27/QBNex</url>
  <url type="bugtracker">https://github.com/thirawat27/QBNex/issues</url>
  <categories>
    <category>Development</category>
  </categories>
  <provides>
    <binary>qb</binary>
  </provides>
  <screenshots>
    <screenshot type="default">
      <caption>A flight over mountains, drawn by a BASIC program with a shader</caption>
      <image>$shots/highlands.png</image>
    </screenshot>
    <screenshot>
      <caption>Neon Rush, an arcade game written in BASIC</caption>
      <image>$shots/neonrush.png</image>
    </screenshot>
    <screenshot>
      <caption>A spreadsheet in text mode, as QuickBASIC programs looked</caption>
      <image>$shots/qbcalc.png</image>
    </screenshot>
    <screenshot>
      <caption>A sheet of silk falls over a ball: physics in BASIC, drawn on the GPU</caption>
      <image>$shots/physics3d.png</image>
    </screenshot>
  </screenshots>
  <content_rating type="oars-1.1"/>
  <releases>
    <release version="$version" date="$(date -u +%Y-%m-%d)"/>
  </releases>
</component>
EOF

mkdir -p "$(dirname "$out")"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$work/appimagetool" --no-appstream --runtime-file "$work/runtime" "$app" "$out"
echo "Built $out"
