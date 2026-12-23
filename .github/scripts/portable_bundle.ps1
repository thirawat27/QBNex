param(
    [Parameter(Mandatory = $true)]
    [string]$BinaryPath,

    [Parameter(Mandatory = $true)]
    [string]$OutputDir,

    [Parameter(Mandatory = $false)]
    [string]$WrapperPath = "qb.cmd",

    [Parameter(Mandatory = $false)]
    [string]$AliasWrapperPath = "qbnex.cmd"
)

$ErrorActionPreference = 'Stop'

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Resolve-Path (Join-Path $scriptDir "..\..")
$binarySource = Join-Path $repoRoot $BinaryPath
$bundleRoot = Join-Path $repoRoot $OutputDir

# A file of an earlier build in it would ship with this one.
if ((Test-Path -LiteralPath $bundleRoot) -and (Get-ChildItem -LiteralPath $bundleRoot -Force | Select-Object -First 1)) {
    throw "portable_bundle: $bundleRoot is not empty; delete it first"
}
New-Item -ItemType Directory -Force -Path $bundleRoot | Out-Null

# Every file of a bundle is required: one that is missing must not ship a bundle without it.
function Copy-Required {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Source,

        [Parameter(Mandatory = $true)]
        [string]$Destination
    )

    if (-not (Test-Path -LiteralPath $Source)) { throw "portable_bundle: $Source is missing" }
    $destinationDir = Split-Path -Parent $Destination
    if ($destinationDir) {
        New-Item -ItemType Directory -Force -Path $destinationDir | Out-Null
    }

    Copy-Item -LiteralPath $Source -Destination $Destination -Recurse -Force
}

Copy-Required -Source $binarySource -Destination (Join-Path $bundleRoot (Split-Path -Leaf $BinaryPath))
Copy-Required -Source (Join-Path $repoRoot $WrapperPath) -Destination (Join-Path $bundleRoot (Split-Path -Leaf $WrapperPath))
Copy-Required -Source (Join-Path $repoRoot $AliasWrapperPath) -Destination (Join-Path $bundleRoot (Split-Path -Leaf $AliasWrapperPath))
# Files the compiler reads at run time next to itself: the $IMPORT standard library and
# the support includes ($COLOR, the SUB _GL table compiler\support\opengl\gl_table.txt).
Copy-Required -Source (Join-Path $repoRoot "compiler\stdlib") -Destination (Join-Path $bundleRoot "compiler\stdlib")
Copy-Required -Source (Join-Path $repoRoot "compiler\support") -Destination (Join-Path $bundleRoot "compiler\support")
# QIR runner (every compiled program is a copy of it plus the program's QIR).
Copy-Required -Source (Join-Path $repoRoot "crates\engine\exec\bin") -Destination (Join-Path $bundleRoot "crates\engine\exec\bin")
# Developer tools behind `qb fmt|lsp|dap|web|update` (qb.cmd, qbnex.cmd), from a cargo
# release build. qbit, the package manager, is a command of its own next to qb.
foreach ($tool in @("qb-fmt.exe", "qb-lsp.exe", "qb-dap.exe", "qb-web-pack.exe", "qb-update.exe", "qbit.exe")) {
    Copy-Required -Source (Join-Path $repoRoot "target\release\$tool") -Destination (Join-Path $bundleRoot $tool)
}
foreach ($notice in @("LICENSE", "LICENSE-EXCEPTION.txt", "NOTICE.txt", "TRADEMARKS.md")) {
    Copy-Required -Source (Join-Path $repoRoot $notice) -Destination (Join-Path $bundleRoot $notice)
}
Copy-Required -Source (Join-Path $repoRoot "licenses") -Destination (Join-Path $bundleRoot "licenses")
Copy-Required -Source (Join-Path $repoRoot "README.md") -Destination (Join-Path $bundleRoot "README.md")
Copy-Required -Source (Join-Path $repoRoot "CHANGELOG.md") -Destination (Join-Path $bundleRoot "CHANGELOG.md")
# The example programs (sources only: a built one next to them stays behind).
$examples = Join-Path $repoRoot "examples"
foreach ($f in Get-ChildItem -LiteralPath $examples -Recurse -File | Where-Object { $_.Extension -in ".bas", ".md" }) {
    Copy-Required -Source $f.FullName -Destination (Join-Path $bundleRoot ("examples" + $f.FullName.Substring($examples.Length)))
}
# The browser runtime behind `qb web`: the scripts from crates\web\www and the wasm VM.
# The wasm is built once on Linux (release.yml, ci.yml); QBNEX_WEB_WASM names it, else a
# cargo build in target\wasm is used. Without a wasm there is no web folder, and
# qb-web-pack reports that it is missing (a local bundle; a QBNEX_WEB_WASM that names
# no file is an error).
$webWasm = $env:QBNEX_WEB_WASM
if ($webWasm -and -not (Test-Path -LiteralPath $webWasm)) { throw "portable_bundle: QBNEX_WEB_WASM=$webWasm is missing" }
if (-not $webWasm) {
    foreach ($profile in @("wasm-release", "release")) {
        $candidate = Join-Path $repoRoot "target\wasm\wasm32-unknown-unknown\$profile\qb_web.wasm"
        if (Test-Path -LiteralPath $candidate) { $webWasm = $candidate; break }
    }
}
if ($webWasm) {
    $webDir = Join-Path $bundleRoot "web"
    New-Item -ItemType Directory -Force -Path $webDir | Out-Null
    Copy-Item -LiteralPath $webWasm -Destination (Join-Path $webDir "qb_web.wasm") -Force
    foreach ($f in @("qbnex.js", "worker.js", "player.js", "template.html")) {
        $source = Join-Path $repoRoot "crates\web\www\$f"
        if (-not (Test-Path -LiteralPath $source)) { throw "portable_bundle: crates\web\www\$f is missing" }
        Copy-Item -LiteralPath $source -Destination (Join-Path $webDir $f) -Force
    }
} else {
    Write-Warning "portable_bundle: no qb_web.wasm (set QBNEX_WEB_WASM); the bundle has no web folder"
}