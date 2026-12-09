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

# Does a write through gh, or only prints it in a dry run.
function Invoke-GhWrite {
    param([Parameter(Mandatory)][string[]]$Arguments, [switch]$DryRun)
    if ($DryRun) {
        Write-Host "[dry run] gh $($Arguments -join ' ')"
        return
    }
    Invoke-Gh $Arguments | Out-Null
}
