#requires -Version 7.2
# Optional integration test. Microsoft binaries are control inputs only.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Loader,
    [string]$Runtime,
    [string]$VideoSample,
    [string]$Directory = "$PSScriptRoot\..\dist-native"
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $Directory).Path
$viewer = (Resolve-Path -LiteralPath (Join-Path $root 'TiefseeRust.exe')).Path
$Loader = (Resolve-Path -LiteralPath $Loader).Path
if (!$Runtime) {
    $candidates = foreach ($base in [Environment]::GetFolderPath('ProgramFilesX86'),$env:ProgramFiles,$env:LOCALAPPDATA) {
        if (!$base) { continue }
        $folder = Join-Path $base 'Microsoft\EdgeWebView\Application'
        if (!(Test-Path -LiteralPath $folder)) { continue }
        Get-ChildItem -LiteralPath $folder -Directory |
            Where-Object { $_.Name -match '^\d+\.\d+\.\d+\.\d+$' } |
            ForEach-Object { Get-Item -LiteralPath (Join-Path $_.FullName 'msedgewebview2.exe') -ErrorAction SilentlyContinue }
    }
    $Runtime = ($candidates | Sort-Object { [version]$_.Directory.Name } -Descending | Select-Object -First 1).FullName
}
if (!$Runtime) {throw 'Controls require an installed WebView2 Runtime. Run test-native.ps1 directly on a clean system.'}
$Runtime = (Resolve-Path -LiteralPath $Runtime).Path
foreach ($file in $Loader,$Runtime) {
    $sig = Get-AuthenticodeSignature -LiteralPath $file
    if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notlike 'CN=Microsoft Corporation,*') {
        throw "Microsoft signature required for control: $file"
    }
}
if ($VideoSample) { $VideoSample = (Resolve-Path -LiteralPath $VideoSample).Path }
Push-Location -LiteralPath "$PSScriptRoot\.."
try {
    cargo build --offline --locked --release --example webview_guard
    if ($LASTEXITCODE) { throw 'Sandbox build failed' }
    $meta = cargo metadata --offline --locked --format-version 1 --no-deps | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cannot locate sandbox runner' }
    $guard = (Resolve-Path -LiteralPath (Join-Path $meta.target_directory 'release\examples\webview_guard.exe')).Path
    "Microsoft-signed controls: Runtime $((Get-Item -LiteralPath $Runtime).VersionInfo.FileVersion), Loader $((Get-Item -LiteralPath $Loader).VersionInfo.FileVersion)"
    & $guard --controls $Runtime $Loader
    if ($LASTEXITCODE) { throw 'Block controls failed. No viewer test can pass without them.' }
    & $guard --idle $viewer
    if ($LASTEXITCODE) { throw 'Empty window test failed' }
    & "$PSScriptRoot\test-native.ps1" -Directory $root -Guard $guard -Gui -VideoSample $VideoSample
    & "$PSScriptRoot\test-formats.ps1" -Exe $viewer -Guard $guard
    'PASS: controls, single-process viewer and restricted codec tests.'
} finally { Pop-Location }
