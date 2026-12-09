# Labels a pull request by the parts of the repository it changes. It reads the
# list of changed files through the API and never checks out the pull request.
#
# The bot owns every label that starts with "area: ". On each push it makes them
# match the files the pull request changes now, so a label goes away when the
# change that earned it is reverted. Any other label is left as people set it.
#
#   pwsh .github/scripts/bot_label.ps1 -Repo owner/name -Number 24 [-DryRun]
#   pwsh .github/scripts/bot_label.ps1 -Files a.rs,docs/x.md   (prints the labels only)

param(
    [string]$Repo,
    [int]$Number,
    [string[]]$Files,
    [switch]$DryRun
)

. "$PSScriptRoot/bot_common.ps1"

$AreaPrefix = 'area: '

# Paths are -like wildcards, where * also matches "/". A file can earn several
# labels; Exclude takes a path back out of one rule.
$Rules = @(
    @{ Label = 'area: compiler';  Color = 'd93f0b'; Description = 'The self-hosted compiler and its Rust crates'; Paths = @('compiler/*', 'crates/compiler/*') }
    @{ Label = 'area: bootstrap'; Color = 'b60205'; Description = 'bootstrap/qbnex.qir, the seed build of the compiler'; Paths = @('bootstrap/*') }
    @{ Label = 'area: runtime';   Color = '0e8a16'; Description = 'The runtime library programs link against'; Paths = @('crates/runtime/*') }
    @{ Label = 'area: engine';    Color = '006b75'; Description = 'The VM and native code engine'; Paths = @('crates/engine/*') }
    @{ Label = 'area: web';       Color = '5319e7'; Description = 'The WebAssembly runtime and web packer'; Paths = @('crates/web/*') }
    @{ Label = 'area: compat';    Color = 'c5def5'; Description = 'QB64 and QBasic compatibility'; Paths = @('crates/compat/*') }
    @{ Label = 'area: tools';     Color = 'bfdadc'; Description = 'Developer tools and build scripts'; Paths = @('crates/tools/*', 'scripts/*') }
    @{ Label = 'area: extension'; Color = '1d76db'; Description = 'The VS Code extension'; Paths = @('packaging/vscode/*', 'crates/compiler/syntax/*') }
    @{ Label = 'area: packaging'; Color = 'fbca04'; Description = 'Installers, Docker images and release bundles'; Paths = @('packaging/*', 'docker/*', 'dist/*'); Exclude = @('packaging/vscode/*') }
    @{ Label = 'area: ci';        Color = '000000'; Description = 'GitHub workflows and the repository bot'; Paths = @('.github/*') }
    @{ Label = 'area: tests';     Color = 'e4e669'; Description = 'Conformance, smoke and documentation tests'; Paths = @('tests/*') }
    @{ Label = 'area: examples';  Color = 'f9d0c4'; Description = 'Example programs'; Paths = @('examples/*') }
    @{ Label = 'area: docs';      Color = '0075ca'; Description = 'The manual, README files and the changelog'; Paths = @('docs/*', '*.md') }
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

if ($Files) {
    Get-AreaLabels $Files
    return
}
if (-not $Repo -or $Number -le 0) {
    throw 'Give -Repo and -Number, or -Files to only print the labels.'
}

$changed = @(Invoke-Gh @('api', "repos/$Repo/pulls/$Number/files", '--paginate', '--jq', '.[].filename'))
$want = @(Get-AreaLabels $changed)
$have = @(Invoke-Gh @('api', "repos/$Repo/issues/$Number/labels", '--paginate', '--jq', '.[].name')) |
    Where-Object { $_ -like "$AreaPrefix*" }
Write-Host "Pull request #$Number changes $($changed.Count) files: $(if ($want) { $want -join ', ' } else { 'no area' })"

$existing = @(Invoke-Gh @('api', "repos/$Repo/labels", '--paginate', '--jq', '.[].name'))
foreach ($rule in $Rules | Where-Object { $want -contains $_.Label -and $existing -notcontains $_.Label }) {
    Write-Host "Creating label '$($rule.Label)'"
    Invoke-GhWrite -DryRun:$DryRun @('api', '--method', 'POST', "repos/$Repo/labels",
        '-f', "name=$($rule.Label)", '-f', "color=$($rule.Color)", '-f', "description=$($rule.Description)")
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
