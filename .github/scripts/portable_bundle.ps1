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

New-Item -ItemType Directory -Force -Path $bundleRoot | Out-Null

function Copy-IfExists {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Source,

        [Parameter(Mandatory = $true)]
        [string]$Destination
    )

    if (Test-Path -LiteralPath $Source) {
        $destinationDir = Split-Path -Parent $Destination
        if ($destinationDir) {
            New-Item -ItemType Directory -Force -Path $destinationDir | Out-Null
        }

        Copy-Item -LiteralPath $Source -Destination $Destination -Recurse -Force
    }
}

Copy-IfExists -Source $binarySource -Destination (Join-Path $bundleRoot (Split-Path -Leaf $BinaryPath))
Copy-IfExists -Source (Join-Path $repoRoot $WrapperPath) -Destination (Join-Path $bundleRoot (Split-Path -Leaf $WrapperPath))
Copy-IfExists -Source (Join-Path $repoRoot $AliasWrapperPath) -Destination (Join-Path $bundleRoot (Split-Path -Leaf $AliasWrapperPath))
# Files the compiler reads at run time next to itself: the $IMPORT standard library and
# the support includes ($COLOR, vwatch, the SUB _GL table compiler\support\opengl\gl_table.txt).
Copy-IfExists -Source (Join-Path $repoRoot "compiler\stdlib") -Destination (Join-Path $bundleRoot "compiler\stdlib")
Copy-IfExists -Source (Join-Path $repoRoot "compiler\support") -Destination (Join-Path $bundleRoot "compiler\support")
# QIR runner (every compiled program is a copy of it plus the program's QIR).
Copy-IfExists -Source (Join-Path $repoRoot "crates\engine\exec\bin") -Destination (Join-Path $bundleRoot "crates\engine\exec\bin")
# Developer tools behind `qb fmt|lsp|dap|web|update` (qb.cmd, qbnex.cmd), when a cargo release build
# made them; otherwise the launcher reports how to build them. qbit, the package manager,
# is a command of its own next to qb.
foreach ($tool in @("qb-fmt.exe", "qb-lsp.exe", "qb-dap.exe", "qb-web-pack.exe", "qb-update.exe", "qbit.exe")) {
    Copy-IfExists -Source (Join-Path $repoRoot "target\release\$tool") -Destination (Join-Path $bundleRoot $tool)
}
foreach ($notice in @("LICENSE", "LICENSE-EXCEPTION.txt", "NOTICE.txt", "TRADEMARKS.md")) {
    Copy-IfExists -Source (Join-Path $repoRoot $notice) -Destination (Join-Path $bundleRoot $notice)
}
Copy-IfExists -Source (Join-Path $repoRoot "licenses") -Destination (Join-Path $bundleRoot "licenses")
Copy-IfExists -Source (Join-Path $repoRoot "README.md") -Destination (Join-Path $bundleRoot "README.md")
Copy-IfExists -Source (Join-Path $repoRoot "CHANGELOG.md") -Destination (Join-Path $bundleRoot "CHANGELOG.md")
# The browser runtime behind `qb web`: the scripts from crates\web\www and the wasm VM.
# The wasm is built once on Linux (release.yml, ci.yml); QBNEX_WEB_WASM names it, else a
# cargo build in target\wasm is used. Without a wasm there is no web folder, and
# qb-web-pack reports that it is missing.
$webWasm = $env:QBNEX_WEB_WASM
if (-not $webWasm) {
    foreach ($profile in @("wasm-release", "release")) {
        $candidate = Join-Path $repoRoot "target\wasm\wasm32-unknown-unknown\$profile\qb_web.wasm"
        if (Test-Path -LiteralPath $candidate) { $webWasm = $candidate; break }
    }
}
if ($webWasm -and (Test-Path -LiteralPath $webWasm)) {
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