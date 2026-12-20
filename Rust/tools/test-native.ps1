#requires -Version 5.1
# Checks the standalone folder without starting any compatibility components.
[CmdletBinding()]
param([string]$Directory, [switch]$Gui, [switch]$Portable, [string]$VideoSample, [string]$Guard)
$ErrorActionPreference = 'Stop'
if (!$Directory) { $Directory = Join-Path $PSScriptRoot '..\dist-native' }
$root = (Resolve-Path -LiteralPath $Directory).Path
$exe = (Resolve-Path -LiteralPath (Join-Path $root 'TiefseeRust.exe')).Path
$fixtures = if ($Portable) { "$PSScriptRoot\..\tests" } else { "$PSScriptRoot\..\..\Tests\Tiefsee.Tests\TestData" }
$pdf = (Resolve-Path -LiteralPath "$PSScriptRoot\..\tests\pages.pdf").Path
$forbidden = '^(msedgewebview2|WebView2Loader|Microsoft\.Web\.WebView2.*|coreclr|mscoree|hostfxr|Tiefsee)\.(dll|exe)$'
$blocked = @(Get-ChildItem -LiteralPath $root -Recurse -File | Where-Object Name -Match $forbidden)
if ($blocked.Count -or (Test-Path -LiteralPath (Join-Path $root 'full'))) {throw 'Unexpected companion, CLR or WebView components'}
if (!$Portable) {
    $tree = cargo tree --manifest-path "$PSScriptRoot\..\Cargo.toml" --locked --offline --all-features -e normal --prefix none
    if ($LASTEXITCODE -or ($tree -match '^(webview2.*|wry|tauri|web-view|cef) ')) {throw 'Could not verify native dependency tree'}
}
$sample = (Resolve-Path -LiteralPath (Join-Path $fixtures 'colors.png')).Path
$probe = Join-Path $root 'missing-browser-runtime'
if (Test-Path -LiteralPath $probe) {throw 'Expected a nonexistent runtime path'}
function Test-Viewer([string]$File,[string]$Mode) {
    $program=if ($Guard) {$Guard} else {$exe}
    $si=[Diagnostics.ProcessStartInfo]::new($program)
    $si.WorkingDirectory=$root
    $si.UseShellExecute=$false
    $si.RedirectStandardOutput=$true
    $si.RedirectStandardError=$true
    $si.StandardOutputEncoding=[Text.Encoding]::UTF8
    $envVars=$si.EnvironmentVariables
    $envVars["PATH"]="$env:SystemRoot\System32;$env:SystemRoot"
    if (!$Guard) { $envVars["WEBVIEW2_BROWSER_EXECUTABLE_FOLDER"]=$probe }
    $envVars["DOTNET_ROOT"]=$probe
    $envVars["DOTNET_ROOT_X64"]=$probe
    $envVars.Remove("TIEFSEE_CPU")
    $envVars.Remove("TIEFSEE_DX12")
    $envVars.Remove("TIEFSEE_BENCH")
    # All test paths are resolved files. Windows filenames cannot contain quotes.
    $si.Arguments='"' + $File + '"'
    if ($Mode -eq 'Inspect') {
        $si.Arguments='--inspect ' + $si.Arguments
    } else {
        $envVars["TIEFSEE_BENCH"]='1'
        if ($Mode -eq 'CPU') { $envVars["TIEFSEE_CPU"]='1' }
        if ($Mode -eq 'DX12') { $envVars["TIEFSEE_DX12"]='1' }
    }
    if ($Guard) { $si.Arguments='--strict "' + $exe + '" ' + $si.Arguments }
    $proc=[Diagnostics.Process]::Start($si)
    $seen = [Collections.Generic.HashSet[string]]::new()
    try {
        $out=$proc.StandardOutput.ReadToEndAsync()
        $err=$proc.StandardError.ReadToEndAsync()
        $timer=[Diagnostics.Stopwatch]::StartNew()
        while (!$proc.WaitForExit(15)) {
            if ($timer.Elapsed.TotalSeconds -gt 30) {
                $proc.Refresh()
                $state = "pid=$($proc.Id) cpu=$($proc.TotalProcessorTime) window=$($proc.MainWindowHandle)"
                # This process runs a read-only fixture with no unsaved user state.
                # Keep the output even when Windows does not deliver WM_CLOSE.
                if (!$proc.HasExited) {
                    [void]$proc.CloseMainWindow()
                    if (!$proc.WaitForExit(2000)) { $proc.Kill() }
                }
                if (!$proc.WaitForExit(3000)) { throw "Timed out stopping $Mode $state" }
                throw "Timed out: $Mode $state $($out.GetAwaiter().GetResult()) $($err.GetAwaiter().GetResult())"
            }
            if ($Guard) { continue }
            $proc.Refresh()
            try {foreach($m in $proc.Modules){[void]$seen.Add($m.ModuleName)}}
            catch {if (!$proc.HasExited){ throw }}
        }
        $text=$out.GetAwaiter().GetResult()
        if ($proc.ExitCode -ne 0) {throw "$Mode failed: $($err.GetAwaiter().GetResult())"}
        $loads=$seen.Count
        $media=$seen.Contains('mfplay.dll')
        if ($Guard) {
            $trace=$err.GetAwaiter().GetResult()
            if ($trace -notmatch '(?m)^GUARD loads=([1-9][0-9]*) children=0 mfplay=(true|false)\s*$') {
                throw "Missing sandbox evidence or unexpected child: $trace"
            }
            $loads=[int]$Matches[1]
            $media=$Matches[2] -eq 'true'
        }
        if ($seen | Where-Object {$_ -match $forbidden}) {throw "Loaded a forbidden module: $Mode"}
        if ($Mode -eq 'Inspect') {
            if ($File -eq $pdf) {
                if ($text -notmatch "\t2400x1600\t1\tWindows PDF\ttrue\t\[0, 255, 0, 255\]") {throw $text}
            } elseif ($text -notmatch "\t96x64\t1\tarchive\t") {throw $text}
        } elseif ($Mode -eq 'Video') {
            if (!$loads -or $text -notmatch 'media [1-9]\d*x[1-9]\d* [0-9]+\.[0-9]+/' -or !$media) {throw "No video playback: $text"}
        } elseif ($Mode -eq 'Document') {
            if (!$loads -or $text -notmatch 'document paint') {throw "Document not painted: $text"}
        } else {
            if (!$loads -or $text -notmatch '(GPU readback Ok|CPU readback Some)\(\[\d+, \d+, \d+, 255\]\)') {throw "No readback: $text"}
            if ($Mode -eq 'CPU' -and $text -match 'GPU ') {throw $text}
            $pixel = if ($File -eq $pdf) { '[0, 255, 0, 255]' } else { '[20, 200, 210, 255]' }
            if ($File -eq $pdf -and $text -notmatch 'page 1 2400x1600') {throw "Unexpected page: $text"}
            if (!$text.Contains($pixel)) {throw "Unexpected pixel: $text"}
        }
        $summary=if ($Guard) {"$loads DLL events, 0 children"} else {"$loads modules"}
        "$Mode $([IO.Path]::GetFileName($File)) | $summary | $(($text.Trim() -split '\r?\n')[-1])"
    } finally {
        try {
            if (!$proc.HasExited) {
                [void]$proc.CloseMainWindow()
                if (!$proc.WaitForExit(2000)) { $proc.Kill() }
            }
        } finally { $proc.Dispose() }
    }
}
$temp=Join-Path ([IO.Path]::GetTempPath()) ("Tiefsee-native-"+[guid]::NewGuid().ToString('N'))
$zip="$temp.zip"
$seven="$temp.7z"
$markdown="$temp.md"
try {
    Compress-Archive -LiteralPath $sample -DestinationPath $zip
    Test-Viewer $zip Inspect
    Test-Viewer $pdf Inspect
    if (!$Portable) {
        $tool=Join-Path $env:ProgramFiles '7-Zip\7z.exe'
        if (!(Test-Path -LiteralPath $tool)) { $tool=(Get-Command 7z.exe).Source }
        & $tool a -t7z $seven $sample | Out-Null
        if ($LASTEXITCODE) {throw 'Could not prepare 7z sample'}
        Test-Viewer $seven Inspect
    }
    if ($Gui) {
        Set-Content -LiteralPath $markdown -Encoding UTF8 -Value "# Tiefsee Rust`n`n- Local document"
        Test-Viewer $markdown Document
        if ($VideoSample) { Test-Viewer (Resolve-Path -LiteralPath $VideoSample).Path Video }
        Test-Viewer $sample CPU
        Test-Viewer $zip CPU
        Test-Viewer $pdf CPU
        if (!$Portable) { Test-Viewer $seven CPU }
        Test-Viewer $pdf Auto
        Test-Viewer $sample Auto
        Test-Viewer $sample DX12
    }
} finally {
    foreach ($file in $zip,$seven,$markdown) { if(Test-Path -LiteralPath $file){ Remove-Item -LiteralPath $file } }
}
