<#
.SYNOPSIS
Release QBNex, the VS Code extension, or both.

.DESCRIPTION
Asks for the new version numbers (or takes them as parameters), then:

  1. checks the repository: branch main, nothing uncommitted, not behind origin,
     the tags do not exist yet;
  2. writes the new version everywhere it is kept and moves the notes under
     "Unreleased" in the changelog to the new version;
  3. makes one commit, an annotated tag for each release, and pushes main and the
     tags together (git push --atomic).

The tags start the release workflows on GitHub:

  v<version>             .github/workflows/release.yml            compiler bundles,
                                                                   installers, Docker
  extension-v<version>   .github/workflows/extension-publish.yml  Marketplace, Open VSX

On Windows double-click scripts\release.bat. Elsewhere: pwsh scripts/release.ps1

A version equal to the current one makes only the tag (for a version that was set
by hand but never tagged, such as the extension's first release).

Runs on Windows PowerShell 5.1 and PowerShell 7 (Windows, Linux, macOS).

.EXAMPLE
scripts\release.bat
.EXAMPLE
scripts\release.bat -QBNex 2.2.0 -Extension 1.0.1 -DryRun
.EXAMPLE
pwsh scripts/release.ps1 -Extension 1.0.1 -NoPush
#>
[CmdletBinding()]
param(
    # New QBNex version (tag v<version>).
    [string]$QBNex,
    # New VS Code extension version (tag extension-v<version>).
    [string]$Extension,
    # Show what would change; change nothing.
    [switch]$DryRun,
    # Commit and tag, but do not push.
    [switch]$NoPush,
    # Do not ask before committing.
    [switch]$Yes
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Ext = 'packaging/vscode'
$VersionRe = '^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.]+))?$'  # as release.yml checks the tag
$NL = '\r?\n'
$END = '(?=\r?$)'   # end of line, CRLF or LF
$Utf8 = New-Object System.Text.UTF8Encoding $false

# ---------------------------------------------------------------- versions

function ConvertTo-Version([string]$Text) {
    $t = $Text.Trim()
    if ($t -match '^[vV]') { $t = $t.Substring(1) }
    $m = [regex]::Match($t, $VersionRe)
    if (-not $m.Success) { throw "'$t' is not a version (MAJOR.MINOR.PATCH or MAJOR.MINOR.PATCH-suffix)" }
    [pscustomobject]@{
        Major = [int]$m.Groups[1].Value
        Minor = [int]$m.Groups[2].Value
        Patch = [int]$m.Groups[3].Value
        Pre   = $m.Groups[4].Value
    }
}

function Format-Version([string]$Text) {
    $v = ConvertTo-Version $Text
    $s = "$($v.Major).$($v.Minor).$($v.Patch)"
    if ($v.Pre) { $s += "-$($v.Pre)" }
    $s
}

# -1, 0 or 1. A pre-release comes before the release of the same number.
function Compare-Version([string]$A, [string]$B) {
    $x = ConvertTo-Version $A
    $y = ConvertTo-Version $B
    foreach ($k in 'Major', 'Minor', 'Patch') {
        if ($x.$k -ne $y.$k) { if ($x.$k -lt $y.$k) { return -1 } else { return 1 } }
    }
    if ($x.Pre -eq $y.Pre) { return 0 }
    if (-not $x.Pre) { return 1 }
    if (-not $y.Pre) { return -1 }
    # semver: dot-separated parts left to right, numbers by value (so rc.10 comes after
    # rc.9) and before words, words by their characters; more parts win a tie
    $xs = $x.Pre.Split('.')
    $ys = $y.Pre.Split('.')
    for ($i = 0; $i -lt [Math]::Min($xs.Count, $ys.Count); $i++) {
        $a = $xs[$i]
        $b = $ys[$i]
        $an = $a -match '^[0-9]+$'
        $bn = $b -match '^[0-9]+$'
        if ($an -and $bn) {
            $c = [System.Numerics.BigInteger]::Parse($a).CompareTo([System.Numerics.BigInteger]::Parse($b))
        } elseif ($an) {
            $c = -1
        } elseif ($bn) {
            $c = 1
        } else {
            $c = [string]::CompareOrdinal($a, $b)
        }
        if ($c -ne 0) { return [Math]::Sign($c) }
    }
    [Math]::Sign($xs.Count - $ys.Count)
}

# ---------------------------------------------------------------- text edits

# Regex replace that must match exactly $Count times (0 = at least once).
# $Replacement may use ${1}; the version strings never contain "$".
function Edit-Exact([string]$Text, [string]$Pattern, [string]$Replacement, [int]$Count, [string]$What) {
    $rx = New-Object System.Text.RegularExpressions.Regex($Pattern, [System.Text.RegularExpressions.RegexOptions]::Multiline)
    $n = $rx.Matches($Text).Count
    if (($Count -and $n -ne $Count) -or (-not $Count -and $n -eq 0)) {
        $want = if ($Count) { "$Count" } else { 'at least 1' }
        throw "${What}: expected $want match(es), found $n"
    }
    $rx.Replace($Text, $Replacement)
}

function Get-Newline([string]$Text) {
    if ($Text.Contains("`r`n")) { "`r`n" } else { "`n" }
}

function Get-QBNexEdits([hashtable]$Files, [string]$Old, [string]$New, [string]$Today) {
    $out = @{}
    $e = [regex]::Escape($Old)
    $o = ConvertTo-Version $Old
    $n = ConvertTo-Version $New

    $out['Cargo.toml'] = Edit-Exact $Files['Cargo.toml'] `
        ('(^\[workspace\.package\][^\[]*?^version = ")' + $e + '"') ('${1}' + $New + '"') 1 'Cargo.toml [workspace.package] version'

    # Workspace crates are the packages with no "source" line after the version.
    $out['Cargo.lock'] = Edit-Exact $Files['Cargo.lock'] `
        ('(^\[\[package\]\]' + $NL + 'name = "[^"]+"' + $NL + 'version = ")' + $e + '"(?=' + $NL + '(?!source = ))') `
        ('${1}' + $New + '"') 0 'Cargo.lock workspace packages'

    $out['compiler/global/version.bas'] = Edit-Exact $Files['compiler/global/version.bas'] `
        ('^(Version\$ = ")' + $e + '"') ('${1}' + $New + '"') 1 'compiler/global/version.bas Version$'

    $bas = $Files['compiler/qbnex.bas']
    foreach ($key in 'FILEVERSION#', 'PRODUCTVERSION#') {
        $bas = Edit-Exact $bas ('^(\$VERSIONINFO:' + [regex]::Escape($key) + '=)' + "$($o.Major),$($o.Minor),$($o.Patch),0" + $END) `
            ('${1}' + "$($n.Major),$($n.Minor),$($n.Patch),0") 1 "compiler/qbnex.bas $key"
    }
    foreach ($key in 'FileVersion', 'ProductVersion') {
        $bas = Edit-Exact $bas ('^(\$VERSIONINFO:' + $key + '=)' + $e + $END) ('${1}' + $New) 1 "compiler/qbnex.bas $key"
    }
    $out['compiler/qbnex.bas'] = $bas

    # The bootstrap compiler keeps Version$ as a hex string constant.
    $oldHex = -join ($Utf8.GetBytes($Old) | ForEach-Object { $_.ToString('X2') })
    $newHex = -join ($Utf8.GetBytes($New) | ForEach-Object { $_.ToString('X2') })
    $out['bootstrap/qbnex.qir'] = Edit-Exact $Files['bootstrap/qbnex.qir'] `
        ('^(const\.str %\d+ x)' + $oldHex + $END) ('${1}' + $newHex) 1 'bootstrap/qbnex.qir version string'

    # Pre-releases leave the changelog alone: their notes come from their own section or
    # that of the version without the suffix (release_notes.sh, which stops without one).
    if ($n.Pre) {
        $base = "$($n.Major).$($n.Minor).$($n.Patch)"
        if (-not [regex]::IsMatch($Files['CHANGELOG.md'], '^## \[(' + [regex]::Escape($New) + '|' + [regex]::Escape($base) + ')\]', 'Multiline')) {
            throw "CHANGELOG.md: no '## [$New]' or '## [$base]' section; the release workflow needs one for the notes of $New"
        }
    } else { $out['CHANGELOG.md'] = Get-QBNexChangelog $Files['CHANGELOG.md'] $New $Today }
    $out
}

function Get-QBNexChangelog([string]$Text, [string]$New, [string]$Today) {
    # Notes written by hand under "## [<new>]" are used as they are.
    if ([regex]::IsMatch($Text, '^## \[' + [regex]::Escape($New) + '\]', 'Multiline')) { return $Text }
    $nl = Get-Newline $Text
    $m = [regex]::Match($Text, '^## \[Unreleased\][ \t]*' + $NL + '(.*?)(?=^## \[|^\[Unreleased\]:|\z)', 'Multiline, Singleline')
    if (-not $m.Success -or -not $m.Groups[1].Value.Trim()) {
        throw "CHANGELOG.md: no '## [$New]' section and nothing under '## [Unreleased]'; write the changes under '## [Unreleased]' first"
    }
    $Text = Edit-Exact $Text ('^## \[Unreleased\][ \t]*' + $END) ('## [Unreleased]' + $nl + $nl + "## [$New] - $Today") 1 'CHANGELOG.md [Unreleased] heading'
    Edit-Exact $Text ('^\[Unreleased\]: (\S+)/compare/(v\S+?)\.\.\.HEAD' + $END) `
        ('[Unreleased]: ${1}/compare/v' + $New + '...HEAD' + $nl + '[' + $New + ']: ${1}/compare/${2}...v' + $New) `
        1 'CHANGELOG.md [Unreleased] compare link'
}

function Get-ExtensionEdits([hashtable]$Files, [string]$Old, [string]$New) {
    $out = @{}
    $e = [regex]::Escape($Old)
    if ($Old -ne $New) {
        $out["$Ext/package.json"] = Edit-Exact $Files["$Ext/package.json"] `
            ('^(  "version": ")' + $e + '",') ('${1}' + $New + '",') 1 'package.json version'
        $lock = Edit-Exact $Files["$Ext/package-lock.json"] `
            ('^(  "version": ")' + $e + '",') ('${1}' + $New + '",') 1 'package-lock.json version'
        $out["$Ext/package-lock.json"] = Edit-Exact $lock `
            ('("": \{' + $NL + '      "name": "qbnex",' + $NL + '      "version": ")' + $e + '"') ('${1}' + $New + '"') 1 'package-lock.json packages[""] version'
    }
    $log = $Files["$Ext/CHANGELOG.md"]
    if (-not [regex]::IsMatch($log, '^## ' + [regex]::Escape($New) + '[ \t]*' + $END, 'Multiline')) {
        $m = [regex]::Match($log, '^## Unreleased[ \t]*' + $NL + '(.*?)(?=^## |\z)', 'Multiline, Singleline')
        if (-not $m.Success -or -not $m.Groups[1].Value.Trim()) {
            throw "$Ext/CHANGELOG.md: no '## $New' section and nothing under '## Unreleased'; write the changes under '## Unreleased' first"
        }
        $out["$Ext/CHANGELOG.md"] = Edit-Exact $log ('^## Unreleased[ \t]*' + $END) "## $New" 1 'extension CHANGELOG heading'
    }
    $out
}

# ---------------------------------------------------------------- git and files

function ConvertTo-Arg([string]$A) {
    if ($A -notmatch '[\s"]') { return $A }
    '"' + ($A -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"'
}

# Runs git and returns its standard output; standard error is kept apart, so a
# warning never ends up in a value.
function Invoke-Git([string[]]$GitArgs, [switch]$NoCheck) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = 'git'
    $psi.Arguments = ($GitArgs | ForEach-Object { ConvertTo-Arg $_ }) -join ' '
    $psi.WorkingDirectory = $Root
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = $Utf8
    $psi.StandardErrorEncoding = $Utf8
    $p = [System.Diagnostics.Process]::Start($psi)
    $stdout = $p.StandardOutput.ReadToEndAsync()
    $stderr = $p.StandardError.ReadToEndAsync()
    $p.WaitForExit()
    if (-not $NoCheck -and $p.ExitCode -ne 0) {
        $msg = $stderr.Result.Trim()
        if (-not $msg) { $msg = $stdout.Result.Trim() }
        throw "git $($GitArgs -join ' ') failed:`n$msg"
    }
    $stdout.Result.Trim()
}

# For git commands that talk to the remote: they may need to ask for a sign-in,
# so they keep the console.
function Invoke-GitConsole([string[]]$GitArgs) {
    $eap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        Push-Location $Root
        & git @GitArgs | Out-Host
        $code = $LASTEXITCODE
    } finally {
        Pop-Location
        $ErrorActionPreference = $eap
    }
    if ($code -ne 0) { throw "git $($GitArgs -join ' ') failed" }
}

function Test-Tag([string]$Tag) {
    if (Invoke-Git @('rev-parse', '-q', '--verify', "refs/tags/$Tag") -NoCheck) { return $true }
    [bool](Invoke-Git @('ls-remote', '--tags', 'origin', "refs/tags/$Tag") -NoCheck)
}

function Get-ActionsUrl {
    $url = Invoke-Git @('remote', 'get-url', 'origin') -NoCheck
    $m = [regex]::Match($url, 'github\.com[:/]([^/]+/[^/]+?)(?:\.git)?$')
    if ($m.Success) { "https://github.com/$($m.Groups[1].Value)/actions" } else { "the repository's Actions page" }
}

function Read-RepoFile([string]$Rel) { [System.IO.File]::ReadAllText((Join-Path $Root $Rel), $Utf8) }
function Write-RepoFile([string]$Rel, [string]$Text) { [System.IO.File]::WriteAllText((Join-Path $Root $Rel), $Text, $Utf8) }

function Get-CurrentQBNex {
    $m = [regex]::Match((Read-RepoFile 'Cargo.toml'), '^\[workspace\.package\][^\[]*?^version = "([^"]+)"', 'Multiline')
    if (-not $m.Success) { throw 'Cargo.toml: no [workspace.package] version' }
    $m.Groups[1].Value
}

function Get-CurrentExtension {
    (Read-RepoFile "$Ext/package.json" | ConvertFrom-Json).version
}

function Get-Release([string]$Name, [string]$Prefix, [string]$Current, [string]$Wanted, [bool]$AllowPre) {
    $new = Format-Version $Wanted
    if ((ConvertTo-Version $new).Pre -and -not $AllowPre) {
        throw "${Name}: the stores take only MAJOR.MINOR.PATCH, not '$new'"
    }
    if ((Compare-Version $new $Current) -lt 0) { throw "${Name}: $new is older than the current $Current" }
    if (Test-Tag "$Prefix$new") { throw "${Name}: the tag $Prefix$new already exists" }
    $new
}

# ---------------------------------------------------------------- main

function Invoke-Release {
    $curQ = Get-CurrentQBNex
    $curE = Get-CurrentExtension
    $tagQ = if (Test-Tag "v$curQ") { 'tagged' } else { 'not tagged yet' }
    $tagE = if (Test-Tag "extension-v$curE") { 'tagged' } else { 'not tagged yet' }
    Write-Host "QBNex              $curQ  ($tagQ)"
    Write-Host "VS Code extension  $curE  ($tagE)"
    Write-Host ''

    $wantQ = $QBNex
    $wantE = $Extension
    if (-not $wantQ -and -not $wantE) {
        $wantQ = (Read-Host 'New QBNex version (Enter: no QBNex release)').Trim()
        $wantE = (Read-Host 'New extension version (Enter: no extension release)').Trim()
    }
    if (-not $wantQ -and -not $wantE) {
        Write-Host 'Nothing to release.'
        return 0
    }

    # Repository state. In a dry run these are warnings, so the edits can still be shown.
    $problems = New-Object System.Collections.Generic.List[string]
    $branch = Invoke-Git @('rev-parse', '--abbrev-ref', 'HEAD')
    if ($branch -ne 'main') { $problems.Add("the current branch is '$branch', not main") }
    if (Invoke-Git @('status', '--porcelain')) { $problems.Add('there are uncommitted changes (commit or stash them first)') }
    Invoke-GitConsole @('fetch', '--quiet', 'origin', 'main')
    $behind = [int](Invoke-Git @('rev-list', '--count', 'HEAD..origin/main'))
    $ahead = [int](Invoke-Git @('rev-list', '--count', 'origin/main..HEAD'))
    if ($behind) { $problems.Add("main is $behind commit(s) behind origin/main (git pull first)") }
    if ($problems.Count -and -not $DryRun) {
        throw ("cannot release:`n  - " + ($problems -join "`n  - "))
    }

    $newQ = if ($wantQ) { Get-Release 'QBNex' 'v' $curQ $wantQ $true } else { $null }
    $newE = if ($wantE) { Get-Release 'VS Code extension' 'extension-v' $curE $wantE $false } else { $null }

    $today = (Get-Date).ToString('yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture)
    $edits = @{}
    if ($newQ -and $newQ -ne $curQ) {
        $files = @{}
        foreach ($r in 'Cargo.toml', 'Cargo.lock', 'compiler/global/version.bas', 'compiler/qbnex.bas', 'bootstrap/qbnex.qir', 'CHANGELOG.md') {
            $files[$r] = Read-RepoFile $r
        }
        $q = Get-QBNexEdits $files $curQ $newQ $today
        foreach ($k in $q.Keys) { $edits[$k] = $q[$k] }
    }
    if ($newE) {
        $files = @{}
        foreach ($r in "$Ext/package.json", "$Ext/package-lock.json", "$Ext/CHANGELOG.md") { $files[$r] = Read-RepoFile $r }
        $x = Get-ExtensionEdits $files $curE $newE
        foreach ($k in $x.Keys) { $edits[$k] = $x[$k] }
    }
    $changes = [ordered]@{}
    foreach ($k in ($edits.Keys | Sort-Object)) {
        if ($edits[$k] -cne (Read-RepoFile $k)) { $changes[$k] = $edits[$k] }
    }

    $tags = @()
    $parts = @()
    if ($newQ) { $tags += , @("v$newQ", "QBNex $newQ"); $parts += "QBNex $newQ" }
    if ($newE) { $tags += , @("extension-v$newE", "QBNex BASIC for VS Code $newE"); $parts += "the VS Code extension $newE" }
    $message = 'Release ' + ($parts -join ' and ')

    Write-Host 'Release:'
    foreach ($t in $tags) {
        $flow = if ($t[0].StartsWith('v')) { 'release.yml' } else { 'extension-publish.yml' }
        Write-Host ('  {0,-34} tag {1,-22} -> {2}' -f $t[1], $t[0], $flow)
    }
    Write-Host 'Files:'
    if ($changes.Count) { foreach ($k in $changes.Keys) { Write-Host "  $k" } }
    else { Write-Host '  (none: the versions are already set; tag only)' }
    if ($changes.Count) { Write-Host "Commit: $message" } else { Write-Host 'Commit: none (the tags go on the current commit)' }
    if ($NoPush) { Write-Host 'Push: no (-NoPush)' }
    else {
        $extra = if ($ahead) { " (with $ahead earlier commit(s) not pushed yet)" } else { '' }
        Write-Host "Push: main$extra and the tags, to origin"
    }
    if ($problems.Count) { Write-Host ("`nNot ready:`n  - " + ($problems -join "`n  - ")) -ForegroundColor Yellow }
    if ($DryRun) {
        Write-Host "`nDry run: nothing was changed."
        if ($problems.Count) { return 1 } else { return 0 }
    }

    if (-not $Yes) {
        $answer = (Read-Host "`nGo on? [Y/n]").Trim().ToLower()
        if ($answer -and $answer -ne 'y' -and $answer -ne 'yes') {
            Write-Host 'Stopped; nothing was changed.'
            return 1
        }
    }

    $originals = @{}
    foreach ($k in $changes.Keys) { $originals[$k] = Read-RepoFile $k }
    try {
        foreach ($k in $changes.Keys) { Write-RepoFile $k $changes[$k] }
        if ($changes.Count) {
            Invoke-Git (@('add', '--') + @($changes.Keys)) | Out-Null
            Invoke-Git @('commit', '--quiet', '-m', $message) | Out-Null
        }
    } catch {
        foreach ($k in $originals.Keys) { Write-RepoFile $k $originals[$k] }
        Invoke-Git (@('reset', '--quiet', '--') + @($originals.Keys)) -NoCheck | Out-Null
        throw
    }
    foreach ($t in $tags) { Invoke-Git @('tag', '-a', $t[0], '-m', $t[1]) | Out-Null }

    $tagNames = @($tags | ForEach-Object { $_[0] })
    if ($NoPush) {
        Write-Host "`nCommitted and tagged. To publish:"
        Write-Host "  git push --atomic origin main $($tagNames -join ' ')"
        return 0
    }
    try {
        Invoke-GitConsole (@('push', '--atomic', 'origin', 'main') + $tagNames)
    } catch {
        # the tags exist now, so running this script again would stop at them
        Write-Host "`nNot pushed. The commit and the tags are kept in this clone. To publish them:" -ForegroundColor Yellow
        Write-Host "  git push --atomic origin main $($tagNames -join ' ')"
        throw
    }
    Write-Host "`nPushed. The release workflows run at $(Get-ActionsUrl)" -ForegroundColor Green
    0
}

try {
    exit (Invoke-Release)
} catch {
    Write-Host "error: $($_.Exception.Message)" -ForegroundColor Red
    exit 2
}
