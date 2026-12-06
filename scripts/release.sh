#!/bin/sh
# Release QBNex and/or the VS Code extension on Linux (macOS: release.command,
# Windows: release.bat). Run it from anywhere, with or without options:
#
#   sh scripts/release.sh
#   sh scripts/release.sh -QBNex 2.2.0 -Extension 1.0.1 -DryRun
#   sh scripts/release.sh -Extension 1.0.1 -NoPush
#
# It asks for the new versions, writes them into every file that keeps one,
# moves the Unreleased changelog notes to the new version, commits, tags
# v<version> and extension-v<version>, and pushes main and the tags. The work is
# done by release.ps1 next to this file, with PowerShell 7 (pwsh).
cd "$(dirname "$0")/.." || exit 1

PWSH=$(command -v pwsh 2>/dev/null)
if [ -z "$PWSH" ]; then
    for p in /opt/homebrew/bin/pwsh /usr/local/bin/pwsh /usr/local/microsoft/powershell/7/pwsh /opt/microsoft/powershell/7/pwsh /snap/bin/pwsh; do
        if [ -x "$p" ]; then PWSH=$p; break; fi
    done
fi
if [ -z "$PWSH" ]; then
    echo "The release script needs PowerShell 7 (pwsh). Install it once, then run this again:"
    if [ "$(uname -s)" = "Darwin" ]; then
        echo "  brew install --cask powershell"
    else
        echo "  sudo snap install powershell --classic"
        echo "  (or the package for your distribution:"
        echo "   https://learn.microsoft.com/powershell/scripting/install/installing-powershell-on-linux)"
    fi
    exit 1
fi
exec "$PWSH" -NoProfile -File scripts/release.ps1 "$@"
