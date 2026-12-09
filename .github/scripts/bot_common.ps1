# Helpers shared by the repository bot scripts. Every call goes through the gh CLI,
# which reads GH_TOKEN from the environment. Arguments go in as one array, so a
# gh flag such as -f is never read as a PowerShell parameter.

$ErrorActionPreference = 'Stop'

# Runs gh and returns its standard output as lines. Throws when gh fails, so a
# step never goes on after a call it depends on did not happen.
function Invoke-Gh {
    param([Parameter(Mandatory)][string[]]$Arguments)
    $output = & gh @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "gh $($Arguments -join ' ') failed with exit code $LASTEXITCODE"
    }
    return $output
}

# The id of the bot's newest comment that starts with Marker, or nothing.
function Get-BotCommentId {
    param([string]$Repo, [int]$Number, [string]$Marker)
    Invoke-Gh @('api', "repos/$Repo/issues/$Number/comments", '--paginate', '--jq',
        ".[] | select(.user.type == ""Bot"" and (.body | startswith(""$Marker""))) | .id") | Select-Object -Last 1
}

# Posts a comment that starts with Marker, or edits the one already there, so the
# bot keeps one comment per topic instead of adding a new one on every push.
function Set-BotComment {
    param([string]$Repo, [int]$Number, [string]$Marker, [string]$Text, [switch]$DryRun, [switch]$OnlyOnce)
    $id = Get-BotCommentId $Repo $Number $Marker
    if ($id -and $OnlyOnce) { Write-Host 'The comment is already there.'; return }
    $file = New-TemporaryFile
    try {
        Set-Content -LiteralPath $file -Value "$Marker`n$Text" -Encoding utf8NoBOM
        if ($id) {
            Invoke-GhWrite -DryRun:$DryRun @('api', '--method', 'PATCH', "repos/$Repo/issues/comments/$id", '-F', "body=@$file")
        } else {
            Invoke-GhWrite -DryRun:$DryRun @('api', '--method', 'POST', "repos/$Repo/issues/$Number/comments", '-F', "body=@$file")
        }
        if ($DryRun) { Write-Host $Text }
    } finally {
        Remove-Item -LiteralPath $file -ErrorAction SilentlyContinue
    }
}

function Remove-BotComment {
    param([string]$Repo, [int]$Number, [string]$Marker, [switch]$DryRun)
    $id = Get-BotCommentId $Repo $Number $Marker
    if ($id) { Invoke-GhWrite -DryRun:$DryRun @('api', '--method', 'DELETE', "repos/$Repo/issues/comments/$id") }
}

# True for someone who can push to the repository.
function Test-CanWrite {
    param([string]$Repo, [string]$Login)
    (Invoke-Gh @('api', "repos/$Repo/collaborators/$Login/permission", '--jq', '.permission')) -in 'admin', 'write'
}

# Does a write through gh, or only prints it in a dry run.
function Invoke-GhWrite {
    param([Parameter(Mandatory)][string[]]$Arguments, [switch]$DryRun)
    if ($DryRun) {
        Write-Host "[dry run] gh $($Arguments -join ' ')"
        return
    }
    Invoke-Gh $Arguments | Out-Null
}
