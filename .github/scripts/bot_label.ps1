# Labels a pull request by the parts of the repository it changes and by how big
# the change is. It reads the list of changed files through the API and never
# checks out the pull request.
#
# The bot owns every label that starts with "area: " or "size: ". On each push it
# makes them match the pull request as it is now, so a label goes away when the
# change that earned it is reverted. Any other label is left as people set it.
#
#   pwsh .github/scripts/bot_label.ps1 -Repo owner/name -Number 24 [-DryRun]
#   pwsh .github/scripts/bot_label.ps1 -Files a.rs,docs/x.md [-Lines 120]   (prints the labels only)

param(
    [string]$Repo,
    [int]$Number,
    [string[]]$Files,
    [int]$Lines = -1,
    [switch]$DryRun
)

. "$PSScriptRoot/bot_common.ps1"

$OwnedPrefixes = @('area: ', 'size: ')

# Paths are -like wildcards, where * also matches "/". A file can earn several
# labels; Exclude takes a path back out of one rule.
#
# A broad label (compiler, runtime, tools, ci) says which layer a change is in; a
# narrow one (stdlib, gpu, lsp, installer, docker, release, bot) names the part
# inside it, so a reviewer can filter for the piece they own.
$Rules = @(
    @{ Label = 'area: compiler';     Color = 'd93f0b'; Description = 'The self-hosted compiler and its Rust crates'; Paths = @('compiler/*', 'crates/compiler/*') }
    @{ Label = 'area: stdlib';       Color = 'f29513'; Description = 'The standard library modules the compiler ships'; Paths = @('compiler/stdlib/*') }
    @{ Label = 'area: bootstrap';    Color = 'b60205'; Description = 'bootstrap/qbnex.qir, the seed build of the compiler'; Paths = @('bootstrap/*') }
    @{ Label = 'area: runtime';      Color = '0e8a16'; Description = 'The runtime library programs link against'; Paths = @('crates/runtime/*') }
    @{ Label = 'area: gpu';          Color = '7057ff'; Description = 'GPU drawing and compute in the runtime'; Paths = @('crates/runtime/gpu/*', 'crates/runtime/ml/*') }
    @{ Label = 'area: engine';       Color = '006b75'; Description = 'The VM, the JIT and native executables'; Paths = @('crates/engine/*') }
    @{ Label = 'area: web';          Color = '5319e7'; Description = 'The WebAssembly runtime and web packer'; Paths = @('crates/web/*', 'crates/tools/web-pack/*', '.github/scripts/build_web_wasm.sh') }
    @{ Label = 'area: compat';       Color = 'c5def5'; Description = 'QB64 and QBasic compatibility'; Paths = @('crates/compat/*') }
    @{ Label = 'area: tools';        Color = 'bfdadc'; Description = 'Developer tools, build scripts and repository settings'; Paths = @('crates/tools/*', 'scripts/*', 'qb.cmd', 'qbnex.cmd', '.gitignore', '.gitattributes', '.editorconfig') }
    @{ Label = 'area: lsp';          Color = 'bfd4f2'; Description = 'The language server, debug adapter and formatter'; Paths = @('crates/tools/lsp/*', 'crates/tools/dap/*', 'crates/tools/fmt/*') }
    @{ Label = 'area: installer';    Color = 'fef2c0'; Description = 'The installer and the self-updater'; Paths = @('crates/tools/setup/*', 'crates/tools/update/*', '.github/scripts/installer_check*') }
    @{ Label = 'area: extension';    Color = '1d76db'; Description = 'The VS Code extension'; Paths = @('packaging/vscode/*', 'crates/compiler/syntax/*', '.github/workflows/extension*') }
    @{ Label = 'area: docker';       Color = '0db7ed'; Description = 'Docker images and their workflow'; Paths = @('docker/*', '*Dockerfile*', '*docker-compose*', '.dockerignore', '.github/workflows/docker.yml') }
    @{ Label = 'area: release';      Color = 'fbca04'; Description = 'Release builds, bundles, AppImage and release notes'
       Paths = @('packaging/*', 'dist/*', 'CHANGELOG.md', '.github/workflows/release.yml', '.github/scripts/appimage*', '.github/scripts/portable_bundle*', '.github/scripts/release_notes*')
       Exclude = @('packaging/vscode/*') }
    @{ Label = 'area: ci';           Color = '000000'; Description = 'GitHub workflows and the repository bot'; Paths = @('.github/*'); Exclude = @('.github/dependabot.yml') }
    @{ Label = 'area: bot';          Color = 'ededed'; Description = 'The repository bot'; Paths = @('.github/workflows/bot.yml', '.github/scripts/bot_*') }
    @{ Label = 'area: tests';        Color = 'e4e669'; Description = 'Conformance, smoke and documentation tests'; Paths = @('tests/*') }
    @{ Label = 'area: examples';     Color = 'f9d0c4'; Description = 'Example programs'; Paths = @('examples/*') }
    @{ Label = 'area: assets';       Color = 'fef2c0'; Description = 'Logos, icons and screenshots'; Paths = @('assets/*') }
    @{ Label = 'area: packages';     Color = 'a2eeef'; Description = 'The qbit package manager and the package registry'; Paths = @('registry/*', 'crates/tools/qbit/*') }
    # The qbit templates hold a Cargo.toml for new packages, not one QBNex builds with.
    @{ Label = 'area: dependencies'; Color = '0366d6'; Description = 'Rust crates, npm packages, the toolchain and Dependabot'
       Paths = @('Cargo.toml', '*/Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', '.cargo/*', '*package.json', '*package-lock.json', '.github/dependabot.yml')
       Exclude = @('crates/tools/qbit/templates/*') }
    @{ Label = 'area: legal';        Color = 'd4c5f9'; Description = 'Licenses, notices and contributor terms'
       Paths = @('LICENSE*', 'NOTICE*', 'CLA.md', 'TRADEMARKS.md', 'licenses/*') }
    @{ Label = 'area: docs';         Color = '0075ca'; Description = 'The manual, README files and the changelog'; Paths = @('docs/*', '*.md', '.github/workflows/docs.yml'); Exclude = @('CLA.md', 'TRADEMARKS.md') }
)

# Changed lines, not counting files that tools write, decide the size label.
$Generated = @('bootstrap/*', '*.qir', '*Cargo.lock', '*package-lock.json')
$Sizes = @(
    @{ Label = 'size: XS'; Below = 10;   Color = '3cbf00' }
    @{ Label = 'size: S';  Below = 50;   Color = '5d9801' }
    @{ Label = 'size: M';  Below = 250;  Color = 'ebb800' }
    @{ Label = 'size: L';  Below = 1000; Color = 'ff823f' }
    @{ Label = 'size: XL'; Below = [int]::MaxValue; Color = 'e11d21' }
)

function Get-AreaLabels {
    param([string[]]$Paths)
    $labels = [System.Collections.Generic.SortedSet[string]]::new()
    foreach ($path in $Paths) {
        foreach ($rule in $Rules) {
            $hit = $rule.Paths | Where-Object { $path -like $_ }
            $out = $rule.Exclude | Where-Object { $path -like $_ }
            if ($hit -and -not $out) { [void]$labels.Add($rule.Label) }
        }
    }
    return @($labels)
}

function Get-SizeRule([int]$Count) {
    $Sizes | Where-Object { $Count -lt $_.Below } | Select-Object -First 1
}

function Test-Generated([string]$Path) {
    [bool]($Generated | Where-Object { $Path -like $_ })
}

if ($Files) {
    Get-AreaLabels $Files
    $unmatched = @($Files | Where-Object { -not (Get-AreaLabels @($_)) })
    if ($unmatched) { Write-Host "No area for: $($unmatched -join ', ')" }
    if ($Lines -ge 0) { (Get-SizeRule $Lines).Label }
    return
}
if (-not $Repo -or $Number -le 0) {
    throw 'Give -Repo and -Number, or -Files to only print the labels.'
}

# A renamed file counts for both its old and its new place.
$rows = @(Invoke-Gh @('api', "repos/$Repo/pulls/$Number/files", '--paginate', '--jq',
    '.[] | "\(.filename)\t\(.previous_filename // "")\t\(.additions + .deletions)"'))
$paths = [System.Collections.Generic.List[string]]::new()
$lines = 0
foreach ($row in $rows) {
    $name, $previous, $count = $row -split "`t"
    $paths.Add($name)
    if ($previous) { $paths.Add($previous) }
    if (-not (Test-Generated $name)) { $lines += [int]$count }
}

$size = Get-SizeRule $lines
$want = @(Get-AreaLabels $paths) + $size.Label
$unmatched = @($paths | Where-Object { -not (Get-AreaLabels @($_)) } | Sort-Object -Unique)
Write-Host "Pull request #$Number changes $($rows.Count) files and $lines lines: $($want -join ', ')"
if ($unmatched) { Write-Host "No area for: $($unmatched -join ', ')" }

$have = @(Invoke-Gh @('api', "repos/$Repo/issues/$Number/labels", '--paginate', '--jq', '.[].name')) |
    Where-Object { $label = $_; $OwnedPrefixes | Where-Object { $label.StartsWith($_) } }

$existing = @(Invoke-Gh @('api', "repos/$Repo/labels", '--paginate', '--jq', '.[].name'))
$definitions = @($Rules) + @($Sizes | ForEach-Object { @{ Label = $_.Label; Color = $_.Color; Description = "Changes $(if ($_.Below -eq [int]::MaxValue) { '1000 or more' } else { "fewer than $($_.Below)" }) lines, not counting generated files" } })
foreach ($def in $definitions | Where-Object { $want -contains $_.Label -and $existing -notcontains $_.Label }) {
    Write-Host "Creating label '$($def.Label)'"
    Invoke-GhWrite -DryRun:$DryRun @('api', '--method', 'POST', "repos/$Repo/labels",
        '-f', "name=$($def.Label)", '-f', "color=$($def.Color)", '-f', "description=$($def.Description)")
}

$add = @($want | Where-Object { $have -notcontains $_ })
if ($add) {
    Write-Host "Adding: $($add -join ', ')"
    $fields = foreach ($label in $add) { '-f'; "labels[]=$label" }
    Invoke-GhWrite -DryRun:$DryRun (@('api', '--method', 'POST', "repos/$Repo/issues/$Number/labels") + $fields)
}
foreach ($label in $have | Where-Object { $want -notcontains $_ }) {
    Write-Host "Removing: $label"
    Invoke-GhWrite -DryRun:$DryRun @('api', '--method', 'DELETE', "repos/$Repo/issues/$Number/labels/$([uri]::EscapeDataString($label))")
}
