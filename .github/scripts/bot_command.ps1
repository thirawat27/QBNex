# Runs a slash command from the first line of an issue or pull request comment.
# Only people who can write to the repository may use them. The comment text comes
# in through the COMMENT_BODY environment variable and is never run as code.
#
#   /rerun               run the failed jobs of this pull request's latest runs again
#   /label a, b          add labels that already exist in the repository
#   /unlabel a, b        remove labels
#   /relabel             set the bot's labels again from the current files or text
#   /assign [@a @b]      assign people (yourself when nobody is named)
#   /unassign [@a @b]    take people off (yourself when nobody is named)
#   /close [not planned] close the issue or pull request
#   /reopen              open it again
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
| `/relabel` | Sets the bot's labels again: `area:` and `size:` from a pull request's files, or `area:`, `os:` and the kind from an issue's text. |
| `/assign @a @b` | Assigns people; yourself when nobody is named. |
| `/unassign @a @b` | Takes people off; yourself when nobody is named. |
| `/close` | Closes it. `/close not planned` closes an issue as not planned. |
| `/reopen` | Opens it again. |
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

# "@a @b" or "a, b" to logins; the commenter when nothing is written, nobody when
# what is written names nobody.
function Split-Logins([string]$Text) {
    if (-not $Text) { return $Author }
    $Text -split '[\s,]+' | ForEach-Object { $_.TrimStart('@') } | Where-Object { $_ -match '^[A-Za-z0-9-]+(\[bot\])?$' }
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
if ($command -notin 'rerun', 'label', 'unlabel', 'relabel', 'assign', 'unassign', 'close', 'reopen', 'help') {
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

    'relabel' {
        if ($PullRequest) {
            & "$PSScriptRoot/bot_label.ps1" -Repo $Repo -Number $Number -DryRun:$DryRun
        } else {
            & "$PSScriptRoot/bot_issue.ps1" -Repo $Repo -Number $Number -Action relabel -DryRun:$DryRun
        }
        Add-Reaction '+1'
    }

    { $_ -in 'assign', 'unassign' } {
        $logins = @(Split-Logins $rest)
        if (-not $logins) { Send-Reply "write GitHub user names after ``/$command``, or nothing for yourself."; return }
        $method = if ($command -eq 'assign') { 'POST' } else { 'DELETE' }
        $fields = foreach ($login in $logins) { '-f'; "assignees[]=$login" }
        Invoke-GhWrite -DryRun:$DryRun (@('api', '--method', $method, "repos/$Repo/issues/$Number/assignees") + $fields)
        # GitHub skips people who cannot be assigned without an error; say who they were.
        if ($command -eq 'assign' -and -not $DryRun) {
            $now = @(Invoke-Gh @('api', "repos/$Repo/issues/$Number", '--jq', '.assignees[].login'))
            $skipped = @($logins | Where-Object { $now -notcontains $_ })
            if ($skipped) {
                Add-Reaction 'confused'
                $names = ($skipped | ForEach-Object { '@' + $_ }) -join ', '
                Send-Reply "could not assign ${names}: only people who can work on this repository can be assigned."
                return
            }
        }
        Add-Reaction '+1'
    }

    'close' {
        $reason = if (-not $PullRequest -and $rest -match '(?i)^not[ _-]?planned$') { 'not_planned' } else { 'completed' }
        $fields = @('-f', 'state=closed')
        if (-not $PullRequest) { $fields += @('-f', "state_reason=$reason") }
        Invoke-GhWrite -DryRun:$DryRun (@('api', '--method', 'PATCH', "repos/$Repo/issues/$Number") + $fields)
        Add-Reaction '+1'
    }

    'reopen' {
        Invoke-GhWrite -DryRun:$DryRun @('api', '--method', 'PATCH', "repos/$Repo/issues/$Number", '-f', 'state=open')
        Add-Reaction '+1'
    }
}