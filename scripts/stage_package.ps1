# Makes an installable folder of the package packages/<Name>: its package.toml, its
# BASIC modules and notices, and the native library cargo built for this computer,
# placed where package.toml's [libs] says (lib/<os>-<arch>/...). qbit installs that
# folder (qbit install <Out>\<Name>) or packs it into the release zip (qbit pack).
#   pwsh scripts/stage_package.ps1 -Name ai -CargoDir target/release -Out target/packages
param(
    [Parameter(Mandatory)][string]$Name,
    [Parameter(Mandatory)][string]$CargoDir,
    [Parameter(Mandatory)][string]$Out,
    [string]$Platform = ''
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$src = Join-Path $repo "packages/$Name"
if (-not (Test-Path (Join-Path $src 'package.toml'))) { throw "packages/$Name/package.toml is missing" }
if (-not $Platform) {
    $os = if ($IsWindows -or $env:OS -eq 'Windows_NT') { 'windows' } elseif ($IsMacOS) { 'macos' } else { 'linux' }
    $arch = switch ([System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture) { 'Arm64' { 'arm64' } default { 'x64' } }
    $Platform = "$os-$arch"
}
$dst = Join-Path $Out $Name
if (Test-Path $dst) { Remove-Item -Recurse -Force $dst }
New-Item -ItemType Directory -Force $dst | Out-Null
Copy-Item (Join-Path $src 'package.toml') $dst
Copy-Item (Join-Path $src 'bas') $dst -Recurse
Get-ChildItem $src -File | Where-Object { $_.Name -match '^(README|LICENSE|CHANGELOG|NOTICE|COPYING)' } | Copy-Item -Destination $dst
# the [libs] line of this platform: key = ["lib/<platform>/file", ...]
$inLibs = $false
foreach ($line in Get-Content (Join-Path $src 'package.toml')) {
    if ($line -match '^\s*\[(.+)\]') { $inLibs = $matches[1] -eq 'libs'; continue }
    if (-not $inLibs -or $line -notmatch "^\s*`"?$([regex]::Escape($Platform))`"?\s*=\s*\[(.*)\]") { continue }
    foreach ($m in [regex]::Matches($matches[1], '"([^"]+)"')) {
        $rel = $m.Groups[1].Value
        $file = Join-Path $CargoDir (Split-Path -Leaf $rel)
        if (-not (Test-Path $file)) { throw "$file is missing: build it with cargo build --release -p <the package's crate>" }
        $to = Join-Path $dst $rel
        New-Item -ItemType Directory -Force (Split-Path -Parent $to) | Out-Null
        Copy-Item $file $to
    }
}
"staged $Name for $Platform in $dst"
