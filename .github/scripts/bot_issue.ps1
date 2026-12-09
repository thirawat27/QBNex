# Triages an issue: labels the part of QBNex, the system and the kind of report it
# is about, and asks once for what a bug report still needs. The labels come from
# the issue form's answers when there are some, and otherwise from the words and
# file paths in the title and text (bot_rules.ps1).
#
# For issues the bot only adds labels: people often correct them by hand, and the
# bot does not undo that on the next edit.
#
#   pwsh .github/scripts/bot_issue.ps1 -Repo owner/name -Number 7 -Action opened [-DryRun]
#   pwsh .github/scripts/bot_issue.ps1 -Title '...' -Body '...'   (prints the result only)

param(
    [string]$Repo,
    [int]$Number,
    [ValidateSet('opened', 'reopened', 'edited', 'relabel')][string]$Action = 'opened',
    [string]$Title,
    [string]$Body,
    [switch]$DryRun
)

. "$PSScriptRoot/bot_common.ps1"
. "$PSScriptRoot/bot_rules.ps1"

$NeedsInfoMarker = '<!-- qbnex-bot:needs-info -->'

# The answers of the "Part of QBNex" question in .github/ISSUE_TEMPLATE.
$FormAreas = @{
    'Compiler'                                = 'area: compiler'
    'Standard library'                        = 'area: stdlib'
    'Runtime (graphics, sound, input, files)' = 'area: runtime'
    'GPU'                                     = 'area: gpu'
    'VM, JIT or native executables'           = 'area: engine'
    'Web (WebAssembly)'                       = 'area: web'
    'QB64 or QBasic compatibility'            = 'area: compat'
    'Language server, debugger or formatter'  = 'area: lsp'
    'VS Code extension'                       = 'area: extension'
    'Installer or updater'                    = 'area: installer'
    'Docker image'                            = 'area: docker'
    'qbit packages'                           = 'area: packages'
    'Documentation'                           = 'area: docs'
}

# An issue form writes each answer under "### <question>"; an empty one reads
# "_No response_".
function Get-FormField([string]$Text, [string]$Heading) {
    $pattern = '(?ms)^###\s+' + [regex]::Escape($Heading) + '[ \t]*\r?$(.*?)(?=^###\s|\z)'
    $m = [regex]::Match($Text, $pattern)
    if (-not $m.Success) { return $null }
    $value = $m.Groups[1].Value.Trim()
    if ($value -eq '_No response_') { return '' }
    return $value
}

function Remove-CodeBlocks([string]$Text) {
    [regex]::Replace($Text, '(?ms)^\s*```.*?^\s*```', ' ')
}

function Get-IssueTriage([string]$Title, [string]$Body) {
    $Body = "$Body"
    $text = "$Title`n$Body"
    $prose = Remove-CodeBlocks $Body
    $areas = [System.Collections.Generic.SortedSet[string]]::new()

    $formArea = Get-FormField $Body 'Part of QBNex'
    if ($formArea -and $FormAreas.ContainsKey($formArea)) {
        [void]$areas.Add($FormAreas[$formArea])
    } else {
        # TitleKeywords catch a topic the title names in a word the text would also
        # use in passing.
        foreach ($rule in $Rules | Where-Object { $_.Keywords -or $_.TitleKeywords }) {
            $inText = $rule.Keywords -and $text -match "(?i)$($rule.Keywords)"
            $inTitle = $rule.TitleKeywords -and "$Title" -match "(?i)$($rule.TitleKeywords)"
            if ($inText -or $inTitle) { [void]$areas.Add($rule.Label) }
        }
    }
    $paths = [regex]::Matches($text, '(?<![\w/])((?:compiler|crates|bootstrap|docs|tests|examples|scripts|packaging|docker|registry|assets|\.github)/[\w./-]+)') |
        ForEach-Object { $_.Groups[1].Value.TrimEnd('.') }
    foreach ($label in Get-AreaLabels @($paths)) { [void]$areas.Add($label) }

    $formOs = Get-FormField $Body 'Operating system'
    $osText = if ($formOs) { $formOs } else { $text }
    $os = @($OsRules | Where-Object { $osText -match "(?i)$($_.Keywords)" } | ForEach-Object { $_.Label })

    # The title says best what kind of report it is; the text only decides when
    # the title does not. Code is left out, since a program may print "error".
    $type = $TypeRules | Where-Object { $Title -match "(?i)$($_.Keywords)" } | Select-Object -First 1
    if (-not $type) { $type = $TypeRules | Where-Object { $_.Label -ne 'question' -and $prose -match "(?i)$($_.Keywords)" } | Select-Object -First 1 }

    $version = Get-FormField $Body 'QBNex version'
    $hasVersion = [bool]$version -or $text -match '(?i)\b\d+\.\d+\.\d+\b|\bv\d+\.\d+\b|version\s*:?\s*v?\d'
    $hasProgram = $Body -match '```'
    $missing = @()
    if (-not $hasVersion) { $missing += 'the QBNex version (the output of `qb --version`)' }
    if (-not $os) { $missing += 'the operating system (Windows, Linux or macOS) and its version' }
    if (-not $hasProgram) { $missing += 'a small program that shows the bug, in a ```basic code block' }

    [pscustomobject]@{
        Areas   = @($areas)
        Os      = $os
        Type    = $type.Label
        Missing = $missing
    }
}

if (-not $Repo) {
    Get-IssueTriage $Title $Body | Format-List
    return
}

$issue = Invoke-Gh @('api', "repos/$Repo/issues/$Number") | ConvertFrom-Json
if ($issue.pull_request) { Write-Host "#$Number is a pull request."; return }
$have = @($issue.labels | ForEach-Object { $_.name })
$triage = Get-IssueTriage $issue.title $issue.body
Write-Host "Issue #$Number ($Action): areas [$($triage.Areas -join ', ')], os [$($triage.Os -join ', ')], type [$($triage.Type)]"

$want = @($triage.Areas) + @($triage.Os)
if ($triage.Type -and -not ($have | Where-Object { $TypeLabels -contains $_ })) { $want += $triage.Type }
$add = @($want | Where-Object { $have -notcontains $_ })
New-MissingLabels -Repo $Repo -Wanted $add -DryRun:$DryRun
Add-Labels -Repo $Repo -Number $Number -Labels $add -DryRun:$DryRun
if ($Action -eq 'relabel') { return }

# A bug report needs a version, a system and a program to be worked on. Ask once,
# when the issue is opened; take the label off when an edit fills the gaps. A reply
# from the author also takes it off (bot.yml), so the bot never nags.
$isBug = ($have + $add) -contains 'bug'
$hasLabel = $have -contains $NeedsInfo.Label
if ($isBug -and $triage.Missing -and $Action -ne 'edited' -and -not (Test-CanWrite $Repo $issue.user.login)) {
    Write-Host "Missing: $($triage.Missing -join '; ')"
    New-MissingLabels -Repo $Repo -Wanted @($NeedsInfo.Label) -DryRun:$DryRun
    if (-not $hasLabel) { Add-Labels -Repo $Repo -Number $Number -Labels @($NeedsInfo.Label) -DryRun:$DryRun }
    $list = ($triage.Missing | ForEach-Object { "- $_" }) -join "`n"
    Set-BotComment -Repo $Repo -Number $Number -Marker $NeedsInfoMarker -OnlyOnce -DryRun:$DryRun -Text @"
**QBNex bot**: thanks for the report, @$($issue.user.login). To look into it we still need:

$list

Edit the issue or reply below with them, and the ``needs-info`` label comes off by itself.
"@
} elseif ($hasLabel -and -not $triage.Missing) {
    Remove-Label -Repo $Repo -Number $Number -Label $NeedsInfo.Label -DryRun:$DryRun
}
