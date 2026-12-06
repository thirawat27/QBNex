@echo off
rem Release QBNex and/or the VS Code extension. Double-click this file, or run it
rem from a terminal with options:
rem
rem   scripts\release.bat
rem   scripts\release.bat -QBNex 2.2.0 -Extension 1.0.1 -DryRun
rem   scripts\release.bat -Extension 1.0.1 -NoPush
rem
rem It asks for the new versions, writes them into every file that keeps one,
rem moves the Unreleased changelog notes to the new version, commits, tags
rem v<version> and extension-v<version>, and pushes main and the tags. The tags
rem start release.yml and extension-publish.yml on GitHub. The work is done by
rem release.ps1 next to this file (on Linux and macOS: pwsh scripts/release.ps1).
rem
rem   QBNEX_CI   1 = no pause at the end
setlocal
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0release.ps1" %*
set "RC=%ERRORLEVEL%"
if not "%QBNEX_CI%"=="1" pause
exit /b %RC%
