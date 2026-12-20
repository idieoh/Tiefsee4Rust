#requires -Version 7.2
# Checks the standalone folder without starting any compatibility components.
[CmdletBinding()]
param([string]$Directory = "$PSScriptRoot\..\dist-native", [switch]$Gui)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $Directory).Path
$exe = (Resolve-Path -LiteralPath (Join-Path $root 'TiefseeRust.exe')).Path
$fixtures = (Resolve-Path -LiteralPath "$PSScriptRoot\..\..\Tests\Tiefsee.Tests\TestData").Path
$forbidden = '^(msedgewebview2|WebView2Loader|Microsoft\.Web\.WebView2.*|coreclr|mscoree|hostfxr|Tiefsee)\.(dll|exe)$'
$blocked = @(Get-ChildItem -LiteralPath $root -Recurse -File | Where-Object Name -Match $forbidden)
if ($blocked.Count -or (Test-Path -LiteralPath (Join-Path $root 'full'))) {throw 'Unexpected companion, CLR or WebView components'}
$tree = cargo tree --manifest-path "$PSScriptRoot\..\Cargo.toml" --locked --offline -e normal --prefix none
if ($LASTEXITCODE -or ($tree -match '^(webview2.*|wry|tauri|web-view|cef) ')) {throw 'Could not verify native dependency tree'}
$sample = Join-Path $fixtures 'colors.png'
$probe = Join-Path $root 'missing-browser-runtime'
if (Test-Path -LiteralPath $probe) {throw 'Expected a nonexistent runtime path'}
function Test-Viewer([string]$File,[string]$Mode) {
    $si=[Diagnostics.ProcessStartInfo]::new($exe)
    $si.WorkingDirectory=$root
    $si.UseShellExecute=$false
    $si.RedirectStandardOutput=$true
    $si.RedirectStandardError=$true
    $si.StandardOutputEncoding=[Text.Encoding]::UTF8
    $si.Environment["PATH"]="$env:SystemRoot\System32;$env:SystemRoot"
    $si.Environment["WEBVIEW2_BROWSER_EXECUTABLE_FOLDER"]=$probe
    $si.Environment["DOTNET_ROOT"]=$probe
    $si.Environment["DOTNET_ROOT_X64"]=$probe
    if ($Mode -eq 'Inspect') {
        $si.ArgumentList.Add('--inspect')
    } else {
        $si.Environment["TIEFSEE_BENCH"]='1'
        $si.Environment.Remove("TIEFSEE_CPU") | Out-Null
        $si.Environment.Remove("TIEFSEE_DX12") | Out-Null
        if ($Mode -eq 'CPU') { $si.Environment["TIEFSEE_CPU"]='1' }
        if ($Mode -eq 'DX12') { $si.Environment["TIEFSEE_DX12"]='1' }
    }
    $si.ArgumentList.Add($File)
    $proc=[Diagnostics.Process]::Start($si)
    $seen = [Collections.Generic.HashSet[string]]::new()
    try {
        $out=$proc.StandardOutput.ReadToEndAsync()
        $err=$proc.StandardError.ReadToEndAsync()
        $timer=[Diagnostics.Stopwatch]::StartNew()
        while (!$proc.WaitForExit(15)) {
            if ($timer.Elapsed.TotalSeconds -gt 30) {throw "Timed out: $Mode"}
            $proc.Refresh()
            try {foreach($m in $proc.Modules){[void]$seen.Add($m.ModuleName)}}
            catch {if (!$proc.HasExited){ throw }}
        }
        $text=$out.GetAwaiter().GetResult()
        if ($proc.ExitCode -ne 0) {throw "$Mode failed: $($err.GetAwaiter().GetResult())"}
        if ($seen | Where-Object {$_ -match $forbidden}) {throw "Loaded a forbidden module: $Mode"}
        if ($Mode -eq 'Inspect') {
            if ($text -notmatch "\t96x64\t1\tarchive\t") {throw $text}
        } else {
            if (!$seen.Count -or $text -notmatch '(GPU readback Ok|CPU readback Some)\(\[\d+, \d+, \d+, 255\]\)') {throw "No readback: $text"}
            if ($Mode -eq 'CPU' -and $text -match 'GPU ') {throw $text}
        }
        "$Mode $([IO.Path]::GetFileName($File)) | $($seen.Count) modules | $(($text.Trim() -split '\r?\n')[-1])"
    } finally { $proc.Dispose() }
}
$temp=Join-Path ([IO.Path]::GetTempPath()) ("Tiefsee-native-"+[guid]::NewGuid().ToString('N'))
$zip="$temp.zip"
$seven="$temp.7z"
try {
    Compress-Archive -LiteralPath $sample -DestinationPath $zip
    $tool=Join-Path $env:ProgramFiles '7-Zip\7z.exe'
    if (!(Test-Path -LiteralPath $tool)) { $tool=(Get-Command 7z.exe).Source }
    & $tool a -t7z $seven $sample | Out-Null
    if ($LASTEXITCODE) {throw 'Could not prepare 7z sample'}
    Test-Viewer $zip Inspect
    Test-Viewer $seven Inspect
    if ($Gui) {
        Test-Viewer $sample CPU
        Test-Viewer $zip CPU
        Test-Viewer $seven CPU
        Test-Viewer $sample Auto
        Test-Viewer $sample DX12
    }
} finally {
    foreach ($file in $zip,$seven) { if(Test-Path -LiteralPath $file){ Remove-Item -LiteralPath $file } }
}
