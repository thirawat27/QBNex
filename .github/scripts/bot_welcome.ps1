# Welcomes someone who opens their first issue or pull request in the repository,
# and tells a first pull request whether it carries the CLA line yet.
#
#   pwsh .github/scripts/bot_welcome.ps1 -Repo owner/name -Number 7 [-DryRun]

param(
    [Parameter(Mandatory)][string]$Repo,
    [Parameter(Mandatory)][int]$Number,
    [switch]$DryRun
)

. "$PSScriptRoot/bot_common.ps1"

$Marker = '<!-- qbnex-bot:welcome -->'
$ClaLine = 'I have read the QBNex Contributor License Agreement'

$issue = Invoke-Gh @('api', "repos/$Repo/issues/$Number") | ConvertFrom-Json
$author = $issue.user.login
if ($issue.user.type -eq 'Bot' -or (Test-CanWrite $Repo $author)) {
    Write-Host "@$author is a bot or can write to the repository."
    return
}

# The search index can lag a few seconds behind, so this item may not be counted yet.
$count = [int](Invoke-Gh @('api', '-X', 'GET', 'search/issues', '-f', "q=repo:$Repo author:$author", '--jq', '.total_count'))
if ($count -gt 1) {
    Write-Host "@$author has opened $count issues and pull requests here."
    return
}

if ($issue.pull_request) {
    $cla = if ("$($issue.body)" -match [regex]::Escape($ClaLine)) {
        'The description already carries the CLA line. Thank you.'
    } else {
        "One thing before it can be merged: add the line at the end of [CLA.md](https://github.com/$Repo/blob/main/CLA.md) to this pull request's description, with your name. A pull request without it cannot be merged."
    }
    $text = @"
**QBNex bot**: welcome, @$author, and thanks for your first pull request!

$cla

While you wait for a review:
- Build with ``scripts\setup_win.cmd``, ``./scripts/setup_lnx.sh`` or ``./scripts/setup_osx.command``.
- A behaviour change gets a case in ``tests/conformance/cases/`` (``cargo run --release -p qbnex-conformance``).
- After a compiler change, run the self-host fixpoint and refresh ``bootstrap/qbnex.qir``.

[CONTRIBUTING.md](https://github.com/$Repo/blob/main/CONTRIBUTING.md) has the details. People who can write to the repository can reply ``/help`` to see the bot's commands.
"@
} else {
    $text = @"
**QBNex bot**: welcome, @$author, and thanks for your first issue! A maintainer will read it soon.
"@
}
Set-BotComment -Repo $Repo -Number $Number -Marker $Marker -Text $text -OnlyOnce -DryRun:$DryRun
