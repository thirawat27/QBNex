# The labels the repository bot sets, and the rules that pick them. bot_label.ps1
# reads Paths for pull requests; bot_issue.ps1 reads Keywords and Paths for issues.

# Paths are -like wildcards, where * also matches "/". A file can earn several
# labels; Exclude takes a path back out of one rule. Keywords is a case-insensitive
# regular expression matched against an issue's title and text.
#
# A broad label (compiler, runtime, tools, ci) says which layer a change is in; a
# narrow one (stdlib, gpu, lsp, installer, docker, release, bot) names the part
# inside it, so a reviewer can filter for the piece they own.
$Rules = @(
    @{ Label = 'area: compiler';     Color = 'd93f0b'; Description = 'The self-hosted compiler and its Rust crates'; Paths = @('compiler/*', 'crates/compiler/*')
       Keywords = '\bcompil(e|er|es|ing|ation)\b|\bE\d{4}\b|syntax error|\bparser?\b' }
    @{ Label = 'area: stdlib';       Color = 'f29513'; Description = 'The standard library modules the compiler ships'; Paths = @('compiler/stdlib/*')
       Keywords = '\bstdlib\b|standard library' }
    @{ Label = 'area: bootstrap';    Color = 'b60205'; Description = 'bootstrap/qbnex.qir, the seed build of the compiler'; Paths = @('bootstrap/*')
       Keywords = '\bbootstrap\b|qbnex\.qir|fixpoint|self-?host' }
    @{ Label = 'area: runtime';      Color = '0e8a16'; Description = 'The runtime library programs link against'; Paths = @('crates/runtime/*', 'crates/compat/*')
       Keywords = '\bruntime\b|graphics|_newimage|\bscreen\s+\d|\bsound\b|\baudio\b|keyboard|\bmouse\b|\bfont\b|\bwindow\b|\bON TIMER\b' }
    @{ Label = 'area: gpu';          Color = '7057ff'; Description = 'GPU drawing and compute in the runtime'; Paths = @('crates/runtime/gpu/*')
       Keywords = '\bgpu\b|opengl|vulkan|\bmetal\b|wgpu|\bshader' }
    @{ Label = 'area: engine';       Color = '006b75'; Description = 'The VM, the JIT and native executables'; Paths = @('crates/engine/*')
       Keywords = '\bvm\b|\bjit\b|cranelift|native (exe|executable|build)|segfault|stack overflow|declare library' }
    @{ Label = 'area: web';          Color = '5319e7'; Description = 'The WebAssembly runtime and web packer'; Paths = @('crates/web/*', 'crates/tools/web-pack/*', '.github/scripts/build_web_wasm.sh')
       Keywords = '\bwasm\b|webassembly|\bbrowser\b|\bqb web\b' }
    @{ Label = 'area: compat';       Color = 'c5def5'; Description = 'QB64 and QBasic compatibility'; Paths = @('docs/dev/deviations.md')
       Keywords = '\bqb64\b|quick ?basic|qbasic 1\.1|compatib' }
    @{ Label = 'area: tools';        Color = 'bfdadc'; Description = 'Developer tools, build scripts and repository settings'; Paths = @('crates/tools/*', 'scripts/*', 'qb.cmd', 'qbnex.cmd', '.gitignore', '.gitattributes', '.editorconfig') }
    @{ Label = 'area: lsp';          Color = 'bfd4f2'; Description = 'The language server, debug adapter and formatter'; Paths = @('crates/tools/lsp/*', 'crates/tools/dap/*', 'crates/tools/fmt/*')
       Keywords = '\blsp\b|language server|debugger|debug adapter|\bdap\b|breakpoint|formatter|\bqb fmt\b' }
    @{ Label = 'area: installer';    Color = 'fef2c0'; Description = 'The installer and the self-updater'; Paths = @('crates/tools/setup/*', 'crates/tools/update/*', '.github/scripts/installer_check*')
       Keywords = '\binstall(er|ing|ation)?\b|qbnex-setup|self-?update|\bupdater\b|\bqb update\b' }
    @{ Label = 'area: extension';    Color = '1d76db'; Description = 'The VS Code extension'; Paths = @('packaging/vscode/*', 'crates/compiler/syntax/*', '.github/workflows/extension*')
       Keywords = 'vs ?code|visual studio code|\bextension\b|intellisense|syntax highlight' }
    @{ Label = 'area: docker';       Color = '0db7ed'; Description = 'Docker images and their workflow'; Paths = @('docker/*', '*Dockerfile*', '*docker-compose*', '.dockerignore', '.github/workflows/docker.yml')
       Keywords = '\bdocker\b|dockerfile|\bcontainer\b|\bpodman\b|ghcr\.io' }
    @{ Label = 'area: release';      Color = 'fbca04'; Description = 'Release builds, bundles, AppImage and release notes'
       Paths = @('packaging/*', 'dist/*', 'CHANGELOG.md', '.github/workflows/release.yml', '.github/scripts/appimage*', '.github/scripts/portable_bundle*', '.github/scripts/release_notes*')
       Exclude = @('packaging/vscode/*')
       Keywords = '\bappimage\b|portable (zip|bundle)|release notes|\bdownload(s|ed)? page\b' }
    @{ Label = 'area: ci';           Color = '000000'; Description = 'GitHub workflows and the repository bot'; Paths = @('.github/*'); Exclude = @('.github/dependabot.yml')
       Keywords = 'github actions|\bworkflow\b|\bci\b' }
    @{ Label = 'area: bot';          Color = 'ededed'; Description = 'The repository bot'; Paths = @('.github/workflows/bot.yml', '.github/scripts/bot_*')
       Keywords = 'qbnex bot|the bot\b' }
    @{ Label = 'area: tests';        Color = 'e4e669'; Description = 'Conformance, smoke and documentation tests'; Paths = @('tests/*')
       Keywords = '\bconformance\b|smoke test' }
    @{ Label = 'area: examples';     Color = 'f9d0c4'; Description = 'Example programs'; Paths = @('examples/*')
       Keywords = 'example program|examples? folder|\bshowcase\b' }
    @{ Label = 'area: assets';       Color = 'fef2c0'; Description = 'Logos, icons and screenshots'; Paths = @('assets/*')
       Keywords = '\blogo\b|\bicon\b|screenshot' }
    @{ Label = 'area: packages';     Color = 'a2eeef'; Description = 'The qbit package manager and the package registry'; Paths = @('registry/*', 'crates/tools/qbit/*')
       Keywords = '\bqbit\b|package (manager|registry)|qbit-registry' }
    # The qbit templates hold a Cargo.toml for new packages, not one QBNex builds with.
    @{ Label = 'area: dependencies'; Color = '0366d6'; Description = 'Rust crates, npm packages, the toolchain and Dependabot'
       Paths = @('Cargo.toml', '*/Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', '.cargo/*', '*package.json', '*package-lock.json', '.github/dependabot.yml')
       Exclude = @('crates/tools/qbit/templates/*')
       Keywords = 'cargo\.(toml|lock)|rust-toolchain|dependabot|\bcrate version\b' }
    @{ Label = 'area: legal';        Color = 'd4c5f9'; Description = 'Licenses, notices and contributor terms'
       Paths = @('LICENSE*', 'NOTICE*', 'CLA.md', 'TRADEMARKS.md', 'licenses/*')
       # Text that is about licensing, not one that only mentions a license in
       # passing ("use them under the project's license").
       Keywords = '\blicen[cs]ing\b|\brelicens|\blicen[cs]e (file|terms|text|header|notice|compatib\w*|violation|question|change|conflict)|\b(LICENSE|NOTICE)(-EXCEPTION)?\.(txt|md)\b|\bspdx\b|copyright (notice|header|holder)|\btrademark|\bCLA\b|contributor license agreement|\b(L?GPL|AGPL)(-?v?\d(\.\d)?)?\b|\bMIT licen[cs]e|\bapache[- ](licen[cs]e|2)|\bBSD licen[cs]e'
       TitleKeywords = '\blicen[cs]e|\btrademark|\bCLA\b' }
    @{ Label = 'area: docs';         Color = '0075ca'; Description = 'The manual, README files and the changelog'; Paths = @('docs/*', '*.md', '.github/workflows/docs.yml'); Exclude = @('CLA.md', 'TRADEMARKS.md')
       Keywords = '\bdocumentation\b|\bdocs?\b|\bmanual\b|\breadme\b|\btypo\b' }
)

# Changed lines, not counting files that tools write, decide a pull request's size.
$Generated = @('bootstrap/*', '*.qir', '*Cargo.lock', '*package-lock.json')
$Sizes = @(
    @{ Label = 'size: XS'; Below = 10;   Color = '3cbf00' }
    @{ Label = 'size: S';  Below = 50;   Color = '5d9801' }
    @{ Label = 'size: M';  Below = 250;  Color = 'ebb800' }
    @{ Label = 'size: L';  Below = 1000; Color = 'ff823f' }
    @{ Label = 'size: XL'; Below = [int]::MaxValue; Color = 'e11d21' }
)

# The system an issue happens on.
$OsRules = @(
    @{ Label = 'os: windows'; Color = '0078d4'; Description = 'Happens on Windows'; Keywords = '\bwindows\b|\bwin ?(10|11)\b|\.exe\b|\bcmd\.exe\b|\bpowershell\b' }
    @{ Label = 'os: linux';   Color = 'f6c915'; Description = 'Happens on Linux';   Keywords = '\blinux\b|\bubuntu\b|\bdebian\b|\bfedora\b|\barch ?linux\b|\bwsl\b|\bappimage\b' }
    @{ Label = 'os: macos';   Color = '999999'; Description = 'Happens on macOS';   Keywords = '\bmac ?os\b|\bos ?x\b|\bdarwin\b|apple silicon|\bmacbook\b' }
)

# The kind of an issue, checked on the title first and then on the text. These
# labels already exist in the repository.
#
# The first rule wins, so a title that opens as a request ("Feature: ...",
# "Add ...") stays one even when it names an error code.
$TypeRules = @(
    @{ Label = 'enhancement'; Keywords = '^\s*\[?(feature|feat|request|proposal|idea)\b|^\s*(please\s+)?(add|support|allow)\b' }
    @{ Label = 'bug';         Keywords = "\bcrash|\berror\b|exception|\bpanic|\bfail(s|ed|ing|ure)?\b|\bbroken\b|doesn'?t work|not work|\bwrong\b|incorrect|\bbug\b|regression|\bE\d{4}\b|\bhang(s|ing)?\b|freez|\bissues? (in|with|on)\b|\binstead of\b|\bunexpected|(?m)^\s*fix:|\bfixed (it|them) locally\b" }
    @{ Label = 'enhancement'; Keywords = '\bfeature\b|support for|please add|would be (nice|great|useful)|\brequest\b|\bproposal\b|\bsuggest|\benhancement\b|\badd (a|an|support)\b|\bimprove' }
    @{ Label = 'question';    Keywords = '^\s*(how|what|why|where|which|can i|is there|does)\b|\?\s*$' }
)
$TypeLabels = @('bug', 'enhancement', 'question', 'documentation', 'duplicate', 'invalid', 'wontfix')

$NeedsInfo = @{ Label = 'needs-info'; Color = 'd876e3'; Description = 'Waiting for the author to add details' }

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

# Every label the bot may create, with its colour and description.
function Get-LabelDefinitions {
    $sizeDefs = $Sizes | ForEach-Object {
        $range = if ($_.Below -eq [int]::MaxValue) { '1000 or more' } else { "fewer than $($_.Below)" }
        @{ Label = $_.Label; Color = $_.Color; Description = "Changes $range lines, not counting generated files" }
    }
    @($Rules) + @($sizeDefs) + @($OsRules) + @($NeedsInfo)
}

# Creates the labels in Wanted that the repository does not have yet.
function New-MissingLabels {
    param([string]$Repo, [string[]]$Wanted, [switch]$DryRun)
    $existing = @(Invoke-Gh @('api', "repos/$Repo/labels", '--paginate', '--jq', '.[].name'))
    foreach ($def in Get-LabelDefinitions | Where-Object { $Wanted -contains $_.Label -and $existing -notcontains $_.Label }) {
        Write-Host "Creating label '$($def.Label)'"
        Invoke-GhWrite -DryRun:$DryRun @('api', '--method', 'POST', "repos/$Repo/labels",
            '-f', "name=$($def.Label)", '-f', "color=$($def.Color)", '-f', "description=$($def.Description)")
    }
}

function Add-Labels {
    param([string]$Repo, [int]$Number, [string[]]$Labels, [switch]$DryRun)
    if (-not $Labels) { return }
    Write-Host "Adding: $($Labels -join ', ')"
    $fields = foreach ($label in $Labels) { '-f'; "labels[]=$label" }
    Invoke-GhWrite -DryRun:$DryRun (@('api', '--method', 'POST', "repos/$Repo/issues/$Number/labels") + $fields)
}

function Remove-Label {
    param([string]$Repo, [int]$Number, [string]$Label, [switch]$DryRun)
    Write-Host "Removing: $Label"
    Invoke-GhWrite -DryRun:$DryRun @('api', '--method', 'DELETE', "repos/$Repo/issues/$Number/labels/$([uri]::EscapeDataString($Label))")
}
