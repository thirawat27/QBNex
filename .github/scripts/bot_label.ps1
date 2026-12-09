# Labels a pull request by the parts of the repository it changes and by how big
# the change is, and reminds the author to refresh bootstrap/qbnex.qir after a
# compiler change. It reads the list of changed files through the API and never
# checks out the pull request.
#
# The bot owns every label that starts with "area: " or "size: ". On each push it
# makes them match the pull request as it is now, so a label goes away when the
# change that earned it is reverted. Any other label is left as people set it.
# The rules live in bot_rules.ps1.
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
. "$PSScriptRoot/bot_rules.ps1"

$OwnedPrefixes = @('area: ', 'size: ')
$BootstrapMarker = '<!-- qbnex-bot:bootstrap -->'

# QBasic source the compiler is built from. The stdlib modules are compiled with
# each program, not into the compiler, so they leave the bootstrap as it is.
function Test-CompilerSource([string]$Path) {
    $Path -like 'compiler/*' -and $Path -notlike 'compiler/stdlib/*' -and $Path -match '\.(bas|bi|bm)$'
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

New-MissingLabels -Repo $Repo -Wanted $want -DryRun:$DryRun
Add-Labels -Repo $Repo -Number $Number -Labels @($want | Where-Object { $have -notcontains $_ }) -DryRun:$DryRun
foreach ($label in $have | Where-Object { $want -notcontains $_ }) {
    Remove-Label -Repo $Repo -Number $Number -Label $label -DryRun:$DryRun
}

# CI on Windows checks that the compiler built from this source gives the same
# QIR as bootstrap/qbnex.qir. Saying so now saves waiting for that check to fail.
$compiler = @($paths | Where-Object { Test-CompilerSource $_ } | Sort-Object -Unique)
if ($compiler -and $paths -notcontains 'bootstrap/qbnex.qir') {
    Write-Host "Compiler source changed without bootstrap/qbnex.qir: $($compiler -join ', ')"
    $shown = @($compiler | Select-Object -First 10 | ForEach-Object { "- ``$_``" })
    if ($compiler.Count -gt 10) { $shown += "- and $($compiler.Count - 10) more" }
    Set-BotComment -Repo $Repo -Number $Number -Marker $BootstrapMarker -DryRun:$DryRun -Text @"
**QBNex bot**: this pull request changes the compiler source but not ``bootstrap/qbnex.qir``:

$($shown -join "`n")

If the change alters the QIR the compiler emits, the Windows fixpoint check in CI fails until the bootstrap is refreshed. On Windows:

``````
scripts\setup_win.cmd
scripts\selfhost_fixpoint.cmd
``````

Once gen2 and gen3 agree, copy ``target/qb-temp/program.qir`` of the last generation to ``bootstrap/qbnex.qir`` and commit it (CONTRIBUTING.md, *Development Setup*). A change that leaves the emitted QIR as it is needs nothing more.
"@
} else {
    Remove-BotComment -Repo $Repo -Number $Number -Marker $BootstrapMarker -DryRun:$DryRun
}
