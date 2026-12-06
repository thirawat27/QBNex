#!/bin/sh
# Release QBNex and/or the VS Code extension on macOS: double-click this file in
# Finder, or run it in Terminal with the options of release.sh. Same as
# release.sh; the window stays open at the end so the result can be read.
#
#   QBNEX_CI   1 = do not wait for Enter at the end
cd "$(dirname "$0")/.." || exit 1
sh scripts/release.sh "$@"
rc=$?
if [ "$QBNEX_CI" != "1" ]; then
    printf 'Press Enter to close.'
    read -r _
fi
exit $rc
