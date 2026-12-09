# Runs a slash command from the first line of an issue or pull request comment.
# Only people who can write to the repository may use them. The comment text comes
# in through the COMMENT_BODY environment variable and is never run as code.
#
#   /rerun               run the failed jobs of this pull request's latest runs again
#   /label a, b          add labels that already exist in the repository
#   /unlabel a, b        remove labels
#   /help                list the commands
#
#   pwsh .github/scripts/bot_command.ps1 -Repo owner/name -Number 24 -Author login
#        -CommentId 123 [-PullRequest] [-DryRun]

param(
    [Parameter(Mandatory)][string]$Repo,
    [Parameter(Mandatory)][int]$Number,
    [Parameter(Mandatory)][string]$Author,
    [long]$CommentId,
    [switch]$PullRequest,
    [string]$Body = $env:COMMENT_BODY,
    [switch]$DryRun
)

. "$PSScriptRoot/bot_common.ps1"

$Marker = '<!-- qbnex-bot -->'
$Help = @'
| Command | What it does |
| --- | --- |
| `/rerun` | Runs the failed jobs of this pull request's latest workflow runs again. |
| `/label a, b` | Adds labels. Each one must already exist in the repository. |
| `/unlabel a, b` | Removes labels. |
| `/help` | Shows this list. |

Only people who can write to the repository can use these commands.
'@

function Send-Reply([string]$Text) {
    $file = New-TemporaryFile
    try {
        Set-Content -LiteralPath $file -Value "$Marker`n**QBNex bot**: $Text" -Encoding utf8NoBOM
        Invoke-GhWrite -DryRun:$DryRun @('api', '--method', 'POST', "repos/$Repo/issues/$Number/comments", '-F', "body=@$file")
        if ($DryRun) { Write-Host $Text }
    } finally {
        Remove-Item -LiteralPath $file -ErrorAction SilentlyContinue
    }
}

function Add-Reaction([string]$Content) {
    if ($CommentId -le 0) { return }
    Invoke-GhWrite -DryRun:$DryRun @('api', '--method', 'POST', "repos/$Repo/issues/comments/$CommentId/reactions", '-f', "content=$Content")
}

function Split-Labels([string]$Text) {
    @($Text -split ',' | ForEach-Object { $_.Trim().Trim('"', "'", '`') } | Where-Object { $_ })
}

$line = (($Body ?? '') -split "`r?`n" | Where-Object { $_.Trim() } | Select-Object -First 1)
if (-not $line -or $line.Trim() -notmatch '^/(?<name>[a-z]+)(\s+(?<rest>.*))?$') {
    Write-Host 'The comment holds no command.'
    return
}
$command = $Matches.name.ToLowerInvariant()
$rest = "$($Matches.rest)".Trim()
if ($command -notin 'rerun', 'label', 'unlabel', 'help') {
    Write-Host "'/$command' is not a bot command."
    return
}
Write-Host "@$Author asked for /$command $rest"

$permission = Invoke-Gh @('api', "repos/$Repo/collaborators/$Author/permission", '--jq', '.permission')
if ($permission -notin 'admin', 'write') {
    Add-Reaction 'confused'
    Send-Reply "@$Author, only people who can write to this repository can use bot commands."
    return
}

switch ($command) {
    'help' {
        Send-Reply "these are the commands I know.`n`n$Help"
    }

    'rerun' {
        if (-not $PullRequest) {
            Send-Reply '`/rerun` only works on a pull request.'
            return
        }
        $sha = Invoke-Gh @('api', "repos/$Repo/pulls/$Number", '--jq', '.head.sha')
        # A workflow can run more than once for one commit; only its newest run counts.
        $runs = Invoke-Gh @('api', "repos/$Repo/actions/runs?head_sha=$sha&per_page=100", '--jq',
            '.workflow_runs | group_by(.workflow_id) | map(max_by(.created_at)) | .[] | select(.conclusion == "failure" or .conclusion == "cancelled" or .conclusion == "timed_out") | "\(.id)\t\(.name)"')
        $runs = @($runs | Where-Object { $_ })
        if (-not $runs) {
            Send-Reply "no workflow run of the latest commit (``$($sha.Substring(0, 7))``) failed, so there is nothing to run again."
            return
        }
        $names = foreach ($run in $runs) {
            $id, $name = $run -split "`t", 2
            Invoke-GhWrite -DryRun:$DryRun @('api', '--method', 'POST', "repos/$Repo/actions/runs/$id/rerun-failed-jobs")
            "**$name**"
        }
        Add-Reaction 'rocket'
        Send-Reply "running the failed jobs again: $($names -join ', ')."
    }

    'label' {
        $labels = Split-Labels $rest
        if (-not $labels) { Send-Reply 'write the labels after `/label`, separated by commas.'; return }
        $existing = @(Invoke-Gh @('api', "repos/$Repo/labels", '--paginate', '--jq', '.[].name'))
        $unknown = @($labels | Where-Object { $existing -notcontains $_ })
        if ($unknown) {
            Add-Reaction 'confused'
            $list = ($unknown | ForEach-Object { '`' + $_ + '`' }) -join ', '
            Send-Reply "these labels do not exist: $list. Nothing was changed."
            return
        }
        $fields = foreach ($label in $labels) { '-f'; "labels[]=$label" }
        Invoke-GhWrite -DryRun:$DryRun (@('api', '--method', 'POST', "repos/$Repo/issues/$Number/labels") + $fields)
        Add-Reaction '+1'
    }

    'unlabel' {
        $labels = Split-Labels $rest
        if (-not $labels) { Send-Reply 'write the labels after `/unlabel`, separated by commas.'; return }
        $have = @(Invoke-Gh @('api', "repos/$Repo/issues/$Number/labels", '--paginate', '--jq', '.[].name'))
        foreach ($label in $labels | Where-Object { $have -contains $_ }) {
            Invoke-GhWrite -DryRun:$DryRun @('api', '--method', 'DELETE', "repos/$Repo/issues/$Number/labels/$([uri]::EscapeDataString($label))")
        }
        Add-Reaction '+1'
    }
}
