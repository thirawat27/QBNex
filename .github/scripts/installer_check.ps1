# The one-file installer on Windows: install into a folder that already holds a
# file of the user's and an old copy of qb.exe, compile and run a program with
# the installed compiler, install again over it, then uninstall.
param(
  [Parameter(Mandatory = $true)][string]$Setup,
  [Parameter(Mandatory = $true)][string]$Bundle,
  [Parameter(Mandatory = $true)][string]$Work
)
$ErrorActionPreference = 'Stop'
if (Test-Path $Work) { Remove-Item -Recurse -Force $Work }
New-Item -ItemType Directory -Force -Path $Work | Out-Null
$pkg = Join-Path $Work 'qbnex-setup-test.exe'
& $Setup --pack $Bundle --out $pkg
if ($LASTEXITCODE) { throw 'pack failed' }

# The installer carries the QBNex icon and version information (Explorer, the
# Details tab of its properties), also after the bundle is appended.
$info = [System.Diagnostics.FileVersionInfo]::GetVersionInfo((Resolve-Path $pkg).Path)
Write-Host "setup: $($info.FileDescription) $($info.ProductVersion), $($info.LegalCopyright)"
if ($info.ProductName -ne 'QBNex' -or -not $info.ProductVersion -or -not $info.LegalCopyright) { throw 'the installer has no version information' }
Add-Type -Namespace QbCheck -Name Res -MemberDefinition @'
[DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
public static extern IntPtr LoadLibraryEx(string name, IntPtr file, uint flags);
[DllImport("kernel32.dll")]
public static extern IntPtr FindResource(IntPtr module, IntPtr name, IntPtr type);
[DllImport("kernel32.dll")]
public static extern bool FreeLibrary(IntPtr module);
'@
$module = [QbCheck.Res]::LoadLibraryEx((Resolve-Path $pkg).Path, [IntPtr]::Zero, 2) # LOAD_LIBRARY_AS_DATAFILE
if ($module -eq [IntPtr]::Zero) { throw 'cannot open the installer to read its resources' }
$group = [QbCheck.Res]::FindResource($module, [IntPtr]1, [IntPtr]14) # icon group 1, RT_GROUP_ICON
[void][QbCheck.Res]::FreeLibrary($module)
if ($group -eq [IntPtr]::Zero) { throw 'the installer has no icon' }
Write-Host 'setup: icon present'
$dir = Join-Path $Work 'QBNex (Install) & Co'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
Set-Content -Path (Join-Path $dir 'notes.txt') -Value 'mine'
Set-Content -Path (Join-Path $dir 'qb.exe') -Value 'old qb'

function Invoke-Hello {
  $src = Join-Path $Work 'hello.bas'
  $exe = Join-Path $Work 'hello.exe'
  Set-Content -Path $src -Value 'PRINT "hello from"; 1 + 1'
  if (Test-Path $exe) { Remove-Item -Force $exe }
  & (Join-Path $dir 'qb.exe') $src -o $exe
  if ($LASTEXITCODE) { throw 'compile failed' }
  $env:QBNEX_HEADLESS = '1'; $env:QBNEX_NO_ERROR_DIALOG = '1'
  $out = (& $exe | Out-String).TrimEnd("`r", "`n")
  if ($out -ne 'hello from 2 ') { throw "unexpected output: [$out]" }
}

# A Windows without the Visual C++ redistributable: nothing shipped or built needs its DLLs.
function Assert-NoCRuntime([string]$File) {
  $text = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($File))
  if ($text -match '(?i)(vcruntime|msvcp)\d+(_\d+)?\.dll|api-ms-win-crt-') {
    throw "$File needs $($Matches[0]): built without crt-static (.cargo/config.toml)"
  }
}

function Assert-Notes {
  if ((Get-Content (Join-Path $dir 'notes.txt')) -ne 'mine') { throw "the user's file changed" }
}

# `qb web` with what the installer put in: the runtime folder, the packer and a page.
# The wasm is built by its own job, so a bundle made without it skips this.
$webBundled = Test-Path (Join-Path $Bundle 'web\qb_web.wasm')
function Invoke-Web {
  if (-not $webBundled) { Write-Host 'web: no runtime in this bundle, skipped'; return }
  foreach ($f in 'qb_web.wasm', 'qbnex.js', 'worker.js', 'player.js', 'template.html') {
    if (-not (Test-Path (Join-Path $dir "web\$f"))) { throw "web\$f was not installed" }
  }
  if (-not (Test-Path (Join-Path $dir 'qb-web-pack.exe'))) { throw 'qb-web-pack.exe was not installed' }
  $src = Join-Path $Work 'hello.bas'
  $out = Join-Path $Work 'hello_web'
  & (Join-Path $dir 'qb.exe') web $src -o $out
  if ($LASTEXITCODE) { throw 'qb web failed' }
  foreach ($f in 'index.html', 'prog.qir', 'qbnex.json', 'qb_web.wasm', 'qbnex.js', 'worker.js', 'player.js') {
    if (-not (Test-Path (Join-Path $out $f))) { throw "qb web did not write $f" }
  }
  $one = Join-Path $Work 'hello_one.html'
  & (Join-Path $dir 'qb.exe') web $src -s -o $one
  if ($LASTEXITCODE) { throw 'qb web -s failed' }
  if ((Get-Item $one).Length -lt 100000) { throw 'the one-file page is too small to hold the wasm' }
  Write-Host 'web: ok'
}
& $pkg --yes --no-path --no-menu --dir $dir
if ($LASTEXITCODE) { throw 'install failed' }
Assert-Notes
& (Join-Path $dir 'qb.exe') --version
if ($LASTEXITCODE) { throw 'qb --version failed' }
$env:QBIT_NO_UPDATE_CHECK = '1'
& (Join-Path $dir 'qbit.exe') --version
if ($LASTEXITCODE) { throw 'qbit --version failed' }
Invoke-Hello
foreach ($f in (Join-Path $dir 'qb.exe'), (Join-Path $dir 'qbit.exe'), (Join-Path $Work 'hello.exe')) { Assert-NoCRuntime $f }
Invoke-Web
Write-Host 'first install: ok'

& $pkg --yes --no-path --no-menu --dir $dir
if ($LASTEXITCODE) { throw 'second install failed' }
Invoke-Hello
Write-Host 'install over the old one: ok'

& (Join-Path $dir 'qbnex-setup.exe') --uninstall --yes --dir $dir
if ($LASTEXITCODE) { throw 'uninstall failed' }
# the uninstaller removes its own exe after it has ended
Start-Sleep -Seconds 5
if (Test-Path (Join-Path $dir 'qb.exe')) { throw 'uninstall left qb.exe behind' }
Assert-Notes
Write-Host 'uninstall: ok'
